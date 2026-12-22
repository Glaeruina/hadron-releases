//! Le générique de fin (`EndingCreditsRun`, état du jeu 0x13 : `PlayMovie 6`), sa logique
//! (12.6, G2, EXP-073).
//!
//! Image : un projectionniste qui suit deux partitions à la fois. La première (piste 0) règle les
//! images : six calques de fond qui apparaissent, glissent et s'effacent, la luminosité des deux
//! écrans, l'échange des écrans. La seconde (piste 1) fait passer les noms de l'équipe : 14 cases
//! de texte qui apparaissent, glissent et disparaissent. Les deux partitions se donnent
//! rendez-vous (attente synchronisée) pour rester d'accord ; à la fin, « END » attend A.
//!
//! Une commande fait 16 octets (`+0` le code, `+4` un court, `+8` un mot, `+0xC` et `+0xE` deux
//! courts). Chaque image, pour chaque piste, dans l'ordre 0 puis 1 (`CreditsSceneStep`, état 2) :
//! - compteur −2 (rendez-vous) : si l'autre piste attend au même rendez-vous, les deux repartent ;
//! - −1 : A pressé, elle repart ;
//! - 0 : une commande (de code 0 à 0x14) est jouée, ou toutes les commandes de texte (0x15 à
//!   0x17) qui se suivent ;
//! - sinon : le compteur baisse ; arrivé à 0 avec un rendez-vous, il passe à −2.
//!
//! Puis le glissement de chaque calque, son fondu, le glissement de chaque case de texte ; après
//! la scène, la luminosité des deux écrans (`CreditsBrightnessStep`). Toutes les glissades
//! suivent `départ + t × (arrivée − départ) / n`, la division du jeu tronquée vers 0
//! (`Div32Signed`). `[CRA][code lu : CreditsSceneStep et ses fonctions, EXP-073 G1]`

use crate::sound::{Music, SoundRequest};

/// La séquence de la musique du générique (`ENDING`, `ScriptBgmPlay`).
pub const ENDING_MUSIC: i32 = 40;

/// Une commande de piste (16 octets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub op: u32,
    /// `+4` : une durée, un n° de texte.
    pub a: i16,
    /// `+8` : un rendez-vous, une ressource, un n° de calque ou de case.
    pub w: u32,
    /// `+0xC`, `+0xE` : une valeur, une place (y puis x pour les calques ; x puis y pour les
    /// textes).
    pub c: i16,
    pub e: i16,
}

impl Command {
    /// Lit une commande de 16 octets.
    pub fn read(b: &[u8; 16]) -> Self {
        let u32_at = |k: usize| u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
        let i16_at = |k: usize| i16::from_le_bytes([b[k], b[k + 1]]);
        Self {
            op: u32_at(0),
            a: i16_at(4),
            w: u32_at(8),
            c: i16_at(0xC),
            e: i16_at(0xE),
        }
    }
}

/// Une valeur qui glisse en ligne droite de `from` à `to` en `n` pas (`t` : les pas faits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glide {
    pub value: i32,
    pub from: i32,
    pub to: i32,
    pub n: i32,
    pub t: i32,
}

impl Glide {
    /// Posée tout de suite.
    fn set(&mut self, v: i32) {
        *self = Self {
            value: v,
            from: v,
            to: v,
            n: 0,
            t: 0,
        };
    }

    /// Vers `to` en `n` pas, depuis la valeur courante.
    fn toward(&mut self, to: i32, n: i32) {
        self.from = self.value;
        self.to = to;
        self.n = n;
        self.t = 0;
    }

    /// Un pas ; rend vrai s'il en a fait un.
    fn step(&mut self) -> bool {
        if self.n == 0 {
            return false;
        }
        self.t += 1;
        // La division de Rust tronque vers 0, comme `Div32Signed`.
        self.value = self.from + (self.t * (self.to - self.from)) / self.n;
        if self.t == self.n {
            self.set(self.value);
        }
        true
    }
}

