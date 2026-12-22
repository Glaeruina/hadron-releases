//! L'écran de saisie d'un nom (`RenameScreen`, overlay 0, `garage/rename` ; EXP-067, Garage, G4
//! partie c).
//!
//! Image : un clavier sur l'écran du bas. Trois onglets de touches (majuscules, minuscules,
//! accents), un curseur que la croix promène dans la grille et jusqu'aux boutons (*Backspace*
//! en haut, *Back* et *Confirm* en bas), A tape, B efface, R et L changent d'onglet, Start va
//! sur *Confirm*. Le clavier a des verrous : tant qu'une animation (un effet de fond, un appel
//! différé) en tient un, il n'écoute rien. *Confirm* range le clavier, vérifie le nom (vide :
//! un message ; sinon une question Yes / No) ; Yes rend le nom.
//!
//! Le même écran sert au Garage (mode 2 : 20 lettres) et au nom du joueur (modes 1 et 4 : 12) ;
//! ici les modes 2 et 1. Fiche : `docs/re/systems/garage-data.md` `[CRA][code lu]`.

use crate::adventure::{Pad, keys};
use crate::bg_effect::{BgEffects, state};
use crate::garage::Touch;
use crate::garage::customize::{TouchRepeat, inside};

/// Les sons demandés (`SoundCommonSePlay(1, n)`).
pub mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    /// L'animation de *Confirm* (deux fois : au départ, puis à la fermeture du clavier).
    pub const CONFIRM: u8 = 14;
    pub const TYPE: u8 = 15;
    pub const ERASE: u8 = 16;
    /// Une touche vide.
    pub const REFUSED: u8 = 0x28;
}

/// Start (`g_pad`, bit 3).
const START: u16 = 0x8;
/// La répétition des menus (`PadMenu…`, A et B : premier coup à 28 images, puis toutes les 8)
/// et celle de la croix dans la grille (`0x0204D3D8` … : 14, puis toutes les 4), comme
/// `Pad::repeat(touche, intervalle, délai)`.
const MENU: (u16, u16) = (8, 20);
const GRID: (u16, u16) = (4, 10);
/// La durée des effets de fond du clavier (`BgEffectOpen(1, …, 10, …)`) et de ses appels
/// différés.
const EFFECT: i32 = 10;
const DELAY: i32 = 10;

/// Les plans de l'écran du bas : BG1 défile, BG2 (le clavier) et BG3 (la question) zooment.
const BG1: u32 = 2;
const BG2: u32 = 4;
const BG3: u32 = 8;

/// Les zones du curseur (`+0x10`).
pub mod zone {
    pub const GRID: u8 = 0;
    pub const TABS: u8 = 1;
    pub const CONFIRM: u8 = 2;
    pub const BACK: u8 = 3;
    pub const BACKSPACE: u8 = 4;
    pub const QUESTION: u8 = 5;
    pub const MESSAGE: u8 = 6;
}

/// Ce que rend un tour (`RenameScreenStep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Running,
    /// *Back* (4).
    Back,
    /// Le nom accepté (5).
    Done,
}

/// Les touches et les mots interdits, tirés de `msg_nameinput` : trois onglets de 5 lignes de
/// 12 touches (lignes `0` à `0xE` ; 0 = touche vide), les 14 mots `0xF` à `0x1C`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameTables {
    pub keys: [[[u8; 12]; 5]; 3],
    pub banned: Vec<Vec<u8>>,
}

impl RenameTables {
    /// Depuis les 29 premiers messages de `msg_nameinput` (octets bruts).
    pub fn from_messages(rows: &[Vec<u8>]) -> Self {
        let mut keys = [[[0; 12]; 5]; 3];
        for (tab, rows_of_tab) in keys.iter_mut().enumerate() {
            for (row, line) in rows_of_tab.iter_mut().enumerate() {
                if let Some(text) = rows.get(tab * 5 + row) {
                    for (key, &b) in line.iter_mut().zip(text.iter().take_while(|&&b| b != 0)) {
                        *key = b;
                    }
                }
            }
        }
        let banned = (0xF..0x1D).filter_map(|k| rows.get(k).cloned()).collect();
        Self { keys, banned }
    }
}

/// Ce que le clavier a fait à un tour, pour son dessin (dans l'ordre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameEvent {
    /// `0x020F4E38` : le curseur posé à la place de la zone, son animation relancée.
    Place,
    /// `0x020F4C6C(0x80000)` : le curseur pulse (séquence suivante, puis la sienne relancée).
    Pulse,
    /// `RenameObj3DBCSetVisible` : le curseur montré ou caché.
    CursorShown(bool),
    /// Le trait et les onglets (`+0x3E90`, `+0x3F64`) montrés ou cachés.
    KeysShown(bool),
    /// *Confirm*, *Back*, *Backspace* glissent à leur place (`0x400`, vrai) ou hors de
    /// l'écran (`0x800`).
    Slide(bool),
    /// Un bouton pulse, sa cellule pressée (`0x80000`) : 0 *Confirm*, 1 *Back*, 2 *Backspace*.
    ButtonPulse(u8),
    /// Les choix de la question (`+0x445C`), *Continue* (`+0x4604`) montrés ou cachés.
    ChoicesShown(bool),
    ContinueShown(bool),
    /// Le choix pressé pulse (0 *No*, 1 *Yes*) ; *Continue* pulse.
    ChoicePulse(u8),
    ContinuePulse,
    /// Le texte du bas : effacé (`TextClear020527CC`, 0), le clavier (`0x020F3D88`, 1), la
    /// question (`0x020F3C5C`, 2), le message (`0x020F3C20`, 3).
    Text(u8),
}

