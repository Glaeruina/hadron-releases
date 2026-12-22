//! L'objet en 3D de l'écran Items (EXP-067, partie b) : la vue de l'objet (`ItemView`), sa
//! file de chargement, la caméra des menus et la caméra libre de la scène commune (`HubScene`
//! en mode 2), tour par tour.
//!
//! Image : une vitrine tournante. Quand on choisit un objet, la vitrine s'éteint, on va
//! chercher l'objet dans la réserve (six petites tâches, une par tour), puis on rallume :
//! l'objet est posé droit, face à la caméra, immobile. Toucher l'écran, ou appuyer sur L, X ou
//! Y, fait glisser les cadres et libère la caméra : X + croix tourne l'objet, L + haut / bas
//! avance ou recule la caméra, Y + croix déplace le point visé. Toucher l'écran rejoue
//! l'animation de l'objet, s'il en a une.
//!
//! Ce que fait le jeu `[CRA][code lu ; CONFIRMÉ EXP-067]` (fiche :
//! `docs/re/systems/item-view.md`) :
//! - `HubSceneUpdate`, à chaque tour : le mode du présentoir (`RoboViewerRunMode` : 9 attend,
//!   10 caméra libre), **une** tâche de la file (`JobQueueRunHead`), l'œil de la caméra
//!   (`ViewCamUpdateOrbit`), puis `ItemViewDraw` : un pas du mouvement, et, objet en marche,
//!   un pas de ses 4 animations et son dessin ;
//! - au changement d'objet (`HubSceneSwapShownPartReset`), la file est vidée, l'objet éteint,
//!   la fiche relue, et six tâches posées : archive, modèle, animations, cadrage, mouvement
//!   fixe, mise en marche. L'objet réapparaît donc au 6ᵉ tour après celui du changement.
//!
//! Le jeu fait un tour toutes les deux images (30 par seconde) ; une animation avance d'une
//! image par tour.

use std::collections::VecDeque;

use hadron_fx::{Angle, Matrix33};

use crate::adventure::keys;

/// Les drapeaux de la vue (`ItemView + 0x00`) qu'emploie l'écran Items.
pub mod flags {
    /// En marche : l'objet est dessiné et ses animations avancent (`ItemViewSetActive(1)`).
    pub const ACTIVE: u32 = 0x4;
    /// Un mouvement est choisi (`ItemViewSetMotion`).
    pub const MOVING: u32 = 0x8;
    /// Mouvement fixe : la rotation suit seulement les angles (`0x1000`).
    pub const FIXED: u32 = 0x1000;
    /// Mouvement animé : les animations jouent selon le genre de la fiche (`0x80000`).
    pub const ANIMATED: u32 = 0x80000;
    /// Le tour qui ralentit (`0x100000`), le mouvement de l'annonce d'une pièce obtenue.
    pub const SPIN: u32 = 0x10_0000;
    /// Le tour régulier (`0x400`), la boîte de la boutique de dioramas : le lacet perd `0x40`
    /// à chaque pas.
    pub const TURN: u32 = 0x400;
    /// La rotation interpolée (`0x800`) : les angles vont vers 0 en `0x14` images (l'ouverture
    /// d'une boîte, `BoxOpenStart`).
    pub const ROTATE: u32 = 0x800;
    /// Le mouvement est fini (`0x1000000`, `ItemViewMotionDone`).
    pub const MOTION_DONE: u32 = 0x100_0000;
}

/// Le tour qui ralentit (`ItemViewSetMotion(0x100000)`, `ItemViewStepMotion`) `[CRA][code
/// lu]` : il part à `0x2000` par pas, perd `0x70` à chaque pas jusqu'à `0x100` ; il s'arrête
/// sur le lacet 0 quand plus de `0x28000` ont été parcourus et que le lacet repasse 0.
const SPIN_START: u16 = 0x2000;
const SPIN_BRAKE: u16 = 0x70;
const SPIN_SLOWEST: u16 = 0x100;
const SPIN_LENGTH: u32 = 0x28000;

/// La durée de la rotation interpolée (`ItemViewStepMotion`, `RotTweenStart(…, 0x14, …)`), en
/// images.
const ROTATE_FRAMES: i32 = 0x14;

/// Les drapeaux d'un lecteur d'animation (`+0x04` des 16 octets d'un lecteur).
mod play {
    pub const LOOP: u32 = 1;
    pub const PLAYING: u32 = 2;
    pub const FINISHED: u32 = 4;
}

/// Un pas de la caméra libre : l'angle de l'objet (`0x1FE`), le point visé (0,25), la distance
/// (0,75) ; les bornes du point visé (±16,0) et de la distance (13,0 à 45,0) (`0x020FF2A4` à
/// `0x020FF2C0`, `0x020FF1CC`, `0x020FF1D4`) `[CRA][code lu ; CONFIRMÉ EXP-067]`, sauf
/// les bornes du point visé, jamais atteintes dans les relevés `[code lu]`.
const TURN_STEP: u16 = 0x1FE;
const PAN_STEP: i32 = 0x400;
const PAN_LIMIT: i32 = 0x10000;
const ZOOM_STEP: i32 = 0xC00;
const DISTANCE_MIN: i32 = 0xD000;
const DISTANCE_MAX: i32 = 0x2D000;

