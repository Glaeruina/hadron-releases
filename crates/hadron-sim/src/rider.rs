//! Le Robo dans son dé (Phase 8, sous-étape 5, palier 4). Référence :
//! `docs/experiments/EXP-034-lancement-depuis-le-cube.md`.
//!
//! Image : pendant le canon et le vol, le Robo voyage collé à son dé. Quand le dé s'arrête et
//! s'ouvre, le Robo, tourné comme le dé, joue l'animation de la face du dessus ; marteler les
//! boutons d'action la fait avancer plus vite ; à la dernière image, il sort, et le combat
//! normal (`UpdateRobo`) le reprend.
//!
//! En vrai `[CRA]` (code lu, overlay 2 ; relevé 6) :
//! - phase 1 (`0x020E8A0C`) : chaque Robo est posé à la position de son dé, puis l'état 5 du
//!   gestionnaire met `S + 2` = 1 ([`Rider::follow`], [`Rider::board`]) ;
//! - phases 3 et 4 (`0x020E8588`) : au fond du dé, puis à l'ouverture état 38 et animation de
//!   la face ([`Rider::in_die`]) ;
//! - pas du combat, `S + 2` = 2 (`0x020F3C84`) : horloge, martèlement, sortie
//!   ([`Rider::step`]) ; `S + 2` = 3 : `UpdateRobo` (hors de ce module).
//!
//! Le centre du corps (`S + 0x308`) vient de la pose de l'animation de dé ([`Rider::step`]).

use crate::sound::{RoboSound, SoundRequest};
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};

use crate::animation::Animator;
use crate::die::Die;
use crate::pose::{BodyRig, Clip, body_offset};
use crate::vertical::Vertical;
use crate::walk::{Mover, Walker};

/// Hauteur du Robo au-dessus du fond de son dé (`y du dé − rayon + 5`).
const ABOVE_FLOOR: i32 = 5;
/// Les boutons d'action dont un nouvel appui accélère la sortie (A, B, R, L, X : `0x703`).
pub const ACTION_BUTTONS: u16 = 0x703;
/// Image de l'animation au-delà de laquelle l'horloge ralentit et le martèlement compte (40).
const SLOW_FROM: i32 = 40 << 12;
/// L'état du Robo dans son dé ouvert.
pub const IN_DIE_STATE: i32 = 38;
/// Première case des animations de dé : `DICE_TOP` (37) + face − 1.
pub const DICE_FIRST_SLOT: i32 = 37;

/// Ce que le Robo a de propre pendant le lancement (des champs de son objet `S`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rider {
    /// `S + 1` : drapeau du sol (2 = en l'air) ; 0 à la sortie.
    pub ground_flag: u8,
    /// `S + 2` : 0 avant le tir, 1 dans le dé, 2 dé ouvert, 3 dehors.
    pub aboard: i8,
    /// Position (`S + 0x70`) et position d'avant (`S + 0x88`).
    pub position: Vec3,
    pub previous: Vec3,
    /// Direction de marche (`S + 0x94`), regard (`S + 0xF4`), rotation (`S + 0x104`).
    pub direction: Vec3,
    pub look: Vec3,
    pub rotation: Matrix33,
    /// État (`S + 0x48`), animation de dé (`S + 0x4C` = face − 1), `S + 0x54`.
    pub state: i32,
    pub dice_animation: i32,
    pub animation_state: i32,
    /// Horloge de l'animation (`S + 0x5C`), bonus du martèlement (`S + 0x60`), boutons
    /// tenus au tour d'avant (`u16 S + 0x16`).
    pub clock: i32,
    pub boost: i32,
    pub held_before: u16,
    /// `s16 S + 0x28` : `[body + 0x184] − 1` pendant le vol, 0 à la sortie ; rôle `[INCONNU]`.
    pub marker: i16,
    /// `s16 S + 0x376` : la case « genre du dernier coup » de sa boîte aux lettres
    /// (`S + 0x374 + 2`, `Mailbox::kind`) ; non nulle, le Robo sort tout de suite : **un coup
    /// reçu dans le dé ouvert le fait sortir** au pas du dé de ce tour, ses PV et sa réaction
    /// viennent à son premier `UpdateRobo` `[CRA][CONFIRMÉ EXP-034]` (relevé 11).
    pub skip: i16,
    /// Centre du corps (`S + 0x308`) et décalage du bassin (`S + 0x314`).
    pub center: Vec3,
    pub pelvis: Vec3,
}

/// Ce qu'il faut savoir du corps pour sa pose dans le dé.
#[derive(Clone, Copy, Debug)]
pub struct DiceBody<'a> {
    pub rig: &'a BodyRig,
    /// L'animation de la face (case 37 + face − 1 de la table du corps).
    pub clip: &'a Clip,
    /// L'échelle du corps (`[body + 0x244]`).
    pub scale: i32,
}

/// Les deux Robos sont sortis de leur dé : le gestionnaire des phases 3 et 4 (`0x020E8870`)
/// passe l'arbitre en phase 5 **pendant** ce tour (encore joué par lui, pas compris) ; le
/// combat commence au tour suivant `[CRA][CONFIRMÉ EXP-034]` (relevé 6, cinq lancements).
pub fn released(riders: &[Rider; 2]) -> bool {
    riders.iter().all(|r| r.aboard == 3)
}