/// Un appel différé du clavier (`RenameDelayedCall`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    /// `RenameConfirmAnimStart`.
    ConfirmAnim,
    /// `RenameBackEnd`.
    BackEnd,
    /// `RenameQuestionYesEnd`.
    Yes,
    /// `RenameQuestionNoEnd`, `RenameMessageEnd` : le clavier revient.
    Return,
}

/// Les places (`RenameLayoutInit`) : boutons et choix (centres, en pixels).
pub const CONFIRM_AT: (i32, i32) = (176, 180);
pub const BACK_AT: (i32, i32) = (80, 180);
pub const BACKSPACE_AT: (i32, i32) = (208, 40);
pub const NO_AT: (i32, i32) = (84, 128);
pub const YES_AT: (i32, i32) = (170, 128);
pub const CONTINUE_AT: (i32, i32) = (128, 128);
/// L'ordre des onglets essayés au stylet selon l'onglet courant (table `0x02115364`).
const TAB_ORDER: [[i32; 3]; 3] = [[0, 1, 2], [1, 0, 2], [2, 1, 0]];
/// Les zones de répétition du stylet tenu (`TouchHoldRepeat`) : une touche, *Backspace*.
const HOLD_KEY: u8 = 5;
const HOLD_BACKSPACE: u8 = 6;

/// L'écran de saisie (`RenameScreen`, `0x46E4` octets) : ce qui compte pour sa logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameScreen {
    /// `+0x58` : la longueur maximale.
    pub max_len: usize,
    /// `+0xC`, `+8` : les verrous, et la saisie lue (sans verrou).
    pub locks: i32,
    pub input_on: bool,
    /// `+0x10`.
    pub zone: u8,
    back: bool,
    done: bool,
    /// `+0x1C` (et sa longueur `+0x5C`) : le nom tapé ; `+0x38` : le nom validé.
    pub typed: Vec<u8>,
    pub validated: Vec<u8>,
    /// `+0x60`, `+0x64`, `+0x68` : l'onglet, la colonne (aussi la place dans les zones), la
    /// ligne.
    pub tab: i32,
    pub col: i32,
    pub row: i32,
    /// `+0x6C`.
    pub question_yes: bool,
    /// `+0x2AC` : la touche tenue au stylet (`0x7FFF` : aucune).
    held_key: i32,
    delayed: Option<(Call, i32)>,
    tables: RenameTables,
    /// Les événements du dernier tour (et, au premier tour, ceux de l'ouverture).
    pub events: Vec<RenameEvent>,
    fresh: bool,
    /// Seul (`RenameScreenStep(1, …)`, mode 1) : le pas avance lui-même les effets de fond, après
    /// l'appel différé (un effet lancé par l'appel avance dès ce tour) ; au Garage, c'est le
    /// Garage qui les avance, avant le pas (EXP-073 c1).
    alone: bool,
    /// Les événements des appels différés et des effets (`events[..early]`) : ils précèdent
    /// le pas des sprites (`0x020F56E8`) ; ceux de la saisie le suivent.
    pub early: usize,
}

impl RenameScreen {
    /// `RenameScreenInit` en mode 2 (le Garage : 20 lettres) avec le nom `name` : le défilement
    /// de BG1 et l'ouverture du clavier (BG2) lancés, trois verrous (les deux effets, et un
    /// que lève l'appelant : le fondu `0x2C` du Garage).
    pub fn garage(name: &[u8], tables: RenameTables, fx: &mut BgEffects) -> Self {
        Self::open(name, 20, false, tables, fx)
    }

    /// `RenameScreenInit` en mode 1 (le nom du joueur : 12 lettres ; `RenameScreenRun`, une
    /// partie neuve ou *Change Name*) : les mêmes effets et verrous qu'au Garage
    /// (`0x020F1288` est appelé quel que soit le mode) ; le dernier verrou est levé par
    /// l'appelant quand le fondu d'entrée arrive à 0 (EXP-073).
    pub fn player(name: &[u8], tables: RenameTables, fx: &mut BgEffects) -> Self {
        Self::open(name, 12, true, tables, fx)
    }