const ONE: i32 = 0x1000;

/// Ce que la vue lit de la fiche `perform/item` de l'objet et de son archive `item/<nom>.lz`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemSetup {
    /// Le nom de la fiche (`ITM00`) : celui de l'archive à charger.
    pub name: String,
    /// Fiche `+0x10` : la distance de la caméra (20.12).
    pub camera_distance: i32,
    /// Fiche `+0x14` : la hauteur du point visé (20.12).
    pub camera_height: i32,
    /// Fiche `+0x18` : le tangage de départ de l'objet.
    pub pitch: u16,
    /// Fiche `+0x1C` : le genre d'animation (0 aucune, 1 d'une traite, 2 en deux temps).
    pub anim_kind: i32,
    /// Fiche `+0x20` : l'image (20.12) du premier arrêt d'une animation de genre 2.
    pub pause_frame: i32,
    /// Le nombre d'images de chaque animation de l'archive, dans l'ordre des lecteurs
    /// (`+0x60` `itm.nsbca`, `+0x70` `itm.nsbta`, `+0x80` `itm.nsbva`, `+0x90` `itm.nsbma`) ;
    /// `None` : pas de fichier.
    pub anim_lengths: [Option<u16>; 4],
}

/// Un lecteur d'animation (16 octets : objet d'animation, drapeaux, longueur, vitesse).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnimPlayer {
    /// L'animation est-elle liée (pointeur `+0x00` non nul) ?
    pub bound: bool,
    /// L'image courante (20.12) : celle de l'objet d'animation.
    pub frame: i32,
    /// Les drapeaux (`play`) : 1 boucle, 2 en lecture, 4 finie.
    pub flags: u32,
    /// La longueur (20.12) : nombre d'images × 4 096 (`AnimPlayOnce`).
    pub length: i32,
    /// La vitesse (20.12), 1,0.
    pub speed: i32,
}

impl AnimPlayer {
    /// `AnimRestart` : en lecture depuis l'image 0, « finie » effacé.
    fn restart(&mut self) {
        if self.bound {
            self.flags = (self.flags | play::PLAYING) & !play::FINISHED;
            self.frame = 0;
        }
    }

    /// `AnimResume` : en lecture sans changer d'image.
    fn resume(&mut self) {
        if self.bound {
            self.flags = (self.flags | play::PLAYING) & !play::FINISHED;
        }
    }

    /// `AnimStop` : ni en lecture, ni finie.
    fn stop(&mut self) {
        self.flags &= !(play::PLAYING | play::FINISHED);
    }

    /// `AnimAdvanceClamp` : en lecture, l'image avance de la vitesse ; au bout, sans boucle,
    /// elle reste juste avant la fin (longueur − 1, en 20.12) et l'animation est « finie ».
    fn advance(&mut self) {
        if self.flags & play::PLAYING == 0 {
            return;
        }
        self.frame += self.speed;
        if self.speed > 0 && self.frame >= self.length {
            if self.flags & play::LOOP != 0 {
                self.frame = 0;
            } else {
                self.frame = self.length - 1;
                self.flags |= play::FINISHED;
            }
        }
    }

    /// L'image à dessiner (entière) : celle que la NitroSystem tire de l'image 20.12.
    pub fn whole_frame(&self) -> u16 {
        (self.frame >> 12) as u16
    }
}

/// Les six tâches qu'un changement d'objet pose dans la file (mode 2), dans l'ordre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// `ItemViewJobLoadArchive` : charge `item/<nom>.lz`.
    LoadArchive,
    /// `ItemViewJobInitModel` : prépare le modèle `itm.nsbmd`.
    InitModel,
    /// `ItemViewJobStartAnims` : lie les animations (genres 1 et 2).
    StartAnims,
    /// `ItemViewJobCamFrame` : cadre la caméra d'après la fiche.
    CamFrame,
    /// `ItemViewJobMotion1000` : le mouvement fixe.
    FixedMotion,
    /// `func_ov000_02106b90` : le tour qui ralentit (mode 4).
    SpinMotion,
    /// `ItemViewSetMotion400` : le tour régulier (mode 1, la boutique de dioramas).
    TurnMotion,
    /// `ItemViewJobActivate` : met l'objet en marche.
    Activate,
}

/// Les cinq tâches de l'annonce d'une pièce obtenue (`HubSceneOpenScreen`, mode 4, objet) :
/// ni animations, ni cadrage avant la file.
const ANNOUNCE_JOBS: [Job; 5] = [
    Job::LoadArchive,
    Job::InitModel,
    Job::CamFrame,
    Job::SpinMotion,
    Job::Activate,
];

/// Les cinq tâches de la boutique de dioramas (`HubSceneOpenScreen` et
/// `HubSceneSwapShownPart`, mode 1, écran 14) : ni animations ; le tour régulier.
const SHOP_JOBS: [Job; 5] = [
    Job::LoadArchive,
    Job::InitModel,
    Job::CamFrame,
    Job::TurnMotion,
    Job::Activate,
];

