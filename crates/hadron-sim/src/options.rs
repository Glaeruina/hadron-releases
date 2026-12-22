//! L'écran System, les options (`OptionsMenuMain`, EXP-067, partie c).
//!
//! Image : un tableau de trois lignes de réglages. La croix choisit la ligne (haut, bas) et sa
//! valeur (gauche, droite), en tournant en rond ; R remet tout par défaut ; A pose une question,
//! puis enregistre ; B annule la question, ou sort sans rien changer. Un fondu ouvre et ferme
//! l'écran ; pendant un fondu, les touches ne comptent pas.
//!
//! Fiche : `docs/re/systems/system-screen.md`.

use crate::adventure::Pad;
use crate::adventure::keys;
use crate::fade::{STEP_EIGHTH, ScreenFade};
use crate::garage::Pick;

/// Les trois lignes : la configuration des touches du combat (A à E), la main du stylet au
/// Garage (*Righty*, *Lefty*), la caméra du combat (*NORMAL*, *REAR*).
pub const LINES: i32 = 3;

/// Le nombre de valeurs de chaque ligne.
const COUNTS: [i32; LINES as usize] = [5, 2, 2];

/// Amélioration PC (13.6, System au large) : le n° que porte `Pick::Line` pour la valeur `value` de
/// la ligne `line`.
pub fn pick_value(line: usize, value: usize) -> usize {
    line * 8 + value
}

/// La répétition d'une flèche tenue : `PadKeyRepeat(touche, 5, 0x12)`.
const REPEAT: (u16, u16) = (5, 0x12);

/// Les sons communs des menus demandés (`SoundCommonSePlay(1, n)`) `[CRA][CONFIRMÉ EXP-067]`.
pub mod sounds {
    /// Une ligne ou une valeur qui change.
    pub const MOVE: u8 = 9;
    /// R, ou A (question, puis enregistrement).
    pub const OK: u8 = 7;
    /// B.
    pub const BACK: u8 = 8;
}

/// L'écran (structure `SystemScreen` de l'atlas, `0x3A38` octets) : ce qui compte pour la
/// logique.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemScreen {
    /// La ligne choisie, 0 à 2 (`+0xC`).
    pub line: i32,
    /// La valeur de la ligne choisie (`+0x10`).
    pub value: i32,
    /// Les trois réglages (`+0x14`, `+0x18`, `+0x1C`).
    pub values: [i32; 3],
    /// La question « A Button: Save settings / B Button: Exit without saving » posée (`+0x34`).
    pub confirming: bool,
    /// La sortie demandée (code −1 en `+8`).
    pub leaving: bool,
    /// Les fondus du moteur A, l'écran du bas (`+0x44`), et du moteur B, l'écran du haut (`+0x74`).
    pub fades: [ScreenFade; 2],
    /// Amélioration PC (13.6, System au large) : ce que la souris désigne (une ligne : `Entry` ; une
    /// valeur : `Line`, [`pick_value`] ; la molette), pris au tour.
    pub picked: Option<Pick>,
}

/// Ce qu'un tour a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    /// Les sons demandés, dans l'ordre.
    pub sounds: Vec<u8>,
    /// Les trois octets écrits dans le bloc système (`+0x2D`, `+0x2E`, `+0x2F`) puis sur la
    /// puce, quand A a confirmé.
    pub saved: Option<[u8; 3]>,
    /// Le jeu a réécrit les lignes et l'aide (`OptionsDrawMenuLines`) : l'aide recommence à
    /// s'écrire, lettre par lettre.
    pub redraw: bool,
    /// L'écran est fini : ce tour va jusqu'au bout (fondus, dessin), puis retour à la carte
    /// (`bVar1 = false`, la boucle ne sort qu'au `while`).
    pub done: bool,
}

impl SystemScreen {
    /// L'écran ouvert avec les réglages du bloc système (`+0x2D`, `+0x2E`, `+0x2F`), ligne 0,
    /// les deux fondus d'entrée lancés (depuis le blanc si `white`, sinon le noir :
    /// `SystemScreenSetupDisplay`, selon la luminosité gardée).
    pub fn new(key_config: u8, garage_hand: u8, camera: u8, white: bool) -> Self {
        let values = [
            i32::from(key_config),
            i32::from(garage_hand != 0),
            i32::from(camera != 6),
        ];
        let mut fades = [ScreenFade::new(0), ScreenFade::new(1)];
        for fade in &mut fades {
            fade.start(false, white, STEP_EIGHTH);
        }
        Self {
            line: 0,
            value: values[0],
            values,
            confirming: false,
            leaving: false,
            fades,
            picked: None,
        }
    }

