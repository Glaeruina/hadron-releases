//! Un dé du lancement (Phase 8, sous-étape 5, palier 3). Référence :
//! `docs/experiments/EXP-034-lancement-depuis-le-cube.md`.
//!
//! Image : un Robo est enfermé dans un dé. Le dé attend au bout du canon en tournant sur
//! lui-même ; au tir, il vole, rebondit, et s'arrête sur une face.
//!
//! En vrai `[CRA]` (code lu, overlay 2) : un objet de `0x1EC` octets, deux dans le gestionnaire
//! `M` (`M + 0x70`, `M + 0x25C`). À chaque tour du gestionnaire : sa mise à jour (`0x020F03DC`,
//! aiguillage sur le mode `+0xD8`), puis, après le canon, son rafraîchissement (`0x020F0224`).
//! Modes : 1 → 2 ; 2 (attente) → 3 ; 3 (dans le canon) ; 4 et 5 (le vol, `0x020EFBB0`) → 6 ;
//! 6 (face, redressement) → 7 → 8 → 9 (posé).
//!
//! Flottants : la vitesse de rotation (`+0x30`, `+0x34`) est un flottant simple ; les calculs
//! qui la lisent sont faits en `f32`, dans l'ordre du jeu ([ADR-0010], EXP-035).
//!
//! [ADR-0010]: ../../../docs/decisions/ADR-0010-flottants-simples-du-jeu.md

use crate::sound::{RoboSound, SoundRequest};
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};

use crate::Rand;
use crate::collision::CollisionWorld;

/// Vitesse de rotation au départ (`[dé + 0x30]` = 3,0, relevé 1).
pub const SPIN_START: f32 = 3.0;
/// Les deux constantes flottantes de la rotation (`0x020EF808`, `0x020EF80C`).
const SPIN_TO_ANGLE: f32 = 500.0;
const TUMBLE: f32 = 1.3;
/// Seuil de vitesse au-delà duquel le dé roule dans le sens de son mouvement (`0x100`).
const ROLL_SPEED: i32 = 0x100;
/// Croissance de l'échelle dans le canon : 823 par la mise à jour, 410 par le
/// rafraîchissement (`0x020F01EC`, `0x020F03CC`).
const GROW_IN_CANNON: i32 = 823;
const GROW_REFRESH: i32 = 410;
const ONE: i32 = 0x1000;
/// Gravité du vol, par tour (`0x020EFE50` : 1 100).
const GRAVITY: i32 = 1100;
/// Freinage de l'air sur x et z (`0x020EFE54` : 0,995 en flottant simple).
const AIR_DRAG: u32 = 0x3F7E_B852;
/// Normale « vers le haut » : y > 0,3 (`0x4CD`) ; sol assez plat pour s'arrêter : y > 0,6
/// (`0x99A`) ; rebond trop vertical : y > 0,9 (`0xE66`).
const UPWARD: i32 = 0x4CD;
const FLAT: i32 = 0x99A;
const STEEP: i32 = 0xE66;
/// Vitesse en dessous de laquelle un dé s'arrête sur un sol plat (chaque composante,
/// `0x1B33`).
const SLOW: i32 = 0x1B33;
/// Écart tiré au hasard sur un rebond trop vertical : `(n + 1) × 410`, `n` de 0 à 8.
const KICK: i32 = 410;
/// Le facteur de l'amorti au sol (`0x020EFB64` : 0,4).
const GROUND_DAMPING: f32 = 0.4;
/// Redressement des angles d'inclinaison : vers le quart de tour le plus proche, `0x7D2` par
/// tour (`0x020EF1A0`, table `0x021099C8`).
const SNAP_STEP: u32 = 0x7D2;
const QUARTERS: [u32; 5] = [0, 0x4000, 0x8000, 0xC000, 0xFFFF];

/// Ce que le dé voit autour de lui pendant sa mise à jour.
pub struct Surroundings<'a> {
    /// L'arène des collisions (`[[dé + 0xE0] + 0x1CBC]`) ; `None` : pas d'arène (le dé ne
    /// touche rien).
    pub world: Option<&'a CollisionWorld>,
    /// Le générateur du combat (rebonds trop verticaux).
    pub rand: &'a mut Rand,
    /// L'amorti de l'autre dé (`[[dé + 0x1E8] + 0x24]` : `+0x1E8` pointe sur l'autre dé).
    pub other_damping: f32,
}