const JOBS: [Job; 6] = [
    Job::LoadArchive,
    Job::InitModel,
    Job::StartAnims,
    Job::CamFrame,
    Job::FixedMotion,
    Job::Activate,
];

/// La vue de l'objet (`ItemView`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemView {
    /// `+0x00` : les drapeaux ([`flags`]).
    pub flags: u32,
    /// `+0x04` : 1 une fois les animations préparées.
    pub started: bool,
    /// `+0x08` : l'état des animations : 0 aucune, 4 prêtes ou finies, 1 en lecture, 2 en
    /// pause (genre 2), 3 reprises.
    pub anim_state: i32,
    /// `+0xA0`, `+0xA2` : le tangage et le lacet de l'objet.
    pub pitch: u16,
    pub yaw: u16,
    /// `+0xA8` : la rotation de dessin, `RotX(tangage) · RotY(lacet)` (lignes, 20.12).
    pub rotation: [i32; 9],
    /// `+0xE8` : le chemin parcouru par le tour qui ralentit ; `+0xEC` : sa vitesse.
    pub spin: u32,
    pub spin_speed: u16,
    /// `+0x60`, `+0x70`, `+0x80`, `+0x90` : les lecteurs des animations `nsbca`, `nsbta`,
    /// `nsbva`, `nsbma`.
    pub players: [AnimPlayer; 4],
    /// Les animations sont attachées au modèle (`ItemViewBindAnims`, genres 1 et 2) ; défait
    /// par `ItemViewStopAnims` au changement d'objet.
    pub anims_attached: bool,
    /// L'interpolation de rotation (`+0xCC`, `RotTweenStart`) : son horloge (images) et les
    /// angles de départ (tangage, lacet, roulis) ; `None` : inactive.
    tween: Option<(i32, [u16; 3])>,
}

impl ItemView {
    /// `ItemViewSetActive`.
    fn set_active(&mut self, on: bool) {
        if on {
            self.flags |= flags::ACTIVE;
            self.rotation = Matrix33::IDENTITY.0;
        } else {
            self.flags = 0;
            self.started = false;
            self.anim_state = 0;
        }
    }