/// Un calque de fond : son BG (1, 2, 3 en haut ; 5, 6 en bas), sa ressource, sa place, son fondu
/// (EVA de 0 à 16, `BLDCNT` ; 0 le cache), et s'il est montré (bit 0 de son objet fond).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layer {
    pub bg: i32,
    pub resource: u32,
    pub x: Glide,
    pub y: Glide,
    pub alpha: Glide,
    pub shown: bool,
}

/// Ce que montre un BG (0 à 3 le moteur A, 4 à 7 le B) : la ressource posée en mémoire vidéo au
/// dernier calque montré dessus (`NNS_G2dBGSetup`), et le défilement écrit (`BgObjectStep`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BgShown {
    pub resource: u32,
    pub x: i32,
    pub y: i32,
}

/// L'affichage tel que le gestionnaire de fonds du jeu le règle (`0x0205E854` : montrer ou
/// cacher, `0x0205EB18` : poser, `CreditsLayerFade` : mélanger) `[CRA][code lu ; CONFIRMÉ
/// EXP-073 : états 2D relevés, traces/teleport/credits19/screens/]`.
///
/// Image : un régisseur qui tient, pour chaque projecteur (BG), la diapositive posée et le
/// calque qui l'a demandée ; montrer un calque éteint le précédent du même projecteur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub bgs: [BgShown; 8],
    /// Le calque montré sur chaque BG (`0x020D70A8` à `0x020D70C4`).
    owner: [Option<usize>; 8],
    /// Les couches visibles de chaque moteur (`DISPCNT` bits 8 à 12 : `0x020D7068`,
    /// `0x020D706C`) ; au départ BG0 et les sprites en haut, les sprites en bas.
    pub visible: [u8; 2],
    /// Le dernier mélange écrit dans chaque moteur (`BLDCNT`, `BLDALPHA`) : le calque fondu en
    /// première cible, les autres couches visibles en seconde (`G2x_SetBlendAlpha`).
    pub blend: [(u16, u16); 2],
}

impl Default for Display {
    fn default() -> Self {
        Self {
            bgs: [BgShown::default(); 8],
            owner: [None; 8],
            visible: [0x11, 0x10],
            blend: [(0, 0); 2],
        }
    }
}

impl Layer {
    /// Le glissement de la place, x et y ensemble (un seul compteur dans le jeu, `+0x38`).
    fn move_step(&mut self) -> bool {
        let moved = self.x.step();
        self.y.step();
        moved
    }
}

/// Une case de texte : le texte qu'elle porte (jeu 10 pour les cases 0 à 6, l'écran du haut ; 11
/// pour 7 à 13, celui du bas), sa place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub shown: Option<usize>,
    pub x: Glide,
    pub y: Glide,
}

/// Une piste : son compteur (−2 rendez-vous, −1 attendre A, 0 lire, > 0 attendre), son
/// rendez-vous, sa commande courante (le script, la place).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub counter: i32,
    pub sync: u32,
    pub script: usize,
    pub pc: usize,
}

/// Les BG des six calques, posés par `CreditsInit` puis par les commandes 7 à 0xC.
const LAYER_BGS: [i32; 6] = [1, 2, 3, 5, 6, 7];