    fn open(
        name: &[u8],
        max_len: usize,
        alone: bool,
        tables: RenameTables,
        fx: &mut BgEffects,
    ) -> Self {
        let mut screen = Self {
            max_len,
            locks: 0,
            input_on: false,
            zone: zone::GRID,
            back: false,
            done: false,
            typed: name.iter().copied().take_while(|&b| b != 0).collect(),
            validated: Vec::new(),
            tab: 0,
            col: 0,
            row: 0,
            question_yes: false,
            held_key: 0x7FFF,
            delayed: None,
            tables,
            events: vec![RenameEvent::Slide(true)],
            fresh: true,
            alone,
            early: 0,
        };
        // `0x020F1288` : `0x020F0DA4(0x400)` et `0x020F0D34(0x400)`, chacun un verrou.
        fx.scroll(EFFECT, BG1, (32, 0));
        screen.lock();
        fx.open(state::OPEN, EFFECT, BG2);
        screen.lock();
        screen.lock();
        screen
    }

    /// La touche de l'onglet `tab`, ligne `row`, colonne `col` (0 : vide).
    pub fn key(&self, tab: i32, row: i32, col: i32) -> u8 {
        self.tables.keys[tab as usize][row as usize][col as usize]
    }

    /// Un verrou posé par l'appelant (`GarageRenameStep`, après un rendu 4 ou 5).
    pub fn lock_now(&mut self) {
        self.lock();
    }

    /// `RenameLock`.
    fn lock(&mut self) {
        self.locks += 1;
        self.input_on = false;
    }

    /// `RenameUnlock` (aussi la fin du fondu `0x2C` du Garage).
    pub fn unlock(&mut self) {
        self.locks -= 1;
        if self.locks < 1 {
            self.locks = 0;
            self.input_on = true;
        }
    }

    /// `RenameDelayedCall` : un appel dans 10 images, un verrou.
    fn schedule(&mut self, call: Call) {
        self.delayed = Some((call, DELAY));
        self.lock();
    }

    /// `RenameCursorReset`.
    fn cursor_reset(&mut self) {
        self.tab = 0;
        self.col = 0;
        self.row = 0;
        self.held_key = 0x7FFF;
    }

    /// Un tour (`RenameScreenStep(0, …)`), les effets de fond déjà avancés par le Garage
    /// (`GarageBgEffectsFrame` ; le pas du clavier n'en refait pas dans la même image).
    pub fn step(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        frames: i32,
        fx: &mut BgEffects,
        repeat: &mut TouchRepeat,
        sounds: &mut Vec<u8>,
    ) -> Outcome {
        if !std::mem::take(&mut self.fresh) {
            self.events.clear();
        }
        // `RenameDelayedCallStep` : l'attente perd les images du tour ; l'appel fait, un
        // verrou de moins.
        if let Some((call, wait)) = self.delayed.as_mut() {
            *wait -= frames;
            if *wait < 1 {
                let call = *call;
                self.delayed = None;
                self.call(call, fx, sounds);
                self.unlock();
            }
        }
        if self.alone {
            fx.step(frames);
        }
        self.effects(fx, sounds);
        self.early = self.events.len();
        if self.input_on {
            self.run_zone(pad, touch, repeat, sounds);
        }
        if self.back {
            self.back = false;
            Outcome::Back
        } else if self.done {
            self.done = false;
            Outcome::Done
        } else {
            Outcome::Running
        }
    }

    fn call(&mut self, call: Call, fx: &mut BgEffects, sounds: &mut Vec<u8>) {
        match call {
            Call::ConfirmAnim => {
                // Le clavier se range : BG1 défile, BG2 se ferme.
                self.events.push(RenameEvent::CursorShown(false));
                self.events.push(RenameEvent::KeysShown(false));
                self.events.push(RenameEvent::Slide(false));
                self.events.push(RenameEvent::Text(0));
                fx.scroll(EFFECT, BG1, (0, 32));
                self.lock();
                fx.open(state::CLOSE, EFFECT, BG2);
                self.lock();
                sounds.push(sounds::CONFIRM);
            }
            Call::BackEnd => {
                self.back = true;
                self.lock();
            }
            Call::Yes => {
                self.lock();
                self.done = true;
            }
            Call::Return => {
                self.events.push(RenameEvent::CursorShown(false));
                self.events.push(RenameEvent::ChoicesShown(false));
                self.events.push(RenameEvent::ContinueShown(false));
                self.events.push(RenameEvent::Text(0));
                fx.open(state::CLOSE, EFFECT, BG3);
                self.lock();
            }
        }
    }

