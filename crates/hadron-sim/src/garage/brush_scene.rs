//! Le concours de nettoyage (`BrushContestRun`, EXP-073 B4) : l'établi seul, sans Garage autour.
//!
//! Image : l'établi de *Polish Robo* posé dans une pièce vide, avec un variateur de lumière à
//! l'entrée et à la sortie. La lumière monte en 5 tours ; pendant ce temps l'établi est
//! « occupé » (il n'écoute pas le stylet). Quand l'établi demande la sortie, la lumière
//! redescend en 5 tours, et c'est seulement à la fin du noir que la scène se ferme.
//!
//! En vrai `[CRA][code lu ; CONFIRMÉ EXP-073 B4]` : `BrushSceneFadeStart(n)` copie la ligne `n`
//! de la table `0x020B19D0` (7 mots : écrire, bas, haut, durée, départ, but, rappel) dans le
//! `BrightLerp` de la scène (`+0x6A54`) ; le départ (`0xFFFF0000`, −16) n'y est **pas** recopié
//! comme valeur courante (seuls `0x7FFF` et `0x7FFFFFFF` le sont) : la luminosité écrite au
//! départ est l'ancienne valeur (0, le bloc vidé) ; puis `BrushBusyInc`. Chaque tour
//! (`BrushSceneUpdate`) : le pas du fondu (`BrightnessLerpStep` ; à sa fin `BrushBusyDec` et le
//! rappel), puis l'établi tant que l'état vaut 0 ou 1 ; quand il demande la sortie : le fondu
//! n° 1 (vers le noir, rappel `BrushSceneRequestExit`) et l'état 2. `BrushSceneCheckExit` ferme
//! la scène au tour où le rappel a posé la sortie, avant le dessin de ce tour.

use crate::Rand;
use crate::adventure::Pad;
use crate::garage::{Fade, Touch};

use super::polish::{Picker, Polish, Tour};

/// La durée des deux fondus de la table (`0x020B19D0`, mot 3), en tours.
const FADE_TOURS: i32 = 5;
/// Le noir (−16 en 20.12).
const BLACK: i32 = -0x10000;

/// La scène du concours.
#[derive(Clone)]
pub struct BrushScene {
    pub polish: Polish,
    /// Le fondu de la scène (`+0x6A54`).
    pub fade: Fade,
    /// L'état (`+0x8`) : 0 au travail, 2 après la demande de sortie.
    pub state: u8,
    /// La sortie posée par la fin du fondu vers le noir (`+0x4 = 0x10000000`).
    pub exit: bool,
}

impl BrushScene {
    /// `BrushScreenOpen` déjà fait (`polish`), puis `BrushSceneFadeStart(2)` : l'entrée depuis
    /// le noir.
    pub fn open(polish: Polish) -> Self {
        let mut scene = Self {
            polish,
            fade: Fade::default(),
            state: 0,
            exit: false,
        };
        scene.fade_start(BLACK, 0);
        scene
    }

    /// `BrushSceneFadeStart` : la valeur courante gardée (voir l'en-tête), l'établi occupé.
    fn fade_start(&mut self, start: i32, target: i32) {
        self.fade = Fade {
            active: true,
            value: self.fade.value,
            time: 0,
            duration: FADE_TOURS,
            start,
            target,
            end: None,
        };
        self.polish.busy_inc();
    }

    /// `BrushSceneUpdate` : un tour. Le fondu de sortie fini pose [`BrushScene::exit`] ; la
    /// scène se ferme alors sans dessiner ce tour (`BrushSceneCheckExit`).
    pub fn update(
        &mut self,
        pad: &Pad,
        touch: Touch,
        delta: (i32, i32),
        frames: i32,
        rand: &mut Rand,
    ) -> Tour {
        if self.fade.step() {
            self.polish.busy_dec();
            // Le rappel de la ligne 1 seulement (la ligne 2 n'en a pas).
            if self.state == 2 {
                self.exit = true;
            }
        }
        if self.state > 1 {
            return Tour::default();
        }
        let tour = self.polish.update(pad, touch, delta, frames, rand);
        if tour.exit {
            self.fade_start(0, BLACK);
            self.state = 2;
        }
        tour
    }

    /// Le dessin du tour (`BrushSceneDraw`) : celui de l'établi, mais le panneau du haut reste
    /// celui d'avant le rayon : un gros plan ouvert par le rayon ne le change qu'au tour suivant
    /// (au Garage, tout de suite) `[CRA][CONFIRMÉ EXP-073 B4 : captures du concours ; la cause
    /// de l'écart avec le Garage est INCONNUE]`.
    pub fn draw(&mut self, touch: Touch, rand: &mut Rand, picker: &mut dyn Picker) -> Vec<u8> {
        let panel = self.polish.zoomed();
        let sounds = self.polish.draw(touch, rand, picker);
        self.polish.panel_zoom = panel;
        sounds
    }

    /// La luminosité des deux écrans (−16 noir, 0 normale).
    pub fn brightness(&self) -> i32 {
        self.fade.brightness()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le fondu `BrightLerp` de 5 tours de −16 à 0 : −13, −10, −7, −4, 0, puis fini au 6e.
    #[test]
    fn the_entry_fade_takes_five_tours() {
        let mut fade = Fade {
            active: true,
            duration: FADE_TOURS,
            start: BLACK,
            ..Fade::default()
        };
        let mut seen = Vec::new();
        let mut over = false;
        while !over {
            over = fade.step();
            seen.push(fade.brightness());
        }
        assert_eq!(seen, [-13, -10, -7, -4, 0, 0]);
    }
}