/// Le générique : trois scripts (pistes 0 et 1, interruption), son état, ses objets.
#[derive(Clone, Debug)]
pub struct Credits {
    scripts: [Vec<Command>; 3],
    /// L'état de la scène (0 la fenêtre, 1 la musique, 2 les pistes, 3 la musique arrêtée,
    /// 4 fini).
    pub state: i32,
    pub tracks: [Track; 2],
    pub layers: [Layer; 6],
    pub texts: [Text; 14],
    /// La luminosité maître des deux écrans (−16 noir).
    pub brightness: [Glide; 2],
    /// Les deux écrans échangés (commande 5 : `POWCNT1` bit 15).
    pub swapped: bool,
    /// L'objet animé (« END », commande 4) allumé.
    pub end_shown: bool,
    /// A, B, Start ou le stylet passent à la piste d'interruption (`+0x6C8`) ; jamais depuis
    /// l'histoire.
    pub skippable: bool,
    /// Les sons demandés au dernier pas.
    pub sounds: Vec<SoundRequest>,
    /// Le fondu des calques chargés : `+0xC` de la commande `0x0216421C`, que le chargement
    /// réécrit (16 ou 0) puis joue ; au départ 0.
    load_alpha: i32,
    /// Ce que montrent les deux moteurs.
    pub display: Display,
    /// Les sprites de texte de l'écran du haut (jeu 10) liés à une case, du dernier lié au
    /// premier (la liste `0x020D7088`, que le système de texte dessine dans cet ordre).
    pub upper: Vec<usize>,
    /// Le décalage de chaque sprite de texte du jeu 10 (`+0xD8`, `TextSpriteSetPos`), gardé
    /// quand il quitte sa case.
    pub offsets: Vec<(i32, i32)>,
}

/// Le nombre de textes du jeu 10 (`0x020BD25C`).
pub const UPPER_TEXTS: usize = 102;
/// Les cases de l'écran du haut (0 à 6, jeu 10).
const UPPER_CASES: usize = 7;

impl Credits {
    /// `CreditsInit` : `tracks` les pistes 0 et 1, `interrupt` la piste d'interruption ; `init`
    /// les deux commandes de chargement des calques du haut et du bas (`0x0216420C`,
    /// `0x021641FC`). La luminosité des deux écrans au noir (`EndingCreditsRun`, état 0).
    pub fn new(
        tracks: [Vec<Command>; 2],
        interrupt: Vec<Command>,
        init: [Command; 2],
        skippable: bool,
    ) -> Self {
        let [t0, t1] = tracks;
        let mut s = Self {
            scripts: [t0, t1, interrupt],
            state: 0,
            tracks: [
                Track {
                    script: 0,
                    ..Track::default()
                },
                Track {
                    script: 1,
                    ..Track::default()
                },
            ],
            layers: [Layer::default(); 6],
            texts: [Text::default(); 14],
            brightness: [Glide::default(); 2],
            swapped: false,
            end_shown: false,
            skippable,
            sounds: Vec::new(),
            load_alpha: 0,
            display: Display::default(),
            upper: Vec::new(),
            offsets: vec![(0, 0); UPPER_TEXTS],
        };
        for b in &mut s.brightness {
            b.set(-16);
        }
        // `CreditsInit` charge le haut sur BG1 à BG3, le bas sur BG5, BG6 et encore BG6
        // `[CRA][code lu ; CONFIRMÉ EXP-073 : credits19]`.
        for (k, bg) in [1, 2, 3, 5, 6, 6].into_iter().enumerate() {
            s.load_layer(k, &init[k / 3], bg);
        }
        s
    }

    /// Commandes 7 à 0xC (`CreditsLayerClear` puis `CreditsLayerLoad`) : le fond `+8` sur `bg`,
    /// à (`+0xE`, `+0xC`) ; le fondu posé à 16 (`+4` = 0), 0 (`+4` = 1), ou comme au chargement
    /// d'avant : le jeu le range dans la commande `0x0216421C` qu'il joue ensuite.
    fn load_layer(&mut self, k: usize, cmd: &Command, bg: i32) {
        match cmd.a {
            0 => self.load_alpha = 16,
            1 => self.load_alpha = 0,
            _ => {}
        }
        let alpha = self.load_alpha;
        // `0x0205EB18` : le calque qui montrait ce BG est caché, puis celui-ci (pas encore
        // montré) ; `0x0205E854` le montre, `CreditsLayerFade` le mélange.
        if let Some(o) = self.display.owner[bg as usize] {
            self.hide(o);
        }
        let l = &mut self.layers[k];
        l.bg = bg;
        l.resource = cmd.w;
        l.x.set(i32::from(cmd.e));
        l.y.set(i32::from(cmd.c));
        l.alpha.set(alpha);
        self.hide(k);
        self.show(k);
        self.blend(k);
    }

