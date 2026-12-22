//! L'écran FREE BATTLE du combat libre de la borne (12.5, EXP-073 ; fiche
//! `docs/re/systems/combat-libre.md`) : sa logique, tour par tour `[CRA][code lu]`.
//!
//! Image : un établi à deux étagères. En bas (au stylet), le Robo du CPU : ses cinq pièces et
//! trois molettes (POW, RNG, OPR) qui règlent son caractère ; en haut, le mien. R échange les
//! étagères, X éteint le CPU, L + A lui tire un Robo au hasard, A sur une pièce ouvre la liste
//! du Garage, START lance le combat, B revient au choix de l'arène.
//!
//! En vrai : `FreeBattleStep` (un tour = 2 images) fait le fondu, l'appel différé, le
//! glissement des fonds, puis lit les entrées **si aucun verrou n'est posé** (`+0`, `+4`). Les
//! listes de pièces sont celles de *Customize* ([`crate::garage::customize::PartList`]). Ici,
//! la logique seule, à la manette : les sprites, les textes, la vitrine 3D (et son son 23) et
//! le stylet viennent avec le dessin.

use crate::adventure::{Pad, keys};
use crate::bg_effect::BgEffects;
use crate::garage::customize::{PartList, Picked, TouchRepeat, act};
use crate::garage::top::Sprite;
use crate::garage::top::bits::{IN, OUT, SHOWN};
use crate::garage::{Fade, ListEvent, Parts, Pick, Touch};
use crate::part_view::{Part, PartView};
use crate::rand::Rand;
use crate::ready::fade_step;
use crate::sound::SoundRequest;

/// La répétition des menus (`PadMenuUp` … : premier coup à 28 images de tenue, puis toutes
/// les 8).
const REPEAT: (u16, u16) = (8, 20);
/// START dans `g_pad`.
const START: u16 = 0x8;

/// Les sons communs (`SoundCommonSePlay(1, n)`) : 7 valider, 8 annuler, 9 déplacer.
mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    /// La pièce essayée est arrivée dans la vitrine d'une liste.
    pub const PART_READY: u8 = 23;
}

/// Les résultats (`+8`) rendus à `UpperLoopStateRivalPick` : 1 le combat, 2 le retour au choix
/// de l'arène.
pub mod result {
    pub const BATTLE: i32 = 1;
    pub const BACK: i32 = 2;
}

/// Les rangées de l'écran principal (`+0x3FCC`) : cinq pièces, puis les trois réglages.
pub mod row {
    pub const BODY: i32 = 0;
    pub const LEGS: i32 = 4;
    pub const POW: i32 = 5;
    pub const RNG: i32 = 6;
    pub const OPR: i32 = 7;
}

/// Les places des sprites de l'écran principal (`FreeBattle…Init`, `…Animate`), en pixels.
pub mod places {
    /// Les quatre boutons : la place de repos (hors de l'écran) et la place montrée.
    pub const EXIT: [(i32, i32); 2] = [(-16, 176), (16, 176)];
    pub const CPU_OFF: [(i32, i32); 2] = [(72, 208), (72, 182)];
    pub const START: [(i32, i32); 2] = [(144, 208), (144, 182)];
    pub const SWAP: [(i32, i32); 2] = [(216, 208), (216, 182)];

    /// La rangée `k` d'une étagère (table `0x02157624`) : `table` 0, celle du CPU (huit
    /// rangées dès y = 18) ; 1, la mienne (cinq rangées dès y = 54).
    pub const fn row(table: usize, k: i32) -> (i32, i32) {
        (48, if table == 0 { 18 } else { 54 } + 20 * k)
    }
}

/// Les cellules des boutons (`free/obj.lz`) : EXIT (pressé `0x21`), START (pressé `0x27`),
/// « R MY ROBO » `0x22` et « R CPU ROBO » `0x24` (pressés : + 1), « CPU OFF » `0x28` et
/// « CPU ON » `0x2A` (pressés `0x29`, `0x2B`).
pub mod cells {
    pub const EXIT: i32 = 0x20;
    pub const START: i32 = 0x26;
    pub const SWAP: [i32; 2] = [0x22, 0x24];
    pub const CPU_OFF: i32 = 0x28;
    pub const CPU_ON: i32 = 0x2A;
}

/// Les sprites de l'écran principal (`FreeBattleSprites`, `0x1EB0` octets) : ce que le dessin
/// en lit `[CRA][code lu]`.
///
/// Image : deux étagères (la mienne, celle du CPU), une sur chaque écran. Celle du bas porte le
/// curseur ; quatre boutons montent du bord ; des couvercles cachent les trois réglages quand
/// le CPU est éteint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// EXIT, CPU OFF, START Battle, R MY ROBO.
    pub exit: Sprite,
    pub cpu_off: Sprite,
    pub start: Sprite,
    pub swap: Sprite,
    /// Le curseur (sa pulsation ; sa place suit le côté et la rangée) et le nombre de fois où
    /// son animation a été relancée.
    pub cursor: Sprite,
    pub cursor_posed: u32,
    /// Les huit rangées du bas : leurs pulsations.
    pub rows: [Sprite; 8],
    /// Les rangées des deux écrans et le curseur montrés (cachés pendant le glissement).
    pub rows_on: bool,
    /// Les couvercles des trois réglages, en bas (côté 0) ou en haut (côté 1).
    pub covers: [bool; 2],
    /// Les textes montrés (effacés pendant le glissement), et le nombre de réécritures de
    /// chaque écran (`FreeBattleTextRedrawA` le bas, `…B` le haut).
    pub text_on: bool,
    pub redraws: [u32; 2],
}

