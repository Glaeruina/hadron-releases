//! L'écran d'avant-combat (`ready3`, EXP-070 ; fiche `docs/re/systems/ready-screen.md`) : sa
//! logique, tour par tour `[CRA][code lu]`.
//!
//! Image : une antichambre à quatre portes (*Garage*, *Enemy*, *Battle*, *Quit*). On choisit une
//! porte avec la croix ; A l'ouvre après un court délai et un fondu au noir ; *Quit* demande
//! d'abord confirmation.
//!
//! En vrai : `ReadyScreenStep` (un tour = 2 images) fait l'appel différé, le fondu, les effets
//! de fond des deux plans du bas, puis l'état (`+0x14`) **si aucun effet ne court** (`+8`).
//! Ici, la logique seule ; la scène 3D, les panneaux de sprites et les textes sont pour le
//! dessin.

use crate::bg_effect::{BgEffects, state as bg};
use crate::garage::Fade;
use crate::garage::top::Sprite;
use crate::sound::SoundRequest;

/// Les touches lues (`g_pad`).
mod keys {
    pub const A: u16 = 0x1;
    pub const B: u16 = 0x2;
    pub const START: u16 = 0x8;
    pub const RIGHT: u16 = 0x10;
    pub const LEFT: u16 = 0x20;
    pub const UP: u16 = 0x40;
    pub const DOWN: u16 = 0x80;
}

/// Les sons communs (`SoundCommonSePlay(1, n)`) : 7 valider, 8 annuler, 9 déplacer.
mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
}

/// Les boutons (`+0x14`) : *Garage*, le bouton caché de la rangée, *Enemy*, *Battle*, *Quit* ;
/// 8 la question *Quit the battle?*, 9 la sortie confirmée.
pub mod choice {
    pub const GARAGE: i32 = 1;
    pub const HIDDEN: i32 = 2;
    pub const ENEMY: i32 = 3;
    pub const BATTLE: i32 = 4;
    pub const QUIT: i32 = 5;
    pub const QUESTION: i32 = 8;
    pub const LEAVE: i32 = 9;
}

/// Les résultats rendus à `UpperLoopRunReadyScreen` (`+4`) : 1 le combat, 3 la sortie, 4 le
/// Garage, 5 la fiche de l'adversaire, 6 la page *Score* de l'arcade.
pub mod result {
    pub const BATTLE: i32 = 1;
    pub const LEAVE: i32 = 3;
    pub const GARAGE: i32 = 4;
    pub const ENEMY: i32 = 5;
    pub const SCORE: i32 = 6;
}

/// Ce que lance l'appel différé (10 images après la validation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delayed {
    /// Un fondu de sortie (`func_0201ca50` : 4, `func_0201c984` : 5, `ReadyScreenFadeByMode` :
    /// 2 au mode 1).
    Fade(u8),
    /// *Quit* (`func_0201c8ec`) : la question.
    Question,
    /// La réponse à la question (`func_0201c7c4`).
    Answer,
}

/// Les fondus (table `0x020AFD40`) : 1 à 6 des sorties en 5 tours, leur rappel pose le résultat
/// (1 → 2, 2 → 1, 3 → 3…) ; 7 et 8 des entrées.
fn fade_of(n: u8) -> (Fade, Option<i32>) {
    let out = (1..=6).contains(&n);
    let (start, target) = if out { (0, -0x10000) } else { (-0x10000, 0) };
    let fade = Fade {
        active: true,
        value: start,
        time: 0,
        duration: 5,
        start,
        target,
        end: None,
    };
    let result = match n {
        1 => Some(2),
        2 => Some(1),
        3..=6 => Some(i32::from(n)),
        _ => None,
    };
    (fade, result)
}

