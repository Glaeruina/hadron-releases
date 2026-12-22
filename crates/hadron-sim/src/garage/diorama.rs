//! La colonne *Diorama* du Garage (EXP-067, Garage, G6) : *View Diorama* (état 1, la caméra
//! libre), *Pose Robo* (états 2 *POSE*, 3 *TURN*, 4 *PARTS*) et leurs questions (états `0xE`
//! « Reset pose? » et `0xF` « Reset camera? »).
//!
//! Image : une figurine dans sa maquette. Les deux écrans partagent un objet de sprites (les
//! boutons du bas, la flèche de sortie) et un seul aiguillage d'événements (`GarageDioEvent`,
//! `0x020ECD80`) ; les gestionnaires d'état ne font que choisir un événement.
//!
//! Ici, la logique des écrans (états, tâches, sons) ; la caméra, la pose et le dessin viennent
//! ensuite. Fiche : `docs/re/systems/garage-diorama.md`.

use super::Touch;
use super::top::{Sprite, Step};
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};

/// Les bits des effets d'un sprite (`SpriteObjStartEffect`).
mod bits {
    pub const SHOWN: u32 = 4;
    pub const EFFECT: u32 = 8;
    pub const IN: u32 = 0x400;
    pub const OUT: u32 = 0x800;
}

/// Les sons communs de ces écrans `[CRA][code lu ; CONFIRMÉ EXP-067 G6 a]`.
pub mod sounds {
    pub const OK: u8 = 7;
    pub const BACK: u8 = 8;
    pub const MOVE: u8 = 9;
    /// La question posée (Select).
    pub const QUESTION: u8 = 14;
    /// Une pièce, la jauge ou le Robo saisis au stylet.
    pub const GRAB: u8 = 0x18;
    /// Un bouton de *PARTS* (l'animation de la pièce).
    pub const PART: u8 = 23;
    /// La caméra qui tourne (en boucle tant qu'on tient).
    pub const TURN: u8 = 0x1B;
    /// La caméra qui avance (en boucle tant qu'on tient).
    pub const MOVE_CAM: u8 = 0x1C;
}

/// Les places des sprites (fx, repos puis montré), main droite puis main gauche.
pub mod places {
    const fn p(x: i32, y: i32) -> (i32, i32) {
        (x << 12, y << 12)
    }
    /// La flèche de sortie, en bas à gauche (comme celle de l'établi).
    pub const ARROW: [[(i32, i32); 2]; 2] = [[p(-16, 200), p(16, 176)], [p(272, 200), p(240, 176)]];
}

/// L'écran ouvert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// *View Diorama* (état 1).
    View,
    /// *Pose Robo* (états 2 à 4).
    Pose,
}

/// L'écran de *Diorama* (`GarageScene + 0xFC`, `0x7B4` octets, et l'objet des sprites
/// `+0x7268`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diorama {
    pub screen: Screen,
    /// La page d'aide de l'écran du haut (`+0x104`) : 4 *Camera* ; 1 à 3 *General* de *POSE*,
    /// *TURN*, *PARTS* ; 5 à 7 *Posing*, *Turn*, *Parts*.
    pub page: u8,
    /// Le mode du diorama (`+0x120`) : 0 *ON*, 1 *OFF*, 2 transparent.
    pub mode: u8,
    /// Les icônes du bas montrées (`+0x124`).
    pub icons: bool,
    /// Les pièces de base (`+0x128`, X en *POSE*).
    pub base_parts: bool,
    /// L'état d'avant la question (`+0x10C`).
    pub prior: i32,
    /// La boucle de son de la caméra en cours (`+0x248`) : 0 aucune, 1 tourner, 2 avancer.
    pub loop_sound: u8,
    /// Les sons communs arrêtés à ce tour (`CommonSeStop(n, 0)`), dans l'ordre ; le Garage les
    /// prend.
    pub stops: Vec<u8>,
    /// La flèche de sortie (`+0x1CFC`).
    pub arrow: Sprite,
    pub left_hand: bool,
    /// Le stylet posé (`+0x8A0`) et les angles d'alors (`+0x88C`) : la rotation au stylet.
    pub touch_start: (i32, i32),
    pub touch_angles: (u16, u16),
    /// La caméra des menus pendant l'écran.
    pub cam: Cam,
    /// Les autres groupes de sprites de l'objet de la pose.
    pub sprites: super::dio_sprites::DioSprites,
    /// La question : *Yes* choisi (`+0x108`), ses boutons montrés, le cadre (effets de fond de
    /// l'écran 0, `GarageBgEffectWaitEnd`).
    pub choice: bool,
    pub choices_shown: bool,
    pub fx: crate::bg_effect::BgEffects,
    /// *PARTS* : le sens rangé de chaque pièce (`HiRobo + 0x2BB4`) et celui qu'elle montre.
    pub part_dirs: [bool; 4],
    pub part_shown: [bool; 4],
    /// Le repère du Robo dans le diorama (équipement `+0x505C`) et sa hauteur (`+0x5064`).
    pub slot: i32,
    pub height: i32,
    /// *POSE* : chercher une poignée au dessin (bit 4 de `+0xFC`), le geste en cours (bit
    /// `0x8000`), l'os allumé (`+0x24C` à `+0x258` : sens, os, niveau).
    pub search: bool,
    pub grab: Option<super::pose_edit::Grab>,
    /// L'os saisi (`+0x130`) : 0 à l'ouverture, l'os pendant un geste, `0x7FFF` après le lâcher
    /// `[CRA][CONFIRMÉ EXP-067 G6 d2 : relevé]` ; la silhouette du haut allume sa case.
    pub held: i32,
    /// L tenu quand on a répondu *Yes* (`+0x110`).
    pub reset_l: bool,
    /// *TURN* : la saisie du Robo (bit `0x10000`) ou de la jauge (`0x20000`), le toucher de
    /// départ (`+0x23C`) et le dernier y de la jauge (`+0x242`).
    pub turn: Option<(bool, (i32, i32), i32)>,
    pub glow: Option<(usize, bool, i32)>,
    /// Le défilement de BG1 du bas posé ce tour (`ViewCamScrollBgByYaw` : −(lacet signé) / 256,
    /// seulement quand le pavé tourne le lacet ; ni le stylet ni les transitions).
    pub scrolled: Option<u16>,
}

/// `ViewCamScrollBgByYaw` (`0x02100EAC`) : −(lacet de la caméra, signé) / 256, vers zéro, sur
/// les 9 bits du registre `[CRA][CONFIRMÉ EXP-067 G6 d4 : registres relevés]`.
pub fn bg1_scroll(yaw: u16) -> u16 {
    (-(i32::from(yaw as i16) / 256)) as u16 & 0x1FF
}