    /// `RenameEffectsStep` : les fins des effets lèvent les verrous et enchaînent.
    fn effects(&mut self, fx: &mut BgEffects, sounds: &mut Vec<u8>) {
        if matches!(fx.state(BG1), 5 | 6) {
            self.unlock();
        }
        match fx.state(BG2) {
            state::CLOSED => {
                // Le clavier rangé : la question (ou le message) s'ouvre.
                self.unlock();
                fx.open(state::OPEN, EFFECT, BG3);
                self.lock();
                sounds.push(sounds::CONFIRM);
            }
            state::OPENED => {
                self.unlock();
                self.events.push(RenameEvent::CursorShown(true));
                self.events.push(RenameEvent::KeysShown(true));
                self.events.push(RenameEvent::Place);
                self.events.push(RenameEvent::Text(1));
            }
            _ => {}
        }
        match fx.state(BG3) {
            state::CLOSED => {
                // La question rangée : le clavier revient, curseur en haut à gauche.
                self.unlock();
                fx.scroll(EFFECT, BG1, (32, 0));
                self.lock();
                fx.open(state::OPEN, EFFECT, BG2);
                self.lock();
                self.zone = zone::GRID;
                self.cursor_reset();
                self.events.push(RenameEvent::Slide(true));
            }
            state::OPENED => {
                self.unlock();
                self.question_yes = true;
                self.zone = if self.validate() {
                    zone::QUESTION
                } else {
                    zone::MESSAGE
                };
                self.events.push(if self.zone == zone::QUESTION {
                    RenameEvent::ChoicesShown(true)
                } else {
                    RenameEvent::ContinueShown(true)
                });
                self.events
                    .push(RenameEvent::Text(if self.zone == zone::QUESTION {
                        2
                    } else {
                        3
                    }));
                self.events.push(RenameEvent::CursorShown(true));
                self.events.push(RenameEvent::Place);
            }
            _ => {}
        }
    }

    /// `RenameValidate` : le nom recopié ; vide ou seulement des espaces : faux (le message) ;
    /// sinon les mots interdits remplacés par des `_`, vrai (la question).
    fn validate(&mut self) -> bool {
        self.validated = self.typed.clone();
        if self.typed.is_empty() || self.typed.iter().all(|&b| b == b' ') {
            return false;
        }
        censor(&mut self.validated, &self.tables.banned);
        true
    }

    /// `RenameStateRun` : la zone du curseur.
    fn run_zone(&mut self, pad: &mut Pad, touch: Touch, repeat: &mut TouchRepeat, s: &mut Vec<u8>) {
        match self.zone {
            zone::GRID => {
                if self.touch_input(pad, touch, repeat, s) || self.start(pad, touch, s) {
                    return;
                }
                if !self.grid(pad, touch, s) {
                    self.tab_cycle(pad, touch, s);
                }
            }
            zone::TABS => {
                if self.touch_input(pad, touch, repeat, s) || self.start(pad, touch, s) {
                    return;
                }
                if !self.tabs(pad, touch, s) {
                    self.tab_cycle(pad, touch, s);
                }
            }
            zone::CONFIRM => {
                if self.touch_input(pad, touch, repeat, s) || self.tab_cycle(pad, touch, s) {
                    return;
                }
                if !self.confirm(false, pad, touch, s) {
                    self.start(pad, touch, s);
                }
            }
            zone::BACK => {
                if self.touch_input(pad, touch, repeat, s)
                    || self.start(pad, touch, s)
                    || self.tab_cycle(pad, touch, s)
                {
                    return;
                }
                self.back_button(false, pad, touch, s);
            }
            zone::BACKSPACE => {
                if self.touch_input(pad, touch, repeat, s) || self.start(pad, touch, s) {
                    return;
                }
                if !self.backspace_button(false, pad, touch, s) {
                    self.tab_cycle(pad, touch, s);
                }
            }
            zone::QUESTION => self.question(pad, touch, s),
            _ => self.message(pad, touch, s),
        }
    }

    /// `RenameTouchInput` : une touche, un onglet, *Confirm*, *Back*, *Backspace* ; vrai si
    /// le stylet a agi.
    fn touch_input(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        repeat: &mut TouchRepeat,
        s: &mut Vec<u8>,
    ) -> bool {
        if let Some(key) = self.touch_key(touch, repeat) {
            self.row = key / 12;
            self.col = key % 12;
            self.zone = zone::GRID;
            self.events.push(RenameEvent::Place);
            self.type_key(s);
            return true;
        }
        if let Some(tab) = self.touch_tab(touch) {
            let changed = self.set_tab(tab, s);
            self.col = [0, 2, 4][self.tab as usize];
            self.zone = zone::TABS;
            self.events.push(RenameEvent::Place);
            if changed {
                self.events.push(RenameEvent::Pulse);
            }
            return true;
        }
        let button = (-40, -10, 40, 10);
        if touch.pressed() && inside(touch, CONFIRM_AT, button) {
            self.confirm(true, pad, touch, s);
            self.zone = zone::CONFIRM;
            self.events.push(RenameEvent::Place);
            return true;
        }
        if touch.pressed() && inside(touch, BACK_AT, button) {
            self.back_button(true, pad, touch, s);
            self.zone = zone::BACK;
            self.events.push(RenameEvent::Place);
            return true;
        }
        // `0x0204A768` : *Backspace*, répété tenu (zone 6).
        if touch.down && inside(touch, BACKSPACE_AT, button) {
            if touch.pressed() || repeat.hit_by(HOLD_BACKSPACE) {
                if touch.pressed() {
                    repeat.start(HOLD_BACKSPACE);
                }
                self.backspace_button(true, pad, touch, s);
                self.zone = zone::BACKSPACE;
                self.events.push(RenameEvent::Place);
                return true;
            }
        } else {
            repeat.release_if(HOLD_BACKSPACE);
        }
        false
    }