    /// `ItemViewSetMotion` pour les deux mouvements de l'écran Items.
    fn set_motion(&mut self, motion: u32, sheet: &ItemSetup) {
        // `RotTweenStop`.
        self.tween = None;
        match motion {
            flags::ROTATE => {
                self.flags = (self.flags & flags::ACTIVE) | flags::ROTATE | flags::MOVING;
            }
            flags::FIXED => {
                self.flags = (self.flags & flags::ACTIVE) | flags::FIXED | flags::MOVING;
                self.yaw = 0;
                self.pitch = sheet.pitch;
            }
            flags::TURN => {
                self.flags = (self.flags & flags::ACTIVE) | flags::TURN | flags::MOVING;
                self.yaw = 0;
                self.pitch = sheet.pitch;
            }
            flags::SPIN => {
                self.flags = (self.flags & flags::ACTIVE) | flags::SPIN | flags::MOVING;
                self.spin = 0;
                self.yaw = 0;
                self.pitch = sheet.pitch;
                self.spin_speed = SPIN_START;
            }
            flags::ANIMATED => {
                if !matches!(sheet.anim_kind, 1 | 2) {
                    return; // genre 0 : rien ne change.
                }
                self.started = true;
                self.flags = (self.flags & flags::ACTIVE) | flags::ANIMATED | flags::MOVING;
                match (sheet.anim_kind, self.anim_state) {
                    (_, 4) => {
                        self.players.iter_mut().for_each(AnimPlayer::restart);
                        self.anim_state = 1;
                    }
                    (2, 2) => {
                        self.players.iter_mut().for_each(AnimPlayer::resume);
                        self.anim_state = 3;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// `ItemViewStartAnimsByKind` : genres 1 et 2, chaque lecteur effacé puis lié à son
    /// animation s'il y en a une, sans la lancer (`AnimPlayOnce` mode 0 ne pose pas « en
    /// lecture ») ; l'état passe à 4.
    fn start_anims(&mut self, sheet: &ItemSetup) {
        self.started = true;
        self.anim_state = 0;
        if matches!(sheet.anim_kind, 1 | 2) {
            for (player, length) in self.players.iter_mut().zip(sheet.anim_lengths) {
                *player = match length {
                    Some(n) => AnimPlayer {
                        bound: true,
                        frame: 0,
                        flags: 0,
                        length: i32::from(n) << 12,
                        speed: ONE,
                    },
                    None => AnimPlayer::default(),
                };
            }
            self.anims_attached = true;
            self.anim_state = 4;
        }
    }

    fn stop_all(&mut self) {
        self.players.iter_mut().for_each(AnimPlayer::stop);
    }

    fn any_finished(&self) -> bool {
        self.players
            .iter()
            .any(|p| p.bound && p.flags & play::FINISHED != 0)
    }

    /// `ItemViewStepMotion`, après un tour de `frames` images, puis la rotation.
    fn step_motion(&mut self, sheet: Option<&ItemSetup>, frames: i32) {
        if self.flags & flags::MOVING == 0 {
            return;
        }
        if self.flags & (flags::TURN | flags::FIXED) == 0 && self.flags & flags::ROTATE != 0 {
            // `RotTweenStep` : inactive, elle part (sans rotation à ce pas) ; sinon l'horloge
            // avance de la durée du tour, poids `EaseSine`, angles mélangés vers 0 ; au bout,
            // le mouvement est fini `[CRA][code lu ; CONFIRMÉ EXP-073 : 11 pas à 2 images]`.
            let Some((clock, from)) = self.tween.as_mut() else {
                self.tween = Some((0, [self.pitch, self.yaw, 0]));
                return;
            };
            *clock += frames;
            let (t, from) = (*clock, *from);
            let w = crate::ending::ease(t, ROTATE_FRAMES);
            self.pitch = crate::part_view::lerp_angle(w, from[0], 0);
            self.yaw = crate::part_view::lerp_angle(w, from[1], 0);
            if t >= ROTATE_FRAMES {
                self.tween = None;
                self.flags = (self.flags & !(flags::ROTATE | flags::MOVING)) | flags::MOTION_DONE;
            }
        } else if self.flags & flags::TURN != 0 {
            self.yaw = self.yaw.wrapping_sub(0x40);
        } else if self.flags & flags::SPIN != 0 {
            let before = self.yaw;
            self.yaw = self.yaw.wrapping_add(self.spin_speed);
            self.spin += u32::from(self.spin_speed);
            self.spin_speed = self.spin_speed.saturating_sub(SPIN_BRAKE).max(SPIN_SLOWEST);
            if self.spin > SPIN_LENGTH && before > 0x8000 && self.yaw < 0x8000 {
                self.yaw = 0;
                self.flags &= !(flags::SPIN | flags::MOVING);
            }
        } else if self.flags & flags::FIXED == 0 {
            if self.flags & flags::ANIMATED == 0 {
                return;
            }
            let kind = sheet.map_or(0, |s| s.anim_kind);
            let pause = sheet.map_or(0, |s| s.pause_frame);
            match (kind, self.anim_state) {
                (1, 1) | (2, 1) | (2, 3) if self.any_finished() => {
                    self.stop_all();
                    self.anim_state = 4;
                }
                // `AnimGetFrame` du lecteur `+0x60` (0 sans animation).
                (2, 1) if self.players[0].frame >= pause => {
                    self.stop_all();
                    self.anim_state = 2;
                }
                _ => {}
            }
        }
        let (p, y) = (Angle::from_raw(self.pitch), Angle::from_raw(self.yaw));
        let x = Matrix33::rot_x(p.sin(), p.cos());
        self.rotation = x.concat(Matrix33::rot_y(y.sin(), y.cos())).0;
    }
}

/// La caméra des menus (`ViewCam`), pour ce que l'écran Items en emploie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuCam {
    /// `+0x04` : l'œil.
    pub eye: [i32; 3],
    /// `+0x10` : le point visé.
    pub target: [i32; 3],
    /// `+0x1C` : le haut.
    pub up: [i32; 3],
    /// `+0x4C` : la distance œil – point visé.
    pub distance: i32,
    /// `+0x50` : l'inclinaison, le lacet, le roulis (et un 4ᵉ, nul).
    pub angles: [u16; 4],
}

impl Default for MenuCam {
    /// `ViewCamInitDefault` : distance 30,0, œil (0 ; 10,0 ; 37,0), angles nuls.
    fn default() -> Self {
        Self {
            eye: [0, 10 * ONE, 37 * ONE],
            target: [0; 3],
            up: [0, ONE, 0],
            distance: 30 * ONE,
            angles: [0; 4],
        }
    }
}

/// `(v × k + 0x800) >> 12` sur 64 bits signés.
fn times(v: i32, k: i32) -> i32 {
    ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32
}

impl MenuCam {
    /// `ViewCamFrameByKind(0, 14, fiche)` : cadrage immédiat d'un objet.
    fn frame_item(&mut self, sheet: &ItemSetup) {
        self.distance = sheet.camera_distance;
        self.angles = [0x1000, 0, 0, 0];
        self.target = [0, sheet.camera_height, 0];
    }

    /// `ViewCamUpdateOrbit` (roulis nul) : l'œil à `distance` du point visé, incliné de
    /// l'angle 0 et tourné du lacet 1, chaque produit arrondi ; le haut vertical.
    fn update_orbit(&mut self) {
        let (p, y) = (
            Angle::from_raw(self.angles[0]),
            Angle::from_raw(self.angles[1]),
        );
        let (sp, cp) = (p.sin().raw(), p.cos().raw());
        let (sy, cy) = (y.sin().raw(), y.cos().raw());
        let flat = times(cp, self.distance);
        let t = self.target;
        self.eye = [
            t[0] + times(flat, sy),
            times(sp, self.distance) + t[1],
            t[2] + times(flat, cy),
        ];
        self.up = [0, ONE, 0];
    }
}

/// L'effet d'ouverture d'une boîte (`OpenEffect*`, `+0x1944` de la scène, modèle
/// `OPEN_EFF`) `[CRA][code lu]` : allumé (drapeau 4), il monte à chaque dessin (le mot `+0x9C`,
/// la hauteur de sa position) de `0x200` (mode `0x400`) ou de `0xA0` × 1, 3, 5… (mode `0x800`),
/// et ses animations, jouées une fois, avancent d'une image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenEffect {
    /// Les drapeaux : 4 allumé, 8 en mouvement, `0x400` ou `0x800` le mode.
    pub flags: u32,
    /// La position (`+0x98`) ; ses angles (`+0xB4` à `+0xB8`) restent nuls.
    pub position: [i32; 3],
    /// Le compteur du mode `0x800` (`+0xB0`).
    counter: i32,
    /// Les lecteurs (os, textures, visibilité, couleurs), liés au chargement (`AnimPlayOnce(…,
    /// 1, …)` : en lecture, sans boucle).
    pub players: [AnimPlayer; 4],
}

impl OpenEffect {
    /// `OpenEffectInit` : les animations de longueurs `lengths` liées, en lecture.
    pub fn new(lengths: [Option<u16>; 4]) -> Self {
        let players = lengths.map(|length| match length {
            Some(n) => AnimPlayer {
                bound: true,
                frame: 0,
                flags: play::PLAYING,
                length: i32::from(n) << 12,
                speed: ONE,
            },
            None => AnimPlayer::default(),
        });
        Self {
            players,
            ..Self::default()
        }
    }

    /// Allumé ou éteint.
    pub fn active(&self) -> bool {
        self.flags & 4 != 0
    }

    /// `OpenEffectSetActive` : éteint, les drapeaux à 0 ; allumé, le drapeau 4 et les
    /// animations relancées.
    pub fn set_active(&mut self, on: bool) {
        if on {
            self.flags |= 4;
            self.players.iter_mut().for_each(AnimPlayer::restart);
        } else {
            self.flags = 0;
        }
    }

    /// `OpenEffectSetMode`.
    pub fn set_mode(&mut self, mode: u32) {
        match mode {
            0x400 => self.flags = (self.flags & 4) | 0x408,
            0x800 => {
                self.flags = (self.flags & 4) | 0x808;
                self.counter = 0;
            }
            _ => {}
        }
    }

    /// `OpenEffectDraw` sans le dessin : `OpenEffectStep`, puis, allumé, les animations.
    fn draw_step(&mut self) {
        if self.flags & 8 != 0 {
            if self.flags & 0x400 != 0 {
                self.position[1] += 0x200;
            } else if self.flags & 0x800 != 0 {
                self.counter += 1;
                let n = self.counter;
                self.counter = n + 1;
                self.position[1] += n * 0xA0;
            }
        }
        if self.active() {
            self.players.iter_mut().for_each(AnimPlayer::advance);
        }
    }
}

/// Ce qu'un tour a fait, pour l'écran qui mène la scène.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemTour {
    /// Le présentoir vient de passer en caméra libre (mode 9 → 10) : les cadres 2D glissent
    /// hors de l'écran (`RoboViewerModeInfoWait`).
    pub free_cam_started: bool,
    /// L'objet a été dessiné à ce tour.
    pub drawn: bool,
}

/// La scène de l'objet : la vue, la caméra, le présentoir, la file de tâches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemScene {
    pub view: ItemView,
    pub camera: MenuCam,
    /// Le présentoir en caméra libre (`+0x1900` = 10), sinon en attente (9).
    pub free_cam: bool,
    /// La boutique de dioramas (mode 1) et l'annonce d'une pièce obtenue (mode 4) : le
    /// présentoir ne fait rien (état 0).
    idle: bool,
    /// La fiche chargée (`LoadPerformFileProxy(14, …)`).
    sheet: Option<ItemSetup>,
    /// La file (`JobQueue`).
    jobs: VecDeque<Job>,
    /// La durée du tour en images (`FramesSinceLastTick`), que lit la rotation interpolée.
    pub frames: i32,
    /// La caméra en orbite (`ViewCamSetOrbitMode`) : ce que `HubViewCamTweenStep` ajoute à
    /// chaque tour à la hauteur du point visé (`+0x14`) : 800 en mode `0x4000`, `0x340` en mode
    /// `0x8000` ; 0 hors de l'ouverture d'une boîte.
    pub orbit_rise: i32,
    /// L'effet d'ouverture (la boutique de dioramas), dessiné après l'objet.
    pub effect: OpenEffect,
    /// L'archive dont le modèle est prêt (`ItemViewInitModel`) : le nom de sa fiche.
    model: Option<String>,
}

impl ItemScene {
    /// La première fiche, à l'ouverture de l'écran (`HubSceneOpenScreen`, mode 2) : la caméra
    /// est cadrée tout de suite, puis les six tâches.
    pub fn open(&mut self, sheet: ItemSetup) {
        self.jobs.clear();
        self.view.set_active(false);
        self.camera.frame_item(&sheet);
        self.sheet = Some(sheet);
        self.free_cam = false;
        self.jobs.extend(JOBS);
    }

