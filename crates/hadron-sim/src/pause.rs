//! Le menu de pause du combat (EXP-064).
//!
//! Image : Start pose un tableau noir sur l'écran du haut. Le tableau s'ouvre en grandissant
//! depuis le centre (un « effet de fond »), puis on y écrit les lignes ; on choisit avec la
//! croix et A ; le tableau se referme en rapetissant, et le combat reprend. Pendant ce temps,
//! les Robos sont figés, mais l'esprit de l'adversaire pense toujours (`Training::tick`).
//!
//! En vrai `[CRA][code lu ; CONFIRMÉ EXP-064]` :
//! - le HUD range le menu en `H + 0x368` (mise en page), `+ 0x36C` (mise en page gardée),
//!   `+ 0x370` (ouvert), `+ 0x374` (choix), `+ 0x594` (nombre de lignes) ;
//! - `HudPauseMenuToggle` (`0x020FEC20`) ouvre, ferme ou change de page en lançant l'effet de
//!   fond du plan 3 de l'écran du haut (`BgEffectOpen`, `0x0203B9E4`) ;
//! - `HudPauseMenuStep` (`0x020FEA70`), à chaque tour de pause, attend la fin de l'effet,
//!   écrit la page, puis lit la liste (`ListMenuUpdateWithKeys`, `0x0209A08C`) ;
//! - l'effet avance de 2 à la fin de chaque tour (`HudDraw` → `BgEffectStepBoth(2)`).

use crate::input::{Buttons, Pad};
use crate::sound::{SoundRequest, StageSound};

/// Les lignes de chaque mise en page (table `0x02109BE8`, 8 × 4 ; −1 = pas de ligne). Une
/// ligne est le numéro de son texte : 0 Continue, 1 Quit, 2 View Objective?, 3 Back to
/// Customization, 4 Back to Stage Selection, 6 Yes, 7 No (`msg_system`, `0x135` à `0x13C`).
const LINES: [[i8; 4]; 8] = [
    [0, 1, -1, -1],
    [0, 1, -1, -1],
    [0, 2, 1, -1],
    [0, 3, 4, 1],
    [0, -1, -1, -1],
    [0, 1, -1, -1],
    [6, 7, -1, -1],
    [0, 0, 0, 0],
];

/// La mise en page des combats du vrai jeu (mode 1, `stage001` : Continue, Quit).
pub const LAYOUT_FIGHT: u8 = 0;
/// La mise en page de l'entraînement du garage (mode 2) : pas de menu, Start fait quitter.
pub const LAYOUT_TRAINING: u8 = 5;
/// La page de confirmation « Quit battle? » (Yes, No).
pub const LAYOUT_CONFIRM: u8 = 6;
/// La page de l'objectif (texte seul, B pour fermer).
pub const LAYOUT_OBJECTIVE: u8 = 7;

/// La mise en page du mode du match (`HudSetLayoutFromMode`, `0x020FE61C`) `[CRA][code lu ;
/// CONFIRMÉ EXP-064 : modes 1 et 2 ; EXP-073 : mode 4, la mission]` : 0 pour l'histoire et le
/// combat libre, 5 pour l'entraînement du garage, 1 pour le mode 3, **2 pour une mission**
/// (Continue, View Objective?, Quit), 4 (Continue seul) pour le rêve et les modes 12 et 13, 3
/// pour le mode 7.
pub fn layout_of_mode(mode: u8) -> u8 {
    match mode {
        2 => LAYOUT_TRAINING,
        3 => 1,
        4 => 2,
        6 | 12 | 13 => 4,
        7 => 3,
        _ => LAYOUT_FIGHT,
    }
}

/// Le choix « annulé » de la liste (B).
const CANCELLED: u16 = 0xFFFF;

/// Durée de l'effet (`BgEffectOpen(…, 5, …)`) et son pas par tour (`BgEffectStepBoth(2)`).
const EFFECT_LENGTH: i32 = 5;
const EFFECT_STEP: i32 = 2;
/// Tours de répétition de la croix avant qu'elle se répète (`0x12`), puis tous les 3 tours.
const REPEAT_DELAY: i32 = 0x12;
const REPEAT_EVERY: i32 = 3;

