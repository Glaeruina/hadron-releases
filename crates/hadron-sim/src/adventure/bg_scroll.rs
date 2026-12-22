//! La secousse de la fenêtre des répliques : le trajet de défilement n° 0 du directeur
//! (`BgScrollPath`, `D + 0x9E0` ; `BgScrollPathReset`, `BgScrollPathAddPoint`,
//! `BgScrollPathStep`, `BgScrollPathGetPos`), que remplit le code `08 "L"` du texte
//! (`TextBoxShakeSetPattern`) `[CRA][code lu ; CONFIRMÉ EXP-073 : sonde type_probe.lua, images
//! 27 121 à 27 135]`.
//!
//! Image : un point qui saute d'étape en étape (des positions fixes autour de l'origine), en
//! glissant tout droit de l'une à la suivante, puis recommence ; la fenêtre et son texte le
//! suivent.
//!
//! Le texte remplit les trajets n° 0 et n° 6 (masque 0x41) avec les mêmes étapes : ils avancent
//! ensemble, un seul suffit ici. Le n° 0 donne la position (le fond 0 du haut défile de (−x, −y),
//! `AdvCameraUpdate`) ; le n° 6 actif fait poser cette position aux cases 0 à 3 du texte
//! (`AdvDirectorFrameDraw`).
//!
//! Le même trajet sert au tangage de la carte (`SceneState::map_scroll`) : les commandes
//! `BgScrollStop`, `BgScrollPreset` et `BgScrollRun` du script remplissent les trajets n° 1, 2
//! et 4 (masque 0x16 : les fonds 1 et 2 et les sprites) du préréglage n° 11, le pont du bateau
//! qui monte et descend sur la mer `[CRA][code lu : AdvScriptCmdBgScrollStop,
//! AdvScriptCmdBgScrollPreset, AdvBgScrollPresetStart, AdvScriptCmdBgScrollRun ; EXP-073]`.
// Les trajets 3 et 5 et les préréglages autres que le n° 11 ne sont pas faits : aucun script ne
// les emploie, test `content::every_script_command_form_is_one_we_play`.

/// Le préréglage n° 11 (`0x0215B230`, dix points en pixels depuis l'origine) : un tangage
/// vertical ; chaque étape dure ce que dit la commande (30 tours sur le pont).
pub const SWAY: [(i32, i32); 10] = [
    (0, 2),
    (0, 3),
    (0, 4),
    (0, 2),
    (0, -2),
    (0, -3),
    (0, -4),
    (0, -3),
    (0, -2),
    (0, 0),
];

/// Les étapes de chaque motif (x, y en pixels depuis l'origine, durée en tours), en boucle ;
/// le motif 0 arrête la secousse (une étape à l'origine, sans boucle).
const PATTERNS: [&[(i32, i32, i32)]; 8] = [
    &[(0, 0, 1)],
    &[
        (3, 3, 2),
        (-3, -3, 2),
        (3, -3, 1),
        (-3, 3, 2),
        (3, 3, 1),
        (3, -3, 1),
    ],
    &[(0, 3, 2), (0, 0, 2)],
    &[
        (2, 2, 2),
        (-2, -2, 2),
        (2, -2, 1),
        (-2, 2, 2),
        (2, 2, 1),
        (2, -2, 1),
    ],
    &[
        (2, 2, 1),
        (-2, -2, 1),
        (2, -2, 1),
        (-2, 2, 1),
        (2, 2, 1),
        (2, -2, 1),
    ],
    &[
        (3, 3, 2),
        (-3, -3, 2),
        (3, -3, 2),
        (-3, 3, 2),
        (3, 3, 2),
        (3, -3, 2),
    ],
    &[(-2, 0, 2), (4, 3, 2), (3, -2, 2), (0, 4, 2), (2, -2, 2)],
    &[(-1, 0, 1), (3, 2, 1), (2, -1, 1), (0, 3, 1), (1, -1, 1)],
];

/// Le trajet : ses étapes (arrivée en `fx32`, durée), l'étape et le tour en cours, la position.
/// L'origine reste (0, 0) : `BgScrollPathReset` la remet à la position, qu'il vient d'effacer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BgScroll {
    pub active: bool,
    pub looping: bool,
    pub steps: Vec<(i32, i32, i32)>,
    pub step: usize,
    pub frame: i32,
    /// La position (`+0x18`, `+0x1C`, `fx32`), gardée quand le trajet s'arrête.
    pub pos: (i32, i32),
}

impl BgScroll {
    /// `TextBoxShakeSetPattern(motif)` : le trajet effacé puis rempli du motif et mis en route ;
    /// un motif inconnu le laisse effacé, à l'arrêt.
    pub fn shake(&mut self, pattern: usize) {
        *self = Self::default();
        if let Some(steps) = PATTERNS.get(pattern) {
            self.steps = steps
                .iter()
                .map(|&(x, y, frames)| (x << 12, y << 12, frames))
                .collect();
            self.looping = pattern != 0;
            self.active = true;
        }
    }