    /// `0x0205E854(…, 1)` : le calque `k` montré sur son BG (le précédent caché), sa ressource
    /// reposée en mémoire vidéo, son défilement écrit.
    fn show(&mut self, k: usize) {
        let bg = self.layers[k].bg as usize;
        if let Some(o) = self.display.owner[bg] {
            self.hide(o);
        }
        let l = &mut self.layers[k];
        l.shown = true;
        self.display.owner[bg] = Some(k);
        self.display.visible[bg / 4] |= 1 << (bg % 4);
        self.display.bgs[bg] = BgShown {
            resource: l.resource,
            x: l.x.value,
            y: l.y.value,
        };
    }

    /// `0x0205E854(…, 0)` : le BG du calque `k` éteint (qu'il le montre ou non).
    fn hide(&mut self, k: usize) {
        let bg = self.layers[k].bg as usize;
        self.layers[k].shown = false;
        self.display.owner[bg] = None;
        self.display.visible[bg / 4] &= !(1 << (bg % 4));
    }

    /// `BgObjectStep` : le défilement du BG écrit, si le calque est montré.
    fn scroll(&mut self, k: usize) {
        let l = self.layers[k];
        if l.shown {
            let shown = &mut self.display.bgs[l.bg as usize];
            (shown.x, shown.y) = (l.x.value, l.y.value);
        }
    }

    /// `G2x_SetBlendAlpha` (`CreditsLayerFade`, `CreditsLayerFadeStep`) : le calque `k` en
    /// première cible, les autres couches visibles de son moteur en seconde ; EVA son fondu,
    /// EVB le reste à 16 ; un fondu nul le cache, sinon il est montré.
    fn blend(&mut self, k: usize) {
        let (bg, alpha) = (self.layers[k].bg as usize, self.layers[k].alpha.value);
        let (engine, bit) = (bg / 4, 1u16 << (bg % 4));
        let others = !bit & u16::from(self.display.visible[engine]) & 0x3F;
        self.display.blend[engine] = (
            bit | 0x40 | others << 8,
            (alpha as u16 & 0x1F) | ((16 - alpha) as u16 & 0x1F) << 8,
        );
        if alpha == 0 {
            self.hide(k);
        } else {
            self.show(k);
        }
    }

    /// Les commandes à jouer encore ?
    pub fn running(&self) -> bool {
        self.state < 4
    }

    /// Un pas du générique (`CreditsSceneStep`, puis `CreditsBrightnessStep` des deux écrans) ;
    /// `pressed` : les touches pressées (A = bit 0), `touching` : le stylet posé. Rend faux quand
    /// il est fini.
    pub fn step(&mut self, pressed: u16, touching: bool) -> bool {
        self.sounds.clear();
        let mut going = true;
        match self.state {
            0 => self.state = 1,
            1 => {
                self.sounds.push(SoundRequest::Bgm(ENDING_MUSIC));
                self.state = 2;
            }
            2 => self.tracks_step(pressed, touching),
            3 => {
                self.sounds
                    .push(SoundRequest::Music(Music::Stop { fade: 0 }));
                self.state = 4;
            }
            _ => going = false,
        }
        for b in &mut self.brightness {
            b.step();
        }
        going
    }

    fn command(&self, t: usize) -> Command {
        let track = &self.tracks[t];
        self.scripts[track.script]
            .get(track.pc)
            .copied()
            .unwrap_or_default()
    }