impl Diorama {
    /// `GarageDioEvent(1)` (*Pose Robo*) ou `(2)` (*View Diorama*) : l'écran préparé, la flèche
    /// qui entre ; rend le nombre de tâches prises (la flèche qui entre en prend une ; *Pose*,
    /// la transition de la caméra une autre).
    pub fn open(screen: Screen, left_hand: bool, cam: Cam) -> (Self, i32) {
        let hand = usize::from(left_hand);
        let arrow = Sprite {
            pos: places::ARROW[hand][0],
            cell: 4,
            ..Default::default()
        };
        let mut dio = Self {
            screen,
            page: 0,
            mode: 0,
            icons: true,
            base_parts: false,
            prior: 0,
            loop_sound: 0,
            stops: Vec::new(),
            arrow,
            left_hand,
            touch_start: (0, 0),
            touch_angles: (0, 0),
            cam,
            sprites: super::dio_sprites::DioSprites::new(left_hand),
            choice: true,
            choices_shown: false,
            fx: Default::default(),
            part_dirs: [false; 4],
            part_shown: [false; 4],
            slot: 0,
            height: 0,
            search: false,
            grab: None,
            held: 0,
            reset_l: false,
            turn: None,
            glow: None,
            scrolled: None,
        };
        effect(&mut dio.arrow, bits::IN);
        dio.set_page(if screen == Screen::Pose { 5 } else { 4 });
        // `GarageDioEvent(1)` : l'onglet *Pose Robo*, la légende, les boutons et leur curseur,
        // l'étiquette *DIORAMA* et son interrupteur, le bouton de la pose spéciale ;
        // `GarageDioEvent(2)` : l'onglet *Camera*.
        use super::dio_sprites::{DioSprites, IN};
        let sp = &mut dio.sprites;
        sp.header_tab.cell = if screen == Screen::Pose { 0 } else { 1 };
        DioSprites::slide(&mut sp.header_tab, IN);
        if screen == Screen::Pose {
            DioSprites::slide(&mut sp.caption, IN);
            DioSprites::slide(&mut sp.buttons, IN);
            sp.cursor_shown = true;
            sp.cursor_cell = 1;
            sp.cursor_dy = -0x10 << 12;
            DioSprites::slide(&mut sp.label, IN);
            sp.badge_shown = true;
            DioSprites::slide(&mut sp.side_tab, IN);
        }
        (dio, if screen == Screen::Pose { 2 } else { 1 })
    }

    /// `GaragePoseObjUpdate` : un pas des sprites ; rend vrai quand la flèche finit son
    /// glissement (une tâche rendue).
    pub fn sprites_step(&mut self, frames: i32) -> bool {
        self.sprites.step(frames);
        let [rest, shown] = places::ARROW[usize::from(self.left_hand)];
        let done = self.arrow.slide(rest, shown, frames) == Step::Done;
        self.arrow.pulse_step(frames);
        done
    }

    /// La flèche touchée (`TouchHitSprite12` : posé à moins de 12 pixels).
    pub fn arrow_hit(&self, touch: Touch) -> bool {
        touch.pressed() && near(self.arrow.pos, touch, 12)
    }

    /// La flèche pressée (`0x02110AB8(5)`, pulsation).
    pub fn press_arrow(&mut self) {
        self.arrow.cell = 5;
        self.arrow.pulse = Some(None);
    }

    /// `0x0210BFF4` : à la sortie, les icônes rangées si elles étaient montrées ; rend vrai si
    /// la flèche est partie en glissement.
    pub fn leave(&mut self) {
        use super::dio_sprites::{DioSprites, OUT};
        let sp = &mut self.sprites;
        // `0x0210BFF4` : icônes montrées, les boutons, la flèche, *DIORAMA*, le bouton de la
        // pose spéciale sortent ; l'onglet d'en-tête toujours.
        if self.icons {
            effect(&mut self.arrow, bits::OUT);
            DioSprites::slide(&mut sp.buttons, OUT);
            DioSprites::slide(&mut sp.label, OUT);
            DioSprites::slide(&mut sp.side_tab, OUT);
        }
        DioSprites::slide(&mut sp.header_tab, OUT);
        // `0x0210BE5C` : le diorama montré, le panneau et la jauge ; les boutons de *PARTS*, et
        // leurs marques cachées.
        if self.mode != 1 {
            DioSprites::slide(&mut sp.panel, OUT);
            DioSprites::slide(&mut sp.gauge, OUT);
        }
        for s in &mut sp.parts {
            DioSprites::slide(s, OUT);
        }
        sp.marks_shown = false;
    }
}

/// `SpriteObjStartEffect` : l'interpolation arrêtée, le groupe affine abandonné (une pulsation
/// en cours s'arrête) `[CRA][code lu ; CONFIRMÉ EXP-067 G6 d4]`.
fn effect(sprite: &mut Sprite, effect: u32) {
    sprite.flags = effect | bits::SHOWN | bits::EFFECT;
    sprite.tween = Default::default();
    sprite.pulse = None;
}

fn near(pos: (i32, i32), touch: Touch, r: i32) -> bool {
    let (dx, dy) = ((touch.x << 12) - pos.0, (touch.y << 12) - pos.1);
    let r = r << 12;
    dx >= -r && dx < r && dy >= -r && dy < r
}

/// La caméra des menus (`ViewCam`, contrôleur `+0xC`) telle que la mènent ces écrans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cam {
    /// Le mode de calcul (`ViewCamUpdateByMode`) : 0 l'œil sur l'orbite du point visé, 1 le
    /// point visé devant l'œil.
    pub cam_mode: i32,
    pub eye: [i32; 3],
    pub target: [i32; 3],
    pub up: [i32; 3],
    /// La rotation de la vue (`+0x28`, lignes : côté, haut, arrière).
    pub rot: [i32; 9],
    pub distance: i32,
    /// Tangage, lacet, roulis, 4e (`+0x50`).
    pub angles: [u16; 4],
    /// Le compteur de tenue (`+0xBC`) et l'état (`+0xC0`) qui le remet à 0 quand il change.
    pub hold: i32,
    pub state: i32,
    /// La transition des angles seuls (`0x200000`) : horloge, durée, de, vers.
    pub turn: Option<(i32, i32, [u16; 4], [u16; 4])>,
    /// La transition complète (`0x100000`, *View Robo*).
    pub full: Option<CamTween>,
    /// Le mode du contrôleur (`+0`) : 0 la caméra libre, 1 l'orbite de *View Robo*.
    pub ctrl_mode: i32,
    /// La caméra montrée figée (`+8`, copie en `+0x1B4`) : œil, point visé, haut.
    pub latch: Option<([i32; 3], [i32; 3], [i32; 3])>,
    /// La caméra sauvée (`+0xE0`) en passant au mode 2.
    pub saved: Option<Saved>,
}

/// Les bornes et vitesses des caméras de ces écrans (`0x020FF1DC` à `0x020FF29C`).
mod speeds {
    /// *View* : avancer (compteur jusqu'à 90, rampe de 10 %, au plus `0x2000`).
    pub const MOVE: (i32, i32) = (90, 0x2000);
    /// *View*, Y tenu : tourner (jusqu'à 90, au plus `0x3FB`).
    pub const TURN_Y: (i32, i32) = (90, 0x3FB);
    /// *View*, X tenu : tourner (jusqu'à 60, au plus `0x3FB`).
    pub const TURN_X: (i32, i32) = (60, 0x3FB);
    /// Le tangage, borné de `0xD000` à `0x3000` (signé).
    pub const PITCH: (i16, i16) = (-0x3000, 0x3000);
    /// L'œil, borné (`ViewCamCtrlApply`, modes 0 et 1) : X et Z à ±200, Y à ±100.
    pub const EYE_XZ: i32 = 0xC8000;
    pub const EYE_Y: i32 = 0x64000;
    /// *Pose*, L + haut et bas : la distance (jusqu'à 60, au plus `0x1800`), bornée de 13,0
    /// à 45,0 (`ViewCamFreeDistanceMin`, `…Max`).
    pub const ZOOM: (i32, i32) = (60, 0x1800);
    pub const ZOOM_MIN: i32 = 0xD000;
    pub const ZOOM_MAX: i32 = 0x2D000;
}

const ONE: i32 = 4096;

