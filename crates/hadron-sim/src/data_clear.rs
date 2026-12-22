//! L'écran d'effacement des données (`DataClearScreenRun(0)`, le code 8 du titre ; 1 : une
//! sauvegarde abîmée, effacement imposé) `[CRA][code lu ; CONFIRMÉ relevé
//! traces/dataclear/]`.
//!
//! Image : deux portes à franchir avant de tout jeter. « Erase all data? », puis « Erased data
//! cannot be restored. Are you sure? » ; deux fois *Yes* : la puce est effacée (« Erasing
//! data… », un cube qui tourne), puis « All data erased. » et son bouton *Yes*. *No* (ou B), à
//! l'une ou l'autre question : retour au titre, rien d'effacé.
//!
//! Un tour par image (`FrameEnd(1)`). Les états (`func_ov003_0211b9f8`) : 0 l'entrée en fondu,
//! 1 la première question, 2 la seconde, 3 l'effacement, 4 le message, 5 la sortie en fondu.

use crate::movie::brightness_step;

/// Les boutons (éléments fixes du jeu de cellules du bas, chacun dessinant la cellule de son
/// numéro de `Cell_down.NCER`) : *Yes* allumé et éteint, *No* allumé et éteint, le *Yes* du
/// message allumé et éteint.
pub mod buttons {
    pub const YES_ON: usize = 3;
    pub const YES_OFF: usize = 4;
    pub const NO_ON: usize = 5;
    pub const NO_OFF: usize = 6;
    pub const OK_ON: usize = 7;
    pub const OK_OFF: usize = 8;
}

/// Le centre de chaque bouton (`func_ov003_0211c4c8`, `0211c44c`, `0211c3d0`), et sa zone de
/// toucher : `0x30 × 0x10` (`func_02038c90`).
pub fn button_center(button: usize) -> (i32, i32) {
    match button {
        3 | 4 => (0xA8, 0x84),
        5 | 6 => (0x58, 0x84),
        _ => (0x80, 0x84),
    }
}

/// Les échelles du « saut » d'un bouton choisi (`0x02156398`, des flottants : 1,0, 1,0, 1,1,
/// 1,2, 1,25, 1,2, 1,1, 1,0, 1,0, 1,0), en fx32 comme le dessin les arrondit
/// (`trunc(4096 × e + 0,5)`, `func_ov003_0211c5d4`), lues de la fin vers le début.
const POP_SCALES: [i32; 10] = [
    0x1000, 0x1000, 4506, 4915, 5120, 4915, 4506, 0x1000, 0x1000, 0x1000,
];

/// Les sons communs : A ou *Yes* (7), B ou *No* (8), le curseur (9).
const SOUND_YES: u8 = 7;
const SOUND_NO: u8 = 8;
const SOUND_MOVE: u8 = 9;

/// Les tours de l'effacement de la puce (`BackupRequest(3, 0x10000…)` jusqu'à `BackupIsIdle`)
/// `[CRA][hypothèse vérifiée : relevé traces/dataclear/dataclear_yes, BizHawk]` : la durée
/// dépend de la puce de la console (512 pour l'effacement imposé du démarrage : `error_boot`).
pub const ERASE_TOURS: u32 = 513;

/// Ce que le bas montre avec ses boutons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// Le curseur, à sa place.
    Cursor((i32, i32)),
    /// Le cube qui tourne.
    Cube,
    /// Rien (la sortie de l'effacement imposé).
    Nothing,
}

/// Les touches : A, B, droite, gauche.
mod keys {
    pub const A: u16 = 0x0001;
    pub const B: u16 = 0x0002;
    pub const RIGHT: u16 = 0x0010;
    pub const LEFT: u16 = 0x0020;
}

/// L'écran en cours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataClear {
    /// L'état (`+8`, 0 à 5).
    pub state: u8,
    /// L'effacement imposé (`+0x14`) : sans questions.
    pub forced: bool,
    /// Le sous-état d'une question ou du message (`+0x10`) : 0 la saisie, 1 *Yes*, 2 *No*.
    pub sub: u8,
    /// Le curseur (`bas + 0xD`) : 0 *No*, 1 *Yes*.
    pub cursor: u8,
    /// Le *Yes* du message choisi (`bas + 0x1C24`) : le bouton allumé.
    pub ok_pressed: bool,
    /// Le compteur du saut et l'échelle de chaque bouton (`+0x10`, `+8`, `+0xC` de l'élément).
    pub pop: [u16; 9],
    pub scale: [i32; 9],
    /// La luminosité des deux écrans (`MASTER_BRIGHT`), haut puis bas.
    pub bright: [i8; 2],
    /// Les tours depuis l'entrée (`local_30`, la période des fondus).
    pub tours: u32,
    /// Les tours de l'effacement en cours (`bas + 0xA`).
    pub erase_tours: u32,
    /// L'effacement demandé à ce tour (`func_02040e5c(0)` : la puce, puis la partie en mémoire
    /// remise à neuf).
    pub erase_now: bool,
    /// Les sons communs de ce tour.
    pub sounds: Vec<u8>,
}