/// L'écran (`0x9110` octets) : les champs que lit sa logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    /// Le mode de la demande (`demande + 0` : 1 au combat libre).
    pub mode: i32,
    /// `+4` le résultat, `+8` prêt (aucun effet en cours), `+0xC` les effets en cours.
    pub result: i32,
    pub ready: bool,
    pub effects: i32,
    /// `+0x10` le bouton − 1, `+0x14` l'état (le bouton, 8, 9), `+0x18` la rangée retenue,
    /// `+0x1C` le curseur de la question (1 *Yes*, 0 *No*).
    pub index: i32,
    pub state: i32,
    pub row: i32,
    pub question: i32,
    /// `+0x2C` la page des boutons, `+0x30` et `+0x34` les genres des boutons de la rangée
    /// (`+0x34` = 2 : *Enemy* ouvre la fiche de l'adversaire), `+0x38` *Quit* permis.
    pub page: i32,
    pub kind_a: i32,
    pub kind_b: i32,
    pub quit_allowed: bool,
    /// Le fondu (`+0x3818`) et le résultat que pose sa fin.
    pub fade: Fade,
    pub fade_result: Option<i32>,
    /// L'appel différé (`+0x3840`) et ses images restantes.
    pub delayed: Option<(Delayed, i32)>,
    /// Les effets de fond du bas (`g_bgEffect`, écran 1 : BG2 masque 4, BG3 masque 8).
    pub bg: BgEffects,
    /// Les sons demandés à ce tour.
    pub sounds: Vec<SoundRequest>,
    /// Le panneau de sprites du bas.
    pub panel: ReadyPanel,
    /// La carte de BG2 posée à la dernière fermeture (`ReadyScreenSubBg2MapShow`) : celle de
    /// la question (`bg2_s_msg`) ou celle des boutons.
    pub question_map: bool,
    /// La question écrite (`ReadyScreenBottomMessageWrite`), effacée par `TextClear020527CC`.
    pub message: bool,
    /// Le stylet posé à ce tour (`ReadTouchState` : courant posé, précédent levé), en pixels de
    /// l'écran du bas ; posé par l'appelant avant [`Ready::step`], oublié à sa fin.
    pub touch_down: Option<(i32, i32)>,
}

/// Les rectangles des 5 boutons pour le stylet (`0x020AFAC0`), en pixels autour de la place de
/// chaque bouton (gauche, haut, droite, bas ; droite et bas exclus) : à la page 1, puis à la
/// page 0 `[CRA][code lu : ReadyScreenTouchButton]`.
const TOUCH_RECTS: [[[i32; 4]; 5]; 2] = [
    [
        [-24, -24, 24, 24],
        [-24, -24, 24, 24],
        [-24, -24, 24, 24],
        [-104, -16, 104, 16],
        [-40, -8, 40, 8],
    ],
    [
        [-40, -24, 40, 24],
        [-40, -24, 40, 24],
        [-40, -24, 40, 24],
        [-104, -16, 104, 16],
        [-40, -8, 40, 8],
    ],
];

/// Le panneau de sprites du bas (`ReadyScreenTopPanelCreate`, `+0x3C`, banque `obj_top`) :
/// le curseur (`+0x1A8`, 16 couleurs, animé), la marque du bouton choisi (`+0x27C`), la rangée
/// des 5 boutons (`+0x350`) et la paire *No* / *Yes* de la question (`+0x774`)
/// `[CRA][code lu : ReadyScreenTopCursorPlace, ReadyScreenTopMarkPlace, func_0201f1f8,
/// func_0201f128, ReadyScreenTopPairSetCells]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyPanel {
    pub cursor: Sprite,
    /// La séquence du curseur et le nombre de fois qu'elle a été posée : chaque pose
    /// (`SpriteObjSetAnimSequence`) relance l'animation à sa première page.
    pub cursor_anim: (i32, u32),
    /// La séquence posée par la place (`+0x30`) : la pulsation passe à la suivante.
    pub cursor_level: i32,
    pub mark: Sprite,
    pub row: [Sprite; 5],
    pub pair: [Sprite; 2],
}

/// Les places des boutons (tables `0x020AFA88` page 0, `0x020AFA60` page 1).
const PLACES: [[(i32, i32); 5]; 2] = [
    [(64, 64), (128, 64), (192, 64), (128, 120), (128, 164)],
    [(52, 64), (128, 64), (204, 64), (128, 120), (128, 164)],
];
/// Le milieu du bouton `state` ([`choice`]) sur l'écran du bas ; `three` : la rangée de trois boutons
/// (la page 1).
pub fn place(three: bool, state: i32) -> (i32, i32) {
    PLACES[usize::from(three)][(state - 1).clamp(0, 4) as usize]
}