impl Cam {
    /// La caméra telle que le menu la laisse.
    pub fn from_menu(eye: [i32; 3], target: [i32; 3], distance: i32, angles: [u16; 4]) -> Self {
        let mut cam = Self {
            cam_mode: 1,
            eye,
            target,
            up: [0, ONE, 0],
            rot: [ONE, 0, 0, 0, ONE, 0, 0, 0, ONE],
            distance,
            angles,
            hold: 0,
            state: 0,
            turn: None,
            full: None,
            ctrl_mode: 0,
            latch: None,
            saved: None,
        };
        cam.apply();
        cam
    }

    /// `ViewCamSetState` : un autre état remet le compteur de tenue à 0.
    fn set_state(&mut self, state: i32) {
        if self.state != state {
            self.state = state;
            self.hold = 0;
        }
    }

    /// `CamHoldCounterStep` puis `CamSpeedRamp` : le compteur monte de 2 (borné), la vitesse
    /// va de 10 % à 100 % du maximum.
    fn speed(&mut self, (max_hold, max): (i32, i32)) -> i32 {
        self.hold = (self.hold + 2).min(max_hold);
        let pct = 10 + (100 - 10) * self.hold / max_hold;
        max * pct / 100
    }

    /// `GarageViewCamMoveForward`, `…MoveSide` : l'œil glisse le long d'un axe normalisé.
    fn slide(&mut self, axis: [i32; 3], v: i32) {
        let d = Vec3::from_raw(axis)
            .normalize()
            .scale(Fx32::from_raw(v))
            .raw();
        for (e, d) in self.eye.iter_mut().zip(d) {
            *e += d;
        }
    }

    /// `ViewCamUpdateByMode` puis la borne de l'œil (`ViewCamCtrlApply`).
    pub fn apply(&mut self) {
        if self.latch.is_some() {
            return;
        }
        if self.cam_mode == 0 {
            self.update_orbit();
        } else if self.cam_mode == 1 {
            let p = Angle::from_raw(self.angles[0]);
            let y = Angle::from_raw(self.angles[1]);
            let m = Matrix33::rot_x(p.sin(), p.cos()).concat(Matrix33::rot_y(y.sin(), y.cos()));
            self.rot = m.0;
            self.up = [m.0[3], m.0[4], m.0[5]];
            let d = mult_vec33([0, 0, -self.distance], &m.0);
            self.target = std::array::from_fn(|k| self.eye[k] + d[k]);
        }
        let clamp = |v: i32, b: i32| v.clamp(-b, b);
        self.eye = [
            clamp(self.eye[0], speeds::EYE_XZ),
            clamp(self.eye[1], speeds::EYE_Y),
            clamp(self.eye[2], speeds::EYE_XZ),
        ];
    }

    /// `ViewCamTweenUpdate` pour la transition des angles seuls (`ViewCamTweenStepAngles` :
    /// poids linéaire `temps << 12 / durée`).
    pub fn tween_step(&mut self, frames: i32) {
        if let Some((clock, length, from, to)) = self.turn.as_mut() {
            *clock += frames;
            if *clock < *length {
                let w = (*clock << 12) / *length;
                // `RotTweenLerpAngles` : trois angles ; le 4e reçoit un reste de la pile du jeu
                // (jamais lu par la caméra), gardé ici tel quel.
                for k in 0..3 {
                    self.angles[k] = crate::part_view::lerp_angle(w, from[k], to[k]);
                }
            } else {
                self.angles = *to;
                self.turn = None;
            }
        }
    }
}

/// `MTX_MultVec33` : le vecteur ligne `v` fois la matrice `m`, chaque somme décalée une fois.
fn mult_vec33(v: [i32; 3], m: &[i32; 9]) -> [i32; 3] {
    std::array::from_fn(|j| {
        let s = i64::from(v[0]) * i64::from(m[j])
            + i64::from(v[1]) * i64::from(m[3 + j])
            + i64::from(v[2]) * i64::from(m[6 + j]);
        (s >> 12) as i32
    })
}

/// Ce que la manette a demandé à *View Diorama* (`GarageViewPadRead`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewAction {
    None,
    /// B : la sortie (`0x7D`).
    Exit,
    /// Select : la question (`0x91`).
    Question,
    /// A : les icônes montrées (vrai, `0x81`) ou cachées (`0x80`).
    Icons(bool),
    /// X pressé : *View Robo* (`0x8E`).
    ViewRobo,
    /// Rien d'autre hors de X tenu (`0x8F`) : le mode 0.
    Free,
}

impl Diorama {
    /// `GarageStateView` sans la flèche : le stylet qui tourne la caméra (`0x020EBF70`), puis la
    /// manette (`GarageViewPadRead`), puis la boucle de son (`0x020EAE20`).
    pub fn view_step(
        &mut self,
        pad: &crate::adventure::Pad,
        touch: Touch,
        sounds: &mut Vec<u8>,
    ) -> ViewAction {
        use crate::adventure::keys;
        let mut cam = self.cam;
        let cam = &mut cam;
        let before = self.loop_sound;
        self.loop_sound = 0;
        self.view_touch(cam, touch);
        let held = pad.held;
        let mut acted = false;
        let mut moved = false;
        let mut plain = true;
        if held & keys::X != 0 {
            cam.set_state(2);
            moved = self.view_turn(cam, held, speeds::TURN_X, false);
            acted = true;
            plain = false;
        } else if held & keys::L != 0 {
            cam.set_state(4);
            if held & keys::DOWN != 0 {
                let v = cam.speed(speeds::MOVE);
                cam.eye[1] -= v;
                moved = true;
            } else if held & keys::UP != 0 {
                let v = cam.speed(speeds::MOVE);
                cam.eye[1] += v;
                moved = true;
            }
            if held & (keys::LEFT | keys::RIGHT) != 0 {
                let v = cam.speed(speeds::MOVE);
                let v = if held & keys::LEFT != 0 { -v } else { v };
                cam.slide([cam.rot[0], cam.rot[1], cam.rot[2]], v);
                moved = true;
            }
            if moved {
                self.loop_sound = 2;
            }
            acted = true;
        } else if held & keys::Y != 0 {
            cam.set_state(1);
            if !touch.down {
                moved = self.view_turn(cam, held, speeds::TURN_Y, true);
            }
            acted = true;
        } else {
            if held & (keys::UP | keys::DOWN) != 0 {
                let v = cam.speed(speeds::MOVE);
                let v = if held & keys::DOWN != 0 { v } else { -v };
                cam.slide([cam.rot[6], 0, cam.rot[8]], v);
                moved = true;
                cam.set_state(3);
            }
            if held & (keys::LEFT | keys::RIGHT) != 0 {
                let v = cam.speed(speeds::MOVE);
                let v = if held & keys::LEFT != 0 { -v } else { v };
                cam.slide([cam.rot[0], cam.rot[1], cam.rot[2]], v);
                moved = true;
                cam.set_state(3);
            }
            if moved {
                self.loop_sound = 2;
                acted = true;
            }
        }
        // `0x8F` posé d'avance hors de X tenu : `GarageDioEvent(0x1E)`, le mode 0.
        let mut action = if plain {
            ViewAction::Free
        } else {
            ViewAction::None
        };
        if plain || pad.pressed & keys::X == 0 {
            if !acted {
                if pad.pressed & keys::B != 0 {
                    action = ViewAction::Exit;
                } else if pad.pressed & 4 != 0 {
                    action = ViewAction::Question;
                } else if pad.pressed & keys::A != 0 {
                    action = ViewAction::Icons(!self.icons);
                }
            }
        } else {
            action = ViewAction::ViewRobo;
        }
        if moved {
            // `0x02100450` : la caméra bouge, la copie montrée est oubliée.
            cam.latch = None;
        }
        if !moved {
            cam.set_state(0);
        }
        if action == ViewAction::Free {
            cam.set_ctrl_mode(0);
        }
        self.cam = *cam;
        // La boucle de son (`0x020EAE20`) : 0x1B tourner, 0x1C avancer, à leur début.
        self.loop_sound_step(before, sounds);
        action
    }