impl Look {
    /// `FreeBattleSpritesInit` : tout caché, à sa place de départ.
    fn new() -> Self {
        let at = |p: (i32, i32), cell| Sprite::at(p.0, p.1, cell);
        Self {
            exit: at(places::EXIT[0], cells::EXIT),
            cpu_off: at(places::CPU_OFF[0], cells::CPU_OFF),
            start: at(places::START[0], cells::START),
            swap: at(places::SWAP[0], cells::SWAP[0]),
            cursor: Sprite::default(),
            cursor_posed: 0,
            rows: [Sprite::default(); 8],
            rows_on: false,
            covers: [false; 2],
            text_on: false,
            redraws: [0; 2],
        }
    }

    /// `SpriteObjStartEffect(0x80000)` : la pulsation.
    fn pulse(sprite: &mut Sprite) {
        sprite.flags |= SHOWN;
        sprite.pulse = Some(None);
    }

    /// `FreeBattleSpritesAnimateAll` : le curseur (sa pulsation finie, son animation repart),
    /// les rangées, puis les boutons, qui glissent en 10 images.
    fn animate(&mut self, frames: i32) {
        if self.cursor.pulse_step(frames) {
            self.cursor_posed += 1;
        }
        for row in &mut self.rows {
            row.pulse_step(frames);
        }
        let fx = |p: [(i32, i32); 2]| p.map(|(x, y)| (x << 12, y << 12));
        for (button, at) in [
            (&mut self.exit, places::EXIT),
            (&mut self.cpu_off, places::CPU_OFF),
            (&mut self.start, places::START),
            (&mut self.swap, places::SWAP),
        ] {
            let [rest, shown] = fx(at);
            button.slide(rest, shown, frames);
        }
        self.exit.pulse_step(frames);
        self.start.pulse_step(frames);
        self.swap.pulse_step(frames);
        // `FreeBattleCpuOffButtonAnimate` : sa pulsation finie, le bouton prend l'étiquette de
        // repos de ce qu'il fera au prochain appui.
        if self.cpu_off.pulse_step(frames) {
            self.cpu_off.cell = match self.cpu_off.cell {
                0x29 => cells::CPU_OFF,
                0x2B => cells::CPU_ON,
                cell => cell,
            };
        }
    }
}

/// Ce que le stylet qui se pose a touché (`FreeBattleTouchEvents` : codes `0x7C` une rangée,
/// `0x7D` EXIT, `0x92` START, `0x8D` R, `0x8E` CPU OFF).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touched {
    None,
    Row,
    Exit,
    Start,
    Swap,
    CpuOff,
}

/// Ce que lance l'appel différé (10 images après la validation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delayed {
    /// Un fondu de la table `0x021573E4` (1 à 8).
    Fade(u8),
    /// `FreeBattleCpuToggleCall` : le CPU allumé ou éteint.
    CpuToggle,
    /// `FreeBattleSwapSidesCall` : les deux étagères échangées.
    SwapSides,
}

/// Ce que l'écran garde d'un passage à l'autre (les mots 4 à 8 de sa demande) : le côté, le
/// CPU allumé, POW (0 à 3), RNG et OPR (0 à 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub side: i32,
    pub cpu_on: bool,
    pub pow: i32,
    pub rng: i32,
    pub opr: i32,
}

impl Default for Settings {
    /// Les réglages d'une demande jamais remplie (`FreeBattleScreenInit`) : POW *Normal*, RNG
    /// *Midrange*, OPR *Aerial/Ground*.
    fn default() -> Self {
        Self {
            side: 0,
            cpu_on: true,
            pow: 1,
            rng: 1,
            opr: 0,
        }
    }
}

/// Les lettres du nom de la fiche d'IA (table `0x020B9000`, 36 noms) : POW, RNG, OPR.
const AI_LETTERS: [&[u8]; 3] = [b"HNEO", b"FMN", b"BAG"];

impl Settings {
    /// Le nom de la fiche d'IA de l'adversaire (`func_0202cae0`) : `fre` et une lettre par
    /// réglage, `freOFF` quand le CPU est éteint.
    pub fn ai_sheet(&self) -> String {
        if !self.cpu_on {
            return "freOFF".to_owned();
        }
        let letter = |k: usize, v: i32| char::from(AI_LETTERS[k][v as usize]);
        format!(
            "fre{}{}{}",
            letter(0, self.pow),
            letter(1, self.rng),
            letter(2, self.opr)
        )
    }
}