impl DataClear {
    /// L'écran ouvert, au noir (la luminosité laissée par le titre).
    pub fn new(forced: bool) -> Self {
        Self {
            state: 0,
            forced,
            sub: 0,
            cursor: 0,
            ok_pressed: false,
            pop: [0; 9],
            scale: [0x1000; 9],
            bright: [-16, -16],
            tours: 0,
            erase_tours: 0,
            erase_now: false,
            sounds: Vec::new(),
        }
    }

    /// Les deux fondus (`func_ov003_0211b9a0`, `0211b508`) vers `target` : vrai quand l'écran
    /// du bas y était déjà.
    fn fade(&mut self, target: i8) -> bool {
        brightness_step(&mut self.bright[0], self.tours, target, 1, 1);
        brightness_step(&mut self.bright[1], self.tours, target, 1, 1)
    }

    /// `func_ov003_0211c04c` : un pas du saut du bouton `button` ; vrai à sa fin (11 appels :
    /// le premier arme le compteur à 10).
    fn pop_step(&mut self, button: usize) -> bool {
        if self.pop[button] == 0 {
            self.pop[button] = 10;
            return false;
        }
        self.pop[button] -= 1;
        self.scale[button] = POP_SCALES[usize::from(self.pop[button])];
        self.pop[button] == 0
    }

    /// Le stylet neuf `touch` sur le bouton `button`.
    fn touched(touch: Option<(i32, i32)>, button: usize) -> bool {
        let (x, y) = button_center(button);
        touch.is_some_and(|(tx, ty)| x - 0x18 < tx && tx < x + 0x18 && y - 8 < ty && ty < y + 8)
    }

    /// Une question (`func_ov003_0211b7e8`, `0211b638`) : 1 *Yes* fini, 2 *No* fini, 0 sinon.
    fn question(&mut self, pressed: u16, touch: Option<(i32, i32)>, first: bool) -> u8 {
        match self.sub {
            2 => {
                self.pop_step(buttons::NO_ON);
                if self.fade(-16) {
                    self.sub = 0;
                    return 2;
                }
            }
            1 => {
                if self.pop_step(buttons::YES_ON) {
                    self.sub = 0;
                    // La première question remet le curseur sur *No*.
                    if first {
                        self.cursor = 0;
                    }
                    return 1;
                }
            }
            _ if pressed & keys::A != 0 => {
                self.sounds.push(SOUND_YES);
                self.sub = if self.cursor == 1 { 1 } else { 2 };
            }
            _ if pressed & keys::B != 0 => {
                self.sounds.push(SOUND_NO);
                self.sub = 2;
                self.cursor = 0;
            }
            _ if Self::touched(touch, buttons::YES_ON) => {
                self.sounds.push(SOUND_YES);
                self.sub = 1;
                self.cursor = 1;
            }
            _ if Self::touched(touch, buttons::NO_ON) => {
                self.sounds.push(SOUND_NO);
                self.sub = 2;
                self.cursor = 0;
            }
            _ if pressed & (keys::LEFT | keys::RIGHT) != 0 => {
                self.sounds.push(SOUND_MOVE);
                self.cursor = (self.cursor + 1) & 1;
            }
            _ => {}
        }
        0
    }

    /// Un tour (`func_ov003_0211b9f8`), la manette `pressed` et le stylet neuf `touch` (pixels
    /// de l'écran du bas) ; vrai quand l'écran se ferme (le titre revient).
    pub fn tour(&mut self, pressed: u16, touch: Option<(i32, i32)>) -> bool {
        self.sounds.clear();
        self.erase_now = false;
        self.tours += 1;
        match self.state {
            0 => {
                if self.fade(0) {
                    if self.forced {
                        self.state = 3;
                        self.erase_now = true;
                    } else {
                        self.state = 1;
                    }
                }
            }
            1 => match self.question(pressed, touch, true) {
                1 => self.state = 2,
                2 => return true,
                _ => {}
            },
            2 => match self.question(pressed, touch, false) {
                1 => {
                    self.erase_now = true;
                    self.state = 3;
                }
                2 => return true,
                _ => {}
            },
            3 => {
                self.erase_tours += 1;
                if self.erase_tours >= ERASE_TOURS - u32::from(self.forced) {
                    self.state = if self.forced { 5 } else { 4 };
                }
            }
            4 => {
                if self.sub == 1 {
                    if self.pop_step(buttons::OK_ON) {
                        self.sub = 0;
                        self.state = 5;
                    }
                } else if pressed & keys::A != 0 || Self::touched(touch, buttons::OK_ON) {
                    self.sounds.push(SOUND_YES);
                    self.sub = 1;
                    self.ok_pressed = true;
                }
            }
            _ => {
                if self.fade(-16) {
                    return true;
                }
            }
        }
        false
    }