    /// `0x020E690C` (Y tenu) et `0x020E6A6C` (X tenu) : tangage et lacet ; le lacet tourne
    /// dans un sens opposé de l'un à l'autre.
    fn view_turn(&mut self, cam: &mut Cam, held: u16, speed: (i32, i32), y: bool) -> bool {
        use crate::adventure::keys;
        let mut moved = false;
        let (lo, hi) = speeds::PITCH;
        if held & keys::DOWN != 0 {
            let s = cam.speed(speed) as i16;
            cam.angles[0] = (cam.angles[0] as i16).wrapping_sub(s).max(lo) as u16;
            moved = true;
        } else if held & keys::UP != 0 {
            let s = cam.speed(speed) as i16;
            cam.angles[0] = (cam.angles[0] as i16).wrapping_add(s).min(hi) as u16;
            moved = true;
        }
        let left: i16 = if y { 1 } else { -1 };
        if held & (keys::LEFT | keys::RIGHT) != 0 {
            let s = cam.speed(speed) as i16;
            let s = if held & keys::LEFT != 0 {
                s * left
            } else {
                -s * left
            };
            cam.angles[1] = (cam.angles[1] as i16).wrapping_add(s) as u16;
            self.scrolled = Some(bg1_scroll(cam.angles[1]));
            moved = true;
        }
        if moved {
            self.loop_sound = 1;
        }
        moved
    }

    /// `0x020EBF70` : le stylet posé garde sa place et les angles ; tenu, les angles visés
    /// (départ − 128 × écart, le tangage borné) atteints par une transition de 10 tours.
    fn view_touch(&mut self, cam: &mut Cam, touch: Touch) {
        if touch.pressed() {
            self.touch_start = (touch.x, touch.y);
            self.touch_angles = (cam.angles[0], cam.angles[1]);
        } else if touch.down {
            let (x0, y0) = self.touch_start;
            let step = |d: i32| (d.wrapping_mul(-0x80_0000) as u32 >> 16) as u16;
            let mut to = cam.angles;
            to[1] = self.touch_angles.1.wrapping_add(step(touch.x - x0));
            let pitch = self.touch_angles.0.wrapping_add(step(touch.y - y0)) as i16;
            let (lo, hi) = speeds::PITCH;
            to[0] = pitch.clamp(lo, hi) as u16;
            cam.turn = Some((0, 10, cam.angles, to));
            self.loop_sound = 1;
        } else {
            cam.turn = None;
        }
    }
}

/// Les boutons de la question (`GaragePoseChoice`, `+0x2470`) : *No* puis *Yes*, leur place
/// (pixels) et le rectangle du stylet autour (`0x0204AC24` : ±24 en largeur, ±10 en hauteur).
pub const CHOICES: [(i32, i32); 2] = [(84, 128), (172, 128)];

/// La réponse à la question (`0x020E6270`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    None,
    Yes,
    No,
}

impl Diorama {
    /// Select : la question (`GarageDioEvent(9 ou 10)`) : l'état d'avant gardé, le cadre qui
    /// s'ouvre (effet de fond de l'écran 0, plan 3, 10 images : une tâche), *Yes* choisi.
    pub fn ask(&mut self, state: i32) {
        self.prior = state;
        self.fx.open(crate::bg_effect::state::OPEN, 10, 8);
        self.choice = true;
    }

    /// Le tour de la question (`0x020EEBB0` : le stylet sur un bouton, sinon
    /// `0x020E6270` : B *No*, A le choix, gauche ou droite l'échangent, son 9).
    pub fn question_step(
        &mut self,
        pad: &crate::adventure::Pad,
        touch: Touch,
        sounds: &mut Vec<u8>,
    ) -> Answer {
        use crate::adventure::keys;
        if touch.pressed() && self.choices_shown {
            for (k, &(x, y)) in CHOICES.iter().enumerate() {
                let (dx, dy) = (touch.x - x, touch.y - y);
                if (-24..24).contains(&dx) && (-10..10).contains(&dy) {
                    return if k == 1 { Answer::Yes } else { Answer::No };
                }
            }
        }
        let mut answer = Answer::None;
        if pad.pressed & keys::B != 0 {
            answer = Answer::No;
        } else if pad.pressed & keys::A != 0 {
            answer = if self.choice { Answer::Yes } else { Answer::No };
        }
        if pad.pressed & (keys::LEFT | keys::RIGHT) != 0 {
            self.choice = !self.choice;
            self.sprites.choice_highlight(self.choice);
            sounds.push(sounds::MOVE);
            return Answer::None;
        }
        answer
    }

    /// `GarageBgEffectWaitEnd` : le cadre de la question qui finit de s'ouvrir montre les
    /// boutons ; qui finit de se fermer ou de s'ouvrir rend une tâche (vrai).
    pub fn fx_step(&mut self, frames: i32) -> bool {
        self.fx.step(frames);
        match self.fx.state(8) {
            crate::bg_effect::state::CLOSED => true,
            crate::bg_effect::state::OPENED => {
                self.choices_shown = true;
                self.sprites.choice_show(true);
                self.sprites.choice_highlight(true);
                true
            }
            _ => false,
        }
    }

    /// La question rangée (`0x0210C2D8` … `0x0210C194`, dans 10 images) : le cadre se ferme
    /// (une tâche), les boutons cachés ; rend l'état d'avant.
    pub fn close_question(&mut self) -> i32 {
        self.fx.open(crate::bg_effect::state::CLOSE, 10, 8);
        self.choices_shown = false;
        self.sprites.choice_show(false);
        self.prior
    }

    /// « Reset camera » (`0x0210C1E4`) : l'œil par défaut (0 ; 10,0 ; 37,0), les angles à 0.
    pub fn reset_camera(&mut self) {
        self.cam.eye = [0, 10 * ONE, 37 * ONE];
        self.cam.angles = [0; 4];
    }

    /// A : les icônes montrées (`GarageDioEvent(0xD)`) ou cachées (`0xE`) ; rend vrai si la
    /// flèche est partie en glissement d'entrée (une tâche).
    pub fn set_icons(&mut self, show: bool) -> bool {
        self.set_icons_in(show, 1)
    }

    /// Les icônes (`GarageDioEvent(0xD)`, `(0xE)`) dans l'état `state` : la flèche, et hors de
    /// *View Diorama* les boutons et leur curseur, *DIORAMA*, le bouton de la pose spéciale ;
    /// en *TURN* les points, le panneau et la jauge (si le diorama est montré) ; en *PARTS* ses
    /// boutons et leurs marques.
    pub fn set_icons_in(&mut self, show: bool, state: i32) -> bool {
        use super::dio_sprites::{DioSprites, IN, OUT};
        let entered = show && !self.icons;
        let e = if show { IN } else { OUT };
        if show != self.icons {
            effect(&mut self.arrow, if show { bits::IN } else { bits::OUT });
            if state != 1 {
                let sp = &mut self.sprites;
                // Cachées (`GarageDioEvent(0xE)`), les icônes posées sur un groupe (le curseur,
                // l'interrupteur, les points, le curseur de la jauge, les marques) restent
                // montrées et glissent dehors avec lui `[CRA][code lu ; CONFIRMÉ EXP-067 G6 d4]`.
                DioSprites::slide(&mut sp.buttons, e);
                sp.cursor_shown |= show;
                DioSprites::slide(&mut sp.label, e);
                sp.badge_shown |= show;
                DioSprites::slide(&mut sp.side_tab, e);
                let diorama = self.mode != 1;
                if state == 3 {
                    sp.slots_shown |= show;
                    sp.gauge_cursor_shown |= show;
                    if !show || diorama {
                        DioSprites::slide(&mut sp.panel, e);
                        DioSprites::slide(&mut sp.gauge, e);
                    }
                }
                if !show {
                    DioSprites::slide(&mut sp.panel, OUT);
                    DioSprites::slide(&mut sp.gauge, OUT);
                }
                if state == 4 {
                    sp.marks_shown |= show;
                    for s in &mut sp.parts {
                        DioSprites::slide(s, e);
                    }
                }
            }
        }
        self.icons = show;
        entered
    }
}

