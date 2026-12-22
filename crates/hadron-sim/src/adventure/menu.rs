//! La manette lue par le jeu et le menu de la carte (EXP-065, partie d1).
//!
//! Image : la manette est lue une fois par tour, à la fin du tour, pour le suivant ; elle
//! retient les touches tenues, celles qui viennent d'être appuyées, et un compteur par touche
//! (en images) pour la répétition. Le menu est une roue de 7 icônes : X l'ouvre (immobile sur
//! une case), la croix la tourne, B (ou X) la referme.

use crate::sound::SoundRequest;

/// Les touches `g_pad` dans l'ordre des 12 compteurs de répétition (table `0x020B1608`) :
/// A, B, X, Y, L, R, haut, bas, gauche, droite, Start, Select.
const REPEAT_KEYS: [u16; 12] = [
    0x1, 0x2, 0x400, 0x800, 0x200, 0x100, 0x40, 0x80, 0x20, 0x10, 0x8, 0x4,
];

/// La manette telle que le jeu la garde (`g_pad`, `0x020C85F4`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    /// Touches appuyées depuis la lecture d'avant (`+2`), relâchées (`+4`), tenues (`+6`).
    pub pressed: u16,
    pub released: u16,
    pub held: u16,
    /// Les compteurs de répétition (`+8`), en images de tenue.
    pub counters: [u16; 12],
    /// Le point où le stylet vient de se poser (`ReadTouchState`, vrai à cette seule lecture).
    pub pen: Option<(i32, i32)>,
}

impl Pad {
    /// `ReadPad` : `keys` tenues, `frames` images écoulées depuis la lecture d'avant.
    pub fn read(&mut self, keys: u16, frames: u16) {
        self.pressed = keys & (keys ^ self.held);
        self.released = self.held & (keys ^ self.held);
        self.held = keys;
        for (counter, key) in self.counters.iter_mut().zip(REPEAT_KEYS) {
            *counter = if keys & key == 0 {
                0
            } else {
                counter.wrapping_add(frames)
            };
        }
    }

    /// `PadKeyRepeat(key, délai, pas)` : vrai quand le compteur de la touche atteint
    /// délai + pas, qu'il ramène alors au pas.
    pub fn repeat(&mut self, key: u16, delay: u16, step: u16) -> bool {
        let Some(i) = REPEAT_KEYS.iter().position(|&k| k == key) else {
            return false;
        };
        let due = self.counters[i] >= delay + step;
        if due {
            self.counters[i] = step;
        }
        due
    }
}

/// Les angles des 7 icônes sur la roue (`0x80` = un tour), précédés d'une case jamais lue
/// (`AdvMainMenuWheelInput`).
const WHEEL: [i32; 9] = [0, 0, 0x12, 0x24, 0x36, 0x48, 0x5A, 0x6C, 0x80];

/// Ce que le dessin de la roue lit à un tour où elle se montre (`AdvMainMenuDrawWheel`) :
/// l'angle d'**avant** la rotation du tour (`& 0xFF000`), le rayon et l'échelle d'**après** leur
/// avance, et la marque d'ouverture (cellule du centre et cadre de l'étiquette).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WheelPose {
    pub angle: i32,
    /// Le rayon d'avant son avance (la cellule du centre ne se montre que s'il était nul).
    pub radius_before: i32,
    pub radius: i32,
    pub scale: i32,
    pub open_mark: i32,
}

/// Le menu de la carte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// `0x0216718D` : 1 ouvert, 2 se ferme, 0 sinon.
    pub flag: u8,
    /// `0x0216718C` : l'icône choisie, 0 à 6.
    pub choice: i8,
    /// `0x02167184` : l'angle de la roue ; `0x02167188` : la rotation qui reste à faire.
    pub angle: i32,
    pub remaining: i32,
    /// `D + 0x129B4` : le rayon (de ±`0x60000` vers 0) ; `+ 0x129B8` : l'échelle (vers
    /// `0x1000` à l'ouverture) ; `+ 0x129BC`, `+ 0x129C4`.
    pub radius: i32,
    pub scale: i32,
    pub after_close: i32,
    pub open_mark: i32,
    /// L'icône validée par A dans ce tour (sa suite : [`super::Field::leaving`]).
    pub picked: Option<i8>,
    /// Les icônes permises (`AdvMainMenuItemEnabled`, d'après la partie) : A sur une autre ne
    /// mène nulle part.
    pub enabled: [bool; 7],
    /// L'étiquette écrite sous la roue (`AdvMainMenuLabelDraw`) : le choix dont elle porte le
    /// nom, écrite à l'ouverture et à chaque cran, effacée quand la fermeture finit.
    pub label: Option<i8>,
    /// Le fondu des sept icônes (`D + 0x129B4 + 0x14`).
    pub icon_fade: IconFade,
}

/// Le fondu des icônes du menu (`AdvMenuIconFadeStart`, `AdvMenuIconFadeStep`) : le niveau
/// va de `0x20` (couleurs normales) à 0 (assombries) ou l'inverse, 4 par tour
/// `[CRA][code lu ; CONFIRMÉ EXP-067]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconFade {
    /// En cours (`+0x14`), niveau (`+0x18`), sens (`+0x1C` : vrai = rallumer).
    pub active: bool,
    pub level: i32,
    pub brighten: bool,
}