/// La cellule de la marque et la séquence du curseur par bouton (tables `0x020AFA38`,
/// `0x020AFA10`), page 0 puis page 1 ; la séquence du curseur sur la paire : 8.
const MARK_CELLS: [[i32; 5]; 2] = [[3, 3, 3, 1, 2], [0, 0, 0, 1, 2]];
const CURSOR_SEQS: [[i32; 5]; 2] = [[6, 6, 6, 2, 4], [0, 0, 0, 2, 4]];
const PAIR_SEQ: i32 = 8;
/// Le bit « montré » des sprites (`SpriteObjShowRange`).
const SHOWN: u32 = 4;

fn sprite(pos: (i32, i32), cell: i32) -> Sprite {
    Sprite {
        pos: (pos.0 << 12, pos.1 << 12),
        cell,
        ..Default::default()
    }
}

fn show(s: &mut Sprite, on: bool) {
    if on {
        s.flags |= SHOWN;
    } else {
        // `SpriteObjHideRange` : tous les drapeaux effacés, l'effet compris.
        s.flags = 0;
        s.pulse = None;
    }
}

/// `SpriteObjStartEffect(0x80000)` : montré, la pulsation lancée.
fn pulse(s: &mut Sprite) {
    s.flags |= SHOWN;
    s.pulse = Some(None);
}

impl ReadyPanel {
    /// `func_0201f6f8`, `func_0201f464`, `func_0201f1f8`, `func_0201f128` : tout caché ; la
    /// rangée selon la page, les genres des boutons 2 et 3, *Quit* permis.
    fn new(page: i32, kind_a: i32, kind_b: i32, quit_allowed: bool) -> Self {
        let places = PLACES[page.clamp(0, 1) as usize];
        let cells = [
            5,
            match kind_a {
                1 => 6,
                2 => 7,
                _ => 0xC,
            },
            match kind_b {
                1 => 9,
                2 => 8,
                _ => 0,
            },
            4,
            if quit_allowed { 0xB } else { 0xC },
        ];
        Self {
            cursor: sprite((0, 0), 0),
            cursor_anim: (0, 0),
            cursor_level: 0,
            mark: sprite(
                if page == 0 { (64, 64) } else { (52, 64) },
                if page == 0 { 3 } else { 0 },
            ),
            row: std::array::from_fn(|k| sprite(places[k], cells[k])),
            pair: [sprite((0x50, 0x80), 0), sprite((0xB0, 0x80), 0)],
        }
    }

    /// `ReadyScreenTopMarkPlace`.
    fn place_mark(&mut self, page: i32, index: i32) {
        let (p, i) = (page.clamp(0, 1) as usize, index.clamp(0, 4) as usize);
        let (x, y) = PLACES[p][i];
        self.mark.pos = (x << 12, y << 12);
        self.mark.cell = MARK_CELLS[p][i];
    }

    /// `ReadyScreenTopCursorPlace` : sur la paire à l'état 8 (selon la réponse), sinon sur le
    /// bouton ; la séquence reposée.
    fn place_cursor(&mut self, state: i32, page: i32, index: i32, question: i32) {
        let (pos, seq) = if state == choice::QUESTION {
            (self.pair[usize::from(question != 0)].pos, PAIR_SEQ)
        } else {
            let (p, i) = (page.clamp(0, 1) as usize, index.clamp(0, 4) as usize);
            let (x, y) = PLACES[p][i];
            ((x << 12, y << 12), CURSOR_SEQS[p][i])
        };
        self.cursor.pos = pos;
        self.cursor_level = seq;
        self.cursor_anim = (seq, self.cursor_anim.1 + 1);
    }

    /// `ReadyScreenTopPairSetCells` : 0 et 3 (*Yes* choisi), ou 1 et 2 (*No* choisi).
    fn pair_cells(&mut self, n: i32) {
        let (a, b) = if matches!(n, 1 | 2) { (1, 2) } else { (0, 3) };
        self.pair[0].cell = a;
        self.pair[1].cell = b;
    }

    /// `ReadyScreenTopCursorStartEffect(0x80000)` : la pulsation (l'effet rend 2), et la
    /// séquence suivante de celle de la place (la version fixe du curseur) relancée.
    fn pulse_cursor(&mut self) {
        pulse(&mut self.cursor);
        self.cursor_anim = (self.cursor_level + 1, self.cursor_anim.1 + 1);
    }