/// La transition complète de la caméra (`ViewCamTweenStep`, poids en sinus) : l'œil, le point
/// visé, la distance et trois angles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CamTween {
    pub clock: i32,
    pub length: i32,
    pub eye: ([i32; 3], [i32; 3]),
    pub target: ([i32; 3], [i32; 3]),
    pub distance: (i32, i32),
    pub angles: ([u16; 4], [u16; 4]),
}

impl Cam {
    /// `ViewCamUpdateOrbit` : l'œil sur la sphère du point visé, le haut d'après le roulis.
    fn update_orbit(&mut self) {
        let round = |a: i32, b: i32| ((i64::from(a) * i64::from(b) + 0x800) >> 12) as i32;
        let p = Angle::from_raw(self.angles[0]);
        let y = Angle::from_raw(self.angles[1]);
        let r = Angle::from_raw(self.angles[2]);
        let (sp, cp) = (p.sin().raw(), p.cos().raw());
        let (sy, cy) = (y.sin().raw(), y.cos().raw());
        let (sr, cr) = (r.sin().raw(), r.cos().raw());
        let flat = round(cp, self.distance);
        let t = self.target;
        self.eye = [
            t[0] + round(flat, sy),
            round(sp, self.distance) + t[1],
            t[2] + round(flat, cy),
        ];
        self.up = [round(sr, cy), cr, -round(sr, sy)];
    }

    /// `ViewCamCtrlSetMode` entre le mode 0 (la caméra libre, calcul depuis l'œil) et le mode
    /// 1 (l'orbite) ; rend vrai si le mode a changé.
    pub fn set_ctrl_mode(&mut self, mode: i32) -> bool {
        if self.ctrl_mode == mode {
            return false;
        }
        self.cam_mode = if mode == 0 { 1 } else { 0 };
        match (self.ctrl_mode, mode) {
            (0, 1) => {
                // `ViewCamOrbitToFreeLook` : la distance mesurée, le tangage inversé, l'orbite.
                self.distance = Vec3::from_raw(self.target)
                    .distance(Vec3::from_raw(self.eye))
                    .raw();
                self.angles[0] = self.angles[0].wrapping_neg();
                self.update_orbit();
            }
            (1, 0) => {
                // L'orbite posée, la caméra montrée figée (`ViewCamCtrlLatchDisplayCam`), puis
                // `ViewCamFreeLookToOrbit` : le tangage inversé, le calcul depuis l'œil.
                self.update_orbit();
                self.latch = Some((self.eye, self.target, self.up));
                self.angles[0] = self.angles[0].wrapping_neg();
                self.cam_mode = 1;
                self.apply_mode();
                self.cam_mode = 1;
            }
            _ => {}
        }
        self.ctrl_mode = mode;
        self.set_state(0);
        true
    }

    /// Le calcul du mode, sans la borne (`ViewCamUpdateByMode`).
    fn apply_mode(&mut self) {
        if self.cam_mode == 1 {
            let p = Angle::from_raw(self.angles[0]);
            let y = Angle::from_raw(self.angles[1]);
            let m = Matrix33::rot_x(p.sin(), p.cos()).concat(Matrix33::rot_y(y.sin(), y.cos()));
            self.rot = m.0;
            self.up = [m.0[3], m.0[4], m.0[5]];
            let d = mult_vec33([0, 0, -self.distance], &m.0);
            self.target = std::array::from_fn(|k| self.eye[k] + d[k]);
        } else {
            self.update_orbit();
        }
    }

    /// Un tour de la transition complète (`ViewCamTweenUpdate`, `0x100000`) ; rend vrai à sa
    /// fin (5 : une tâche rendue, les animations de la maquette relancées).
    pub fn full_step(&mut self, frames: i32) -> bool {
        let Some(tw) = self.full.as_mut() else {
            return false;
        };
        tw.clock += frames;
        if tw.clock < tw.length {
            let w = crate::ending::ease(tw.clock, tw.length);
            let lerp = |a: i32, b: i32| {
                ((i64::from(a) * i64::from(ONE - w) + 0x800) >> 12) as i32
                    + ((i64::from(b) * i64::from(w) + 0x800) >> 12) as i32
            };
            let (e0, e1) = tw.eye;
            let (t0, t1) = tw.target;
            self.eye = std::array::from_fn(|k| lerp(e0[k], e1[k]));
            self.target = std::array::from_fn(|k| lerp(t0[k], t1[k]));
            self.distance = lerp(tw.distance.0, tw.distance.1);
            for k in 0..3 {
                self.angles[k] = crate::part_view::lerp_angle(w, tw.angles.0[k], tw.angles.1[k]);
            }
            false
        } else {
            self.eye = tw.eye.1;
            self.target = tw.target.1;
            self.distance = tw.distance.1;
            self.angles = tw.angles.1;
            self.full = None;
            true
        }
    }
}

impl Diorama {
    /// X pressé dans *View Diorama* (`GarageDioEvent(0x1D)`) : l'orbite autour de la base du
    /// Robo (`robo`), atteinte par une transition de 30 tours ; rend vrai si une tâche est
    /// prise.
    pub fn view_robo(&mut self, robo: [i32; 3]) -> bool {
        let cam = &mut self.cam;
        if !cam.set_ctrl_mode(1) {
            return false;
        }
        if let Some((eye, target, up)) = cam.latch {
            // La caméra montrée redevient la courante (`+0x1B4` → `+0xC`).
            cam.eye = eye;
            cam.target = target;
            cam.up = up;
            cam.full = None;
            return false;
        }
        // `0x021000B4` : les angles de la base vers l'œil.
        let d = [
            cam.eye[0] - robo[0],
            cam.eye[1] - robo[1],
            cam.eye[2] - robo[2],
        ];
        let dv = Vec3::from_raw(d);
        let (mut angles, distance) = if dv.length().raw() < ONE {
            (cam.angles, ONE)
        } else {
            let yaw = Angle::atan2(Fx32::from_raw(d[0]), Fx32::from_raw(d[2])).raw();
            let n = Angle::from_raw(yaw.wrapping_neg());
            let m = Matrix33::rot_y(n.sin(), n.cos());
            let v = mult_vec33(d, &m.0);
            // (le jeu prend la valeur absolue de x, jamais relue)
            let pitch = Angle::atan2(Fx32::from_raw(v[1]), Fx32::from_raw(v[2])).raw();
            (
                [pitch, yaw, 0, 0],
                Vec3::from_raw(robo).distance(Vec3::from_raw(cam.eye)).raw(),
            )
        };
        let mut eye_to = cam.eye;
        // `0x020FFF80` : le tangage borné ; borné, l'œil visé vient de l'orbite courante.
        let p = angles[0] as i16;
        let (lo, hi) = speeds::PITCH;
        if p < lo || p > hi {
            angles[0] = p.clamp(lo, hi) as u16;
            let mut c = *cam;
            c.update_orbit();
            eye_to = c.eye;
        }
        cam.full = Some(CamTween {
            clock: 0,
            length: 30,
            eye: (cam.eye, eye_to),
            target: (cam.target, robo),
            distance: (cam.distance, distance),
            angles: (cam.angles, angles),
        });
        true
    }
}