    /// L'annonce d'une pièce obtenue (`HubSceneOpenScreenFresh`, mode 4, objet) : une scène
    /// neuve, la fiche lue, puis les cinq tâches ; l'objet tourne en ralentissant.
    pub fn open_announce(sheet: ItemSetup) -> Self {
        let mut scene = Self {
            sheet: Some(sheet),
            idle: true,
            ..Self::default()
        };
        scene.jobs.extend(ANNOUNCE_JOBS);
        scene
    }

    /// La boutique de dioramas ouverte sur la boîte `sheet` (`HubSceneOpenScreenFresh`, mode 1,
    /// écran 14) : l'objet éteint, la caméra cadrée tout de suite, puis les cinq tâches.
    pub fn open_shop(sheet: ItemSetup) -> Self {
        let mut scene = Self {
            idle: true,
            ..Self::default()
        };
        scene.camera.frame_item(&sheet);
        scene.sheet = Some(sheet);
        scene.jobs.extend(SHOP_JOBS);
        scene
    }

    /// Une autre boîte dans la boutique (`HubSceneSwapShownPartReset`, mode 1) : l'archive
    /// démontée, l'objet éteint si la file était vide, la fiche relue, la file refaite.
    pub fn show_shop(&mut self, sheet: ItemSetup) {
        self.model = None;
        if self.jobs.is_empty() {
            self.view.set_active(false);
        }
        self.sheet = Some(sheet);
        self.jobs.clear();
        self.jobs.extend(SHOP_JOBS);
    }