    /// `ReadyScreenTopAnimate` : les pulsations du curseur, de la marque et de la paire.
    fn animate(&mut self, frames: i32) {
        self.cursor.pulse_step(frames);
        self.mark.pulse_step(frames);
        for s in &mut self.pair {
            s.pulse_step(frames);
        }
    }
}

impl Ready {
    /// `ReadyScreenInit` : le mode (1 : le combat libre), le bouton de départ (`Some` : celui
    /// de la demande, au retour du Garage), les deux plans du bas qui s'ouvrent, le fondu
    /// d'entrée 7.
    pub fn new(mode: i32, back_on: Option<i32>) -> Self {
        let (page, kind_a, kind_b, quit_allowed) = match mode {
            3 => (1, 1, 1, false),
            4 => (1, 2, 2, true),
            _ => (0, 0, 2, true),
        };
        let start = back_on.unwrap_or(choice::GARAGE);
        let mut r = Self {
            mode,
            result: 0,
            ready: false,
            effects: 0,
            index: 0,
            state: 0,
            row: start,
            question: 0,
            page,
            kind_a,
            kind_b,
            quit_allowed,
            fade: Fade::default(),
            fade_result: None,
            delayed: None,
            bg: BgEffects::default(),
            sounds: Vec::new(),
            panel: ReadyPanel::new(page, kind_a, kind_b, quit_allowed),
            question_map: false,
            message: false,
            touch_down: None,
        };
        // `func_0201c69c` : les deux plans du bas s'ouvrent.
        r.open_bg(4, bg::OPEN);
        r.open_bg(8, bg::OPEN);
        r.set_choice(start);
        r.start_fade(7);
        r
    }

    fn begin(&mut self) {
        self.effects += 1;
        self.ready = false;
    }

    fn end(&mut self) {
        self.effects -= 1;
        if self.effects < 1 {
            self.effects = 0;
            self.ready = true;
        }
    }

    /// `ReadyScreenSubBg2EffectOpen` (masque 4) et `Bg3` (masque 8) : 8 s'ouvre (`0x400`), 7 se
    /// ferme (`0x800`), en 5.
    fn open_bg(&mut self, mask: u32, st: u8) {
        self.bg.open(st, 5, mask);
        self.begin();
    }

    fn start_fade(&mut self, n: u8) {
        let (fade, result) = fade_of(n);
        self.fade = fade;
        self.fade_result = result;
        self.begin();
    }

    /// `ReadyScreenSetChoice` : l'état et, pour un bouton, son rang.
    fn set_choice(&mut self, c: i32) {
        self.state = c;
        if (1..=5).contains(&c) {
            self.index = c - 1;
            self.panel.place_mark(self.page, self.index);
            self.place_cursor();
        }
    }

    fn place_cursor(&mut self) {
        self.panel
            .place_cursor(self.state, self.page, self.index, self.question);
    }

    /// `ReadyScreenTopPanelShow` : tout montré (la rangée selon la page : son 2ᵉ bouton caché à
    /// la page 0), le curseur et la marque replacés ; ou tout caché.
    fn show_panel(&mut self, on: bool) {
        let p = &mut self.panel;
        show(&mut p.cursor, on);
        show(&mut p.mark, on);
        for s in &mut p.row {
            show(s, on);
        }
        if on && self.page == 0 {
            show(&mut p.row[1], false);
        }
        if on {
            self.place_cursor();
            self.panel.place_mark(self.page, self.index);
        } else {
            for s in &mut self.panel.pair {
                show(s, false);
            }
        }
    }

    /// Les pulsations de la validation d'un bouton : le curseur et la marque.
    fn pulse_choice(&mut self) {
        self.panel.pulse_cursor();
        pulse(&mut self.panel.mark);
    }

    fn delay(&mut self, what: Delayed) {
        self.delayed = Some((what, 10));
        self.begin();
    }

    fn sound(&mut self, n: u8) {
        self.sounds.push(SoundRequest::Screen(n));
    }