    /// `RenameTouchKey` : la touche posée, ou tenue et répétée (zone 5).
    fn touch_key(&mut self, touch: Touch, repeat: &mut TouchRepeat) -> Option<i32> {
        if !touch.down {
            repeat.release_if(HOLD_KEY);
            return None;
        }
        for key in 0..60 {
            let at = (18 + 20 * (key % 12), 72 + 20 * (key / 12));
            if !inside(touch, at, (-8, -8, 8, 8)) {
                continue;
            }
            if touch.pressed() {
                repeat.start(HOLD_KEY);
                self.held_key = key;
                return Some(key);
            }
            if self.held_key == key {
                return repeat.hit_by(HOLD_KEY).then_some(key);
            }
            repeat.release_if(HOLD_KEY);
        }
        None
    }

    /// `RenameTouchTab` : un onglet posé (le courant ±24 × −12..12 ; un précédent −24..8, un
    /// suivant −8..24, −8..12).
    fn touch_tab(&self, touch: Touch) -> Option<i32> {
        if !touch.pressed() {
            return None;
        }
        TAB_ORDER[self.tab as usize].into_iter().find(|&t| {
            let rect = match t.cmp(&self.tab) {
                std::cmp::Ordering::Less => (-24, -8, 8, 12),
                std::cmp::Ordering::Greater => (-8, -8, 24, 12),
                std::cmp::Ordering::Equal => (-24, -12, 24, 12),
            };
            inside(touch, (32 + 32 * t, 44), rect)
        })
    }

    /// `RenameStartToConfirm`.
    fn start(&mut self, pad: &mut Pad, touch: Touch, s: &mut Vec<u8>) -> bool {
        if touch.down || pad.pressed & START == 0 {
            return false;
        }
        self.zone = zone::CONFIRM;
        self.events.push(RenameEvent::Place);
        self.confirm(true, pad, touch, s);
        true
    }

    /// `RenameTabCycle` : R l'onglet suivant, L le précédent (en boucle).
    fn tab_cycle(&mut self, pad: &Pad, touch: Touch, s: &mut Vec<u8>) -> bool {
        if touch.down {
            return false;
        }
        if pad.pressed & keys::R != 0 {
            self.set_tab((self.tab + 1) % 3, s);
            true
        } else if pad.pressed & keys::L != 0 {
            self.set_tab((self.tab + 2) % 3, s);
            true
        } else {
            false
        }
    }

    /// `RenameTabSet` ; vrai si l'onglet a changé.
    fn set_tab(&mut self, tab: i32, s: &mut Vec<u8>) -> bool {
        if tab == self.tab {
            return false;
        }
        s.push(sounds::MOVE);
        self.tab = tab;
        self.events.push(RenameEvent::Text(1));
        true
    }

    /// `RenameGridInput` ; vrai si quelque chose a agi.
    fn grid(&mut self, pad: &mut Pad, touch: Touch, s: &mut Vec<u8>) -> bool {
        if touch.down {
            return false;
        }
        let hit = |pad: &mut Pad, key: u16, (i, d): (u16, u16)| {
            pad.pressed & key != 0 || pad.repeat(key, i, d)
        };
        let moved = if hit(pad, keys::UP, GRID) {
            if self.row < 1 {
                self.zone = if (0..=6).contains(&self.col) {
                    zone::TABS
                } else {
                    zone::BACKSPACE
                };
            } else {
                self.row -= 1;
                self.skip_empty(0, -1);
            }
            true
        } else if hit(pad, keys::DOWN, GRID) {
            if self.row < 4 {
                self.row += 1;
                self.skip_empty(0, 1);
            } else {
                self.zone = if self.col < 7 {
                    zone::BACK
                } else {
                    zone::CONFIRM
                };
            }
            true
        } else if hit(pad, keys::LEFT, GRID) {
            self.col = if self.col < 1 { 11 } else { self.col - 1 };
            self.skip_empty(-1, 0);
            true
        } else if hit(pad, keys::RIGHT, GRID) {
            self.col = if self.col < 11 { self.col + 1 } else { 0 };
            self.skip_empty(1, 0);
            true
        } else {
            false
        };
        if moved {
            self.events.push(RenameEvent::Place);
            s.push(sounds::MOVE);
            return true;
        }
        if hit(pad, keys::A, MENU) {
            self.type_key(s);
            // Le nom plein sur un appui neuf : le curseur va sur *Confirm*.
            if self.typed.len() >= self.max_len && pad.pressed & keys::A != 0 {
                self.zone = zone::CONFIRM;
                self.events.push(RenameEvent::Place);
                s.push(sounds::MOVE);
            }
            return true;
        }
        if hit(pad, keys::B, MENU) {
            self.erase(keys::B, pad, s);
            return true;
        }
        false
    }

    /// `0x020F3230` : sur une touche vide, le curseur continue dans le même sens ; passé la
    /// ligne 4, il va sur *Back* (colonnes 0 à 6) ou *Confirm*. Les tables USA n'ont aucune
    /// touche vide : sans effet ici `[CRA][code lu]`.
    // (Une colonne qui sortirait de la grille arrête la recherche ; le jeu lirait la mémoire
    // suivante. Sans effet : aucune touche vide, test `content::the_name_keyboard_has_no_empty_key`.)
    fn skip_empty(&mut self, dx: i32, dy: i32) {
        while (0..12).contains(&self.col)
            && (0..5).contains(&self.row)
            && self.key(self.tab, self.row, self.col) == 0
        {
            self.col += dx;
            self.row += dy;
            if self.row >= 5 {
                self.row = 4;
                self.zone = if self.col < 7 {
                    zone::BACK
                } else {
                    zone::CONFIRM
                };
                break;
            }
        }
    }

