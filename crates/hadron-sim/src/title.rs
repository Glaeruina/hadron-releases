//! L'écran-titre et le menu principal (`TitleScreenRun`, EXP-068, partie c).
//!
//! Image : un guichet qui suit une fiche à cinq cases. 0 : l'écran sort du blanc (ou du noir) ;
//! 1 : « Touch to Start!! » attend A ou le stylet ; 2 : le menu principal (*Story*,
//! *Multiplayer*, *Nintendo WFC*, *Battle Data*, *Options*) ; 3 : le sous-menu d'*Options*
//! (*System*, *Change Name*, *Erase Data*) ; 4 : fini, le programme principal lance le choix.
//! Sans rien toucher, une horloge fait partir le titre vers une démo (10 s, ou 30 s dans les
//! menus).
//!
//! Fiche : `docs/re/systems/title-screen.md`.

use crate::adventure::Pad;
use crate::adventure::keys;
use crate::fade::{STEP_EIGHTH, ScreenFade};

/// Les cinq états de la scène (`+0x10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    FadeIn = 0,
    Press = 1,
    Menu = 2,
    SubMenu = 3,
    Done = 4,
}

/// Les choix du menu principal (`+4`) : *Story*, *Multiplayer*, *Nintendo WFC* en colonne,
/// *Battle Data* et *Options* côte à côte en bas.
pub mod choices {
    pub const STORY: i32 = 0;
    pub const BATTLE_DATA: i32 = 3;
    pub const OPTIONS: i32 = 4;
}

/// Les sons demandés (`SoundCommonSePlay(1, n)`) `[CRA][CONFIRMÉ EXP-068]`.
pub mod sounds {
    pub const MOVE: u8 = 9;
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    /// Une case grisée touchée au stylet, sans partie.
    pub const REFUSED: u8 = 0x45;
}

/// L'appui sur « appuie » : `SoundCuePlay(1, 4, 0x20)`.
pub const PRESS_CUE: (u8, u8, u8) = (1, 4, 0x20);

/// La répétition d'une flèche tenue dans les deux menus : `PadKeyRepeat(touche, 8, 0x14)`.
const REPEAT: (u16, u16) = (8, 0x14);

/// L'appel différé de la validation : 10 images (`TitleMenuDelayedCallArm`).
const CONFIRM_WAIT: i32 = 10;

/// Le compteur du bloc « appuie » : l'apparition des sprites du bas, puis le menu.
const PRESS_BLEND_AT: i32 = 0x11;
const PRESS_DONE_AT: i32 = 0x46;

/// Les places des cinq cases (table `0x02157A08`), en pixels.
pub const ENTRY_AT: [(i32, i32); 5] = [(128, 32), (128, 72), (128, 112), (68, 160), (188, 160)];
/// Les boutons tactiles du sous-menu : *Back* et *Confirm*.
const BACK_AT: (i32, i32) = (86, 166);
const OK_AT: (i32, i32) = (172, 166);

/// Le stylet tel que le jeu le lit (`TouchState`, `0x020C85CC`) : le relevé courant et si le
/// stylet était posé au relevé d'avant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touch {
    pub x: i32,
    pub y: i32,
    pub down: bool,
    pub was_down: bool,
}

impl Touch {
    /// `ReadTouchState` : vrai seulement au relevé où le stylet se pose.
    pub fn landed(self) -> bool {
        self.down && !self.was_down
    }

    /// `TouchPointInRectFx` : le point dans le rectangle `gauche ≤ x < droite`,
    /// `haut ≤ y < bas`, autour de `at` (demi-largeur `w`, demi-hauteur `h`).
    fn inside(self, at: (i32, i32), w: i32, h: i32) -> bool {
        (at.0 - w..at.0 + w).contains(&self.x) && (at.1 - h..at.1 + h).contains(&self.y)
    }
}