impl Cam {
    /// *Pose Robo* ouvert (`GarageDioEvent(1)`) : le mode 2 (la caméra courante sauvée,
    /// l'orbite), puis une transition de 30 tours vers la base du Robo (`robo`), à la distance
    /// et aux angles par défaut (`ViewCamInitDefault` : 30,0, angles nuls) ; depuis la distance
    /// mesurée et le tangage inversé.
    pub fn open_pose(&mut self, robo: [i32; 3]) {
        if self.ctrl_mode == 0 {
            self.saved = Some(Saved {
                eye: self.eye,
                target: self.target,
                up: self.up,
                rot: self.rot,
                distance: self.distance,
                angles: self.angles,
            });
        }
        self.ctrl_mode = 2;
        self.cam_mode = 0;
        self.set_state(0);
        let distance = Vec3::from_raw(self.target)
            .distance(Vec3::from_raw(self.eye))
            .raw();
        let mut from = self.angles;
        from[0] = from[0].wrapping_neg();
        self.full = Some(CamTween {
            clock: 0,
            length: 30,
            eye: (self.eye, self.eye),
            target: (self.target, robo),
            distance: (distance, 30 * ONE),
            angles: (from, [0; 4]),
        });
    }

    /// La sortie de *Pose Robo* (`0x0210BE5C`) : le mode 0, la caméra sauvée rendue
    /// (`ViewCamRestoreSaved`), atteinte par une transition de 30 tours depuis l'orbite
    /// quittée (distance d'alors, tangage inversé) ; rend vrai si une transition part.
    pub fn leave_pose(&mut self) -> bool {
        if self.ctrl_mode != 2 {
            return false;
        }
        let before = *self;
        if let Some(saved) = self.saved.take() {
            self.eye = saved.eye;
            self.target = saved.target;
            self.up = saved.up;
            self.rot = saved.rot;
            self.distance = saved.distance;
            self.angles = saved.angles;
        }
        self.ctrl_mode = 0;
        self.cam_mode = 1;
        self.set_state(0);
        let distance = Vec3::from_raw(self.target)
            .distance(Vec3::from_raw(self.eye))
            .raw();
        let mut from = before.angles;
        from[0] = from[0].wrapping_neg();
        self.full = Some(CamTween {
            clock: 0,
            length: 30,
            eye: (before.eye, self.eye),
            target: (before.target, self.target),
            distance: (before.distance, distance),
            angles: (from, self.angles),
        });
        true
    }
}

/// La caméra sauvée par le contrôleur (`ViewCamSave`, `+0xE0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    pub eye: [i32; 3],
    pub target: [i32; 3],
    pub up: [i32; 3],
    pub rot: [i32; 9],
    pub distance: i32,
    pub angles: [u16; 4],
}

/// Les places des sprites de *Pose Robo* (main droite, pixels) `[CRA][relevé : OAM des états 2D
/// de garage_diorama_pose.keys]`.
pub mod pose_places {
    /// Les rectangles des boutons *POSE*, *TURN*, *PARTS* dans leur groupe (`0x020EC6C4` : x de
    /// −12 à 12 ; y de −28 à −4, de 4 à 28, de 36 à 60).
    pub const BUTTON_Y: [(i32, i32); 3] = [(-28, -4), (4, 28), (36, 60)];
}

/// Ce que demandent les touches et le stylet des états 2 à 4 (`GaragePoseCommonTouch`,
/// `GaragePosePadAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PoseAction {
    None,
    /// Le stylet ou la manette ont agi sans autre suite.
    Blocked,
    /// La flèche ou B : la sortie (`0x7D`).
    Exit,
    /// Un bouton : *POSE*, *TURN*, *PARTS* (états 2, 3, 4).
    Mode(i32),
    /// L'interrupteur *DIORAMA* (cas 8).
    Diorama,
    /// A ou L + gauche / droite : les icônes montrées (vrai) ou cachées.
    Icons(bool),
    /// R : la page d'aide (`0x8D`).
    Page,
    /// X en *POSE* : les pièces de base (`0x8E`, cas `0xF`).
    BaseParts,
    /// Select : la question (`0x91`).
    Question,
    /// Un point de *TURN* (le repère 0 à 2).
    Slot(i32),
    /// Un bouton de *PARTS* (gun, bombe, pod, jambes).
    Part(usize),
    /// Le bouton de la pose spéciale (`0x020EC460`).
    Special,
}

/// Le stylet depuis la place `(x, y)` (fx32) d'un sprite.
fn from_sprite(touch: Touch, (x, y): (i32, i32)) -> (i32, i32) {
    ((touch.x << 12) - x, (touch.y << 12) - y)
}

fn in_circle(touch: Touch, at: (i32, i32)) -> bool {
    let round = |d: i32| ((i64::from(d) * i64::from(d) + 0x800) >> 12) as i32;
    let (dx, dy) = from_sprite(touch, at);
    round(dx) + round(dy) < 0x64000
}

fn in_square(touch: Touch, at: (i32, i32), r: i32) -> bool {
    let (dx, dy) = from_sprite(touch, at);
    let side = -(r << 12)..r << 12;
    side.contains(&dx) && side.contains(&dy)
}

impl Diorama {
    /// `GaragePoseCommonTouch` : la flèche, les trois boutons (tenu dessus : rien d'autre ce
    /// tour), *DIORAMA* ; seulement si les icônes sont là.
    pub fn pose_touch(&self, touch: Touch, state: i32) -> PoseAction {
        if self.arrow_hit(touch) {
            return PoseAction::Exit;
        }
        if !self.icons {
            return PoseAction::None;
        }
        if touch.down {
            for (k, &(y0, y1)) in pose_places::BUTTON_Y.iter().enumerate() {
                let (dx, dy) = from_sprite(touch, self.sprites.buttons.pos);
                let (x, y) = (-(12 << 12)..12 << 12, y0 << 12..y1 << 12);
                if x.contains(&dx) && y.contains(&dy) {
                    if !touch.pressed() {
                        return PoseAction::Blocked;
                    }
                    let to = 2 + k as i32;
                    return if to == state {
                        PoseAction::Blocked
                    } else {
                        PoseAction::Mode(to)
                    };
                }
            }
        }
        if touch.pressed() && in_square(touch, self.sprites.badge_at(), 10) {
            return PoseAction::Diorama;
        }
        let sp = &self.sprites;
        if sp.special && touch.pressed() && in_square(touch, sp.side_tab.pos, 10) {
            return PoseAction::Special;
        }
        PoseAction::None
    }

    /// Les cibles propres à *TURN* (les trois points, montrés avec le diorama) et à *PARTS*.
    pub fn mode_touch(&self, touch: Touch, state: i32) -> PoseAction {
        if !touch.pressed() || !self.icons {
            return PoseAction::None;
        }
        if state == 3 && self.mode != 1 {
            for k in 0..3 {
                if in_circle(touch, self.sprites.slot_at(k)) {
                    return PoseAction::Slot(k as i32);
                }
            }
        }
        if state == 4 {
            for k in 0..4 {
                if in_circle(touch, self.sprites.mark_at(k)) {
                    return PoseAction::Part(k);
                }
            }
        }
        PoseAction::None
    }