/// L'écran (`FreeBattleScreen`, `0x9810` octets) : les champs que lit sa logique.
#[derive(Clone, Debug)]
pub struct FreeSetup {
    /// Les pièces, comme le Garage les connaît : le catalogue de chaque genre (corps, gun,
    /// bombe, pod, jambes) avec les drapeaux de la partie, les tailles et les cadrages de la
    /// vitrine. `parts.equipped` : l'équipement du côté dont une liste est ouverte.
    pub parts: Parts,
    /// Les deux équipements, par leurs lignes du catalogue : `[0]` le CPU (`+0x9444`), `[1]`
    /// le mien (`+0x95D4`) ; l'indice est le côté au toucher.
    pub loadouts: [[usize; 5]; 2],
    /// `+0` les entrées lues, `+4` les verrous posés, `+8` le résultat, `+0xC` l'état des
    /// entrées (0 l'écran principal ; dans une liste, sa ligne à l'écran + 1).
    pub input_ready: bool,
    pub locks: i32,
    pub result: i32,
    pub list_state: i32,
    /// Le fondu (`+0x3F6C`) et le rappel de sa fin (son numéro dans la table).
    pub fade: Fade,
    pub fade_end: u8,
    /// L'appel différé (`+0x3F94`) et ses images restantes.
    pub delayed: Option<(Delayed, i32)>,
    /// `+0x3FC8` à `+0x3FDC` : le côté, le CPU, les trois réglages ; `+0x3FCC` le curseur.
    pub settings: Settings,
    pub cursor: i32,
    /// Le glissement des fonds quand les étagères s'échangent (`g_bgEffect`, écran 0 : BG1
    /// masque 2, BG2 masque 4 ; l'écran 1 glisse de même, pour le dessin).
    pub slide: BgEffects,
    /// Le même glissement sur l'écran 1 (le haut), et le défilement vertical de BG1 et BG2 de
    /// chaque écran (`[bas, haut]`) tel que `FreeBattleBgScrollSet` l'a posé.
    pub slide_top: BgEffects,
    scroll_base: [[i32; 2]; 2],
    /// Les sprites de l'écran principal (refaits à chaque retour d'une liste).
    pub look: Look,
    /// La liste des pièces ouverte (`PartTabList`, `+0x9764`).
    pub list: PartList,
    /// La vitrine 3D d'une liste (`HubScene` en mode 8, `+0x79F8`) : le Robo du côté, et la
    /// pièce qu'on y essaie (emplacement, ligne du catalogue).
    pub view: PartView,
    pub tried: Option<(usize, usize)>,
    /// La vitrine et la pièce essayée au moment du dessin 3D (`HubSceneUpdate`, avant la
    /// lecture des touches du tour : une ligne changée à ce tour n'y est pas encore).
    pub view_drawn: PartView,
    pub tried_drawn: Option<(usize, usize)>,
    /// Ce que la liste a fait à ce tour (ses sprites : `GarageCusObj`), dans l'ordre.
    pub list_events: Vec<ListEvent>,
    /// Les sons demandés et les tirages rendus à ce tour.
    pub sounds: Vec<SoundRequest>,
    pub draws: Vec<u16>,
    /// Le stylet (pixels de l'écran du bas) ; posé par l'appelant avant [`FreeSetup::step`],
    /// qui l'efface. La répétition du stylet tenu sur une flèche d'une liste (`+0x3FA4`).
    pub touch: Touch,
    pub touch_repeat: TouchRepeat,
    /// Amélioration PC (13.6), comme au Garage : haut et bas parcourent toute la catégorie d'une
    /// liste ; ce que la souris désigne (une ligne de la liste, la molette), posé avant [`FreeSetup::step`], qui l'efface.
    pub whole_list: bool,
    pub picked: Option<Pick>,
}

impl FreeSetup {
    /// `FreeBattleScreenInit` : `mine` et `cpu` les deux équipements (lignes des catalogues),
    /// `kept` les réglages du passage d'avant (`None` au premier) ; le curseur sur la rangée 0,
    /// le fondu d'entrée 9.
    pub fn new(parts: Parts, mine: [usize; 5], cpu: [usize; 5], kept: Option<Settings>) -> Self {
        let mut s = Self {
            parts,
            loadouts: [cpu, mine],
            input_ready: false,
            locks: 0,
            result: 0,
            list_state: 0,
            fade: Fade::default(),
            fade_end: 0,
            delayed: None,
            settings: kept.unwrap_or_default(),
            cursor: 0,
            slide: BgEffects::default(),
            slide_top: BgEffects::default(),
            scroll_base: [[0; 2]; 2],
            look: Look::new(),
            list: PartList::default(),
            view: PartView::default(),
            tried: None,
            view_drawn: PartView::default(),
            tried_drawn: None,
            list_events: Vec::new(),
            sounds: Vec::new(),
            draws: Vec::new(),
            touch: Touch::default(),
            touch_repeat: TouchRepeat::default(),
            whole_list: false,
            picked: None,
        };
        // `FreeBattleBgScrollSet` : l'étagère du côté au toucher en bas, l'autre en haut (celle
        // du CPU y est descendue de 16 pixels).
        s.scroll_base = if s.settings.side == 0 {
            [[0x100, 0], [0, -0x100]]
        } else {
            [[0, -0x100], [0x100, -0x10]]
        };
        s.build_main();
        s.start_fade(9);
        s
    }