/// Le bloc « appuie » (`TitlePress`, `+0x4368`) : ce qui compte pour la logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    /// 0 en attente ; 1 à l'appui, puis +1 par tour (`+0`).
    pub counter: i32,
    /// Les cellules du bloc (le cube, « Touch to Start!! ») se dessinent (`+8`) : en attente
    /// de l'appui, jusqu'à la fin de l'apparition des sprites du bas.
    pub cells: bool,
    /// Le clignotement de « Touch to Start!! » (`+0xC`) et sa phase (`+0x10`, 20.12).
    pub pulse: bool,
    pub pulse_phase: i32,
    /// L'apparition en fondu des sprites du bas (`+0x14`) et son niveau, 0 à 16 (`+0x18`).
    pub blend: bool,
    pub blend_level: i32,
    /// L'éclair blanc après l'appui (`+0x1C`) et son niveau, 0 à 16 (`+0x20`).
    pub flash: bool,
    pub flash_level: i32,
    /// Les fondus de l'écran du haut (`+0x28`) et du bas (`+0x58`).
    pub fades: [ScreenFade; 2],
}

impl Press {
    /// `TitlePressInit(bloc, attente)` : `waiting` faux = menu direct (compteur à `0x45`).
    fn new(waiting: bool, white: bool) -> Self {
        let mut fades = [ScreenFade::new(0), ScreenFade::new(1)];
        for fade in &mut fades {
            fade.start(false, white, STEP_EIGHTH);
        }
        Self {
            counter: if waiting { 0 } else { PRESS_DONE_AT - 1 },
            cells: waiting,
            pulse: waiting,
            pulse_phase: 0,
            blend: false,
            blend_level: 0,
            flash: false,
            flash_level: 0,
            fades,
        }
    }

    /// `TitlePressStep` : rend vrai quand le bloc a fini (le compteur à `0x46`).
    fn step(&mut self, pad: &Pad, touch: Touch, tour: &mut Tour) -> bool {
        if self.counter != 0 {
            self.counter += 1;
        }
        // L'appui n'est pris qu'une fois l'entrée du fondu du bas finie.
        let bottom = &self.fades[1];
        if !bottom.active
            && !bottom.out
            && (pad.pressed & keys::A != 0 || touch.landed())
            && self.counter == 0
        {
            self.flash = true;
            self.pulse = false;
            self.counter = 1;
            tour.cue = Some(PRESS_CUE);
        }
        if self.counter == PRESS_BLEND_AT {
            self.blend = true;
        }
        let done = self.counter == PRESS_DONE_AT;
        // TitlePressFlashWhite, TitleSubObjBlendIn : deux niveaux qui montent de 0 à 16.
        // Chacun range sa demande de mélange du moteur B ; la dernière du tour l'emporte.
        if self.flash {
            tour.blend = Some(Blend::Brighten(self.flash_level));
            self.flash_level += 1;
            if self.flash_level > 16 {
                self.flash_level = 16;
                self.flash = false;
                tour.blend = Some(Blend::Brighten(0));
                // Les 128 premières couleurs de la palette des cellules passent au blanc.
                tour.flash_done = true;
            }
        }
        if self.blend {
            tour.blend = Some(Blend::Alpha(16 - self.blend_level, self.blend_level));
            self.blend_level += 1;
            if self.blend_level > 16 {
                self.blend_level = 16;
                self.blend = false;
                self.cells = false;
                tour.blend = Some(Blend::Alpha(16, 0));
            }
        }
        // TitlePressPalettePulse : la phase tourne de −6,0 à 4,0 ; quand elle est positive, les
        // 32 premières couleurs sont tirées vers le blanc de |phase − 2,0| (en 32ᵉ).
        if self.pulse {
            if self.pulse_phase > 0 {
                tour.pulse = Some((self.pulse_phase - 0x20000).abs() >> 12);
            }
            self.pulse_phase += 0x1000;
            if self.pulse_phase > 0x3FFFF {
                self.pulse_phase = -0x60000;
            }
        }
        for fade in &mut self.fades {
            fade.step();
        }
        done
    }
}