    /// Le message du bas de l'état (`func_ov003_0211c0e8` : messages communs de `msg_system`)
    /// et le haut de sa case (`TextSetBox(0, y, 0xFF, 0xFF)`).
    pub fn message(&self) -> Option<(usize, i32)> {
        Some(match self.state {
            0 if self.forced => (0x1F, 0x3C),
            0 | 1 => (0x1D, 0x36),
            2 => (0x1E, 0x2C),
            3 => (0x1F, 0x3C),
            4 => (0x20, 0x3C),
            _ if self.forced => return None,
            _ => (0x20, 0x3C),
        })
    }

    /// Ce que le bas montre (`func_ov003_0211c908`) : les boutons dans l'ordre de leur dessin,
    /// puis le curseur ou le cube.
    pub fn drawn(&self) -> (Vec<usize>, Pointer) {
        use Pointer::*;
        use buttons::*;
        let question = |cursor: u8| {
            if cursor == 0 {
                (vec![YES_OFF, NO_ON], Cursor(button_center(NO_ON)))
            } else {
                (vec![YES_ON, NO_OFF], Cursor(button_center(YES_ON)))
            }
        };
        match self.state {
            0 if self.forced => (vec![], Cube),
            0 => question(self.cursor),
            1 | 2 => question(self.cursor),
            3 => (vec![], Cube),
            4 => (
                vec![if self.ok_pressed { OK_ON } else { OK_OFF }],
                Cursor(button_center(OK_ON)),
            ),
            _ if self.forced => (vec![], Nothing),
            _ => (vec![OK_ON], Cursor(button_center(OK_ON))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(screen: &mut DataClear, pressed: u16) -> bool {
        screen.tour(pressed, None)
    }

    /// B à la première question : *No* saute, l'écran s'éteint, rien d'effacé.
    #[test]
    fn b_leaves_without_erasing() {
        let mut s = DataClear::new(false);
        let mut n = 0;
        while s.state == 0 {
            run(&mut s, 0);
            n += 1;
        }
        assert_eq!(n, 17, "le fondu d'entrée : 16 pas, puis le constat");
        assert_eq!(s.bright, [0, 0]);
        run(&mut s, keys::B);
        assert_eq!(s.sounds, [SOUND_NO]);
        let mut left = 0;
        while !run(&mut s, 0) {
            assert!(!s.erase_now);
            left += 1;
            assert!(left < 40);
        }
        assert_eq!(s.bright, [-16, -16]);
    }

    /// Deux fois *Yes* : l'effacement, le message, puis la sortie.
    #[test]
    fn yes_twice_erases_then_leaves() {
        let mut s = DataClear::new(false);
        while s.state == 0 {
            run(&mut s, 0);
        }
        run(&mut s, keys::RIGHT);
        assert_eq!((s.cursor, s.sounds.as_slice()), (1, &[SOUND_MOVE][..]));
        run(&mut s, keys::A);
        let mut pops = 0;
        while s.state == 1 {
            run(&mut s, 0);
            pops += 1;
        }
        assert_eq!(pops, 11, "le saut de Yes");
        assert_eq!((s.state, s.cursor), (2, 0), "la seconde question, sur No");
        run(&mut s, keys::RIGHT);
        run(&mut s, keys::A);
        let mut erased = false;
        while s.state == 2 {
            run(&mut s, 0);
            erased |= s.erase_now;
        }
        assert!(erased && s.state == 3);
        while s.state == 3 {
            run(&mut s, 0);
        }
        assert_eq!(s.drawn().0, [buttons::OK_OFF]);
        run(&mut s, keys::A);
        assert_eq!(s.drawn().0, [buttons::OK_ON]);
        let mut n = 0;
        while !run(&mut s, 0) {
            n += 1;
            assert!(n < 60);
        }
    }

    /// Le stylet sur *Yes* : choisi d'un coup ; à côté de la zone (bord exclu) : rien.
    #[test]
    fn the_stylus_hits_inside_the_button_only() {
        assert!(DataClear::touched(Some((0xA8, 0x84)), buttons::YES_ON));
        assert!(!DataClear::touched(
            Some((0xA8 + 0x18, 0x84)),
            buttons::YES_ON
        ));
        assert!(!DataClear::touched(Some((0xA8, 0x84 - 8)), buttons::YES_ON));
    }
}