    /// `ReadyScreenStep` : un tour ; `pressed` les touches appuyées (`g_pad + 2`), `frames` les
    /// images du tour d'avant (`FramesSinceLastTick`).
    pub fn step(&mut self, pressed: u16, frames: i32) {
        self.sounds.clear();
        // L'appel différé : l'attente perd les images du tour ; fait, un effet de moins.
        if let Some((what, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let what = *what;
                self.delayed = None;
                self.call(what);
                self.end();
            }
        }
        // Le fondu (`ReadyScreenFadeStep`).
        if fade_step(&mut self.fade) {
            self.end();
            if let Some(r) = self.fade_result.take() {
                self.result = r;
                self.begin();
            }
        }
        self.panel.animate(frames);
        self.bg_step();
        if self.ready {
            self.run_state(pressed);
        }
        self.touch_down = None;
    }

    /// Ce que fait l'appel différé.
    fn call(&mut self, what: Delayed) {
        match what {
            Delayed::Fade(n) => self.start_fade(n),
            Delayed::Question => {
                self.set_choice(choice::QUESTION);
                self.message = false;
                self.show_panel(false);
                self.open_bg(4, bg::CLOSE);
                self.open_bg(8, bg::CLOSE);
            }
            Delayed::Answer => {
                if self.question == 0 {
                    self.message = false;
                    show(&mut self.panel.cursor, false);
                    for s in &mut self.panel.pair {
                        show(s, false);
                    }
                    self.set_choice(choice::QUIT);
                    self.open_bg(4, bg::CLOSE);
                } else {
                    self.set_choice(choice::LEAVE);
                }
            }
        }
    }

    /// `ReadyScreenBgEffectsStep` : les effets avancent de 2 ; leurs fins enchaînent les fonds.
    fn bg_step(&mut self) {
        self.bg.step(2);
        if matches!(self.bg.state(8), bg::CLOSED | bg::OPENED) {
            self.end();
        }
        match self.bg.state(4) {
            bg::CLOSED => {
                self.end();
                match self.state {
                    // Les états 2 et 7 : le jeu y change de panneau (7 ouvre `obj_han`, 2 le
                    // referme). Rien ici : 7 n'est posé que par `ReadyScreenItem2Chosen` de genre
                    // 1 (le mode 3, le jeu sans fil, hors du projet), 2 n'y mène qu'en revenant ;
                    // l'état 2 de l'arcade (*Score*) part par le fondu 6 sans fermer ce fond
                    // `[CRA][code lu ; CONFIRMÉ EXP-073 : arcade_score]`.
                    6 | 2 | 7 => {}
                    choice::QUESTION => {
                        self.question_map = true;
                        self.open_bg(4, bg::OPEN);
                    }
                    0 | 1 | 3..=5 => {
                        self.question_map = false;
                        self.open_bg(4, bg::OPEN);
                        self.open_bg(8, bg::OPEN);
                    }
                    _ => {}
                }
            }
            bg::OPENED => {
                self.end();
                if self.state == choice::QUESTION {
                    // La question écrite, le curseur sur *Yes* (`ReadyScreenCursorOnPairB`), la
                    // paire montrée.
                    self.question = 1;
                    self.message = true;
                    for s in &mut self.panel.pair {
                        show(s, true);
                    }
                    self.panel.pair_cells(3);
                    show(&mut self.panel.cursor, true);
                    self.place_cursor();
                } else if (0..=5).contains(&self.state) {
                    self.show_panel(true);
                }
            }
            _ => {}
        }
    }

    /// `ReadyScreenRunState` : le gestionnaire de l'état.
    fn run_state(&mut self, pressed: u16) {
        match self.state {
            1..=5 => {
                if self.touch_select() {
                    return;
                }
                if pressed & keys::START != 0 {
                    self.set_choice(choice::BATTLE);
                    self.pulse_choice();
                    self.delay(Delayed::Fade(self.battle_fade()));
                    self.sound(sounds::OK);
                    return;
                }
                self.item_input(pressed);
            }
            choice::QUESTION => self.question_input(pressed),
            // `ReadyScreenStateLeave` (`0x0201FF88`) : *Quit*, *Yes* ; sans liaison sans fil (le
            // jeu en réseau est hors du projet), le fondu de sortie n° 3 (résultat 3)
            // `[CRA][code lu]`.
            choice::LEAVE => self.start_fade(3),
            _ => {}
        }
    }

    /// `ReadyScreenFadeByMode` : le fondu de *Battle* (1 au mode 3, 2 sinon).
    fn battle_fade(&self) -> u8 {
        if self.mode == 3 { 1 } else { 2 }
    }