/// L'appel différé de la validation (`DelayedCall`, `+0x34`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DelayedCall {
    pub active: bool,
    pub wait: i32,
    /// La fonction rappelée est celle du retour (`TitleSubMenuBackCallback`).
    pub back: bool,
}

/// Ce qu'un tour a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// Les sons communs demandés, dans l'ordre.
    pub sounds: Vec<u8>,
    /// Le son de l'appui sur « appuie ».
    pub cue: Option<(u8, u8, u8)>,
    /// Le clignotement de ce tour : la part (sur 32) des couleurs d'origine des 32 premières
    /// couleurs de la palette des cellules, le reste tiré vers le blanc (`Rgb555Lerp32`).
    pub pulse: Option<i32>,
    /// L'éclair blanc a fini : les 128 premières couleurs de cette palette deviennent blanches.
    pub flash_done: bool,
    /// Le curseur et les surbrillances ont été replacés (`TitleMenuSelectionRefresh`) : un
    /// déplacement, ou une case touchée avant sa validation.
    pub refresh: bool,
    /// Une validation a lancé son effet ce tour.
    pub confirm: Option<Confirm>,
    /// La dernière demande de mélange du moteur B de ce tour (`SetBlendFadeB`, `SetBlendB`).
    pub blend: Option<Blend>,
    /// Le pas rend 1 : la boucle s'arrête après ce tour.
    pub done: bool,
}

/// Une demande de mélange du moteur B, recopiée dans les registres au retour de balayage
/// (`Flush2dShadows`) `[CRA][code lu ; CONFIRMÉ EXP-068]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    /// `SetBlendFadeB(0x10, n)` : les sprites éclaircis de n / 16 (`BLDCNT` `0x0090`, `BLDY`).
    Brighten(i32),
    /// `SetBlendB(0x10, 0xF, a, b)` : les sprites mélangés aux fonds, a / 16 contre b / 16
    /// (`BLDCNT` `0x0F50`, `BLDALPHA`).
    Alpha(i32, i32),
}

/// Ce qu'une validation fait pulser (`SpriteObjStartEffect(0x80000)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// Menu principal : le curseur et la surbrillance du choix.
    Menu,
    /// Sous-menu : le bouton *Confirm*, ou le bouton *Back*.
    Ok,
    Back,
}

/// Ce que l'écran reçoit en entrant (`TitleScreenRun`, `TitleScreenInit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// Le mode laissé par le programme principal (fiche `+0`) : 0 ou 1 l'attente de l'appui,
    /// 2 le menu, 3 le sous-menu.
    pub mode: i32,
    /// Les choix rangés dans la fiche (`+4`, `+8`, `+0xC`), repris en modes 2 et 3.
    pub record: [i32; 3],
    /// Une partie sauvée existe.
    pub has_save: bool,
    /// Les luminosités des deux écrans à l'entrée (`MASTER_BRIGHT`, −16 à 16).
    pub bright: [i8; 2],
    /// La luminosité sauvée vaut 16 : les fondus du bloc « appuie » partent du blanc.
    pub white: bool,
    /// Le compteur de tics à l'entrée.
    pub ticks: u64,
}