/// L'effet de fond du tableau (`g_bgEffect`, plan 3 de l'écran du haut, `0x38` octets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    /// `+ 0x04` : 0 éteint, 7 se ferme, 8 s'ouvre, 9 fermé (va se rouvrir), 10 fermé,
    /// 11 ouvert.
    pub state: u8,
    /// `+ 0x08` : 0 (fermé) à 5 (ouvert) ; la taille du tableau en dépend.
    pub counter: i32,
    /// `+ 0x10` = 2 : une fois fermé, l'effet se rouvre (le changement de page).
    pub reopen: bool,
}

pub const EFFECT_CLOSING: u8 = 7;
pub const EFFECT_OPENING: u8 = 8;
const EFFECT_REOPEN: u8 = 9;
const EFFECT_CLOSED: u8 = 10;
const EFFECT_OPENED: u8 = 11;

impl Effect {
    /// `BgEffectOpen` : un effet qui s'ouvre (8) part de 0, un effet qui se ferme (7) de 5.
    fn start(state: u8, reopen: bool) -> Self {
        let counter = if state == EFFECT_CLOSING {
            EFFECT_LENGTH
        } else {
            0
        };
        Self {
            state,
            counter,
            reopen,
        }
    }

    /// Un tour de `BgEffectStep` (`0x0203B03C`) : un effet fini (10, 11) s'éteint ; sinon le
    /// compteur avance de 2 vers sa borne.
    fn step(&mut self) {
        if matches!(self.state, EFFECT_CLOSED | EFFECT_OPENED) {
            *self = Self::default();
            return;
        }
        match self.state {
            EFFECT_CLOSING => {
                self.counter -= EFFECT_STEP;
                if self.counter < 1 {
                    self.counter = 0;
                    self.state = if self.reopen {
                        EFFECT_REOPEN
                    } else {
                        EFFECT_CLOSED
                    };
                }
            }
            EFFECT_OPENING => {
                self.counter += EFFECT_STEP;
                if self.counter >= EFFECT_LENGTH {
                    self.counter = EFFECT_LENGTH;
                    self.state = EFFECT_OPENED;
                }
            }
            EFFECT_REOPEN if self.reopen => {
                self.counter = 0;
                self.state = EFFECT_OPENING;
            }
            _ => {}
        }
    }
}

/// Ce que demande [`PauseMenu::toggle`] (`r1` de `HudPauseMenuToggle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toggle {
    Open,
    Close,
    /// Fermer puis rouvrir sur une autre page.
    Page,
}

/// Le menu de pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PauseMenu {
    /// `H + 0x368` : la mise en page (ligne de [`LINES`]).
    pub layout: u8,
    /// `H + 0x36C` : la mise en page gardée pendant une page (8 au retour).
    pub saved_layout: u8,
    /// `H + 0x370` : le tableau est ouvert (ou va l'être).
    pub open: bool,
    /// `H + 0x374` : le choix.
    pub choice: u16,
    /// `H + 0x594` : le nombre de lignes de la page écrite.
    pub rows: usize,
    /// La ligne sous le curseur (`liste + 0x980`).
    pub cursor: usize,
    /// Tours de croix tenue (`liste + 0x994`).
    repeat: i32,
    pub effect: Effect,
}

impl PauseMenu {
    pub fn new(layout: u8) -> Self {
        Self {
            layout,
            saved_layout: 0,
            open: false,
            choice: 0,
            rows: 0,
            cursor: 0,
            repeat: 0,
            effect: Effect::default(),
        }
    }