    /// `BgScrollPathReset`, puis `BgScrollPathSetActive(0)` (`BgScrollStop`) : les étapes et la
    /// position effacées, le trajet à l'arrêt ; la boucle n'est pas touchée.
    pub fn reset(&mut self) {
        *self = Self {
            looping: self.looping,
            ..Self::default()
        };
    }

    /// `AdvBgScrollPresetStart` sur un préréglage de points fixes : chaque point ajouté
    /// (`BgScrollPathAddPoint`, depuis l'origine), `frames` tours par étape ; le trajet part.
    pub fn preset(&mut self, points: &[(i32, i32)], frames: i32) {
        self.steps
            .extend(points.iter().map(|&(x, y)| (x << 12, y << 12, frames)));
        self.active = true;
    }

    /// `BgScrollPathSetLoop`, puis `BgScrollPathSetActive(1)` (`BgScrollRun`).
    pub fn run(&mut self, looping: bool) {
        self.looping = looping;
        self.active = true;
    }

    /// Pas encore parti : à sa première étape, aucun tour joué.
    pub fn fresh(&self) -> bool {
        self.step == 0 && self.frame == 0
    }

    /// `BgScrollPathStep` : un tour de plus dans l'étape ; la position glisse tout droit depuis
    /// l'arrivée de l'étape d'avant (l'origine pour la première) ; l'étape finie, la suivante,
    /// ou la première (en boucle) ou l'arrêt après la dernière.
    pub fn step(&mut self) {
        if !self.active || self.steps.is_empty() {
            return;
        }
        let (x, y, frames) = self.steps[self.step];
        let (fx, fy) = match self.step {
            0 => (0, 0),
            k => (self.steps[k - 1].0, self.steps[k - 1].1),
        };
        self.frame += 1;
        // `Div32Signed` : le pas arrondi vers zéro.
        self.pos = (
            fx + self.frame * ((x - fx) / frames),
            fy + self.frame * ((y - fy) / frames),
        );
        if self.frame >= frames {
            self.frame = 0;
            if self.step + 1 == self.steps.len() {
                self.step = 0;
                // `loops_left` vaut −1 (sans fin) après `BgScrollPathSetLoop`.
                self.active = self.looping;
            } else {
                self.step += 1;
            }
        }
    }

    /// `BgScrollPathGetPos` : la position en pixels (arrondie en dessous).
    pub fn pixels(&self) -> (i32, i32) {
        (self.pos.0 >> 12, self.pos.1 >> 12)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le tangage du pont (`BgScrollStop`, `BgScrollPreset 01 0B` à 30 tours, `BgScrollRun 02`) :
    /// le pas de chaque étape est arrondi vers zéro (2 pixels / 30 tours = 273 / 4096), si bien
    /// que la fin d'une étape montante reste un pixel sous son but (1 au lieu de 2, 3 au lieu
    /// de 4), alors qu'une étape descendante l'atteint (−4) ; puis la boucle.
    #[test]
    fn the_deck_sways_in_a_loop() {
        let mut s = BgScroll::default();
        s.reset();
        s.preset(&SWAY, 30);
        assert!(s.fresh());
        s.run(true);
        let mut at = |tours: usize| {
            (0..tours).for_each(|_| s.step());
            s.pixels()
        };
        assert_eq!(at(15), (0, 0));
        assert_eq!(at(15), (0, 1));
        assert_eq!(at(60), (0, 3), "le haut, au tour 90");
        assert_eq!(at(120), (0, -4), "le bas, au tour 210");
        assert_eq!(at(90), (0, -1), "la fin du tour de boucle");
        assert_eq!(at(30), (0, 1), "la boucle repart de l'origine");
    }

    /// Le motif 1, tour par tour, comme la sonde du jeu (images 27 123 à 27 131 : x = y = 1,5,
    /// 3, 0, −3, puis (3, −3)) ; le motif 0 ramène à l'origine en un tour et s'arrête.
    #[test]
    fn pattern_one_then_stop() {
        let mut s = BgScroll::default();
        s.shake(1);
        assert_eq!((s.active, s.pos), (true, (0, 0)));
        let mut seen = Vec::new();
        for _ in 0..5 {
            s.step();
            seen.push(s.pos);
        }
        assert_eq!(
            seen,
            [
                (6144, 6144),
                (12288, 12288),
                (0, 0),
                (-12288, -12288),
                (12288, -12288)
            ]
        );
        assert_eq!(s.pixels(), (3, -3));
        s.step();
        assert_eq!(s.pos, (0, 0));
        s.shake(0);
        assert!(s.active);
        s.step();
        assert_eq!((s.active, s.pos), (false, (0, 0)));
    }
}