/// L'angle que le Robo prend du dé ouvert (`0x020EEDD4`) : selon la face du dessus, une ligne
/// de l'orientation du dé (faces 1 et 2 : la ligne Z ; 3 et 4 : la ligne Y ; 5 et 6 : la
/// ligne Z, par `(0 ; 0 ; 1) × orientation`) comparée à `(0 ; 0 ; ±1)` par un arc cosinus
/// (`0x02033B3C`), de signe inversé si le produit vectoriel pointe vers le bas.
pub fn die_yaw(die: &Die) -> Angle {
    let m = die.orientation.0;
    let row = |i: usize| Vec3::from_raw([m[3 * i], m[3 * i + 1], m[3 * i + 2]]);
    let z = |sign: i32| Vec3::from_raw([0, 0, sign * 0x1000]);
    let (reference, axis) = match die.face {
        1 => (z(1), row(2)),
        2 => (z(-1), row(2)),
        3 => (z(-1), row(1)),
        4 => (z(1), row(1)),
        // `0x02068B10((0 ; 0 ; 1), orientation)` donne exactement la ligne Z.
        5 | 6 => (z(1), row(2)),
        _ => return Angle::ZERO,
    };
    let angle = Angle::acos(reference.dot(axis));
    if reference.cross(axis).y.raw() < 0 {
        Angle::from_raw(angle.raw().wrapping_neg())
    } else {
        angle
    }
}

impl Rider {
    /// Le Robo au premier tour de l'intro, à `position` : en l'air (`S + 1` = 2), pas encore
    /// dans son dé, regard et direction (0 ; 0 ; 1), rotation identité, centre = position,
    /// tout le reste à 0 `[CRA][CONFIRMÉ EXP-034]` (relevé 10 : le même départ dans les cinq
    /// scènes, pour les deux Robos ; places (∓60,0 ; 0 ; −10,0)).
    pub fn start(position: Vec3) -> Self {
        let forward = Vec3::from_raw([0, 0, 0x1000]);
        Self {
            ground_flag: 2,
            aboard: 0,
            position,
            previous: Vec3::ZERO,
            direction: forward,
            look: forward,
            rotation: Matrix33([0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000]),
            state: 0,
            dice_animation: 0,
            animation_state: 0,
            clock: 0,
            boost: 0,
            held_before: 0,
            marker: 0,
            skip: 0,
            center: position,
            pelvis: Vec3::ZERO,
        }
    }

    /// Phase 1 : le Robo voyage avec son dé (`0x020ED154`, au début du tour).
    pub fn follow(&mut self, die: &Die) {
        self.position = die.position;
    }

    /// L'état 5 du gestionnaire (le tir) : le Robo est dans son dé (`S + 2` = 1).
    pub fn board(&mut self) {
        self.aboard = 1;
    }

    /// Phases 3 et 4 (`0x020E8588`), après la mise à jour du dé ; `body_marker` = `[body +
    /// 0x184]`. Rend vrai si le dé vient de s'ouvrir (l'arbitre passe en phase 4).
    pub fn in_die(&mut self, die: &Die, body_marker: i16) -> bool {
        let mut opened = false;
        if self.aboard == 1 {
            let [x, y, z] = die.position.raw();
            self.position = Vec3::from_raw([x, y - die.radius + ABOVE_FLOOR, z]);
            if die.mode >= 7 {
                // Le dé est ouvert : le Robo prend sa face et son orientation.
                self.previous = self.position;
                self.aboard = 2;
                self.clock = 0;
                self.direction = Vec3::from_raw([0, 0, 0x1000]);
                let yaw = die_yaw(die);
                self.rotation = Matrix33::rot_y(yaw.sin(), yaw.cos());
                self.look = self.look.rotate_y(yaw);
                self.start_dice_animation(die.face);
                opened = true;
            }
            self.marker = body_marker.wrapping_sub(1);
        }
        if self.aboard != 3 {
            self.previous = self.position;
        }
        opened
    }

    /// Le Robo sorti, tel que `UpdateRobo` le reprend au pas suivant (relevé 6) : sa position
    /// (au fond du dé), sa direction (0 ; 0 ; 1), le drapeau du sol mis à 0 par la sortie ;
    /// élan, vitesse, sol, sauts restants, minuteurs : tous à 0 (jamais écrits depuis le début
    /// du combat). Le premier `UpdateRobo` le pose au sol, ou le fait sauter si A est appuyé.
    pub fn mover(&self) -> Mover {
        Mover {
            walker: Walker {
                position: self.position,
                velocity: Vec3::ZERO,
                direction: self.direction,
                speed: Fx32::ZERO,
                flag: self.ground_flag,
                ground: Vec3::ZERO,
            },
            vertical: Vertical {
                y: self.position.y,
                vy: Fx32::ZERO,
                airborne: self.ground_flag == 2,
                pushes_left: 0,
                landed: None,
                landing_lag: 0,
                landing_total: 0,
                recovering: false,
                lag_bonus: 0,
            },
            airdashes: 0,
            airdash: None,
            orientation: Vec3::ZERO,
            shooting: None,
            bombing: None,
            podding: None,
            pausing: None,
            charging: None,
            halted_speed: None,
            cut_recovery: None,
            cut: Default::default(),
            down_flag: false,
            closed_flag: false,
            charge_flag: false,
            rush_flag: false,
            show_flags: 0,
            soiling: Default::default(),
            sounds: Default::default(),
            reaction: None,
            wall: Vec3::ZERO,
            blind_look: None,
            surface: crate::walk::Surface::default(),
        }
    }

