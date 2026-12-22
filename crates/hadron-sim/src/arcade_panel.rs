//! Le panneau de score de fin d'un combat d'arcade (`ArcadeEndPanelCreate`, `…Start`,
//! `…Update` : l'écran de l'arcade en mode 2, sur le moteur B, pendant la scène de fin du combat)
//! `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de arcade_score et arcade_lost]`.
//!
//! Image : le ticket de caisse du combat. Quand la scène de fin a montré son grand mot, le cadre
//! s'ouvre et cinq lignes se comptent une à une, chacune en 15 tours : les PV, le temps, le
//! combo, les pièces illégales, puis le score. A pose tout d'un coup. Après une défaite, pas de
//! ticket : « GAME OVER » glisse en travers de l'écran.
//!
//! Il prend la place du bulletin des combats ordinaires dans `EndSceneMain` : `start` au pas 5
//! de la scène, `tour` à chaque tour (deux images) ; il rend « fini » quand le compte est fait
//! (une victoire) ou quand « GAME OVER » est en place.

use crate::arcade::FightScore;
use crate::arcade_screen::Screen;
use crate::bg_effect::{BgEffects, Plane, state as fx};
use crate::fade::{STEP_EIGHTH, ScreenFade};

/// Les tours du compte d'une ligne (`0xF`).
const COUNT_TOURS: i32 = 15;
/// En dessous de 16 points, une ligne est écrite d'un coup.
const COUNTED_FROM: i32 = 16;
/// « GAME OVER » part 255 pixels à côté et arrive en 20 images.
const GAME_OVER_AWAY: i32 = 255;
const GAME_OVER_FRAMES: i32 = 20;

/// Une écriture de texte demandée au dessin (moteur B), dans l'ordre du tour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelText {
    /// La page effacée, toutes les cases fermées.
    Clear,
    /// La dernière case fermée (`TextSlotCloseLast`).
    CloseLast,
    /// La ligne des PV : les PV en dixièmes de pour cent, leurs points.
    Hp { permille: i32, points: i32 },
    /// La ligne du temps : le temps restant en dixièmes de seconde, ses points.
    Time { tenths: i32, points: i32 },
    /// La ligne du combo : le combo, ses points.
    Combo { combo: i32, points: i32 },
    /// La ligne des pièces illégales : leur nombre, le taux en centièmes.
    Illegal { count: i32, rate: i32 },
    /// La ligne du score.
    Score(i32),
}

/// Le panneau.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndPanel {
    /// L'écran commun (mode 2) : seuls le moteur B et son fondu servent.
    pub base: Screen,
    /// Le combat gagné (l'issue 2 de la scène de fin).
    pub won: bool,
    /// Le détail du score (`V + 0x3840` à `+0x3860`) et le score du combat.
    pub score: FightScore,
    /// La ligne comptée (`V + 0x382C`), son compteur (`+0x3830`), l'état (`+0x3834` : 0
    /// l'attente, 1 le compte, 2 tout d'un coup, 3 fini).
    pub line: i32,
    pub counter: i32,
    pub state: i32,
    /// Les effets lancés (`+0x74`), le cadre ouvert : le texte se montre (`+0x78`).
    started: bool,
    pub shown: bool,
    /// Le défilement horizontal de BG1, en pixels : « GAME OVER » est posé en 128 moins lui.
    pub slide: i32,
    /// Ce que le tour laisse : les écritures, les sons communs.
    pub ops: Vec<PanelText>,
    pub sounds: Vec<u8>,
}

impl EndPanel {
    /// `ArcadeEndPanelCreate` : le fondu du moteur B part du noir ; les effets sont préparés
    /// puis retenus (`BgEffectFieldSetMask(1, 0xE, 0)`) jusqu'à [`EndPanel::start`] : le zoom
    /// des cadres et, gagné, la descente du bandeau ; perdu, la glissade de « GAME OVER ».
    pub fn new(won: bool, score: FightScore) -> Self {
        let mut fade = ScreenFade::new(1);
        fade.start(false, false, STEP_EIGHTH);
        let mut effects = BgEffects::default();
        effects.open(fx::OPEN, 10, 0xC);
        if won {
            effects.scroll(10, 2, (32, 0));
            // Retenu, le bandeau reste 32 pixels plus haut (`SetBg1ScrollB(0, 0x20)`).
            effects.scrolled[1] = Some(32);
        } else {
            // Un défilement horizontal : compté ici, sa place dans `slide`.
            effects.scroll(GAME_OVER_FRAMES, 2, (0, 0));
        }
        for plane in &mut effects.planes[1..] {
            plane.active = false;
        }
        // Le moteur A appartient à la scène de fin : ni effet ni fondu.
        let rest = ScreenFade {
            active: false,
            ..ScreenFade::new(0)
        };
        Self {
            base: Screen {
                mode: 2,
                fx: [BgEffects::default(), effects],
                fades: [rest, fade],
                wall: [0; 2],
                bright: [0, -16],
                request: 0,
            },
            won,
            score,
            line: 0,
            counter: 0,
            state: 0,
            started: false,
            shown: false,
            // Retenu, BG1 est posé à −255 (`SetBg1ScrollB`) : « GAME OVER » hors de l'écran.
            slide: if won { 0 } else { -GAME_OVER_AWAY },
            ops: Vec::new(),
            sounds: Vec::new(),
        }
    }