/// Arrondi « au plus proche, en s'éloignant de 0 » d'un flottant × 4096, comme le jeu le fait
/// avant de repasser en entiers (`v > 0 ? v·4096 + 0,5 : v·4096 − 0,5`, puis troncature).
pub(crate) fn round_away(v: f32) -> i32 {
    let scaled = 4096.0 * v;
    let rounded = if v > 0.0 { 0.5 + scaled } else { scaled - 0.5 };
    rounded as i32
}

/// Un dé (`M + 0x70 + 0x1EC × joueur`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Die {
    /// Position (`+0x00`).
    pub position: Vec3,
    /// Place de repos, au bout du canon (`+0x0C`), posée par le canon (pas 3b2).
    pub rest: Vec3,
    /// Vitesse (`+0x18`).
    pub velocity: Vec3,
    /// Un flottant de réglage (`+0x24`, 3,6 au départ), rôle `[INCONNU]` (rebonds ?).
    pub damping: f32,
    /// Deux angles d'inclinaison (`u16 +0x28`, `+0x2C`) ; `+0x2A`, `+0x2E` : rôle `[INCONNU]`.
    pub tilt_angles: [u16; 2],
    pub tilt_pads: [u16; 2],
    /// Deux vitesses de rotation (`+0x30`, `+0x34`).
    pub spin: [f32; 2],
    /// Échelle (`+0x38`, `+0x3C`, `+0x40`) et sa cible (`+0x48`).
    pub scale: [i32; 3],
    /// Rayon de la bulle du dé (`+0x44`, 3,0) `[CRA][CONFIRMÉ EXP-034]` (le vol des dés,
    /// rebonds contre l'arène compris, identique au jeu au bit près dans les lancements relevés).
    pub radius: i32,
    pub scale_target: i32,
    /// Numéro du joueur (`u8 +0x4C`, 0 ou 1) et face du dessus (`s8 +0x4D`, 1 à 6).
    pub flags: u8,
    pub face: i8,
    /// Matrice d'inclinaison (`+0x50`) : rotation X (angle `+0x28`) × rotation Z (`+0x2C`).
    pub tilt: Matrix33,
    /// Façon de tourner (`u8 +0x74` : 0 dans le canon, 1 ou 2 en vol) et rebonds (`u8 +0x75`).
    pub turning: u8,
    pub bounces: u8,
    /// Les deux octets suivants (`+0x76`, `+0x77`), rôle `[INCONNU]`.
    pub pad_76: [u8; 2],
    /// Tir puissant (`+0x78`).
    pub boosted: i32,
    /// Orientation (`+0x7C`) = base (`+0xA0`) × rotation(axe `+0xC4`, angle `u16 +0xD0`).
    pub orientation: Matrix33,
    pub base: Matrix33,
    pub axis: Vec3,
    pub spin_angle: u16,
    /// Minuteur (`u16 +0xD4`), attente (`u16 +0xD6`), mode (`+0xD8`), actif (`+0xDC`).
    pub timer: u16,
    pub wait: u16,
    pub mode: i32,
    pub active: bool,
    /// Normale du dernier contact (`+0xE4`).
    pub normal: Vec3,
    /// L'horloge du dé qui s'ouvre (`+0x1E0`, 20.12) : l'image de l'animation
    /// `ROBOCUBE_01.nsbca`, avancée par l'arbitre ([`Die::open`]).
    pub open_clock: i32,
}

/// Longueur de l'animation du dé qui s'ouvre (`model_lo/effect/ROBOCUBE_01.nsbcalz`), en
/// images : 100 (vérifiée contre la ROM, `hadron-assets/tests/cannon_rig.rs`).
pub const OPEN_DIE_FRAMES: i32 = 100;
/// Ce que l'horloge du dé qui s'ouvre avance par tour (`0x020EE6C4` : + 2,0).
const OPEN_STEP: i32 = 0x2000;
/// Le fondu de l'arrêt de `SE_CANO_TRA` (`RoboSeStop(…, 3, 3)`).
const OPEN_SOUND_FADE: i32 = 3;