    /// `RenameTypeKey` : la touche du curseur ; vide, refusée ; à la limite, elle remplace la
    /// dernière lettre.
    fn type_key(&mut self, s: &mut Vec<u8>) {
        let key = self.tables.keys[self.tab as usize][self.row as usize][self.col as usize];
        if key == 0 {
            s.push(sounds::REFUSED);
            return;
        }
        if self.typed.len() >= self.max_len {
            self.typed.pop();
        }
        self.typed.push(key);
        self.events.push(RenameEvent::Text(1));
        self.events.push(RenameEvent::Pulse);
        s.push(sounds::TYPE);
    }

    /// `RenameBackspace(touches)` : une lettre de moins ; sur un nom vide, si une des touches
    /// vient d'être pressée, le curseur va sur *Back*.
    fn erase(&mut self, keys_mask: u16, pad: &Pad, s: &mut Vec<u8>) -> bool {
        if self.typed.pop().is_some() {
            self.events.push(RenameEvent::Text(1));
            self.events.push(RenameEvent::ButtonPulse(2));
            s.push(sounds::ERASE);
            return true;
        }
        if pad.pressed & keys_mask != 0 {
            self.zone = zone::BACK;
            self.events.push(RenameEvent::Place);
            s.push(sounds::MOVE);
        }
        false
    }