    /// Son chef d'orchestre à la sortie : état 38 (l'animation de dé jouée jusqu'au bout),
    /// horloge, regard et rotation du dé ; `S + 0xA` (le virage du regard) à 0.
    pub fn animator(&self) -> Animator {
        Animator {
            state: self.state,
            clock: self.clock,
            playing: self.animation_state,
            look: self.look,
            turn: 0,
            rotation: self.rotation.0,
            restarted: false,
            footstep: false,
        }
    }

    /// L'animation de la face (`0x020FA1F8(Robo, 0x25 + face)`) : état 38, case 37 + face − 1.
    fn start_dice_animation(&mut self, face: i8) {
        self.state = IN_DIE_STATE;
        self.animation_state = IN_DIE_STATE;
        self.dice_animation = i32::from(face) - 1;
    }

    /// Le pas du combat dans le dé ouvert (`0x020F3C84`, `S + 2` = 2) ; `held` : les boutons
    /// tenus par le Robo (`u16 S + 0x3AC0`), `body` : son squelette et son animation de dé.
    /// Rend vrai à la sortie. Ses sons (le Robo qui force la sortie) vont sur le pupitre du
    /// Robo `robo`.
    pub fn step(
        &mut self,
        held: u16,
        body: DiceBody,
        robo: usize,
        sounds: &mut Vec<SoundRequest>,
    ) -> bool {
        let clock_before = self.clock;
        // D'abord la pose (`0x020F4CC0`), à l'image de la fin du pas d'avant : le décalage du
        // bassin, et le centre du corps (`VEC_Add`, `0x0206A530`).
        let (offset, _) = body_offset(body.rig, body.clip, self.clock, body.scale);
        self.pelvis = Vec3::from_raw(offset);
        self.center = self.position + self.pelvis;
        let frames = body.clip.frame_count;
        if self.clock > SLOW_FROM {
            // Au-delà de l'image 40 : 1,5 de plus par tour de bonus, un bonus de 3 tours à
            // chaque nouvel appui d'un bouton d'action (`0x020F41D0`), puis 0,5.
            if self.boost > 0 {
                self.clock += 0x1800;
                self.boost -= 1;
            }
            if held & ACTION_BUTTONS != self.held_before & ACTION_BUTTONS && held != 0 {
                self.boost = 3;
            }
            self.held_before = held;
            self.clock += 0x800;
        } else if self.clock < 16 {
            // Les 16 premiers tours : un seul trait (1/4096) de plus.
            self.clock += 1;
        } else {
            self.clock += 0x1000;
        }
        // Dernière image : l'horloge y est bloquée, l'animation est finie (`0x02024A7C`).
        let end = i32::from(frames) << 12;
        let finished = self.clock >= end;
        if finished {
            self.clock = end;
        }
        // Les efforts du Robo : `SE_BODYPULL_S` aux trois premières images de la table de son
        // animation, `SE_BODYPULL_L` à la quatrième, quand l'horloge les franchit (avant ≤
        // image < après), même au tour de la sortie (`0x020F3DF4`… `[CRA][CONFIRMÉ EXP-057]`).
        if let Some(frames) = pull_frames(self.dice_animation) {
            for (k, frame) in frames.iter().enumerate() {
                let at = i32::from(*frame) << 12;
                if clock_before <= at && at < self.clock {
                    let sound = if k < 3 {
                        RoboSound::BodyPullShort
                    } else {
                        RoboSound::BodyPullLong
                    };
                    sounds.push(SoundRequest::Play { robo, sound });
                }
            }
        }
        if finished || self.skip != 0 {
            self.aboard = 3;
            self.ground_flag = 0;
            if self.skip == 0 {
                self.marker = 0;
            }
            return true;
        }
        false
    }
}

/// Les images des efforts du Robo qui sort de son dé, selon son animation de dé (`S + 0x4C`,
/// face − 1) : trois `SE_BODYPULL_S`, puis un `SE_BODYPULL_L` ; les autres animations n'en ont
/// pas (`UpdateRoboInCube`, `0x020F3C84`) `[CRA][code lu ; CONFIRMÉ EXP-057]`.
fn pull_frames(animation: i32) -> Option<[u16; 4]> {
    match animation {
        1 => Some([0x73, 0x7E, 0x87, 0x8F]),
        4 => Some([0x3C, 0x4B, 0x5A, 0x60]),
        5 => Some([0x39, 0x48, 0x57, 0x66]),
        _ => None,
    }
}