    /// `ReadyScreenTouchSelect` (`ReadyScreenTouchButton`) : le stylet posé à ce tour sur un des
    /// 5 boutons montrés (son rectangle de la page, autour de sa place) en fait le choix, validé
    /// comme par A (`ReadyScreenItemNInput(0x7C)`) ; *Quit* n'est choisi que s'il est permis.
    /// Rend vrai si un bouton est touché `[CRA][code lu]`.
    fn touch_select(&mut self) -> bool {
        let Some((x, y)) = self.touch_down else {
            return false;
        };
        let rects = &TOUCH_RECTS[usize::from(self.page == 0)];
        let hit = self.panel.row.iter().zip(rects).position(|(s, r)| {
            let (px, py) = (x << 12, y << 12);
            s.flags & SHOWN != 0
                && px >= s.pos.0 + (r[0] << 12)
                && px < s.pos.0 + (r[2] << 12)
                && py >= s.pos.1 + (r[1] << 12)
                && py < s.pos.1 + (r[3] << 12)
        });
        let Some(i) = hit else {
            return false;
        };
        let c = i as i32 + 1;
        if c == choice::QUIT {
            if self.quit() {
                self.set_choice(choice::QUIT);
            }
        } else {
            self.set_choice(c);
            self.validate();
        }
        true
    }

    /// Ce que valide A sur le bouton courant.
    fn validate(&mut self) {
        let what = match self.state {
            choice::GARAGE => Some(Delayed::Fade(4)),
            // `ReadyScreenItem2Chosen` : le bouton du milieu de la rangée, *Score* quand son
            // genre vaut 2 (le mode 4, l'arcade) : le fondu 6 `[CRA][code lu ; CONFIRMÉ EXP-073 :
            // arcade_score]`.
            // décision : le genre 1 (le mode 3, le jeu sans fil, hors du projet) ne fait rien.
            choice::HIDDEN => (self.kind_a == 2).then_some(Delayed::Fade(6)),
            choice::ENEMY => (self.kind_b == 2).then_some(Delayed::Fade(5)),
            choice::BATTLE => Some(Delayed::Fade(self.battle_fade())),
            _ => None,
        };
        if let Some(what) = what {
            self.delay(what);
        }
        self.pulse_choice();
        self.sound(sounds::OK);
    }

    /// `ReadyScreenItem5Input(0x7C)` : *Quit* validé, s'il est permis ; rend vrai alors.
    fn quit(&mut self) -> bool {
        if !self.quit_allowed {
            return false;
        }
        self.delay(Delayed::Question);
        self.pulse_choice();
        self.sound(sounds::BACK);
        true
    }