    /// `RenameTabsInput` ; vrai si quelque chose a agi.
    fn tabs(&mut self, pad: &mut Pad, touch: Touch, s: &mut Vec<u8>) -> bool {
        if touch.down {
            return false;
        }
        let hit =
            |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, MENU.0, MENU.1);
        let moved = if hit(pad, keys::UP) {
            self.zone = if self.col < 7 {
                zone::BACK
            } else {
                zone::CONFIRM
            };
            true
        } else if hit(pad, keys::DOWN) {
            self.row = 0;
            self.zone = zone::GRID;
            true
        } else if hit(pad, keys::LEFT) {
            match self.col {
                0..=1 => {
                    self.col = 7;
                    self.zone = zone::BACKSPACE;
                }
                2..=3 => self.col = 0,
                _ => self.col = 2,
            }
            true
        } else if hit(pad, keys::RIGHT) {
            match self.col {
                0..=1 => self.col = 2,
                2..=3 => self.col = 4,
                _ => {
                    self.col = 7;
                    self.zone = zone::BACKSPACE;
                }
            }
            true
        } else {
            false
        };
        if moved {
            self.events.push(RenameEvent::Place);
            s.push(sounds::MOVE);
            return true;
        }
        if pad.pressed & keys::A != 0 {
            let tab = match self.col {
                0..=1 => 0,
                2..=3 => 1,
                _ => 2,
            };
            if self.set_tab(tab, s) {
                self.events.push(RenameEvent::Pulse);
            }
            return true;
        }
        if hit(pad, keys::B) {
            self.erase(keys::B, pad, s);
            return true;
        }
        false
    }

    /// `RenameConfirmInput(0x7C si forcé)` ; vrai si quelque chose a agi.
    fn confirm(&mut self, act: bool, pad: &mut Pad, touch: Touch, s: &mut Vec<u8>) -> bool {
        let mut act = act;
        if !act && !touch.down {
            let hit =
                |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, MENU.0, MENU.1);
            let moved = if hit(pad, keys::UP) {
                self.row = 4;
                self.zone = zone::GRID;
                true
            } else if hit(pad, keys::DOWN) {
                self.zone = if (0..=6).contains(&self.col) {
                    zone::TABS
                } else {
                    zone::BACKSPACE
                };
                true
            } else if hit(pad, keys::LEFT) || hit(pad, keys::RIGHT) {
                self.col = 3;
                self.zone = zone::BACK;
                true
            } else {
                false
            };
            if moved {
                self.events.push(RenameEvent::Place);
                s.push(sounds::MOVE);
                return true;
            }
            if pad.pressed & keys::A != 0 {
                act = true;
            } else if pad.pressed & keys::B != 0 {
                self.erase(keys::B, pad, s);
                return true;
            }
        }
        if act {
            self.schedule(Call::ConfirmAnim);
            self.events.push(RenameEvent::ButtonPulse(0));
            self.events.push(RenameEvent::Pulse);
            return true;
        }
        false
    }

    /// `RenameBackInput(0x7C si forcé)`.
    fn back_button(&mut self, act: bool, pad: &mut Pad, touch: Touch, s: &mut Vec<u8>) {
        let mut act = act;
        if !act && !touch.down {
            let hit =
                |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, MENU.0, MENU.1);
            let moved = if hit(pad, keys::UP) {
                self.row = 4;
                self.zone = zone::GRID;
                true
            } else if hit(pad, keys::DOWN) {
                self.zone = zone::TABS;
                true
            } else if hit(pad, keys::LEFT) || hit(pad, keys::RIGHT) {
                self.col = 8;
                self.zone = zone::CONFIRM;
                true
            } else {
                false
            };
            if moved {
                self.events.push(RenameEvent::Place);
                s.push(sounds::MOVE);
                return;
            }
            if pad.pressed & keys::A != 0 {
                act = true;
            } else if pad.pressed & keys::B != 0 {
                if !self.typed.is_empty() {
                    self.erase(keys::B, pad, s);
                    return;
                }
                act = true;
            }
        }
        if act {
            self.schedule(Call::BackEnd);
            self.events.push(RenameEvent::ButtonPulse(1));
            self.events.push(RenameEvent::Pulse);
            s.push(sounds::BACK);
        }
    }

    /// `RenameBackspaceInput(0x7C si forcé)` ; vrai si quelque chose a agi.
    fn backspace_button(
        &mut self,
        act: bool,
        pad: &mut Pad,
        touch: Touch,
        s: &mut Vec<u8>,
    ) -> bool {
        let mut act = act;
        if !act && !touch.down {
            let hit =
                |pad: &mut Pad, key: u16| pad.pressed & key != 0 || pad.repeat(key, MENU.0, MENU.1);
            let moved = if hit(pad, keys::UP) {
                self.zone = zone::CONFIRM;
                true
            } else if hit(pad, keys::DOWN) {
                self.row = 0;
                self.zone = zone::GRID;
                true
            } else if hit(pad, keys::LEFT) {
                self.col = 6;
                self.zone = zone::TABS;
                true
            } else if hit(pad, keys::RIGHT) {
                self.col = 0;
                self.zone = zone::TABS;
                true
            } else {
                false
            };
            if moved {
                self.events.push(RenameEvent::Place);
                s.push(sounds::MOVE);
                return true;
            }
            act = hit(pad, keys::A) || hit(pad, keys::B);
        }
        if act && self.erase(keys::A | keys::B, pad, s) {
            self.events.push(RenameEvent::Pulse);
        }
        act
    }

    /// `RenameStateQuestion` et `RenameQuestionInput`.
    fn question(&mut self, pad: &Pad, touch: Touch, s: &mut Vec<u8>) {
        let choice = (-24, -10, 24, 10);
        let code = if touch.pressed() && inside(touch, NO_AT, choice) {
            Some(false)
        } else if touch.pressed() && inside(touch, YES_AT, choice) {
            Some(true)
        } else {
            if pad.pressed & (keys::LEFT | keys::RIGHT) != 0 {
                self.question_yes = !self.question_yes;
                self.events.push(RenameEvent::Place);
                s.push(sounds::MOVE);
                return;
            }
            if pad.pressed & keys::B != 0 {
                Some(false)
            } else if pad.pressed & keys::A != 0 {
                Some(self.question_yes)
            } else {
                None
            }
        };
        match code {
            Some(true) => {
                self.schedule(Call::Yes);
                self.events.push(RenameEvent::ChoicePulse(1));
                self.events.push(RenameEvent::Pulse);
                s.push(sounds::OK);
            }
            Some(false) => {
                self.question_yes = false;
                self.events.push(RenameEvent::Place);
                self.schedule(Call::Return);
                self.events.push(RenameEvent::ChoicePulse(0));
                self.events.push(RenameEvent::Pulse);
                s.push(sounds::BACK);
            }
            None => {}
        }
    }

    /// `RenameStateMessage` et `RenameMessageInput` : *Continue* (A ou le bouton).
    fn message(&mut self, pad: &Pad, touch: Touch, s: &mut Vec<u8>) {
        let touched = touch.pressed() && inside(touch, CONTINUE_AT, (-28, -10, 28, 10));
        if touched || pad.pressed & keys::A != 0 {
            self.schedule(Call::Return);
            self.events.push(RenameEvent::ContinuePulse);
            self.events.push(RenameEvent::Pulse);
            s.push(sounds::OK);
        }
    }
}

/// `RenameCensor` : chaque mot interdit trouvé dans le nom mis en majuscules
/// (`RenameToUpper` : `a`–`z` et `0xE0`–`0xFD` sauf `0xF7`) y est remplacé par des `_`.
fn censor(name: &mut [u8], banned: &[Vec<u8>]) {
    let mut upper: Vec<u8> = name.iter().take(20).copied().collect();
    for b in upper.iter_mut() {
        if b.is_ascii_lowercase() || ((0xE0..0xFE).contains(b) && *b != 0xF7) {
            *b -= 0x20;
        }
    }
    let mut hit = false;
    for word in banned {
        hit |= censor_word(word, &mut upper);
    }
    if hit {
        for (b, u) in name.iter_mut().zip(&upper) {
            if *u == b'_' {
                *b = b'_';
            }
        }
    }
}