    fn tracks_step(&mut self, pressed: u16, touching: bool) {
        if self.skippable && (pressed & 0xB != 0 || touching) {
            for t in &mut self.tracks {
                *t = Track {
                    script: 2,
                    ..Track::default()
                };
            }
            self.skippable = false;
        }
        for i in 0..2 {
            let mut counter = self.tracks[i].counter;
            match counter {
                -2 => {
                    // Le rendez-vous : l'autre piste attend au même n°.
                    for j in 0..2 {
                        if j != i
                            && self.tracks[j].counter == -2
                            && self.tracks[i].sync == self.tracks[j].sync
                        {
                            self.tracks[i].sync = 0;
                            self.tracks[j].sync = 0;
                            self.tracks[j].counter = 0;
                            counter = 0;
                        }
                    }
                }
                -1 => {
                    if pressed & 1 != 0 {
                        counter = 0;
                    }
                }
                0 => counter = self.play(i),
                _ => {
                    counter -= 1;
                    if counter == 0 && self.tracks[i].sync != 0 {
                        counter = -2;
                    }
                }
            }
            self.tracks[i].counter = counter;
        }
        for k in 0..6 {
            if self.layers[k].move_step() {
                self.scroll(k);
            }
        }
        for k in 0..6 {
            if self.layers[k].alpha.step() {
                self.blend(k);
            }
        }
        // `CreditsTextMoveStep` : la case glisse, son sprite suit (`TextSpriteSetPos`).
        for (case, t) in self.texts.iter_mut().enumerate() {
            let moved = t.x.step();
            t.y.step();
            if moved
                && case < UPPER_CASES
                && let Some(n) = t.shown
            {
                self.offsets[n] = (t.x.value, t.y.value);
            }
        }
    }

    /// La piste `i` lit : une commande de 0 à 0x14, ou toutes les commandes de texte qui se
    /// suivent. Rend le compteur.
    fn play(&mut self, i: usize) -> i32 {
        let mut counter = 0;
        let cmd = self.command(i);
        self.tracks[i].pc += 1;
        if cmd.op > 0x14 {
            let mut cmd = cmd;
            loop {
                self.text_command(&cmd);
                let next = self.command(i);
                if next.op <= 0x14 {
                    break;
                }
                self.tracks[i].pc += 1;
                cmd = next;
            }
            return counter;
        }
        match cmd.op {
            0 => self.state = 3,
            1 => {
                counter = i32::from(cmd.a);
                self.tracks[i].sync = cmd.w;
                if cmd.w != 0 && counter == 0 {
                    counter = -2;
                }
            }
            2 | 3 => {
                let screen = (cmd.op - 2) as usize;
                let (target, n) = (i32::from(cmd.c), i32::from(cmd.a));
                if n == 0 {
                    self.brightness[screen].set(target);
                } else {
                    self.brightness[screen].toward(target, n);
                }
            }
            4 => self.end_shown = true,
            5 => self.swapped = !self.swapped,
            6 => counter = -1,
            7..=0xC => {
                let k = (cmd.op - 7) as usize;
                // `CreditsLayerClear` : le calque caché, place, glissement et fondu remis à zéro.
                let bg = LAYER_BGS[k];
                self.hide(k);
                self.layers[k] = Layer::default();
                self.load_layer(k, &cmd, bg);
            }
            0xD..=0x12 => {
                let k = (cmd.op - 0xD) as usize;
                let l = &mut self.layers[k];
                if cmd.a == 0 {
                    // Posé : x du mot `+8` (le jeu le lit en entier), y de `+0xC`.
                    l.x.set(cmd.w as i32);
                    l.y.set(i32::from(cmd.c));
                    self.scroll(k);
                } else {
                    l.x.toward(i32::from(cmd.e), i32::from(cmd.a));
                    l.y.toward(i32::from(cmd.c), i32::from(cmd.a));
                }
            }
            0x13 | 0x14 => {
                let base = if cmd.op == 0x13 { 0 } else { 3 };
                if let Some(k) = (1..=3).position(|n| n == cmd.w) {
                    let a = &mut self.layers[base + k].alpha;
                    if cmd.a == 0 {
                        a.set(i32::from(cmd.c));
                        self.blend(base + k);
                    } else {
                        a.toward(i32::from(cmd.c), i32::from(cmd.a));
                    }
                }
            }
            _ => {}
        }
        counter
    }