    /// Un autre objet choisi (`HubSceneSwapShownPartReset`, mode 2) : file vidée, animations
    /// détachées, objet éteint, fiche relue, retour au mode 9, six tâches.
    pub fn show(&mut self, sheet: ItemSetup) {
        self.jobs.clear();
        self.view.stop_all();
        self.view.anims_attached = false;
        self.model = None;
        // La file vient d'être vidée : `JobQueueIsIdle` vaut 1, l'objet est éteint.
        self.view.set_active(false);
        self.sheet = Some(sheet);
        self.free_cam = false;
        self.jobs.extend(JOBS);
    }

    /// Amélioration PC (13.6, Items au large) : la caméra libre quittée sans quitter l'écran,
    /// l'objet remis comme au premier jour (animations, cadrage, pose droite).
    pub fn leave_free_cam(&mut self) {
        self.free_cam = false;
        for job in [Job::StartAnims, Job::CamFrame, Job::FixedMotion] {
            self.run(job);
        }
    }

    /// Une case vendue (`GarageInfoAbortIfNoPart`, mode 1 : `GarageInfoViewsStopByMode`) :
    /// l'objet éteint, la file vidée ; l'archive reste montée.
    pub fn stop(&mut self) {
        self.view.set_active(false);
        self.jobs.clear();
    }

    /// `RoboViewerFreeCamKeyHeld` : en caméra libre, L, X ou Y tenu ; la liste ne fait alors
    /// pas son pas.
    pub fn list_frozen(&self, held: u16) -> bool {
        self.free_cam && held & (keys::L | keys::X | keys::Y) != 0
    }

    /// La fiche de l'objet en cours (chargée ou en chargement).
    pub fn sheet(&self) -> Option<&ItemSetup> {
        self.sheet.as_ref()
    }

    /// Le nom de l'archive dont le modèle est prêt à dessiner, s'il y en a une.
    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    /// L'objet est-il dessiné (en marche) ?
    pub fn drawn(&self) -> bool {
        self.view.flags & flags::ACTIVE != 0
    }

    /// Un tour de `HubSceneUpdate` pour l'objet : `held` et `pressed` (mots de touches du jeu),
    /// `touched` (le stylet vient de toucher l'écran), `touching` (il est posé).
    pub fn tour(&mut self, held: u16, pressed: u16, touched: bool, touching: bool) -> ItemTour {
        let mut out = ItemTour::default();
        // 1. Le présentoir (`RoboViewerRunMode`).
        if self.idle {
        } else if !self.free_cam {
            // Mode 9 (`RoboViewerModeInfoWait`) : objet en marche, L, X, Y ou le stylet.
            let keyed = pressed & (keys::L | keys::X | keys::Y) != 0;
            if self.drawn() && (keyed || touched) {
                self.free_cam = true;
                out.free_cam_started = true;
                if touched {
                    self.animate();
                }
            }
        } else if touched {
            self.animate();
        } else if !touching {
            self.free_cam_keys(held);
        }
        // 2. Une tâche de la file.
        if let Some(job) = self.jobs.pop_front() {
            self.run(job);
        }
        // 3. La caméra (`HubViewCamTweenStep`, `ViewCamUpdateOrbit`), puis 4. `ItemViewDraw`.
        self.camera.target[1] += self.orbit_rise;
        self.camera.update_orbit();
        self.view.step_motion(self.sheet.as_ref(), self.frames);
        if self.drawn() {
            self.view.players.iter_mut().for_each(AnimPlayer::advance);
            out.drawn = true;
        }
        // 5. `OpenEffectDraw`.
        self.effect.draw_step();
        out
    }

    /// `BoxOpenStart` : la boîte se redresse (`ItemViewSetMotion(0x800)`).
    pub fn box_rotate(&mut self) {
        if let Some(sheet) = self.sheet.clone() {
            self.view.set_motion(flags::ROTATE, &sheet);
        }
    }