    /// Le défilement vertical de BG1 et BG2 des deux écrans (`[bas, haut]`), glissement compris.
    pub fn scrolls(&self) -> [[i32; 2]; 2] {
        let of = |fx: &BgEffects, base: [i32; 2]| {
            [
                fx.scrolled[1].unwrap_or(base[0]),
                fx.scrolled[2].unwrap_or(base[1]),
            ]
        };
        [
            of(&self.slide, self.scroll_base[0]),
            of(&self.slide_top, self.scroll_base[1]),
        ]
    }

    /// `FreeBattleBuildMainScreen` : les sprites refaits (`FreeBattleSpritesInit`), montrés
    /// (`FreeBattleSpritesShowAll(1)`), puis les textes des deux écrans.
    fn build_main(&mut self) {
        let mut look = Look::new();
        look.rows_on = true;
        look.cursor_posed = self.look.cursor_posed + 1;
        look.exit.effect(IN);
        look.start.effect(IN);
        look.swap.effect(IN);
        let side = self.side();
        if side == 0 {
            look.cpu_off.effect(IN);
        }
        look.covers[side] = !self.settings.cpu_on;
        look.swap.cell = cells::SWAP[side];
        look.text_on = true;
        look.redraws = self.look.redraws.map(|n| n + 1);
        self.look = look;
        self.sync_cursor();
    }

    /// `FreeBattleInputLock`.
    fn lock(&mut self) {
        self.locks += 1;
        self.input_ready = false;
    }

    /// `FreeBattleInputUnlock`.
    fn unlock(&mut self) {
        self.locks -= 1;
        if self.locks < 1 {
            self.locks = 0;
            self.input_ready = true;
        }
    }

    /// `FreeBattleFadeStart` (table `0x021573E4`) : 1 à 8 vont au noir en 5 tours, 9 lève le
    /// noir ; chaque fondu pose un verrou.
    fn start_fade(&mut self, n: u8) {
        let (start, target) = if n == 9 { (-0x10000, 0) } else { (0, -0x10000) };
        self.fade = Fade {
            active: true,
            value: start,
            time: 0,
            duration: 5,
            start,
            target,
            end: None,
        };
        self.fade_end = n;
        self.lock();
    }

    fn delay(&mut self, what: Delayed) {
        self.delayed = Some((what, 10));
        self.lock();
    }

    fn sound(&mut self, n: u8) {
        self.sounds.push(SoundRequest::Screen(n));
    }

    /// Le côté au toucher : 0 le CPU, 1 mon Robo.
    fn side(&self) -> usize {
        usize::from(self.settings.side != 0)
    }

    /// Les noms de fichier des cinq pièces d'un équipement (0 le CPU, 1 le mien), ce que la
    /// demande rend (`LoadoutCopyPartNames`).
    pub fn part_files(&self, who: usize) -> [String; 5] {
        std::array::from_fn(|k| {
            self.parts.catalogs[k].lines[self.loadouts[who][k]]
                .file
                .clone()
        })
    }

    /// `FreeBattleStep` : un tour ; `pad` la manette lue, `frames` les images du tour d'avant
    /// (`FramesSinceLastTick`), `rand` le générateur du jeu.
    pub fn step(&mut self, pad: &mut Pad, frames: i32, rand: &mut Rand) {
        self.sounds.clear();
        self.draws.clear();
        self.list_events.clear();
        // Le fondu (`FreeBattleFadeStep`) : fini, son verrou levé, puis son rappel.
        if fade_step(&mut self.fade) {
            self.unlock();
            self.fade_done();
        }
        // L'appel différé : l'attente perd les images du tour ; fait, son verrou levé.
        if let Some((what, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let what = *what;
                self.delayed = None;
                self.call(what);
                self.unlock();
            }
        }
        // `TouchHoldRepeatUpdate`.
        self.touch_repeat.update(self.touch, frames);
        // `FreeBattleSpritesUpdate`.
        if self.list_state == 0 {
            self.look.animate(frames);
        }
        // Le glissement des fonds (`FreeBattleBgSlideStep`, au rythme des images) : fini, son
        // verrou levé, le bouton R à l'étiquette du côté, les couvercles, le curseur et les
        // rangées remontrés, les textes réécrits.
        self.slide.step(frames);
        self.slide_top.step(frames);
        if matches!(self.slide.state(2), 5 | 6) {
            self.unlock();
            let side = self.side();
            self.look.swap.cell = cells::SWAP[side];
            self.look.covers[side] = !self.settings.cpu_on;
            self.look.rows_on = true;
            self.look.cursor.flags |= SHOWN;
            self.look.cursor_posed += 1;
            self.sync_cursor();
            self.look.text_on = true;
            self.look.redraws = self.look.redraws.map(|n| n + 1);
        }
        // `HubSceneUpdate` : la vitrine avance d'une tâche ; la pièce essayée arrivée sonne.
        if self.view.tour(frames).sound {
            self.sound(sounds::PART_READY);
        }
        self.view_drawn = self.view.clone();
        self.tried_drawn = self.tried;
        if self.input_ready {
            if self.list_state == 0 {
                self.main_input(pad, rand);
            } else {
                self.list_input(pad);
            }
        }
        self.touch = Touch::default();
        self.picked = None;
    }