impl Die {
    /// Un dé au début d'un vrai combat, pour le joueur `player` (0 ou 1) dont le corps a la
    /// taille `size` (`body + 0x248` : 3,5 pour `SP_07`, 6,0 pour `TF_01`). Création du
    /// gestionnaire (`0x020EEC04`) : échelle cible `k = (size << 12) / 3,5` (division entière),
    /// rayon `3 × k` (`0x020F04E0`) ; le reste relevé au premier appel (relevé 3).
    pub const fn new(player: u8, size: Fx32) -> Self {
        let target = (size.raw() << 12) / 0x3800;
        Self {
            // La base du canon de `stage001` ; ailleurs, `Launcher::with_base` la remplace.
            position: Vec3::from_raw([0, 14 * ONE, 0]),
            rest: Vec3::ZERO,
            velocity: Vec3::ZERO,
            damping: 3.6,
            tilt_angles: [0; 2],
            tilt_pads: [0; 2],
            spin: [SPIN_START, 0.0],
            scale: [0; 3],
            radius: 3 * target,
            scale_target: target,
            flags: player,
            face: 0,
            tilt: Matrix33([0; 9]),
            turning: 0,
            bounces: 0,
            pad_76: [0; 2],
            boosted: 0,
            orientation: Matrix33::IDENTITY,
            base: Matrix33::IDENTITY,
            axis: Vec3::from_raw([ONE, 0, 0]),
            spin_angle: 0,
            timer: 0,
            wait: 120,
            mode: 1,
            active: true,
            normal: Vec3::ZERO,
            open_clock: 0,
        }
    }

    /// Un tour du dé qui s'ouvre (`0x020EE6A0`, appelé par l'arbitre pour un Robo dans son dé
    /// ouvert, pas au tour où il s'ouvre) : l'horloge avance de 2,0 ; arrivée au bout de
    /// l'animation, elle y reste (`AnimFinished`, `0x02024A7C`) et le dé ouvert n'est plus
    /// dessiné. Rend vrai tant qu'il l'est encore `[CRA][code lu ; CONFIRMÉ EXP-053]`.
    ///
    /// Les sons, sur le pupitre du Robo `robo` (EXP-057) : `SE_CANO_TRA` au premier tour
    /// (horloge = 2,0, `0x020EE6F0`) ; une fois l'animation finie, son arrêt avec un fondu de 3
    /// à **chaque** tour (`0x020EE734`).
    pub fn open(&mut self, robo: usize, sounds: &mut Vec<SoundRequest>) -> bool {
        self.open_clock += OPEN_STEP;
        if self.open_clock == OPEN_STEP {
            sounds.push(SoundRequest::Play {
                robo,
                sound: RoboSound::CannonTravel,
            });
        }
        let end = OPEN_DIE_FRAMES << 12;
        if self.open_clock >= end {
            self.open_clock = end;
            sounds.push(SoundRequest::Stop {
                robo,
                sound: RoboSound::CannonTravel,
                fade: OPEN_SOUND_FADE,
            });
            return false;
        }
        true
    }

    /// Changer de mode (`0x020EF488`) : le minuteur repart de 0.
    pub fn set_mode(&mut self, mode: i32) {
        self.mode = mode;
        self.timer = 0;
    }

    /// La mise à jour d'un tour (`0x020F03DC`) ; rend le mode. Ses rebonds jouent sur le
    /// pupitre du Robo `robo`.
    pub fn update(
        &mut self,
        around: &mut Surroundings,
        robo: usize,
        sounds: &mut Vec<SoundRequest>,
    ) -> i32 {
        if !self.active {
            return 0;
        }
        match self.mode {
            1 => self.mode = 2,
            2 => {
                if self.wait_in_place() {
                    self.mode = 3;
                }
            }
            3 => self.in_cannon(),
            4 | 5 => {
                if self.fly(around, robo, sounds) {
                    self.mode = 6;
                }
            }
            6 => {
                let up = self.normal;
                self.face = self.settle(up);
                if self.wobble() {
                    self.mode = 7;
                }
            }
            7 => self.mode = 8,
            8 => self.mode = 9,
            _ => {}
        }
        self.respawn_if_fallen();
        self.mode
    }