/// La scène (structure `TitleScreen` de l'atlas, `0x4D80` octets) : ce qui compte pour la
/// logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleScreen {
    pub choice: i32,
    pub sub_choice: i32,
    /// La case du bas retenue, 3 ou 4 (`+0xC`).
    pub last_choice: i32,
    pub state: State,
    pub has_save: bool,
    /// Un fondu de sortie en cours (`+0x1C`).
    pub exiting: bool,
    /// L'attente est dépassée : la sortie mène à une démo (`+0x20`).
    pub timed_out: bool,
    /// Le tic de la dernière touche (`+0x24`).
    pub last_input_tick: u64,
    /// Le sous-menu doit revenir au menu principal (`+0x2C`).
    pub back_requested: bool,
    pub delayed: DelayedCall,
    /// Les luminosités du haut (`+0x30`) et du bas (`+0x31`).
    pub bright: [i8; 2],
    /// Les entrées permises (`+0x44`) et le nombre d'actions en cours (`+0x48`).
    pub input_enabled: bool,
    pub busy: i32,
    /// Les choix rangés dans la fiche de sortie à la validation (`TitleMenuStoreChoice`).
    pub record: [i32; 3],
    pub press: Press,
    /// Amélioration PC (13.6) : le menu montré deux par deux (*Story*, puis *Multiplayer* et
    /// *Nintendo WFC*, puis *Battle Data* et *Options*) ; la croix y va au bouton qu'on voit de ce
    /// côté.
    pub pairs: bool,
}

/// `BrightnessStepTowardA` / `B` (pas 1, chaque tour) : rend vrai seulement si le niveau était
/// **déjà** à la cible ; sinon il s'en rapproche d'un cran.
fn toward(level: &mut i8, target: i8) -> bool {
    if *level == target {
        return true;
    }
    *level += if target < *level { -1 } else { 1 };
    false
}

impl TitleScreen {
    /// `TitleScreenInit`.
    pub fn new(start: Start) -> Self {
        // Sans partie, toujours l'apparition ; avec, le mode laissé par le programme principal.
        let state = if start.has_save { start.mode } else { 0 };
        // Les choix ne sont repris de la fiche que pour revenir dans un menu.
        let [choice, sub_choice, last_choice] = if state >= 2 {
            start.record
        } else {
            [0, 0, choices::BATTLE_DATA]
        };
        let mut screen = Self {
            choice,
            sub_choice,
            last_choice,
            state: match state {
                0 => State::FadeIn,
                1 => State::Press,
                2 => State::Menu,
                _ => State::SubMenu,
            },
            has_save: start.has_save,
            exiting: false,
            timed_out: false,
            last_input_tick: start.ticks,
            back_requested: false,
            delayed: DelayedCall::default(),
            bright: start.bright,
            input_enabled: false,
            busy: 0,
            record: start.record,
            press: Press::new(state < 2, start.white),
            pairs: false,
        };
        if state >= 2 {
            screen.busy_end();
        }
        screen
    }

    /// Le code rendu au programme principal (`TitleScreenResultCode`) : 5 la démo, 0 à 3 le
    /// choix, 6 à 8 le sous-choix d'*Options*.
    pub fn result(&self) -> i32 {
        if self.timed_out {
            5
        } else if self.choice == choices::OPTIONS {
            6 + self.sub_choice
        } else {
            self.choice
        }
    }

    /// Un tour (`TitleScreenStep`), avec la manette lue à la fin du tour d'avant (les
    /// répétitions la modifient), le stylet, les images écoulées depuis le tour d'avant
    /// (`FramesSinceLastTick`) et les deux lectures du compteur de tics que fait l'attente :
    /// `ticks[0]` celle d'une remise à zéro, `ticks[1]` celle de la comparaison.
    pub fn tour(&mut self, pad: &mut Pad, touch: Touch, frames: i32, ticks: [u64; 2]) -> Tour {
        let mut tour = Tour::default();
        // TitleMenuDelayedCallStep : l'attente perd les images écoulées ; à son terme, la
        // fonction rappelée demande la sortie (et le retour, pour B dans le sous-menu).
        if self.delayed.active {
            self.delayed.wait -= frames;
            if self.delayed.wait < 1 {
                self.exiting = true;
                self.back_requested |= self.delayed.back;
                self.delayed = DelayedCall::default();
                self.busy_end();
            }
        }
        let pressed_done = self.press.step(pad, touch, &mut tour);
        match self.state {
            State::FadeIn => {
                toward(&mut self.bright[0], 0);
                if toward(&mut self.bright[1], 0) {
                    self.state = State::Press;
                }
            }
            State::Press => {
                if !self.exiting {
                    if self.idle(pad, touch, ticks) {
                        self.exiting = true;
                    } else if pressed_done {
                        self.state = State::Menu;
                        self.busy_end();
                    }
                } else {
                    toward(&mut self.bright[0], -16);
                    if toward(&mut self.bright[1], -16) {
                        self.exiting = false;
                        self.state = State::Done;
                    }
                }
            }
            State::Menu => {
                if let Some(code) = self.menu_step(pad, touch, ticks, &mut tour) {
                    if code == choices::OPTIONS {
                        self.state = State::SubMenu;
                        self.sub_choice = 0;
                    } else {
                        self.state = State::Done;
                    }
                }
            }
            State::SubMenu => {
                if let Some(code) = self.sub_menu_step(pad, touch, ticks, &mut tour) {
                    self.state = if code == 9 { State::Menu } else { State::Done };
                }
            }
            State::Done => tour.done = true,
        }
        tour
    }