    /// `FreeBattleTouchEvents` : ce que touche le stylet qui se pose, le dernier testé
    /// l'emportant : EXIT (32 × 32 autour du bouton montré), une rangée montrée (20 × 20
    /// autour de son icône : le curseur s'y pose ; refusée pour un réglage du CPU éteint),
    /// START, R, CPU OFF (64 × 18 autour de la place du bouton, montré ou non).
    fn touch_events(&mut self) -> Touched {
        let t = self.touch;
        if !t.down || t.was_down {
            return Touched::None;
        }
        let hit = |at: (i32, i32), w: i32, h: i32| {
            (at.0 - w..at.0 + w).contains(&t.x) && (at.1 - h..at.1 + h).contains(&t.y)
        };
        let at = |s: &Sprite| (s.pos.0 >> 12, s.pos.1 >> 12);
        let mut code = Touched::None;
        if self.look.exit.shown() && hit(at(&self.look.exit), 16, 16) {
            code = Touched::Exit;
        }
        let side = self.side();
        let rows = if !self.look.rows_on {
            0
        } else if side == 0 {
            8
        } else {
            5
        };
        if let Some(k) = (0..rows).find(|&k| hit(places::row(side, k), 10, 10))
            && (side != 0 || self.settings.cpu_on || k <= row::LEGS)
        {
            self.cursor = k;
            self.sync_cursor();
            code = Touched::Row;
        }
        for (button, touched) in [
            (&self.look.start, Touched::Start),
            (&self.look.swap, Touched::Swap),
            (&self.look.cpu_off, Touched::CpuOff),
        ] {
            if hit(at(button), 32, 9) {
                code = touched;
            }
        }
        code
    }

    /// Le rappel de fin du fondu : 1 et 2 posent le résultat (et un verrou : plus rien n'est
    /// lu) ; 3 à 7 ouvrent la liste d'un genre ; 8 la referme ; puis le noir se lève (9).
    fn fade_done(&mut self) {
        match std::mem::take(&mut self.fade_end) {
            n @ 1..=2 => {
                self.result = i32::from(n);
                self.lock();
            }
            n @ 3..=7 => {
                // `FreeBattleListOpen` : la liste du genre, sur la pièce portée du côté.
                let slot = usize::from(n - 3);
                let worn = self.loadouts[self.side()][slot];
                self.list = PartList::setup(slot, &self.parts.catalogs[slot], worn);
                self.list_state = self.list.state() - 7;
                // La vitrine ouverte sur le Robo du côté (`LoadoutLoadPerformSheets`,
                // `HubSceneOpenScreenFresh`) : ses cinq pièces lues par la file de tâches.
                self.parts.equipped = self.loadouts[self.side()];
                self.tried = Some((slot, worn));
                let sizes: [u32; 5] =
                    std::array::from_fn(|k| self.parts.shown_size(k, self.parts.equipped[k]).0);
                self.view
                    .open(Part::ALL[slot], sizes, self.parts.framing(slot, worn));
                self.view.aim_frames = self.parts.aim_frames(slot);
                // (`GarageCusObjShow(1)` : les sprites de la liste montrés d'emblée, sans effet
                // de fond.)
                self.list_events.push(ListEvent::Show);
                self.start_fade(9);
            }
            8 => {
                // `FreeBattleListClose` : l'écran principal refait, côté et curseur gardés.
                self.list_state = 0;
                self.view.close();
                self.tried = None;
                self.build_main();
                self.start_fade(9);
            }
            _ => {}
        }
    }