    /// Commandes 0x15 (montrer le texte `+4` dans la case `+8`, à sa place), 0x16 (vider la
    /// case), 0x17 (la faire glisser en `+4` images).
    fn text_command(&mut self, cmd: &Command) {
        let case = cmd.w as usize;
        if case >= self.texts.len() {
            return;
        }
        let (x, y) = (i32::from(cmd.c), i32::from(cmd.e));
        match cmd.op {
            0x15 => {
                let n = cmd.a as usize;
                self.bind(case, Some(n));
                let t = &mut self.texts[case];
                *t = Text {
                    shown: Some(n),
                    ..Text::default()
                };
                t.x.set(x);
                t.y.set(y);
                self.place_text(case);
            }
            0x16 => {
                self.bind(case, None);
                self.texts[case] = Text::default();
            }
            0x17 if self.texts[case].shown.is_some() => {
                let n = i32::from(cmd.a);
                let t = &mut self.texts[case];
                if n == 0 {
                    t.x.set(x);
                    t.y.set(y);
                    self.place_text(case);
                } else {
                    t.x.toward(x, n);
                    t.y.toward(y, n);
                }
            }
            _ => {}
        }
    }

    /// `TextSpriteSetPos` : le sprite de la case `case` à la place de la case.
    fn place_text(&mut self, case: usize) {
        let t = self.texts[case];
        if case < UPPER_CASES
            && let Some(n) = t.shown
            && let Some(o) = self.offsets.get_mut(n)
        {
            *o = (t.x.value, t.y.value);
        }
    }

    /// `CreditsTextSlotBind` : le sprite `sprite` lié à la case `case` ; l'ancien sprite de la
    /// case quitte la liste de son écran, le nouveau la rejoint en tête. Rien ne change si la
    /// case garde le même sprite. Les cases 7 à 13 (l'écran du bas, jeu 11) ne servent jamais :
    /// la piste n'en nomme aucune (et la table du jeu 11 lit d'autres données).
    fn bind(&mut self, case: usize, sprite: Option<usize>) {
        let old = self.texts[case].shown;
        if case >= UPPER_CASES || old == sprite {
            return;
        }
        self.upper.retain(|&n| Some(n) != old && Some(n) != sprite);
        if let Some(n) = sprite {
            self.upper.insert(0, n);
        }
    }

    /// L'adresse de la commande courante de la piste `t` dans l'overlay, les scripts partant de
    /// `starts` (pour les juges).
    pub fn pc_address(&self, t: usize, starts: [u32; 3]) -> u32 {
        let track = &self.tracks[t];
        starts[track.script] + 16 * track.pc as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(n: i16, sync: u32) -> Command {
        Command {
            op: 1,
            a: n,
            w: sync,
            ..Command::default()
        }
    }

    /// Deux pistes qui se donnent rendez-vous : la plus rapide attend l'autre, puis les deux
    /// repartent ensemble.
    #[test]
    fn two_tracks_meet() {
        let end = Command::default();
        let mut c = Credits::new(
            [vec![wait(0, 1), end], vec![wait(3, 0), wait(0, 1), end]],
            vec![end],
            [Command::default(); 2],
            false,
        );
        c.step(0, false);
        c.step(0, false);
        assert_eq!(c.state, 2);
        let mut steps = 0;
        while c.state == 2 && steps < 20 {
            c.step(0, false);
            steps += 1;
        }
        assert_eq!(
            c.state, 3,
            "la fin, jouée par la piste 0 après le rendez-vous"
        );
        assert!(steps > 3, "la piste 0 a attendu la piste 1");
    }

    /// La glissade du jeu : tronquée vers 0, arrivée exacte.
    #[test]
    fn a_glide_truncates_toward_zero() {
        let mut g = Glide::default();
        g.set(0);
        g.toward(-16, 40);
        g.step();
        assert_eq!(g.value, 0, "−16 / 40 tronqué vers 0");
        for _ in 0..39 {
            g.step();
        }
        assert_eq!((g.value, g.n), (-16, 0));
    }
}