    /// `TitleMenuBusyBegin` : une action commence, les entrées sont coupées.
    fn busy_begin(&mut self) {
        self.busy += 1;
        self.input_enabled = false;
    }

    /// `TitleMenuBusyEnd` : une action finit ; à zéro (jamais au-dessous), les entrées reviennent.
    fn busy_end(&mut self) {
        self.busy -= 1;
        if self.busy <= 0 {
            self.busy = 0;
            self.input_enabled = true;
        }
    }

    /// `TitleMenuDelayedCallArm` : l'appel différé de 10 images, les entrées coupées.
    fn arm(&mut self, back: bool) {
        self.delayed = DelayedCall {
            active: true,
            wait: CONFIRM_WAIT,
            back,
        };
        self.busy_begin();
    }

    /// `TitleIdleTimeoutCheck` : une touche tenue ou le stylet posé remet l'horloge à zéro ;
    /// vrai (et l'attente dépassée) quand plus de 30 s (menus) ou 10 s (« appuie ») ont passé,
    /// en millisecondes entières : `tics × 64 / 33 514` `[CRA][CONFIRMÉ EXP-068]`.
    fn idle(&mut self, pad: &Pad, touch: Touch, ticks: [u64; 2]) -> bool {
        if pad.held & 0xFFF != 0 || touch.down {
            self.last_input_tick = ticks[0];
        }
        let limit = if matches!(self.state, State::Menu | State::SubMenu) {
            30_000
        } else {
            10_000
        };
        let ms = (ticks[1].wrapping_sub(self.last_input_tick) << 6) / 0x82EA;
        let over = ms > limit;
        if over {
            self.timed_out = true;
        }
        over
    }

    /// `TitleMainMenuStep` : rend le code de sortie quand le fondu de sortie est arrivé.
    fn menu_step(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        ticks: [u64; 2],
        tour: &mut Tour,
    ) -> Option<i32> {
        if self.exiting {
            // Vers *Options*, l'écran du haut reste allumé : seul le bas s'éteint.
            if self.choice != choices::OPTIONS || self.timed_out {
                toward(&mut self.bright[0], -16);
            }
            if toward(&mut self.bright[1], -16) {
                self.exiting = false;
                if self.timed_out {
                    return Some(5);
                }
                self.store();
                return Some(self.choice);
            }
            return None;
        }
        toward(&mut self.bright[0], 0);
        toward(&mut self.bright[1], 0);
        if self.input_enabled {
            // TitleMenuEntryTouchHit : la case touchée est choisie et validée aussitôt.
            if let Some(entry) = touched_entry(touch, 5) {
                if !self.has_save && entry > 0 {
                    tour.sounds.push(sounds::REFUSED);
                } else {
                    self.choice = entry;
                    tour.refresh = true;
                    self.confirm(false, tour);
                }
            } else {
                self.menu_keys(pad, touch, tour);
            }
            if self.idle(pad, touch, ticks) {
                self.exiting = true;
            }
        }
        None
    }