    /// Un tour de vol (`0x020EFBB0`) : vrai quand le dé est posé.
    fn fly(
        &mut self,
        around: &mut Surroundings,
        robo: usize,
        sounds: &mut Vec<SoundRequest>,
    ) -> bool {
        let previous = self.position;
        self.position += self.velocity;
        self.rotate();
        let radius = Fx32::from_raw(self.radius);
        let world = around.world;
        let sweep = |from: Vec3, to: Vec3| world.and_then(|w| w.sweep_sphere(from, to, radius));
        let Some(hit) = sweep(previous, self.position) else {
            // En l'air : gravité, et freinage sur x et z (en flottant).
            let [vx, vy, vz] = self.velocity.raw();
            let drag = |v: i32| (v as f32 * f32::from_bits(AIR_DRAG)) as i32;
            self.velocity = Vec3::from_raw([drag(vx), vy - GRAVITY, drag(vz)]);
            return false;
        };
        // Contact : replacé au point corrigé (`0x020EF3AC`) ; un second balayage, du même
        // départ, peut encore le repousser.
        self.normal = hit.normal;
        self.position = hit.center;
        let mut normal = hit.normal;
        if let Some(again) = sweep(previous, self.position) {
            self.position = again.center;
            normal = again.normal;
        }
        self.bounces = self.bounces.wrapping_add(1);
        let ny = normal.y.raw();
        let stop = if self.bounces > 10 {
            ny > UPWARD || self.bounces > 20
        } else {
            let slow = self.velocity.raw().iter().all(|&v| -SLOW < v && v < SLOW);
            slow && ny > FLAT
        };
        if stop {
            self.velocity = Vec3::ZERO;
            let up = Vec3::from_raw([0, ONE, 0]);
            self.normal = up;
            self.face = self.settle(up);
        } else {
            self.bounce(normal, around);
            self.respin();
        }
        // Un contact qui laisse une vitesse verticale : le rebond s'entend (`0x020EFDD4`).
        if self.velocity.y.raw() != 0 {
            sounds.push(SoundRequest::Play {
                robo,
                sound: RoboSound::CannonBounce,
            });
            return false;
        }
        self.timer = 0;
        true
    }

    /// Le rebond (`0x020EF818`) sur une surface de normale `n`.
    fn bounce(&mut self, n: Vec3, around: &mut Surroundings) {
        let d = self.velocity.normalize_or_up();
        // L'amorti du rebond : celui d'avant ce contact, au moins 1,0 (`0x02091C60`, « < » :
        // l'égalité ne change rien ici).
        let speed = if self.damping < 1.0 {
            1.0
        } else {
            self.damping
        };
        if n.y.raw() > UPWARD {
            // Au sol : le dé roule, et son amorti baisse (jamais au-dessus de celui de l'autre
            // dé).
            self.turning = self.turning.wrapping_add(1);
            if self.mode == 4 {
                self.mode = 5;
            }
            if self.damping > around.other_damping {
                self.damping = around.other_damping;
            }
            let factor = if self.turning < 2 {
                let k = self.scale_target.min(0x4000);
                ((0x4000 - k) as f32 / 32768.0 + GROUND_DAMPING) * 1.0
            } else {
                1.0 * GROUND_DAMPING
            };
            self.damping *= factor;
            self.snap_tilt();
        }
        // Le reflet de la direction sur la normale, fois l'amorti : `(2(n·d)n − d) × −amorti`.
        let reflected = n.scale(Fx32::from_raw(0x2000)).scale(n.dot(d)) - d;
        let speed_fx = Fx32::from_raw(round_away(0.0 - speed));
        self.velocity = reflected.scale(speed_fx);
        let mut dir = self.velocity.normalize_or_up();
        if dir.y.raw() > STEEP {
            // Trop vertical : un écart tiré au hasard sur x et z (H-043).
            let (kx, kz) = (around.rand.draw(9), around.rand.draw(9));
            let [mut x, y, mut z] = dir.raw();
            let y = y * 3;
            let step = |k: u16| (i32::from(k) + 1) * KICK;
            x = if around.rand.draw(2) != 0 {
                x + step(kx)
            } else {
                x - step(kx)
            };
            z = if around.rand.draw(2) != 0 {
                z + step(kz)
            } else {
                z - step(kz)
            };
            dir = Vec3::from_raw([x, y, z]).normalize_or_up();
            self.velocity = dir.scale(Fx32::from_raw(round_away(speed)));
            // Le jeu met à l'échelle **sur place** (`0x02033804(sp, m, sp)`) : le vecteur qui
            // sert ensuite à l'axe est la vitesse, plus la direction normalisée.
            dir = self.velocity;
        }
        // La rotation en cours est figée dans la base ; le nouvel axe = normale × direction.
        let angle = Angle::from_raw(self.spin_angle);
        self.base = self
            .base
            .concat(Matrix33::rot_axis(self.axis, angle.sin(), angle.cos()));
        self.axis = n.cross(dir).normalize_or_up();
    }