impl IconFade {
    /// `AdvMenuIconFadeStart(menu, sens)`.
    pub fn start(&mut self, brighten: bool) {
        self.active = true;
        self.brighten = brighten;
        self.level = if brighten { 0 } else { 0x20 };
    }

    /// `AdvMenuIconFadeStep`, à chaque tour, en cours ou non : le niveau avance de 4 vers son
    /// but, et le fondu finit en l'atteignant.
    pub fn step(&mut self) {
        if self.brighten {
            self.level += 4;
            if self.level > 0x20 {
                self.level = 0x20;
                self.active = false;
            }
        } else {
            self.level -= 4;
            if self.level < 0 {
                self.level = 0;
                self.active = false;
            }
        }
    }
}

impl Menu {
    /// L'ouverture (état 0 du directeur, drapeau à 1).
    pub fn open(&mut self) {
        self.radius = 0x60000;
        self.scale = 0x4000;
        self.open_mark = 1;
        self.choice = 0;
        self.angle = 0;
        self.remaining = 0;
        self.label = Some(0);
    }

    /// `AdvMainMenuWheelInput` (état 0xD) : la croix tourne la roue, le drapeau 2 lance la
    /// fermeture, A valide ; rend le nouvel état du directeur.
    /// `sounds` reçoit les sons demandés : 13 à chaque cran, 12 à la fermeture, 7 pour A.
    pub fn wheel_input(&mut self, pad: &mut Pad, sounds: &mut Vec<SoundRequest>) -> i32 {
        self.picked = None;
        if self.remaining == 0 {
            // Droite d'abord ; la répétition de droite n'est lue que sans appui.
            if pad.pressed & 0x10 != 0 || pad.repeat(0x10, 10, 10) {
                let i = self.choice as usize;
                self.choice += 1;
                self.remaining = (WHEEL[i + 1] - WHEEL[i + 2]) << 12;
                if self.choice > 6 {
                    self.choice = 0;
                }
                self.label = Some(self.choice);
                sounds.push(SoundRequest::Screen(super::sounds::MENU_ROTATE));
            } else if pad.pressed & 0x20 != 0 || pad.repeat(0x20, 10, 10) {
                let i = if self.choice == 0 {
                    7
                } else {
                    self.choice as usize
                };
                self.choice -= 1;
                self.remaining = (WHEEL[i + 1] - WHEEL[i]) << 12;
                if self.choice < 0 {
                    self.choice = 6;
                }
                self.label = Some(self.choice);
                sounds.push(SoundRequest::Screen(super::sounds::MENU_ROTATE));
            }
            if self.flag == 2 {
                self.flag = 0;
                self.radius = -0x60000;
                self.scale = 0x1001;
                sounds.push(SoundRequest::Screen(super::sounds::MENU_CLOSE));
            }
            if pad.pressed & 1 != 0 && self.radius == 0 {
                sounds.push(SoundRequest::Screen(super::sounds::OK));
                self.picked = Some(self.choice);
                // Save et Exit to Title : les questions de l'état 0xE, sur la carte ; la roue
                // reste ouverte, son étiquette effacée, les icônes s'assombrissent.
                if self.choice == 5 || self.choice == 6 {
                    self.open_mark = 0;
                    self.after_close = 1;
                    self.label = None;
                    self.icon_fade.start(false);
                    return 0xE;
                }
            }
        }
        if self.radius < 0 && self.radius > -0x28000 {
            // La roue refermée : retour à la carte, ou (après A sur 5 et 6, `after_close`) aux
            // questions de l'état 0xE.
            self.label = None;
            if self.after_close == 0 {
                self.choice = 0;
                return 0;
            }
            self.flag = 0;
            return 0xE;
        }
        0xD
    }

    /// L'avance de la roue, faite par son dessin à chaque tour où elle se montre
    /// (`AdvMainMenuDrawWheel`) : le rayon vers 0, l'échelle vers `0x1000`, la rotation ; rend
    /// ce que le dessin lit.
    pub fn wheel_step(&mut self) -> WheelPose {
        let angle = self.angle & 0xFF000;
        let radius_before = self.radius;
        if self.scale != 0x1000 {
            self.scale += if self.radius < 1 { 0x400 } else { -0x400 };
        }
        if self.radius != 0 {
            self.radius += if self.radius < 1 { 0x8000 } else { -0x8000 };
        }
        let pose = WheelPose {
            angle,
            radius_before,
            radius: self.radius,
            scale: self.scale,
            open_mark: self.open_mark,
        };
        if self.remaining >> 12 != 0 {
            if self.remaining >> 12 < 1 {
                self.remaining += 0x2000;
                self.angle -= 0x4000;
                if self.remaining > 0 {
                    self.angle = 0;
                    self.remaining = 0;
                }
            } else {
                self.remaining -= 0x2000;
                self.angle += 0x4000;
                if self.remaining < 0 {
                    self.angle = 0;
                    self.remaining = 0;
                }
            }
            if self.remaining == 0 {
                self.angle = i32::from(self.choice) * -0x24546;
                match self.choice {
                    1 => self.angle += 0x1000,
                    6 => self.angle -= 0x1000,
                    _ => {}
                }
            }
        }
        pose
    }
}