    /// `TitleMainMenuHandleInput` : la croix, puis A ; une seule touche par tour, rien si le
    /// stylet est posé, et sans partie seul A compte.
    fn menu_keys(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        if touch.down {
            return;
        }
        let pressed = pad.pressed;
        let (delay, step) = REPEAT;
        let c = self.choice;
        let moved = if self.pairs && pressed & keys::A == 0 {
            self.has_save && self.move_in_pairs(pad)
        } else if pressed & keys::UP != 0 {
            // L'appui fait le tour : de *Story* à la case du bas retenue.
            self.has_save
                && self.set_choice(match c {
                    0 => self.last_choice,
                    1 | 2 => c - 1,
                    _ => 2,
                })
        } else if pad.repeat(keys::UP, delay, step) {
            // Tenue, elle s'arrête en haut.
            self.has_save && c > 0 && self.set_choice(if c > 2 { 2 } else { c - 1 })
        } else if pressed & keys::DOWN != 0 {
            self.has_save
                && self.set_choice(match c {
                    0 | 1 => c + 1,
                    2 => self.last_choice,
                    _ => 0,
                })
        } else if pad.repeat(keys::DOWN, delay, step) {
            self.has_save && c < 3 && self.set_choice(if c == 2 { self.last_choice } else { c + 1 })
        } else if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            // Droite et gauche : seulement entre les deux cases du bas, qui sont retenues.
            if self.has_save && c > 2 {
                self.choice = 7 - c;
                self.last_choice = self.choice;
                true
            } else {
                false
            }
        } else {
            if pressed & keys::A != 0 {
                self.confirm(false, tour);
            }
            false
        };
        if moved {
            tour.sounds.push(sounds::MOVE);
            tour.refresh = true;
        }
    }

    /// La croix dans le menu montré deux par deux ([`Self::pairs`]) : haut et bas restent dans la
    /// colonne (celle de la case du bas retenue, depuis *Story*) et font le tour à l'appui ; gauche
    /// et droite passent à l'autre bouton de la rangée.
    fn move_in_pairs(&mut self, pad: &mut Pad) -> bool {
        let pressed = pad.pressed;
        let (delay, step) = REPEAT;
        let (c, low) = (self.choice, self.last_choice);
        let to = if pressed & keys::UP != 0 || pad.repeat(keys::UP, delay, step) {
            match c {
                0 if pressed & keys::UP != 0 => low,
                3.. => c - 2,
                _ => 0,
            }
        } else if pressed & keys::DOWN != 0 || pad.repeat(keys::DOWN, delay, step) {
            match c {
                0 => low - 2,
                1 | 2 => c + 2,
                _ if pressed & keys::DOWN != 0 => 0,
                _ => c,
            }
        } else if pressed & (keys::LEFT | keys::RIGHT) != 0 {
            match c {
                1 | 2 => 3 - c,
                3.. => 7 - c,
                _ => c,
            }
        } else {
            c
        };
        if to > 0 {
            self.last_choice = if to < 3 { to + 2 } else { to };
        }
        self.choice = to;
        to != c
    }

    /// Pose le choix ; vrai (il y a eu un déplacement, même vers la même case).
    fn set_choice(&mut self, choice: i32) -> bool {
        self.choice = choice;
        true
    }

    /// La validation (A, le stylet, *Confirm*) ou le retour (B, *Back*) : son, appel différé.
    fn confirm(&mut self, back: bool, tour: &mut Tour) {
        tour.sounds
            .push(if back { sounds::BACK } else { sounds::OK });
        tour.confirm = Some(match (self.state, back) {
            (State::SubMenu, true) => Confirm::Back,
            (State::SubMenu, false) => Confirm::Ok,
            _ => Confirm::Menu,
        });
        self.arm(back);
    }

    /// `TitleMenuStoreChoice` : les choix recopiés dans la fiche de sortie.
    fn store(&mut self) {
        self.record = [self.choice, self.sub_choice, self.last_choice];
    }

    /// `TitleSubMenuStep` : rend 9 (retour au menu), 5 (attente), ou 6 à 8 (le sous-choix).
    fn sub_menu_step(
        &mut self,
        pad: &mut Pad,
        touch: Touch,
        ticks: [u64; 2],
        tour: &mut Tour,
    ) -> Option<i32> {
        if self.exiting {
            // Le retour n'éteint que le bas ; quitter l'écran éteint aussi le haut.
            if !self.back_requested {
                toward(&mut self.bright[0], -16);
            }
            if toward(&mut self.bright[1], -16) {
                self.exiting = false;
                if self.timed_out {
                    return Some(5);
                }
                self.store();
                if self.back_requested {
                    self.back_requested = false;
                    return Some(9);
                }
                return Some(6 + self.sub_choice);
            }
            return None;
        }
        if self.input_enabled {
            // Les trois lignes, puis les deux boutons : chaque touché compte, dans cet ordre.
            let line = touched_entry(touch, 3);
            if let Some(line) = line {
                self.sub_choice = line;
                tour.refresh = true;
                self.confirm(false, tour);
            }
            let button = |at| touch.landed() && touch.inside(at, 28, 10);
            let back = button(BACK_AT);
            if back {
                self.confirm(true, tour);
            }
            let ok = button(OK_AT);
            if ok {
                self.confirm(false, tour);
            }
            if line.is_none() && !back && !ok {
                self.sub_menu_keys(pad, touch, tour);
            }
            if self.idle(pad, touch, ticks) {
                self.exiting = true;
            }
        }
        toward(&mut self.bright[0], 0);
        toward(&mut self.bright[1], 0);
        None
    }

    /// `TitleSubMenuHandleInput` : haut et bas (en boucle à l'appui, arrêtés au bord tenus),
    /// A valide, B revient ; rien si le stylet est posé.
    fn sub_menu_keys(&mut self, pad: &mut Pad, touch: Touch, tour: &mut Tour) {
        if touch.down {
            return;
        }
        let pressed = pad.pressed;
        let (delay, step) = REPEAT;
        let s = self.sub_choice;
        let moved = if pressed & keys::UP != 0 {
            self.sub_choice = (s + 2) % 3;
            true
        } else if pad.repeat(keys::UP, delay, step) {
            self.sub_choice = (s - 1).max(0);
            s > 0
        } else if pressed & keys::DOWN != 0 {
            self.sub_choice = (s + 1) % 3;
            true
        } else if pad.repeat(keys::DOWN, delay, step) {
            self.sub_choice = (s + 1).min(2);
            s < 2
        } else {
            if pressed & keys::A != 0 {
                self.confirm(false, tour);
            } else if pressed & keys::B != 0 {
                self.confirm(true, tour);
            }
            false
        };
        if moved {
            tour.sounds.push(sounds::MOVE);
            tour.refresh = true;
        }
    }
}