    /// `ReadyScreenItemNInput(0x7B)` : les touches sur les boutons 1 à 5.
    fn item_input(&mut self, pressed: u16) {
        let s = self.state;
        if s == choice::QUIT {
            if pressed & (keys::A | keys::B) != 0 {
                self.quit();
            } else if pressed & keys::UP != 0 {
                self.set_choice(choice::BATTLE);
                self.sound(sounds::MOVE);
            } else if pressed & keys::DOWN != 0 {
                self.set_choice(self.row);
                self.sound(sounds::MOVE);
            }
            return;
        }
        if pressed & keys::B != 0 {
            if self.quit() {
                self.set_choice(choice::QUIT);
            }
        } else if pressed & keys::A != 0 {
            self.validate();
        } else if s == choice::BATTLE {
            if pressed & keys::UP != 0 {
                self.set_choice(self.row);
                self.sound(sounds::MOVE);
            } else if pressed & keys::DOWN != 0 {
                let c = if self.quit_allowed {
                    choice::QUIT
                } else {
                    self.row
                };
                self.set_choice(c);
                self.sound(sounds::MOVE);
            }
        } else if pressed & keys::UP != 0 {
            self.row = s;
            let c = if self.quit_allowed {
                choice::QUIT
            } else {
                choice::BATTLE
            };
            self.set_choice(c);
            self.sound(sounds::MOVE);
        } else if pressed & keys::DOWN != 0 {
            self.row = s;
            self.set_choice(choice::BATTLE);
            self.sound(sounds::MOVE);
        } else if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            let right = pressed & keys::LEFT == 0;
            // La rangée : page 0, *Garage* ↔ *Enemy* (le bouton 2 caché) ; page 1, les trois.
            let next = match (s, right, self.page) {
                (choice::GARAGE, true, 0) => Some(choice::ENEMY),
                (choice::GARAGE, true, 1) => Some(choice::HIDDEN),
                (choice::GARAGE, false, _) => Some(choice::ENEMY),
                (choice::HIDDEN, true, _) => Some(choice::ENEMY),
                (choice::HIDDEN, false, _) => Some(choice::GARAGE),
                (choice::ENEMY, true, _) => Some(choice::GARAGE),
                (choice::ENEMY, false, 0) => Some(choice::GARAGE),
                (choice::ENEMY, false, 1) => Some(choice::HIDDEN),
                _ => None,
            };
            if let Some(c) = next {
                self.set_choice(c);
            }
            self.sound(sounds::MOVE);
        }
    }

    /// `func_0201d56c(0x7B)` : la question ; gauche ou droite basculent, A valide, B répond
    /// *No*.
    fn question_input(&mut self, pressed: u16) {
        if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            self.question ^= 1;
            self.panel
                .pair_cells(if self.question == 0 { 2 } else { 3 });
            self.place_cursor();
            self.sound(sounds::MOVE);
        } else if pressed & keys::A != 0 {
            self.delay(Delayed::Answer);
            pulse(&mut self.panel.pair[usize::from(self.question != 0)]);
            self.panel.pulse_cursor();
            let s = if self.question == 0 {
                sounds::BACK
            } else {
                sounds::OK
            };
            self.sound(s);
        } else if pressed & keys::B != 0 {
            self.delay(Delayed::Answer);
            self.panel.pair_cells(1);
            self.question = 0;
            self.place_cursor();
            pulse(&mut self.panel.pair[0]);
            self.panel.pulse_cursor();
            self.sound(sounds::BACK);
        }
    }
}

/// `BrightnessLerpStep` (le pas de `garage::Fade`, recopié : rend vrai au tour qui finit).
pub(crate) fn fade_step(f: &mut Fade) -> bool {
    if !f.active {
        return false;
    }
    f.time += 1;
    let over = f.time > f.duration;
    f.time = f.time.min(f.duration);
    let w = (f.time << 12) / f.duration;
    let part = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
    f.value = part(f.start, 0x1000 - w) + part(f.target, w);
    if over {
        f.active = false;
    }
    over
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'écran du combat libre prêt à lire les touches (fondu d'entrée et fonds ouverts).
    fn settled() -> Ready {
        let mut r = Ready::new(1, None);
        for _ in 0..60 {
            r.step(0, 2);
        }
        assert!(r.ready, "l'écran attend les touches");
        r
    }

    /// Le stylet posé au centre d'un bouton montré le choisit et le valide comme A ; ailleurs,
    /// rien (`ReadyScreenTouchSelect`).
    #[test]
    fn the_stylus_selects_a_shown_button() {
        let mut r = settled();
        r.touch_down = Some((0, 0));
        r.step(0, 2);
        assert_eq!(r.state, choice::GARAGE, "hors des boutons : rien");
        assert!(r.delayed.is_none());

        let battle = r.panel.row[3].pos;
        r.touch_down = Some((battle.0 >> 12, battle.1 >> 12));
        r.step(0, 2);
        assert_eq!(r.state, choice::BATTLE, "Battle choisi");
        assert!(
            matches!(r.delayed, Some((Delayed::Fade(_), _))),
            "et validé (le fondu de sortie en attente)"
        );
    }

    /// L'arcade (mode 4) : droite depuis *Garage* va sur *Score*, A le valide et l'écran rend 6
    /// (`ReadyScreenItem2Input`, `ReadyScreenItem2Chosen`).
    #[test]
    fn the_arcade_score_button_returns_six() {
        let mut r = Ready::new(4, None);
        for _ in 0..60 {
            r.step(0, 2);
        }
        r.step(keys::RIGHT, 2);
        assert_eq!(r.state, choice::HIDDEN, "Score visé");
        r.step(keys::A, 2);
        for _ in 0..30 {
            r.step(0, 2);
        }
        assert_eq!(r.result, result::SCORE);
        // Le combat libre (mode 1) n'a pas ce bouton : rien ne part.
        let mut free = settled();
        free.set_choice(choice::HIDDEN);
        free.step(keys::A, 2);
        assert!(free.delayed.is_none());
    }
}