    /// `ViewCamFrameByKind(0, 13, fiche)` : le cadrage immédiat d'un diorama (distance et
    /// hauteur de sa fiche, inclinaison `0x1000`), après `ViewCamReset`.
    pub fn frame_diorama(&mut self, distance: i32, height: i32) {
        self.camera.distance = distance;
        self.camera.angles = [0x1000, 0, 0, 0];
        self.camera.target = [0, height, 0];
    }

    /// `ItemViewMotionDone`.
    pub fn motion_done(&self) -> bool {
        self.view.flags & flags::MOTION_DONE != 0
    }

    /// `BoxOpenModeLanded` : les animations de la boîte liées (`ItemViewBindAnims(0)`, une fois)
    /// puis relancées depuis l'image 0 (`ItemViewAnimsRestart`).
    pub fn box_open_anims(&mut self) {
        let Some(sheet) = self.sheet.clone() else {
            return;
        };
        for (player, length) in self.view.players.iter_mut().zip(sheet.anim_lengths) {
            *player = match length {
                Some(n) => AnimPlayer {
                    bound: true,
                    frame: 0,
                    flags: play::PLAYING,
                    length: i32::from(n) << 12,
                    speed: ONE,
                },
                None => AnimPlayer::default(),
            };
        }
        self.view.anims_attached = true;
    }

    /// `ViewCamSetOrbitMode(0x4000)` ou `(0x8000)` : la caméra monte de `rise` par tour ; au
    /// début du mode 3 (`BoxOpenModeOpening`), son point visé posé en `target`.
    pub fn box_orbit(&mut self, rise: i32, target: Option<[i32; 3]>) {
        self.orbit_rise = rise;
        if let Some(t) = target {
            self.camera.target = t;
        }
    }

    /// `ItemViewAnyAnimFinished`.
    pub fn anims_finished(&self) -> bool {
        self.view.any_finished()
    }

    /// `ItemViewSetMotion(0x80000)`.
    fn animate(&mut self) {
        if let Some(sheet) = &self.sheet {
            self.view.set_motion(flags::ANIMATED, sheet);
        }
    }

    /// Mode 10 (`0x02029B7C`), touches tenues : L avant tout, puis Y, puis X.
    fn free_cam_keys(&mut self, held: u16) {
        let on = |k: u16| held & k != 0;
        let cam = &mut self.camera;
        if on(keys::L) {
            if on(keys::UP) {
                cam.distance = (cam.distance - ZOOM_STEP).max(DISTANCE_MIN);
            } else if on(keys::DOWN) {
                cam.distance = (cam.distance + ZOOM_STEP).min(DISTANCE_MAX);
            }
        } else if on(keys::Y) {
            if on(keys::UP) {
                cam.target[1] = (cam.target[1] + PAN_STEP).min(PAN_LIMIT);
            } else if on(keys::DOWN) {
                cam.target[1] = (cam.target[1] - PAN_STEP).max(-PAN_LIMIT);
            }
            if on(keys::LEFT) {
                cam.target[0] = (cam.target[0] - PAN_STEP).max(-PAN_LIMIT);
            } else if on(keys::RIGHT) {
                cam.target[0] = (cam.target[0] + PAN_STEP).min(PAN_LIMIT);
            }
        } else if on(keys::X) {
            let view = &mut self.view;
            if on(keys::UP) {
                view.pitch = view.pitch.wrapping_sub(TURN_STEP);
            } else if on(keys::DOWN) {
                view.pitch = view.pitch.wrapping_add(TURN_STEP);
            }
            if on(keys::LEFT) {
                view.yaw = view.yaw.wrapping_sub(TURN_STEP);
            } else if on(keys::RIGHT) {
                view.yaw = view.yaw.wrapping_add(TURN_STEP);
            }
        }
    }