    /// `ArcadeEndPanelStart` (une fois) : les effets retenus partent ; perdu, seule la glissade.
    pub fn start(&mut self) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        let planes = if self.won { 1..4 } else { 1..2 };
        for plane in &mut self.base.fx[1].planes[planes] {
            plane.active = true;
        }
    }

    /// `ArcadeEndPanelUpdate` : un tour de la scène de fin, de `frames` images ; `pressed` : A
    /// appuyée (le saut). Rend vrai quand le panneau est fini.
    pub fn tour(&mut self, pressed: bool, frames: i32) -> bool {
        self.ops.clear();
        self.sounds.clear();
        // A sur un panneau pas encore montré : il rend « fini » à ce tour (le jeu lit `+0x78`
        // avant qu'il ne passe à 1) `[CRA][code lu : ArcadeEndPanelUpdate ; CONFIRMÉ EXP-074 :
        // arcade_fusion, la défaite sautée par A]`.
        let mut done_now = false;
        if pressed && (self.base.request & 8 == 0 || !self.won) {
            if self.state == 3 || !self.won {
                if !self.shown {
                    self.base.request = 6;
                    done_now = true;
                }
            } else if self.state == 1 {
                self.state = 2;
            } else if self.state == 0 {
                self.start();
            }
        }
        let mut done = self.state == 3 || done_now;
        if self.base.fx[1].state(4) == fx::OPENED {
            if self.state == 0 {
                self.state = 1;
            }
            self.shown = true;
        }
        if !self.won && self.base.fx[1].state(2) == fx::SCROLLED {
            self.base.request = 8;
            done = true;
        }
        self.text_step();
        // `ArcadeScreenEffectsStart` : la demande 6 (perdu, A avant « GAME OVER ») ne fait que
        // lancer la glissade.
        if self.base.request != 0 && self.base.request & 8 == 0 {
            self.start();
            self.base.request = 8;
        }
        self.base.step_effects(frames);
        if !self.won {
            let plane: &Plane = &self.base.fx[1].planes[1];
            if plane.active {
                let w = crate::ending::ease(plane.counter, plane.length);
                self.slide = ((i64::from(GAME_OVER_AWAY) * i64::from(0x1000 - w)) >> 12) as i32;
            }
        }
        self.base.step_fades();
        done
    }

    /// `ArcadeEndPanelTextStep` : tant que le cadre n'est pas ouvert, la page effacée ; puis la
    /// ligne en cours réécrite avec ses valeurs qui montent, un tic à chaque tour du compte.
    fn text_step(&mut self) {
        if !self.shown {
            self.ops.push(PanelText::Clear);
            return;
        }
        if !(1..=2).contains(&self.state) {
            return;
        }
        if self.state == 1 && (self.counter != 0 || self.line != 0) {
            self.sounds.push(0x14);
        }
        if self.state == 2 && self.counter != 0 {
            self.ops.push(PanelText::CloseLast);
        }
        loop {
            if self.line_print() {
                self.counter = COUNT_TOURS;
            }
            if self.counter < COUNT_TOURS {
                // La ligne 5 : la jauge de cote, qui ne monte pas ici.
                // `V + 0x3864` (les points de cote à ajouter) est toujours nul : sa seule
                // écriture le remet à 0 (`ArcadeEndPanelComputeScore`, `0x02128538`), le reste ne
                // fait que le décompter ici `[CRA][code lu]`.
                if self.line == 5 {
                    self.counter = COUNT_TOURS;
                } else {
                    self.counter += 1;
                }
            } else {
                self.counter = 0;
                self.line += 1;
                if self.line > 5 {
                    self.state = 3;
                    return;
                }
            }
            if self.state != 2 {
                return;
            }
        }
    }

    /// `ArcadeEndPanelLinePrint` : la ligne en cours ; rend vrai si elle est écrite d'un coup
    /// (moins de 16 points, ou la ligne des pièces illégales).
    fn line_print(&mut self) -> bool {
        let line = self.line;
        if line != 5 && self.state == 2 {
            self.counter = COUNT_TOURS;
        }
        if self.state != 2 && self.counter != 0 && (0..5).contains(&line) {
            self.ops.push(PanelText::CloseLast);
        }
        let c = self.counter;
        let s = self.score;
        // Une valeur et ses points : comptés ensemble, ou posés d'un coup sous 16 points.
        let counted = |value: i32, points: i32| {
            if points < COUNTED_FROM {
                (value, points, true)
            } else {
                (value * c / COUNT_TOURS, points * c / COUNT_TOURS, false)
            }
        };
        match line {
            0 => {
                let (permille, points, whole) = counted(s.hp, s.hp_points);
                self.ops.push(PanelText::Hp { permille, points });
                whole
            }
            1 => {
                let (tenths, points, whole) = counted(s.tenths, s.time_points);
                self.ops.push(PanelText::Time { tenths, points });
                whole
            }
            2 => {
                let (combo, points, whole) = counted(s.combo, s.combo_points);
                self.ops.push(PanelText::Combo { combo, points });
                whole
            }
            3 => {
                self.ops.push(PanelText::Illegal {
                    count: s.illegal,
                    rate: s.rate,
                });
                true
            }
            4 => {
                let (_, points, whole) = counted(0, s.score);
                self.ops.push(PanelText::Score(points));
                whole
            }
            _ => false,
        }
    }
}