    /// Les vitesses de rotation d'après un rebond (`0x020EF2EC`) : `|d.z| / 500 × amorti` et
    /// `|d.x| / 500 × amorti` (en flottant), `d` la nouvelle direction.
    fn respin(&mut self) {
        let [x, _, z] = self.velocity.normalize_or_up().raw();
        let f = self.damping;
        let spin = |v: i32| (v.wrapping_abs() as f32 / SPIN_TO_ANGLE) * f;
        self.spin = [spin(z), spin(x)];
    }

    /// Redresse les deux angles d'inclinaison vers le quart de tour le plus proche, de
    /// `0x7D2` au plus (`0x020EF1A0`).
    fn snap_tilt(&mut self) {
        for angle in &mut self.tilt_angles {
            let a = u32::from(*angle);
            for i in 0..4 {
                let t = QUARTERS[i];
                if a < t + 0x2000 {
                    *angle = if a > t + SNAP_STEP {
                        (a - SNAP_STEP) as u16
                    } else {
                        t as u16
                    };
                    break;
                }
                if a < QUARTERS[i + 1] {
                    *angle = if a + SNAP_STEP < t {
                        (a + SNAP_STEP) as u16
                    } else if i != 3 {
                        QUARTERS[i + 1] as u16
                    } else {
                        0
                    };
                    break;
                }
            }
        }
    }

    /// Mode 6 (`0x020EFB78`) : 14 tours de redressement des angles ; vrai ensuite.
    fn wobble(&mut self) -> bool {
        let t = self.timer;
        self.timer = t.wrapping_add(1);
        if t > 13 {
            self.timer = 0;
            return true;
        }
        self.snap_tilt();
        false
    }

    /// La face du dessus (`0x020EFE58`) : la ligne de l'orientation la plus alignée avec `up`
    /// (le plus petit produit vectoriel) ; Y vers le haut = 1, vers le bas = 2 ; Z : 3, 4 ;
    /// X : 6, 5. L'orientation est ensuite redressée sur cette face (sauf alignement parfait).
    pub fn settle(&mut self, up: Vec3) -> i8 {
        let m = self.orientation.0;
        let row = |i: usize| Vec3::from_raw([m[3 * i], m[3 * i + 1], m[3 * i + 2]]).normalize();
        let mut rows = [row(0), row(1), row(2)];
        let gaps = rows.map(|r| up.cross(r).length().raw());
        // L'axe choisi (0 = X, 1 = Y, 2 = Z) et les deux autres, dans l'ordre du jeu.
        let (axis, faces, a, b) = if gaps[0] <= gaps[1] && gaps[0] <= gaps[2] {
            (0, (6, 5), 1, 2)
        } else if gaps[1] <= gaps[0] && gaps[1] <= gaps[2] {
            (1, (1, 2), 2, 0)
        } else {
            (2, (3, 4), 0, 1)
        };
        let mut u = up;
        let face = if up.dot(rows[axis]).raw() >= 0 {
            faces.0
        } else {
            u = u.scale(Fx32::from_raw(-ONE));
            faces.1
        };
        if gaps[axis] == 0 {
            return face;
        }
        // Les deux autres axes refaits perpendiculaires à la face (produits vectoriels).
        rows[b] = u.cross(rows[a]);
        rows[a] = rows[b].cross(u);
        rows[axis] = u;
        rows[a] = rows[a].normalize();
        rows[b] = rows[b].normalize();
        let r = rows.map(Vec3::raw);
        self.orientation = Matrix33([
            r[0][0], r[0][1], r[0][2], r[1][0], r[1][1], r[1][2], r[2][0], r[2][1], r[2][2],
        ]);
        face
    }

    /// Mode 2 (`0x020F01F0`) : le minuteur compte ; tant qu'il n'a pas dépassé l'attente + 30,
    /// le dé reste à sa place de repos.
    fn wait_in_place(&mut self) -> bool {
        let t = self.timer;
        self.timer = t.wrapping_add(1);
        if i32::from(t) > i32::from(self.wait) + 30 {
            return true;
        }
        self.position = self.rest;
        false
    }