    /// Ce que fait l'appel différé.
    fn call(&mut self, what: Delayed) {
        match what {
            Delayed::Fade(n) => self.start_fade(n),
            Delayed::CpuToggle => {
                // `FreeBattleCpuOnOffApply` : éteint, les trois réglages sont couverts.
                self.settings.cpu_on = !self.settings.cpu_on;
                if !self.settings.cpu_on && self.cursor > row::LEGS {
                    self.cursor = row::LEGS;
                }
                // Les couvercles du bas (le CPU ne s'éteint qu'au côté 0), les textes du bas.
                self.look.covers[0] = !self.settings.cpu_on;
                self.look.redraws[0] += 1;
            }
            Delayed::SwapSides => {
                self.settings.side ^= 1;
                // `FreeBattleBgSlideStart` : BG1 et BG2 des deux écrans glissent en 15 images,
                // depuis leur place vers celle du nouveau côté (le défilement vaut l'opposé de
                // la place du plan).
                let [bottom, top] = self.scrolls();
                let (to_bottom, to_top) = if self.settings.side == 1 {
                    ([0, 0x100], [-0x100, -0x10])
                } else {
                    ([0x100, 0], [0, -0x100])
                };
                for k in 0..2 {
                    self.slide.scroll(15, 2 << k, (bottom[k], to_bottom[k]));
                    self.slide_top.scroll(15, 2 << k, (top[k], to_top[k]));
                }
                self.lock();
                // Le bouton CPU OFF sort (côté 1) ou revient ; les textes effacés, le curseur,
                // les rangées et les couvercles cachés jusqu'à la fin du glissement.
                self.look
                    .cpu_off
                    .effect(if self.settings.side == 1 { OUT } else { IN });
                self.look.cpu_off.pulse = None;
                self.look.text_on = false;
                self.look.rows_on = false;
                self.look.cursor.flags = 0;
                self.look.cursor.pulse = None;
                self.look.covers = [false; 2];
                for row in &mut self.look.rows {
                    row.pulse = None;
                }
            }
        }
    }

    /// `FreeBattleCursorSync` : côté 1 (mon Robo), pas de rangée de réglage.
    fn sync_cursor(&mut self) {
        if self.settings.side == 1 && self.cursor > row::LEGS {
            self.cursor = row::LEGS;
        }
    }

    /// `FreeBattleMainInput` : L (le tirage), B, START, R, puis la rangée du curseur ; le
    /// premier qui agit consomme le tour.
    fn main_input(&mut self, pad: &mut Pad, rand: &mut Rand) {
        // Amélioration PC (13.6) : la molette, les rangées en boucle.
        if let Some(Pick::Step(by)) = self.picked.take() {
            let tuned = self.side() == 0 && self.settings.cpu_on;
            let rows = if tuned { row::OPR } else { row::LEGS } + 1;
            self.cursor = (self.cursor + by).rem_euclid(rows);
            self.sound(sounds::MOVE);
            return;
        }
        // Le stylet d'abord ; la manette n'est lue que s'il n'a rien touché et n'est pas posé.
        let touched = self.touch_events();
        let pad_read = touched == Touched::None && !self.touch.down;
        let pressed = |key: u16| pad_read && pad.pressed & key != 0;
        // L tenue consomme tout le tour ; avec A, le tirage : critère 4, `0x1C` haut tenu,
        // `0x18` bas tenu (`FreeBattleInputRandom`).
        if pad_read && pad.held & keys::L != 0 {
            if pad.pressed & keys::A != 0 {
                let rule = if pad.held & keys::UP != 0 {
                    0x1C
                } else if pad.held & keys::DOWN != 0 {
                    0x18
                } else {
                    4
                };
                self.random_select(rule, rand);
                // (`FreeBattleCpuRandomSelect` réécrit les textes du bas.)
                self.look.redraws[0] += 1;
                self.sound(sounds::OK);
            }
            return;
        }
        // Le bouton validé pulse et prend sa cellule pressée.
        if touched == Touched::Exit || pressed(keys::B) {
            self.delay(Delayed::Fade(2));
            Look::pulse(&mut self.look.exit);
            self.look.exit.cell = cells::EXIT + 1;
            self.sound(sounds::BACK);
        } else if touched == Touched::Start || pressed(START) {
            self.delay(Delayed::Fade(1));
            Look::pulse(&mut self.look.start);
            self.look.start.cell = cells::START + 1;
            self.sound(sounds::OK);
        } else if touched == Touched::Swap || pressed(keys::R) {
            self.delay(Delayed::SwapSides);
            Look::pulse(&mut self.look.swap);
            self.look.swap.cell += 1;
            self.sound(sounds::OK);
        } else {
            self.row_input(pad, touched, pad_read);
        }
    }

    /// X, ou le bouton CPU OFF touché (`FreeBattleCpuOffButtonStartEffect(0x80000)` : la
    /// cellule pressée de l'autre étiquette) : le CPU basculera dans 10 images.
    fn press_cpu_off(&mut self) {
        self.delay(Delayed::CpuToggle);
        Look::pulse(&mut self.look.cpu_off);
        self.look.cpu_off.cell = match self.look.cpu_off.cell {
            0x28 | 0x29 => 0x2B,
            _ => 0x29,
        };
        self.sound(sounds::OK);
    }

    /// `FreeBattleCpuRandomSelect` : une pièce tirée par genre pour le CPU
    /// (`PartRandomPick(genre, 3, critère)`, sinon avec `0x1C`), comme le *Random Select* du
    /// Garage.
    fn random_select(&mut self, rule: u32, rand: &mut Rand) {
        for slot in 0..5 {
            for r in [rule, 0x1C] {
                let candidates = self.parts.catalogs[slot].random_candidates(r);
                let draw = rand.draw(candidates.len() as u32);
                self.draws.push(draw);
                if let Some(&line) = candidates.get(usize::from(draw)) {
                    self.loadouts[0][slot] = line;
                    break;
                }
            }
        }
    }