/// `RenameCensorWord(mot, nom)` : la recherche du jeu, telle quelle (20 pas au plus ; un
/// échec après un début de correspondance réexamine la lettre).
fn censor_word(word: &[u8], name: &mut [u8]) -> bool {
    let n = word.len();
    if n == 0 {
        return false;
    }
    let (mut matched, mut w, mut start, mut p, mut found) = (0, 0, 0, 0usize, false);
    let mut steps = 0;
    while steps < 20 && p < name.len() && name[p] != 0 {
        if w == n {
            if matched != 0 {
                p -= 1;
            }
            matched = 0;
            w = 0;
        }
        if word[w] == name[p] {
            if matched == 0 {
                start = p;
            }
            matched += 1;
            w += 1;
            if n <= matched {
                name[start..start + n].fill(b'_');
                found = true;
            }
        } else {
            let had = matched != 0;
            matched = 0;
            w = 0;
            if had {
                p -= 1;
            }
        }
        steps += 1;
        p += 1;
    }
    found
}

/// L'écran du nom du joueur, seul (`RenameScreenRun(1, nom)` : une partie neuve ou *Change
/// Name*, EXP-073) : un tour = une image (`FrameEnd(1)`). La luminosité des deux écrans part de
/// −16 ; elle monte d'un cran par tour, et à 0 le dernier verrou du clavier est levé ; *Back* (4,
/// un verrou) ou le nom accepté (5, recopié) la font redescendre d'un cran par tour jusqu'à −16,
/// où l'écran rend. `[CRA][code lu ; CONFIRMÉ EXP-073 c1]`
#[derive(Clone, Debug)]
pub struct NameEntry {
    pub screen: RenameScreen,
    pub fx: BgEffects,
    pub repeat: TouchRepeat,
    /// La luminosité des deux écrans (`SetBrightnessA`, `B` : visible au tour suivant).
    pub bright: i32,
    phase: u8,
    /// Ce que l'écran a rendu (4 ou 5), le nom recopié (5).
    pub result: Option<Outcome>,
    pub name: Vec<u8>,
}

/// Ce que rend un tour de [`NameEntry`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameTour {
    pub sounds: Vec<u8>,
    /// L'écran a fini (la luminosité revenue à −16) : `Some(nom)` validé, `None` abandonné.
    pub done: Option<Option<Vec<u8>>>,
}

impl NameEntry {
    /// `RenameScreenInit` en mode 1 avec le nom du joueur (`PlayerNameGet`).
    pub fn new(name: &[u8], tables: RenameTables) -> Self {
        let mut fx = BgEffects::default();
        let screen = RenameScreen::player(name, tables, &mut fx);
        Self {
            screen,
            fx,
            repeat: TouchRepeat::default(),
            bright: -16,
            phase: 0,
            result: None,
            name: Vec::new(),
        }
    }

    /// Un tour, `frames` images après le tour d'avant (`FramesSinceLastTick`, `0x020C85AC` ; au
    /// premier tour, depuis le dernier tour de l'écran d'avant : 6 dans le relevé, chargement
    /// compris) : `RenameScreenStep(1, …)` (qui met à jour lui-même la répétition du stylet tenu
    /// et avance les effets de fond d'autant, après l'appel différé), puis le fondu de
    /// `RenameScreenRun`, d'un cran par tour.
    pub fn tour(&mut self, pad: &mut Pad, touch: Touch, frames: i32) -> NameTour {
        let mut tour = NameTour::default();
        self.repeat.update(touch, frames);
        let outcome = self.screen.step(
            pad,
            touch,
            frames,
            &mut self.fx,
            &mut self.repeat,
            &mut tour.sounds,
        );
        match self.phase {
            0 => {
                self.bright += 1;
                if self.bright >= 0 {
                    self.bright = 0;
                    self.phase = 1;
                    self.screen.unlock();
                }
            }
            1 => match outcome {
                Outcome::Back => {
                    self.phase = 2;
                    self.screen.lock_now();
                    self.result = Some(Outcome::Back);
                }
                Outcome::Done => {
                    self.name = self.screen.validated.clone();
                    self.phase = 2;
                    self.result = Some(Outcome::Done);
                }
                Outcome::Running => {}
            },
            _ => {
                self.bright -= 1;
                if self.bright <= -16 {
                    self.bright = -16;
                    tour.done =
                        Some((self.result == Some(Outcome::Done)).then(|| self.name.clone()));
                }
            }
        }
        tour
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_banned_word_is_replaced_by_underscores_whatever_its_case() {
        let mut name = b"my damn robo".to_vec();
        censor(&mut name, &[b"DAMN".to_vec()]);
        assert_eq!(name, b"my ____ robo");
    }

    #[test]
    fn typing_at_the_limit_replaces_the_last_letter() {
        let mut fx = BgEffects::default();
        let mut tables = RenameTables::default();
        tables.keys[0][0][0] = b'A';
        let mut r = RenameScreen::garage(&[b'x'; 20], tables, &mut fx);
        let mut s = Vec::new();
        r.type_key(&mut s);
        assert_eq!(r.typed.len(), 20);
        assert_eq!(r.typed[19], b'A');
        assert_eq!(s, [sounds::TYPE]);
    }
}
