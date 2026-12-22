//! L'écran de l'arcade (`V`, `0x3A5C` octets : `ArcadeScreenOpen` et ses boucles), sa logique
//! `[CRA][code lu ; CONFIRMÉ EXP-073 : captures des relevés d'arcade]`.
//!
//! Image : un théâtre à deux scènes (les deux écrans). Le rideau de chacune se lève (un fondu
//! depuis le noir), ses cadres grandissent (un zoom), son bandeau descend (un défilement), et
//! derrière, un mur « ARCADE BATTLE » glisse sans fin. Pour sortir, on demande aux deux scènes de
//! se refermer ; la boucle s'arrête quand le rideau du moteur B est retombé.
//!
//! Les modes (`V + 0`) : 0 le choix du parcours, 1 la page *Score* de l'écran d'avant-combat,
//! 2 le panneau de score de fin d'un combat, 3 le classement de fin de parcours.

use crate::adventure::Pad;
use crate::arcade::{CourseSelect, QUESTION};
use crate::bg_effect::{BgEffects, state as fx};
use crate::fade::{STEP_EIGHTH, ScreenFade};

/// La vitesse du mur, en 20.12 par tour, sur les deux axes (`BgScrollFixed(…, 0x600, 0x600)`).
const WALL_SPEED: i32 = 0x600;
/// Les images que la console met à charger l'écran, comptées d'un coup par le premier tour
/// (`FramesSinceLastTick`) : les effets d'entrée, de 10 images, sont finis dès ce tour, seul le
/// fondu (un pas par tour) reste à voir `[CRA][CONFIRMÉ EXP-073 : captures, cadres ouverts à la
/// première image visible]`.
pub const LOAD_FRAMES: i32 = 12;
/// La durée des zooms des cadres et du défilement d'entrée du bandeau (`BgEffectOpen(…, 10, …)`).
const EFFECT_LENGTH: i32 = 10;
/// Les cadres : BG2 et BG3 (le masque `0xC`) ; le bandeau : BG1 (le masque 2).
const FRAMES_MASK: u32 = 0xC;
const BANNER_MASK: u32 = 2;
/// Le bandeau part 32 pixels plus haut.
const BANNER_AWAY: i32 = 32;

/// La partie commune de l'écran : les effets de fond et les fondus des deux moteurs (0 : le
/// moteur A, 1 : le moteur B), le mur, la demande de sortie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub mode: u8,
    pub fx: [BgEffects; 2],
    /// Les fondus (`V + 0xBC`, `V + 0xEC`).
    pub fades: [ScreenFade; 2],
    /// La place du mur de chaque moteur (20.12, la même sur les deux axes).
    pub wall: [i32; 2],
    /// La luminosité écrite pour chaque moteur (−16 le noir, 0 l'image) : le niveau du fondu
    /// avant son pas, et tout de suite le niveau final au pas qui le finit (`ScreenFadeStep`) : le
    /// cran −2 d'une entrée n'est jamais montré `[CRA][code lu ; CONFIRMÉ EXP-073 : captures]`.
    pub bright: [i32; 2],
    /// La demande de sortie (`V + 0x68`) : bit 0 le moteur A, bit 1 le moteur B, bit 2 sans
    /// fondu du moteur B, 8 : faite.
    pub request: u8,
}

impl Screen {
    /// `ArcadeScreenOpen` : les deux fondus partent du noir, le bandeau et les cadres du moteur B
    /// entrent ; ceux du moteur A aussi, sauf au classement (mode 3 : sa 3D).
    pub fn open(mode: u8) -> Self {
        let mut fades = [ScreenFade::new(0), ScreenFade::new(1)];
        for fade in &mut fades {
            fade.start(false, false, STEP_EIGHTH);
        }
        let mut effects = [BgEffects::default(); 2];
        effects[1].scroll(EFFECT_LENGTH, BANNER_MASK, (BANNER_AWAY, 0));
        effects[1].open(fx::OPEN, EFFECT_LENGTH, FRAMES_MASK);
        if mode != 3 {
            effects[0].scroll(EFFECT_LENGTH, BANNER_MASK, (BANNER_AWAY, 0));
            effects[0].open(fx::OPEN, EFFECT_LENGTH, FRAMES_MASK);
        }
        Self {
            mode,
            fx: effects,
            fades,
            wall: [0; 2],
            bright: [-16; 2],
            request: 0,
        }
    }

    /// `ArcadeScreenEffectsStart` : une demande de sortie neuve lance les fondus vers le noir,
    /// referme les cadres et renvoie le bandeau du moteur A (en 5 images).
    // Le mode 2 (le panneau de fin, ses fenêtres) : `crate::arcade_panel`.
    pub fn effects_start(&mut self) {
        let request = self.request;
        if request == 0 || request & 8 != 0 {
            return;
        }
        if request & 1 != 0 {
            self.fades[0].start(true, false, STEP_EIGHTH);
            if self.mode != 3 {
                self.fx[0].open(fx::CLOSE, EFFECT_LENGTH, FRAMES_MASK);
                self.fx[0].scroll(5, BANNER_MASK, (0, BANNER_AWAY));
            }
        }
        if request & 2 != 0 {
            if request & 4 == 0 {
                self.fades[1].start(true, false, STEP_EIGHTH);
            }
            self.fx[1].open(fx::CLOSE, EFFECT_LENGTH, FRAMES_MASK);
        }
        self.request = 8;
    }

    /// `BgEffectStepBoth` : les effets avancent de `frames` images, le mur d'un cran.
    pub fn step_effects(&mut self, frames: i32) {
        for (effects, wall) in self.fx.iter_mut().zip(&mut self.wall) {
            effects.step(frames);
            *wall += WALL_SPEED;
        }
    }