    /// Une tâche de la file ; chacune finit en un tour.
    fn run(&mut self, job: Job) {
        let Some(sheet) = self.sheet.clone() else {
            return;
        };
        match job {
            Job::LoadArchive => {}
            Job::InitModel => self.model = Some(sheet.name.clone()),
            Job::StartAnims => self.view.start_anims(&sheet),
            Job::CamFrame => self.camera.frame_item(&sheet),
            Job::FixedMotion => self.view.set_motion(flags::FIXED, &sheet),
            Job::SpinMotion => self.view.set_motion(flags::SPIN, &sheet),
            Job::TurnMotion => self.view.set_motion(flags::TURN, &sheet),
            Job::Activate => self.view.set_active(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(kind: i32, pause: i32, lengths: [Option<u16>; 4]) -> ItemSetup {
        ItemSetup {
            name: "ITM99".into(),
            camera_distance: 20 * ONE,
            camera_height: 0,
            pitch: 0,
            anim_kind: kind,
            pause_frame: pause,
            anim_lengths: lengths,
        }
    }

    /// Ouvre la scène et la mène jusqu'à l'objet en marche ; rend le nombre de tours.
    fn until_drawn(s: &mut ItemScene) -> usize {
        (1..20).find(|_| s.tour(0, 0, false, false).drawn).unwrap()
    }

    #[test]
    fn the_item_appears_at_the_sixth_tour() {
        let mut s = ItemScene::default();
        s.open(sheet(0, 0, [None; 4]));
        assert_eq!(until_drawn(&mut s), 6);
        // L'œil : 20,0 à l'inclinaison 0x1000 (22,5°), comme le relevé (0 ; 31 340 ; 75 680).
        assert_eq!(s.camera.eye, [0, 31340, 75680]);
        assert_eq!(s.view.rotation, Matrix33::IDENTITY.0);
        s.show(sheet(0, 0, [None; 4]));
        assert!(!s.drawn());
        assert_eq!(until_drawn(&mut s), 6);
    }

    #[test]
    fn the_shop_box_turns_steadily_from_the_fifth_tour() {
        let mut s = ItemScene::open_shop(sheet(0, 0, [None; 4]));
        assert_eq!(until_drawn(&mut s), 5);
        // Le mouvement part un tour avant la mise en marche : deux pas faits quand elle paraît.
        assert_eq!(s.view.yaw, 0u16.wrapping_sub(0x80));
        s.tour(0, 0, false, false);
        assert_eq!(s.view.yaw, 0u16.wrapping_sub(0xC0));
        // Une autre boîte, file vide : éteinte, puis de nouveau au 5ᵉ tour, le lacet repris à 0.
        s.show_shop(sheet(0, 0, [None; 4]));
        assert!(!s.drawn());
        assert_eq!(until_drawn(&mut s), 5);
        assert_eq!(s.view.yaw, 0u16.wrapping_sub(0x80));
    }

    #[test]
    fn the_announced_item_spins_slower_then_stops_facing_us() {
        let mut s = ItemScene::open_announce(sheet(0, 0, [None; 4]));
        assert_eq!(until_drawn(&mut s), 5);
        // Le mouvement part un tour avant la mise en marche : deux pas faits quand il apparaît.
        assert_eq!((s.view.yaw, s.view.spin_speed), (0x2000 + 0x1F90, 0x1F20));
        // Il tourne en ralentissant, puis s'arrête sur le lacet 0 après plus de 0x28000.
        let mut tours = 0;
        while s.view.flags & flags::MOVING != 0 {
            s.tour(keys::X, keys::X, true, true);
            tours += 1;
            assert!(tours < 1000);
        }
        assert!(s.view.spin > SPIN_LENGTH && !s.free_cam);
        assert_eq!((s.view.yaw, s.view.rotation), (0, Matrix33::IDENTITY.0));
    }

    #[test]
    fn a_kind_two_animation_pauses_then_resumes_then_restarts() {
        let mut s = ItemScene::default();
        s.open(sheet(2, 3 * ONE, [Some(5), None, None, Some(5)]));
        until_drawn(&mut s);
        // Le toucher : caméra libre, lecture depuis 0 ; une image par tour.
        let t = s.tour(0, 0, true, true);
        assert!(t.free_cam_started && s.free_cam);
        assert_eq!((s.view.anim_state, s.view.players[0].frame), (1, ONE));
        s.tour(0, 0, false, false);
        s.tour(0, 0, false, false);
        assert_eq!(s.view.players[0].frame, 3 * ONE);
        // Arrêt à l'image 3 au tour suivant.
        s.tour(0, 0, false, false);
        assert_eq!((s.view.anim_state, s.view.players[0].frame), (2, 3 * ONE));
        // Reprise jusqu'au bout (5 × 4 096 − 1), puis état 4 ; le toucher suivant relance.
        s.tour(0, 0, true, true);
        assert_eq!(s.view.anim_state, 3);
        s.tour(0, 0, false, false);
        s.tour(0, 0, false, false);
        assert_eq!(s.view.players[3].frame, 5 * ONE - 1);
        assert_eq!(s.view.anim_state, 4);
        s.tour(0, 0, true, true);
        assert_eq!((s.view.anim_state, s.view.players[0].frame), (1, ONE));
    }

    #[test]
    fn the_free_camera_turns_zooms_and_pans_within_bounds() {
        let mut s = ItemScene::default();
        s.open(sheet(0, 0, [None; 4]));
        until_drawn(&mut s);
        s.tour(keys::X, keys::X, false, false);
        assert!(s.free_cam && s.list_frozen(keys::X));
        s.tour(keys::X | keys::RIGHT | keys::DOWN, 0, false, false);
        assert_eq!((s.view.pitch, s.view.yaw), (TURN_STEP, TURN_STEP));
        for _ in 0..100 {
            s.tour(keys::L | keys::DOWN, 0, false, false);
            s.tour(keys::Y | keys::UP | keys::LEFT, 0, false, false);
        }
        assert_eq!(s.camera.distance, DISTANCE_MAX);
        assert_eq!(s.camera.target, [-PAN_LIMIT, PAN_LIMIT, 0]);
        // Un autre objet : mode 9, caméra et angles remis par les tâches.
        s.show(sheet(0, 0, [None; 4]));
        assert!(!s.free_cam);
        until_drawn(&mut s);
        assert_eq!((s.camera.distance, s.view.yaw), (20 * ONE, 0));
    }
}