    /// `GaragePosePadRead` (stylet levé) : L tenu, haut et bas rapprochent la caméra, gauche
    /// et droite les icônes ; sinon la croix tourne la caméra ; puis B, R, X, Select, A ; enfin
    /// la boucle de son (sons `0x1B`, `0x1C`).
    pub fn pose_pad(
        &mut self,
        pad: &crate::adventure::Pad,
        touch: Touch,
        sounds: &mut Vec<u8>,
    ) -> PoseAction {
        use crate::adventure::keys;
        let before = self.loop_sound;
        self.loop_sound = 0;
        let mut moved = false;
        let mut action = PoseAction::None;
        if !touch.down {
            let held = pad.held;
            let mut done = false;
            if held & keys::L != 0 {
                self.cam.set_state(4);
                if held & keys::UP != 0 {
                    let v = self.cam.speed(speeds::ZOOM);
                    self.cam.distance = (self.cam.distance - v).max(speeds::ZOOM_MIN);
                    self.loop_sound = 2;
                    moved = true;
                } else if held & keys::DOWN != 0 {
                    let v = self.cam.speed(speeds::ZOOM);
                    self.cam.distance = (self.cam.distance + v).min(speeds::ZOOM_MAX);
                    self.loop_sound = 2;
                    moved = true;
                } else if pad.pressed & keys::LEFT != 0 {
                    action = PoseAction::Icons(self.left_hand);
                } else if pad.pressed & keys::RIGHT != 0 {
                    action = PoseAction::Icons(!self.left_hand);
                }
                done = true;
            } else {
                self.cam.set_state(2);
                moved = self.orbit_pad(held);
            }
            if !done {
                let p = pad.pressed;
                if p & keys::B != 0 {
                    action = PoseAction::Exit;
                } else if p & keys::R != 0 {
                    action = PoseAction::Page;
                } else if p & keys::X != 0 {
                    action = PoseAction::BaseParts;
                } else if p & 4 != 0 {
                    action = PoseAction::Question;
                } else if p & keys::A != 0 {
                    action = PoseAction::Icons(!self.icons);
                }
            }
        }
        if !moved {
            self.cam.set_state(0);
            // La caméra immobile : les deux sons arrêtés, à chaque tour.
            self.stops.extend([sounds::TURN, sounds::MOVE_CAM]);
        }
        self.loop_sound_step(before, sounds);
        action
    }

    /// `GaragePosePadRead` appelée pour la flèche de sortie (code `0x7D`) : la croix n'est pas
    /// lue, mais la fin se fait : la caméra immobile (état 0), les deux sons arrêtés,
    /// la boucle de son finie `[CRA][code lu]`.
    pub fn pose_pad_idle(&mut self, sounds: &mut Vec<u8>) {
        let before = self.loop_sound;
        self.loop_sound = 0;
        self.cam.set_state(0);
        self.stops.extend([sounds::TURN, sounds::MOVE_CAM]);
        self.loop_sound_step(before, sounds);
    }

    /// La boucle de son de la caméra (`0x020EAE20`, et la fin de `GaragePosePadRead`), d'un tour
    /// à l'autre : finie, le son d'avant arrêté ; changée, l'ancien arrêté puis le nouveau joué ;
    /// commencée, le nouveau joué `[CRA][code lu]`.
    fn loop_sound_step(&mut self, before: u8, sounds: &mut Vec<u8>) {
        let sound = |s: u8| {
            if s == 1 {
                sounds::TURN
            } else {
                sounds::MOVE_CAM
            }
        };
        match (before, self.loop_sound) {
            (1 | 2, 0) => self.stops.push(sound(before)),
            (0, s @ (1 | 2)) => sounds.push(sound(s)),
            (1, 2) | (2, 1) => {
                self.stops.push(sound(before));
                sounds.push(sound(self.loop_sound));
            }
            _ => {}
        }
    }

    /// `GaragePoseCamOrbitPad` : haut et bas le tangage (borné), gauche et droite le lacet.
    fn orbit_pad(&mut self, held: u16) -> bool {
        use crate::adventure::keys;
        let cam = &mut self.cam;
        let mut moved = false;
        let (lo, hi) = speeds::PITCH;
        if held & keys::DOWN != 0 {
            let s = cam.speed(speeds::TURN_X) as i16;
            cam.angles[0] = (cam.angles[0] as i16).wrapping_sub(s).max(lo) as u16;
            moved = true;
        } else if held & keys::UP != 0 {
            let s = cam.speed(speeds::TURN_X) as i16;
            cam.angles[0] = (cam.angles[0] as i16).wrapping_add(s).min(hi) as u16;
            moved = true;
        }
        if held & keys::LEFT != 0 {
            let s = cam.speed(speeds::TURN_X) as i16;
            cam.angles[1] = (cam.angles[1] as i16).wrapping_sub(s) as u16;
            let y = cam.angles[1];
            self.scrolled = Some(bg1_scroll(y));
            moved = true;
        } else if held & keys::RIGHT != 0 {
            let s = cam.speed(speeds::TURN_X) as i16;
            cam.angles[1] = (cam.angles[1] as i16).wrapping_add(s) as u16;
            let y = cam.angles[1];
            self.scrolled = Some(bg1_scroll(y));
            moved = true;
        }
        if moved {
            self.loop_sound = 1;
        }
        moved
    }
}

impl Diorama {
    /// `EndRoboPartAnimsRequest` : chaque pièce (gun, bombe, pod, jambes) jouée dans le sens
    /// reçu (`stored` faux) ou dans son sens rangé ; une pièce qui change de sens joue son
    /// animation (son 23).
    /// `on` : le drapeau « animée » de chaque pièce (`+0x2B78`…), levé par un changement de sens,
    /// baissé par une demande dans le même sens.
    pub fn part_anims(&mut self, stored: bool, dir: bool, on: &mut [bool], sounds: &mut Vec<u8>) {
        for (k, on) in on.iter_mut().enumerate() {
            let want = if stored { self.part_dirs[k] } else { dir };
            *on = self.part_shown[k] != want;
            if *on {
                self.part_shown[k] = want;
                sounds.push(sounds::PART);
            }
        }
    }

    /// Un bouton de *PARTS* (`GarageDioEvent(0x19 + n)`) : le sens rangé de la pièce change,
    /// son animation part.
    pub fn toggle_part(&mut self, k: usize, on: &mut [bool], sounds: &mut Vec<u8>) {
        // `0x0210FC98(0x80000)` : la marque du bouton pulse.
        self.sprites.mark_pulse[k] = Some(None);
        self.part_dirs[k] = !self.part_dirs[k];
        on[k] = self.part_shown[k] != self.part_dirs[k];
        self.part_shown[k] = self.part_dirs[k];
        sounds.push(sounds::PART);
    }

    /// *DIORAMA* (`GarageDioEvent(8)`, `GarageDioModeNext`) : 0 *ON*, 1 *OFF*, 2 transparent.
    pub fn next_mode(&mut self) {
        self.mode = (self.mode + 1) % 3;
    }

    /// R (`0x8D`) : la page *General* du mode, ou celle du mode (1 ↔ 5, 2 ↔ 6, 3 ↔ 7).
    pub fn swap_page(&mut self) {
        let page = match self.page {
            1..=3 => self.page + 4,
            5..=7 => self.page - 4,
            p => p,
        };
        self.set_page(page);
    }