    /// La rangée du curseur (`FreeBattleRowBodyInput` … `FreeBattleRowOprInput`) : A d'abord,
    /// puis haut, bas, X.
    fn row_input(&mut self, pad: &mut Pad, touched: Touched, pad_read: bool) {
        let (delay, step) = REPEAT;
        let side = self.settings.side;
        // Les rangées de réglage n'existent qu'au côté 0, CPU allumé.
        let tuned = side == 0 && self.settings.cpu_on;
        let cursor = self.cursor;
        // (Une rangée touchée vaut A sur elle.)
        if touched == Touched::Row || (pad_read && pad.pressed & keys::A != 0) {
            self.sound(sounds::OK);
            // Le curseur et la rangée pulsent (`FreeBattleCursorStartEffect`,
            // `FreeBattleBottomRowStartEffect`).
            Look::pulse(&mut self.look.cursor);
            Look::pulse(&mut self.look.rows[cursor as usize]);
            match cursor {
                row::POW => self.settings.pow = (self.settings.pow + 1) % 4,
                row::RNG => self.settings.rng = (self.settings.rng + 1) % 3,
                row::OPR => self.settings.opr = (self.settings.opr + 1) % 3,
                // Une pièce : sa liste, après le fondu 3 à 7.
                _ => self.delay(Delayed::Fade(3 + cursor as u8)),
            }
            // (Un réglage changé : les textes du bas réécrits.)
            if cursor >= row::POW {
                self.look.redraws[0] += 1;
            }
            return;
        }
        // Le stylet posé : la croix n'est pas lue ; seul le bouton CPU OFF compte encore.
        if !pad_read {
            if touched == Touched::CpuOff && side == 0 {
                self.press_cpu_off();
            }
            return;
        }
        let up = |pad: &mut Pad| pad.pressed & keys::UP != 0 || pad.repeat(keys::UP, delay, step);
        // Haut : la rangée d'au-dessus ; depuis la première, **sur un appui neuf**, la dernière.
        let moved_up = if cursor == row::BODY {
            if pad.pressed & keys::UP != 0 {
                self.cursor = if tuned { row::OPR } else { row::LEGS };
                Some(true)
            } else {
                None
            }
        } else if up(pad) {
            self.cursor -= 1;
            Some(true)
        } else {
            None
        };
        // Bas : la rangée d'en dessous ; depuis la dernière, sur un appui neuf, la première.
        let moved = moved_up.or_else(|| {
            let last = cursor == row::OPR || (cursor == row::LEGS && !tuned);
            if last && cursor == row::OPR {
                // (La rangée OPR ne lit que l'appui neuf.)
                (pad.pressed & keys::DOWN != 0).then(|| {
                    self.cursor = row::BODY;
                    true
                })
            } else if pad.pressed & keys::DOWN != 0 || pad.repeat(keys::DOWN, delay, step) {
                Some(if !last {
                    self.cursor += 1;
                    true
                } else if pad.pressed & keys::DOWN != 0 {
                    self.cursor = row::BODY;
                    true
                } else {
                    false
                })
            } else {
                None
            }
        });
        match moved {
            Some(true) => {
                self.sync_cursor();
                self.sound(sounds::MOVE);
            }
            Some(false) => {}
            // X : le CPU allumé ou éteint, au côté 0 seulement.
            None => {
                if pad.pressed & keys::X != 0 && side == 0 {
                    self.press_cpu_off();
                }
            }
        }
    }

    /// `FreeBattleListInputRow0` … `Row4` : la croix lue sur la ligne de l'écran, puis l'action
    /// (`FreeBattleListEventDispatch`).
    fn list_input(&mut self, pad: &mut Pad) {
        let slot = self.list.slot;
        if let Some(pick) = self.picked.take() {
            match self.list.pick(&self.parts.catalogs[slot], pick) {
                Picked::Confirm => self.list_action(act::CONFIRM),
                Picked::Moved(new_tab) => self.list_moved(new_tab),
                Picked::Nothing => {}
            }
            return;
        }
        // Le stylet d'abord (`GarageCusTouchEvent`, comme au Garage) : *Back*, *Confirm*, les
        // flèches, une ligne (une autre : le curseur s'y pose ; celle du curseur : elle vaut
        // A), la barre d'onglets ; sinon la croix.
        let (touched, at) = self.list.touch_event(self.touch, &mut self.touch_repeat);
        let code = match touched {
            act::TOUCH_ROW if at != self.list.row => {
                // `FreeBattleListRowTouchSelect`.
                self.list.row = at;
                self.list_state = self.list.state() - 7;
                self.row_changed();
                return;
            }
            act::TOUCH_ROW => act::CONFIRM,
            act::TOUCH_PAGE => {
                // `FreeBattleListTabTouch`.
                if self.list.select_tab(&self.parts.catalogs[slot], at) {
                    self.list_state = self.list.state() - 7;
                    self.row_changed();
                    self.list_events.push(ListEvent::Tab(None));
                }
                return;
            }
            act::NONE => {
                if self.whole_list
                    && !self.touch.down
                    && let Some(new_tab) = self.list.whole_input(&self.parts.catalogs[slot], pad)
                {
                    self.list_moved(new_tab);
                    return;
                }
                let code = self.list.input(self.list_state - 1, pad, self.touch.down);
                self.list_state = self.list.state() - 7;
                code
            }
            code => code,
        };
        self.list_action(code);
    }