    /// Un tour de la boucle, avec la manette `pad` lue à la fin du tour d'avant (les
    /// répétitions la modifient, comme `PadKeyRepeat`).
    pub fn tour(&mut self, pad: &mut Pad) -> Tour {
        let mut tour = Tour::default();
        let picked = self.picked.take();
        if !self.fades[0].active && !self.fades[1].active {
            self.input(pad, &mut tour);
            self.pick(picked, &mut tour);
            self.confirm_cancel(pad, &mut tour);
            tour.done = !self.fades[1].active && self.fades[1].out && self.leaving;
        }
        for fade in &mut self.fades {
            fade.step();
        }
        tour
    }

    /// `OptionsMenuInput` : la croix et R.
    fn input(&mut self, pad: &mut Pad, tour: &mut Tour) {
        if self.confirming {
            return;
        }
        let held = pad.held;
        let pressed = pad.pressed;
        let (delay, step) = REPEAT;
        // Une flèche compte si elle vient d'être appuyée ou si sa répétition tombe.
        let mut hit = |key: u16| pad.repeat(key, delay, step) || pressed & key != 0;
        if held & (keys::UP | keys::DOWN) != 0 {
            let moved = if hit(keys::UP) {
                self.line = (self.line + LINES - 1) % LINES;
                true
            } else if hit(keys::DOWN) {
                self.line = (self.line + 1) % LINES;
                true
            } else {
                false
            };
            if moved {
                tour.sounds.push(sounds::MOVE);
                tour.redraw = true;
                self.value = self.values[self.line as usize];
            }
        } else if held & (keys::LEFT | keys::RIGHT) != 0 {
            let count = COUNTS[self.line as usize];
            let moved = if hit(keys::LEFT) {
                self.value = (self.value + count - 1) % count;
                true
            } else if hit(keys::RIGHT) {
                self.value = (self.value + 1) % count;
                true
            } else {
                false
            };
            if moved {
                tour.sounds.push(sounds::MOVE);
                tour.redraw = true;
                self.values[self.line as usize] = self.value;
            }
        } else if pressed & keys::R != 0 {
            tour.sounds.push(sounds::OK);
            tour.redraw = true;
            self.values = [0; 3];
            self.value = self.values[self.line as usize];
        }
    }

    /// La souris : une ligne, ou une valeur (et sa ligne), choisie d'un coup ; ce qui l'est déjà ne
    /// fait rien (A, qui enregistre, a son bouton).
    fn pick(&mut self, picked: Option<Pick>, tour: &mut Tour) {
        let (line, value) = match picked {
            Some(Pick::Entry(line)) => (line, None),
            Some(Pick::Line(k)) => (k as i32 / 8, Some(k as i32 % 8)),
            Some(Pick::Step(by)) => ((self.line + by).rem_euclid(LINES), None),
            _ => return,
        };
        if self.confirming || !(0..LINES).contains(&line) {
            return;
        }
        let at = line as usize;
        let value = value.filter(|&v| v < COUNTS[at]).unwrap_or(self.values[at]);
        if (line, value) != (self.line, self.value) {
            (self.line, self.value, self.values[at]) = (line, value, value);
            tour.sounds.push(sounds::MOVE);
            tour.redraw = true;
        }
    }

    /// `OptionsMenuConfirmCancel` : A et B.
    fn confirm_cancel(&mut self, pad: &Pad, tour: &mut Tour) {
        if pad.pressed & keys::A != 0 {
            tour.sounds.push(sounds::OK);
            if !self.confirming {
                self.confirming = true;
                tour.redraw = true;
            } else {
                tour.saved = Some([
                    self.values[0] as u8,
                    if self.values[1] != 0 { 5 } else { 0 },
                    if self.values[2] != 0 { 7 } else { 6 },
                ]);
                self.values[self.line as usize] = self.value;
                self.confirming = false;
                self.leave();
            }
        } else if pad.pressed & keys::B != 0 {
            tour.sounds.push(sounds::BACK);
            if self.confirming {
                self.confirming = false;
                tour.redraw = true;
            } else {
                self.leave();
            }
        }
    }

    /// Les deux fondus de sortie vers le noir, et le code de sortie.
    fn leave(&mut self) {
        for fade in &mut self.fades {
            fade.start(true, false, STEP_EIGHTH);
        }
        self.leaving = true;
    }
}