    /// Une page d'aide (`GarageDioEvent(0x12 à 0x18)`) : la légende du haut prend sa cellule
    /// (`0x021117B8` : `0x12`, `0x14`, `0x16` pour *General* de *POSE*, *TURN*, *PARTS*,
    /// `0x10` pour les pages des modes ; + 1 main gauche ; *Camera* ne la change pas).
    pub fn set_page(&mut self, page: u8) {
        self.page = page;
        let cell = match page {
            1..=3 => 0x10 + 2 * i32::from(page),
            5..=7 => 0x10,
            _ => return,
        };
        self.sprites.caption.cell = cell + i32::from(self.left_hand);
    }

    /// La page d'aide d'un mode (`GarageDioEvent(3 à 5)` : General si on y était).
    pub fn mode_page(&mut self, state: i32) {
        let general = (1..=3).contains(&self.page);
        let k = (state - 2) as u8;
        self.set_page(if general { 1 + k } else { 5 + k });
    }
}

impl Diorama {
    /// La caméra du geste : la caméra courante (œil, haut, point visé).
    pub fn gesture_cam(&self) -> super::pose_edit::GestureCam {
        super::pose_edit::GestureCam {
            eye: self.cam.eye,
            up: self.cam.up,
            target: self.cam.target,
        }
    }

    /// `GaragePoseStep` (*POSE*, chaque tour sans tâche) : le stylet suivi
    /// (`GaragePoseTouchTrack` : posé ou tenu sans geste, chercher ; levé, lâcher), le pas du
    /// geste (`PoseDragStep`), les os recalculés, la lueur.
    pub fn pose_step(
        &mut self,
        robo: &mut super::pose_robo::PoseRobo,
        sockets: &[super::pose_limit::Socket; 4],
        touch: Touch,
    ) {
        self.search = false;
        if touch.pressed() || (touch.down && self.grab.is_none()) {
            self.search = true;
        } else if !touch.down && touch.was_down {
            // `GaragePoseRelease` : les os recalculés, leurs axes et leur départ refaits ; la
            // poitrine (poignée 42) emmène les rotules des bras (`0x020EAACC`).
            robo.update_draw();
            if self.grab.is_some_and(|g| g.handle == 42) {
                robo.update_sockets(sockets, 0..2);
            }
            robo.update_axes();
            robo.commit();
            self.grab = None;
            self.glow = None;
            self.held = 0x7FFF;
        }
        let now = self.gesture_cam();
        if let Some(g) = self.grab.as_mut() {
            if g.wait > 0 {
                g.wait -= 1;
            } else if g.aim_at(touch.x, touch.y) {
                let moved = g.move_joint(robo);
                if moved != 0 {
                    robo.update_draw();
                }
                // La réponse 4 : le geste repart du stylet et de la dernière bonne pose.
                if moved == 2 && robo.constrain(sockets, g) {
                    (g.grabbed, g.cam) = (g.aim, now);
                    let b = &mut robo.bones[g.joint];
                    (b.base_rot, b.base_angles, b.base_draw) = (b.rot, b.angles, b.draw);
                }
            }
        }
        // `PoseJointGlowStep` : la pièce allumée pulse de 0 à 31 par pas de 2.
        if let Some((_, down, level)) = self.glow.as_mut() {
            if !*down {
                *level += 2;
                if *level > 0x1F {
                    *level = 0x1F;
                    *down = true;
                }
            } else {
                *level -= 2;
                if *level < 1 {
                    *level = 0;
                    *down = false;
                }
            }
        }
    }

    /// Au dessin (`GarageTouchPickRoboPart`) : si la recherche est demandée, l'os touché devient
    /// un geste (`0x020E9858`, son `0x18`).
    pub fn pose_pick(
        &mut self,
        robo: &super::pose_robo::PoseRobo,
        touch: Touch,
        picker: &mut dyn super::polish::Picker,
        sounds: &mut Vec<u8>,
    ) {
        if !self.search {
            return;
        }
        let cam = self.gesture_cam();
        let Some((bone, point)) = picker.pick_pose(robo, &cam, touch.x, touch.y) else {
            return;
        };
        if let Some((grab, glow)) = super::pose_edit::grab(robo, bone, point, cam) {
            self.grab = Some(grab);
            self.held = bone as i32;
            self.glow = Some((glow, false, 0));
            sounds.push(sounds::GRAB);
        }
    }
}

impl Cam {
    /// `ViewCamInitDefault` sur la caméra courante : l'œil (0 ; 10,0 ; 37,0), la distance
    /// 30,0, les angles nuls ; le point visé revient au Robo au dessin.
    pub fn reset_default(&mut self) {
        self.eye = [0, 10 * ONE, 37 * ONE];
        self.distance = 30 * ONE;
        self.angles = [0; 4];
        self.full = None;
        self.turn = None;
    }
}

impl Diorama {
    /// *TURN* (`GarageStateTurn`, `GarageTurnTouch`) : saisir la jauge (son `0x18`) ou le Robo
    /// (rectangle 224 × 192, son `0x18`) ; tenu, le Robo tourne ou la hauteur change ; levé, la
    /// rotation est gardée. Rend vrai si le stylet a agi (la manette n'est pas lue).
    pub fn turn_step(
        &mut self,
        robo: &mut super::pose_robo::PoseRobo,
        sockets: &[super::pose_limit::Socket; 4],
        place: &mut [i32; 3],
        touch: Touch,
        sounds: &mut Vec<u8>,
    ) -> bool {
        if touch.pressed() {
            if self.turn.is_none()
                && self.icons
                && self.mode != 1
                && in_square(touch, self.sprites.gauge_cursor_at(self.height), 10)
            {
                self.turn = Some((false, (touch.x, touch.y), touch.y));
                // `0x02110310(0x80000)` : le curseur de la jauge pulse.
                self.sprites.gauge_pulse = Some(None);
                sounds.push(sounds::GRAB);
                return true;
            }
            if (0..224).contains(&touch.x) && (0..192).contains(&touch.y) {
                self.turn = Some((true, (touch.x, touch.y), touch.y));
                sounds.push(sounds::GRAB);
            }
            return true;
        }
        if touch.down {
            let inv = hadron_fx::billboard::inverse_4x3(&self.gesture_cam_matrix())
                .unwrap_or(super::skeleton::IDENTITY);
            match self.turn.as_mut() {
                Some((true, (x0, y0), _)) => {
                    robo.turn(touch.x - *x0, touch.y - *y0, &inv);
                    true
                }
                Some((false, _, last)) => {
                    // `GarageTurnHeightDrag` : plus d'un pixel en y.
                    if (touch.y - *last).abs() > 1 {
                        let h = Fx32::from_raw((0x60 - touch.y) * 0x14000)
                            .div(Fx32::from_raw(0x30000))
                            .raw();
                        place[1] = h.clamp(-0x14000, 0x14000);
                        *last = touch.y;
                    }
                    true
                }
                None => false,
            }
        } else if touch.was_down {
            // Le stylet qui vient de se relever consomme le tour (la croix n'est pas lue), geste
            // en cours ou non `[CRA][code lu]` ; `GarageTurnRelease` : les os recalculés, leurs
            // axes et leur départ refaits.
            if self.turn.take().is_some() {
                robo.update_sockets(sockets, 0..4);
                robo.update_draw();
                robo.update_axes();
                robo.commit();
            }
            true
        } else {
            false
        }
    }

    /// La matrice de la caméra posée au dernier dessin (`g_nnsGlbCamera`).
    fn gesture_cam_matrix(&self) -> [i32; 12] {
        hadron_fx::view::look_at(
            Vec3::from_raw(self.cam.eye),
            Vec3::from_raw(self.cam.up),
            Vec3::from_raw(self.cam.target),
        )
    }
}