    /// La liste sur une autre ligne, peut-être d'un autre onglet (la roue entière, la souris).
    fn list_moved(&mut self, new_tab: bool) {
        self.list_state = self.list.state() - 7;
        self.row_changed();
        if new_tab {
            self.list_events.push(ListEvent::Tab(None));
        }
    }

    /// `FreeBattleListEventDispatch`.
    fn list_action(&mut self, code: u32) {
        let slot = self.list.slot;
        match code {
            // `FreeBattleListConfirm` : la pièce posée si elle est possédée et utilisable,
            // puis le retour ; une ligne « ??? » ne fait rien, sans son.
            act::CONFIRM => {
                let catalog = &self.parts.catalogs[slot];
                let owned = self
                    .list
                    .line(catalog)
                    .filter(|&l| catalog.lines[l].owned());
                if let Some(line) = owned {
                    self.loadouts[self.side()][slot] = line;
                    self.delay(Delayed::Fade(8));
                    self.list_events.push(ListEvent::Confirm);
                    self.sound(sounds::OK);
                }
            }
            act::BACK => {
                self.delay(Delayed::Fade(8));
                self.list_events.push(ListEvent::Back);
                self.sound(sounds::BACK);
            }
            act::ROW_UP | act::ROW_DOWN => self.row_changed(),
            act::TAB_PREV | act::TAB_PREV_WRAP | act::TAB_NEXT | act::TAB_NEXT_WRAP => {
                let catalog = &self.parts.catalogs[slot];
                let changed = match code {
                    act::TAB_PREV => self.list.tab_prev(catalog, false),
                    act::TAB_PREV_WRAP => self.list.tab_prev(catalog, true),
                    act::TAB_NEXT => self.list.tab_next(catalog, false),
                    _ => self.list.tab_next(catalog, true),
                };
                if changed {
                    self.list_state = self.list.state() - 7;
                    self.row_changed();
                    let left = matches!(code, act::TAB_PREV | act::TAB_PREV_WRAP);
                    let fresh = matches!(code, act::TAB_PREV_WRAP | act::TAB_NEXT_WRAP);
                    self.list_events.push(ListEvent::Tab(Some((left, fresh))));
                }
            }
            // L, R et X ne font rien dans ces listes.
            _ => {}
        }
    }

    /// `FreeBattleListRowChanged` : la pièce de la ligne montrée dans la vitrine
    /// (`HubSceneSwapShownPart`), son 9 ; une ligne « ??? » montre le modèle de remplacement.
    fn row_changed(&mut self) {
        let slot = self.list.slot;
        if let Some(line) = self.list.line(&self.parts.catalogs[slot]) {
            let (size, dirt) = self.parts.shown_size(slot, line);
            self.view.dirt_sizes[slot] = dirt;
            self.view.dummy[slot] =
                slot > 0 && self.parts.catalogs[slot].lines[line].flags & 2 == 0;
            self.view
                .swap(Part::ALL[slot], size, self.parts.framing(slot, line));
            self.view.aim_frames = self.parts.aim_frames(slot);
            self.tried = Some((slot, line));
        }
        self.list_events.push(ListEvent::Row);
        self.sound(sounds::MOVE);
    }

    /// Les mots de l'état que le carnet relève (ligne `EP` de `free_probe.lua`) : entrées lues,
    /// verrous, résultat, état des entrées ; le fondu (actif, valeur, temps) ; l'appel différé
    /// (armé, attente) ; le côté, le curseur, le CPU, POW, RNG, OPR.
    pub fn words(&self) -> [i64; 15] {
        let (armed, wait) = self.delayed.map_or((0, 0), |(_, w)| (1, w));
        [
            i64::from(self.input_ready),
            i64::from(self.locks),
            i64::from(self.result),
            i64::from(self.list_state),
            i64::from(self.fade.active),
            i64::from(self.fade.value),
            i64::from(self.fade.time),
            armed,
            i64::from(wait),
            i64::from(self.settings.side),
            i64::from(self.cursor),
            i64::from(self.settings.cpu_on),
            i64::from(self.settings.pow),
            i64::from(self.settings.rng),
            i64::from(self.settings.opr),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ai_sheet_takes_one_letter_per_setting() {
        // Les réglages de départ : POW Normal, RNG Midrange, OPR Aerial/Ground.
        assert_eq!(Settings::default().ai_sheet(), "freNMB");
        let s = Settings {
            pow: 2,
            rng: 2,
            opr: 2,
            ..Settings::default()
        };
        assert_eq!(s.ai_sheet(), "freENG");
        let off = Settings { cpu_on: false, ..s };
        assert_eq!(off.ai_sheet(), "freOFF");
    }
}