    /// `ArcadeScreenFrameUpdate`, son début : un pas des deux fondus.
    pub fn step_fades(&mut self) {
        for (fade, bright) in self.fades.iter_mut().zip(&mut self.bright) {
            if fade.delay == 0 && fade.active {
                *bright = fade.brightness();
            }
            if fade.step() {
                *bright = fade.brightness();
            }
        }
    }

    /// La fin de la boucle : le fondu du moteur B au repos après une sortie (`V + 0xF0` nul,
    /// `V + 0xF4` = 1).
    pub fn over(&self) -> bool {
        !self.fades[1].active && self.fades[1].out
    }

    /// Le moteur B au repos ou ses cadres fermés (`ArcadeScreenLowerBgIdle`) : la garde du
    /// dessin de ses cellules.
    pub fn lower_idle(&self) -> bool {
        matches!(self.fx[1].state(4), fx::OFF | fx::CLOSED)
    }

    /// De même pour le moteur A (`ArcadeScreenUpperCells`).
    pub fn upper_idle(&self) -> bool {
        matches!(self.fx[0].state(4), fx::OFF | fx::CLOSED)
    }
}

/// L'écran du choix du parcours (`ArcadeCourseSelectRun`, mode 0) : la liste sur le moteur B,
/// la fiche des trophées du parcours visé sur le moteur A.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectScreen {
    pub base: Screen,
    pub select: CourseSelect,
    /// Ce que le tour demande au dessin : les cartes de BG2 et BG3 du moteur B à changer (vrai :
    /// la boîte de la question, faux : la liste), le mélange à régler de même, les textes à
    /// écrire, ceux à effacer (moteur A, moteur B ; après l'écriture).
    pub swap: Option<bool>,
    pub blend: Option<bool>,
    pub write_text: bool,
    pub clear_text: [bool; 2],
}

impl SelectScreen {
    /// L'écran ouvert sur `count` parcours.
    pub fn new(count: usize) -> Self {
        Self {
            base: Screen::open(0),
            select: CourseSelect::new(count),
            swap: None,
            blend: None,
            write_text: false,
            clear_text: [false; 2],
        }
    }

    /// Un tour de la boucle, de `frames` images ; rend vrai au dernier (l'écran se ferme après).
    pub fn tour(&mut self, pad: &mut Pad, frames: i32) -> bool {
        let last = self.base.over();
        // `ArcadeCourseSelectInput`.
        let busy = self.base.fx[1].state(4) != fx::OFF || self.base.fades[1].active;
        let (moving, leaving) = (self.select.box_moving, self.select.leaving);
        self.select.step(pad, busy);
        if self.select.box_moving && !moving {
            // `BgEffectOpen(1, 7, 10, 0xC, 1)` : les cadres se ferment puis se rouvrent.
            self.base.fx[1].open(fx::CLOSE, EFFECT_LENGTH, FRAMES_MASK);
            for plane in &mut self.base.fx[1].planes[2..] {
                plane.again = true;
            }
        } else if self.select.leaving && !leaving {
            self.base.request = 3;
        }
        self.base.effects_start();
        // `ArcadeScreenTransitionStep` : cadres fermés, la boîte ou la liste est posée.
        let state = self.base.fx[1].state(4);
        let question = self.select.state == QUESTION;
        self.swap = None;
        if self.select.box_moving && matches!(state, 9 | fx::CLOSED) {
            self.swap = Some(question);
            self.select.redraw = true;
            self.select.box_moving = false;
        }
        self.blend = matches!(state, fx::CLOSED | fx::OPEN).then_some(question);
        self.base.step_effects(frames);
        // `ArcadeScreenTextRefresh`.
        let state = self.base.fx[1].state(4);
        self.write_text = matches!(state, fx::OPENED | fx::OFF) && self.select.redraw;
        if self.write_text {
            self.select.redraw = false;
        }
        self.clear_text = [
            (7..=9).contains(&self.base.fx[0].state(4)),
            (7..=9).contains(&state),
        ];
        self.base.step_fades();
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adventure::keys::{A, B};

    /// Les tours joués jusqu'à la fin, avec les touches `keys` (tour, touches tenues).
    fn run(keys: &[(usize, u16)]) -> (SelectScreen, usize) {
        let mut screen = SelectScreen::new(1);
        let mut pad = Pad::default();
        for tour in 0..400 {
            let held = keys.iter().find(|k| k.0 == tour).map_or(0, |k| k.1);
            pad.read(held, 1);
            if screen.tour(&mut pad, 1) {
                return (screen, tour);
            }
        }
        panic!("l'écran ne se ferme pas");
    }

    #[test]
    fn b_on_the_list_leaves_without_a_course() {
        let (screen, tours) = run(&[(30, B)]);
        assert!(!screen.select.confirmed);
        // Le fondu de sortie : 8 pas, vu fini au tour suivant.
        assert_eq!(tours, 39);
    }

    #[test]
    fn a_then_yes_confirms_the_course() {
        // A ouvre la question (les cadres se ferment et se rouvrent : 22 tours), A sur Yes.
        let (screen, _) = run(&[(30, A), (60, A)]);
        assert!(screen.select.confirmed);
    }

    #[test]
    fn the_pad_is_not_read_while_the_frames_open() {
        let (screen, _) = run(&[(3, A), (30, B)]);
        assert!(!screen.select.confirmed);
        assert_eq!(screen.select.state, crate::arcade::LIST);
    }
}