    /// Les textes des lignes de la page (numéros de [`LINES`]).
    pub fn lines(&self) -> impl Iterator<Item = u8> + '_ {
        LINES[usize::from(self.layout)]
            .iter()
            .take(self.rows)
            .map(|&l| l as u8)
    }

    /// Start pendant le combat (`CombatCheckPauseStart`) : ouvre le tableau.
    pub fn open(&mut self, sounds: &mut Vec<SoundRequest>) {
        self.toggle(Toggle::Open, sounds);
    }

    /// `HudPauseMenuToggle` : rien tant qu'un effet tourne, ni pour une demande qui ne
    /// change rien. L'entraînement (mise en page 5) n'a pas de tableau : la validation seule.
    fn toggle(&mut self, toggle: Toggle, sounds: &mut Vec<SoundRequest>) {
        if self.layout == LAYOUT_TRAINING {
            sounds.push(SoundRequest::Stage(StageSound::Decide));
            return;
        }
        let wanted = match toggle {
            Toggle::Open => !self.open,
            Toggle::Close | Toggle::Page => self.open,
        };
        if self.effect.state != 0 || !wanted {
            return;
        }
        let (state, reopen) = if toggle == Toggle::Open {
            self.open = true;
            self.choice = 0;
            sounds.push(SoundRequest::Stage(StageSound::Pose));
            (EFFECT_OPENING, false)
        } else {
            self.open = toggle == Toggle::Page;
            (EFFECT_CLOSING, toggle == Toggle::Page)
        };
        self.effect = Effect::start(state, reopen);
    }

    /// Un tour de pause (`HudPauseMenuStep`, avec les touches tenues et tout juste appuyées)
    /// : `Some(choix)` quand le tableau est refermé (0 Continue, 1 Quit), `None` tant qu'il
    /// est ouvert. À l'entraînement : `Some(1)` aussitôt.
    pub fn step(&mut self, pad: Pad, sounds: &mut Vec<SoundRequest>) -> Option<u16> {
        if self.layout == LAYOUT_TRAINING {
            return Some(1);
        }
        let state = self.effect.state;
        if !self.open {
            return (state == 0).then_some(self.choice);
        }
        match state {
            // Ouvert : la page s'écrit (`HudPauseMenuBuild`, 0x020FE718), curseur en haut.
            EFFECT_OPENED => {
                // (La page de l'objectif n'a pas de liste : `HudPauseMenuBuild` rend 0.)
                self.rows = if self.layout == LAYOUT_OBJECTIVE {
                    0
                } else {
                    LINES[usize::from(self.layout)]
                        .iter()
                        .take_while(|&&l| l != -1)
                        .count()
                };
                self.cursor = 0;
                return None;
            }
            // Fermé pour changer de page : la confirmation (ou l'objectif), ou le retour.
            EFFECT_REOPEN => {
                if matches!(self.layout, LAYOUT_CONFIRM | LAYOUT_OBJECTIVE) {
                    self.layout = self.saved_layout;
                    self.saved_layout = 8;
                } else {
                    self.saved_layout = self.layout;
                    self.layout = if self.choice == 2 {
                        LAYOUT_OBJECTIVE
                    } else {
                        LAYOUT_CONFIRM
                    };
                }
                return None;
            }
            0 => {}
            _ => return None,
        }
        if self.layout == LAYOUT_OBJECTIVE {
            if pad.pressed.contains(Buttons::B) {
                self.choice = 7;
                self.toggle(Toggle::Page, sounds);
            }
            return None;
        }
        let picked = self.list_step(pad, sounds)?;
        self.choice = picked;
        let toggle = match picked {
            1 | 2 | 7 => Toggle::Page,
            6 => {
                self.choice = 1;
                Toggle::Close
            }
            CANCELLED if matches!(self.layout, LAYOUT_CONFIRM | LAYOUT_OBJECTIVE) => {
                self.choice = 7;
                Toggle::Page
            }
            CANCELLED => {
                self.choice = 0;
                Toggle::Close
            }
            _ => Toggle::Close,
        };
        self.toggle(toggle, sounds);
        None
    }

    /// `ListMenuUpdateWithKeys` : la croix tenue bouge le curseur au premier tour, puis au
    /// 19ᵉ et tous les 3 tours ; la liste fait le tour seulement avant la répétition ; A rend
    /// la ligne, B l'annulation.
    fn list_step(&mut self, pad: Pad, sounds: &mut Vec<SoundRequest>) -> Option<u16> {
        let held = pad.held;
        let vertical = Buttons::UP | Buttons::DOWN;
        let mut tick = false;
        if held.bits() & vertical.bits() == 0 {
            self.repeat = 0;
        } else {
            let r = self.repeat;
            tick = r == 0 || (r >= REPEAT_DELAY && (r - REPEAT_DELAY) % REPEAT_EVERY == 0);
            self.repeat += 1;
        }
        let rows = self.rows;
        let wrap = self.repeat < REPEAT_DELAY;
        if tick && held.contains(Buttons::UP) {
            let moved = if self.cursor >= 1 {
                self.cursor -= 1;
                true
            } else if wrap {
                self.cursor = rows - 1;
                true
            } else {
                false
            };
            if moved && rows > 1 {
                sounds.push(SoundRequest::Stage(StageSound::CursorMove));
            }
        }
        if tick && held.contains(Buttons::DOWN) {
            let moved = if self.cursor + 1 < rows {
                self.cursor += 1;
                true
            } else if wrap {
                self.cursor = 0;
                true
            } else {
                false
            };
            if moved && rows > 1 {
                sounds.push(SoundRequest::Stage(StageSound::CursorMove));
            }
        }
        if pad.pressed.contains(Buttons::A) {
            sounds.push(SoundRequest::Stage(StageSound::Decide));
            return Some(LINES[usize::from(self.layout)][self.cursor] as u16);
        }
        if pad.pressed.contains(Buttons::B) {
            sounds.push(SoundRequest::Stage(StageSound::Cancel));
            return Some(CANCELLED);
        }
        None
    }

    /// La fin d'un tour (`HudDraw`) : l'effet avance.
    pub fn end_tick(&mut self) {
        self.effect.step();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(held: Buttons, pressed: Buttons) -> Pad {
        Pad {
            held,
            pressed,
            ..Pad::default()
        }
    }

    /// Un tour : le pas du menu puis la fin du tour.
    fn turn(menu: &mut PauseMenu, p: Pad) -> Option<u16> {
        let out = menu.step(p, &mut Vec::new());
        menu.end_tick();
        out
    }

    #[test]
    fn opens_in_three_turns_then_writes_and_reads() {
        let mut m = PauseMenu::new(LAYOUT_FIGHT);
        m.open(&mut Vec::new());
        m.end_tick();
        // Ouverture : 2, 4, puis 5 (ouvert) ; la page s'écrit au tour suivant.
        assert_eq!(turn(&mut m, Pad::default()), None);
        assert_eq!((m.effect.state, m.effect.counter), (EFFECT_OPENING, 4));
        turn(&mut m, Pad::default());
        assert_eq!(m.effect.state, EFFECT_OPENED);
        turn(&mut m, Pad::default());
        assert_eq!((m.rows, m.effect.state), (2, 0));
        // Bas : Quit ; A : la confirmation.
        turn(&mut m, pad(Buttons::DOWN, Buttons::DOWN));
        assert_eq!(m.cursor, 1);
        turn(&mut m, pad(Buttons::NONE, Buttons::A));
        while m.layout != LAYOUT_CONFIRM {
            turn(&mut m, Pad::default());
        }
        while m.rows != 2 || m.effect.state != 0 {
            turn(&mut m, Pad::default());
        }
        assert_eq!(m.lines().collect::<Vec<_>>(), [6, 7]);
        // Yes : le tableau se ferme, puis le choix « Quit » sort.
        turn(&mut m, pad(Buttons::NONE, Buttons::A));
        let mut out = None;
        for _ in 0..10 {
            out = out.or(turn(&mut m, Pad::default()));
        }
        assert_eq!(out, Some(1));
    }

    #[test]
    fn held_cross_repeats_without_wrapping() {
        let mut m = PauseMenu::new(LAYOUT_FIGHT);
        m.rows = 2;
        // Bas tenu : 0 → 1 au premier tour, puis plus de tour de liste pendant la répétition.
        let mut moves = Vec::new();
        for _ in 0..30 {
            let mut s = Vec::new();
            m.list_step(pad(Buttons::DOWN, Buttons::NONE), &mut s);
            moves.push(m.cursor);
        }
        assert_eq!(moves[0], 1);
        assert!(moves.iter().all(|&c| c == 1));
    }
}