    /// Mode 3 (`0x020F0180`) : au bout du canon ; l'échelle grandit jusqu'à 1,0 ; il tourne.
    fn in_cannon(&mut self) {
        self.position = self.rest;
        if self.scale[0] >= ONE {
            self.scale = [ONE; 3];
        } else {
            for s in &mut self.scale {
                *s += GROW_IN_CANNON;
            }
        }
        self.rotate();
    }

    /// Un dé tombé sous y = −10 revient en (0 ; 100 ; 0), immobile (`0x020EF15C`).
    fn respawn_if_fallen(&mut self) {
        if self.position.y.raw() >= -10 * ONE {
            return;
        }
        self.position = Vec3::from_raw([0, 100 * ONE, 0]);
        self.tilt_angles = [0; 2];
        self.tilt_pads[0] = 0;
        self.velocity = Vec3::ZERO;
    }

    /// La rotation (`0x020EF4C4`).
    pub fn rotate(&mut self) {
        // Un angle d'inclinaison avance de `vitesse × 500` (× 1,3 en roulant), converti en
        // entier non signé et ajouté sur 16 bits.
        let step = |spin: f32, tumble: bool| -> u16 {
            let turned = SPIN_TO_ANGLE * spin;
            let turned = if tumble { TUMBLE * turned } else { turned };
            turned as u32 as u16
        };
        let [a, b] = self.spin;
        match self.turning {
            0 => {
                self.tilt_angles[0] = self.tilt_angles[0].wrapping_add(step(a, false));
                self.tilt_angles[1] = self.tilt_angles[1].wrapping_add(step(b, false));
                self.axis = self.axis.rotate_y(Angle::from_raw(0x100)).normalize();
            }
            turning => {
                // En vol : le dé roule selon le signe de sa vitesse en x (angle `+0x2C`) et
                // en z (angle `+0x28`).
                let tumble = turning == 1;
                let [vx, _, vz] = self.velocity.raw();
                if vx > ROLL_SPEED {
                    self.tilt_angles[1] = self.tilt_angles[1].wrapping_sub(step(b, tumble));
                } else if vx < -ROLL_SPEED {
                    self.tilt_angles[1] = self.tilt_angles[1].wrapping_add(step(b, tumble));
                }
                if vz > ROLL_SPEED {
                    self.tilt_angles[0] = self.tilt_angles[0].wrapping_add(step(a, tumble));
                } else if vz < -ROLL_SPEED {
                    self.tilt_angles[0] = self.tilt_angles[0].wrapping_sub(step(a, tumble));
                }
            }
        }
        // L'angle autour de l'axe avance de la plus grande des deux vitesses, arrondie à
        // l'entier le plus proche (en s'éloignant de 0) après × 4096, puis × 0,75 (`0x300`).
        let turn = |spin: f32| -> i32 {
            let scaled = 4096.0 * spin;
            let rounded = if spin > 0.0 {
                0.5 + scaled
            } else {
                scaled - 0.5
            };
            Fx32::from_raw(rounded as i32)
                .mul_round(Fx32::from_raw(0x300))
                .raw()
        };
        let step = turn(a).max(turn(b));
        self.spin_angle = self.spin_angle.wrapping_add(step as u16);
        let angle = Angle::from_raw(self.spin_angle);
        self.orientation =
            self.base
                .concat(Matrix33::rot_axis(self.axis, angle.sin(), angle.cos()));
    }

    /// Le rafraîchissement d'après le canon (`0x020F0224`) : l'échelle (modes 3 à 5) et la
    /// matrice d'inclinaison (modes 0 et 3 à 7 ; rien en modes 1, 2, 8 et 9).
    pub fn refresh(&mut self) {
        match self.mode {
            1 | 2 | 8 | 9 => return,
            3 if self.scale[0] < ONE => {
                let s = (self.scale[0] + GROW_REFRESH).min(ONE);
                self.scale = [s; 3];
            }
            // En vol : l'échelle rejoint sa cible d'un dixième de la cible par tour (division
            // entière `0x02093D10`).
            4 | 5 => {
                let target = self.scale_target;
                let s = if self.scale[0] < target {
                    (self.scale[0] + target / 10).min(target)
                } else {
                    target
                };
                self.scale = [s; 3];
            }
            _ => {}
        }
        let (x, z) = (
            Angle::from_raw(self.tilt_angles[0]),
            Angle::from_raw(self.tilt_angles[1]),
        );
        self.tilt = Matrix33::rot_x(x.sin(), x.cos()).concat(Matrix33::rot_z(z.sin(), z.cos()));
    }
}