/// `TitleMenuEntryTouchHit` sur les `count` premières cases montrées : celle que le stylet
/// vient de toucher (la dernière trouvée), dans un rectangle de 176 × 32 px (les trois de la
/// colonne) ou 104 × 32 px (les deux du bas).
fn touched_entry(touch: Touch, count: usize) -> Option<i32> {
    if !touch.landed() {
        return None;
    }
    let mut hit = None;
    for (i, &at) in ENTRY_AT.iter().enumerate().take(count) {
        let half_width = if i < 3 { 88 } else { 52 };
        if touch.inside(at, half_width, 16) {
            hit = Some(i as i32);
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le menu deux par deux (13.6) : la croix suit ce qu'on voit, et A valide toujours. Témoin :
    /// l'ordre de la DS.
    #[test]
    fn the_cross_follows_the_pairs() {
        use keys::{DOWN, LEFT, RIGHT, UP};
        let walk = |pairs: bool| {
            let mut screen = start(true);
            screen.pairs = pairs;
            let mut pad = Pad::default();
            let mut seen = Vec::new();
            for key in [DOWN, RIGHT, DOWN, DOWN, DOWN, UP, UP, LEFT, UP] {
                for held in [key, 0] {
                    pad.read(held, 1);
                    screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
                }
                seen.push(screen.choice);
            }
            pad.read(keys::A, 1);
            let tour = screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
            assert_eq!(tour.confirm, Some(Confirm::Menu), "A valide");
            seen
        };
        assert_eq!(walk(true), [1, 2, 4, 0, 2, 0, 4, 3, 1]);
        assert_ne!(walk(false), walk(true));
    }

    /// Le menu principal ouvert, entrées permises.
    fn start(has_save: bool) -> TitleScreen {
        let mut screen = TitleScreen::new(Start {
            mode: 2,
            record: [0, 0, 3],
            has_save,
            bright: [0, 0],
            white: true,
            ticks: 0,
        });
        // Sans partie, le jeu passe d'abord par l'apparition et « appuie » : on saute au menu.
        screen.state = State::Menu;
        screen.busy_end();
        screen
    }

    fn press(screen: &mut TitleScreen, key: u16) -> Tour {
        let mut pad = Pad::default();
        pad.read(key, 1);
        let tour = screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
        pad.read(0, 1);
        tour
    }

    #[test]
    fn the_column_wraps_through_the_remembered_bottom_box() {
        let mut screen = start(true);
        let mut seen = Vec::new();
        for key in [
            keys::DOWN,
            keys::DOWN,
            keys::DOWN,
            keys::RIGHT,
            keys::DOWN,
            keys::UP,
        ] {
            press(&mut screen, key);
            seen.push(screen.choice);
        }
        assert_eq!(seen, [1, 2, 3, 4, 0, 4]);
    }

    #[test]
    fn without_a_save_only_a_counts() {
        let mut screen = start(false);
        assert!(press(&mut screen, keys::DOWN).sounds.is_empty());
        assert_eq!(press(&mut screen, keys::A).sounds, [sounds::OK]);
        assert!(!screen.input_enabled);
    }

    #[test]
    fn thirty_seconds_are_counted_in_whole_milliseconds() {
        let mut screen = start(true);
        let mut pad = Pad::default();
        // Un rien sous 30 s (29 999 ms entières) : pas encore ; 30 001 ms : la sortie.
        let exact = 30_000 * 0x82EA / 64;
        screen.tour(&mut pad, Touch::default(), 1, [0, exact]);
        assert!(!screen.timed_out);
        screen.tour(&mut pad, Touch::default(), 1, [0, exact + 600]);
        assert!(screen.timed_out && screen.exiting);
    }
    /// La touche qui coupe une démo, gardée tenue, n'est pas prise par « Touch to Start!! » :
    /// l'appui n'y compte qu'après le fondu d'entrée ; relâchée puis reprise, elle l'est.
    #[test]
    fn a_key_held_since_before_the_title_is_not_a_press() {
        let mut screen = TitleScreen::new(Start {
            mode: 0,
            record: [0, 0, 3],
            has_save: true,
            bright: [-16, -16],
            white: false,
            ticks: 0,
        });
        let mut pad = Pad::default();
        for _ in 0..200 {
            pad.read(keys::A, 1);
            screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
        }
        assert_eq!((screen.state, screen.press.counter), (State::Press, 0));
        pad.read(0, 1);
        screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
        pad.read(keys::A, 1);
        screen.tour(&mut pad, Touch::default(), 1, [0, 0]);
        assert_eq!(screen.press.counter, 1);
    }
}
