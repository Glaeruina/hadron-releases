//! Le saut et la croix de l'IA (Phase 10, sous-étape 10.4, palier 5e) : ce que les décisions
//! précédentes ont voulu devient des boutons de la manette virtuelle.
//!
//! Image : le pilote a décidé où aller (la navigation, les manœuvres) ; il reste à appuyer.
//! A : un saut au hasard de temps en temps, un saut par-dessus un mur entre lui et son repère,
//! un saut pour fuir une bombe ou un pod, un second appui en l'air ; la croix : pencher le
//! manche vers le point voulu, vu depuis la caméra.
//!
//! En vrai : `AiJumpButtonStep` (`0x021057F8`) puis `AiSteerPadForManeuver` (`0x02105B90`), dans
//! le cas 3 d'`AiBrainThinkStep`, après la navigation `[CRA][code lu]`. Entre les deux, le jeu
//! appelle `AiAirdashAvoidBlockedDir` (`0x0210560C`), qui remplacerait une direction de la croix
//! menant à un sol qui blesse : elle lit la croix voulue (`+0x5BC`) avant que
//! `AiSteerPadForManeuver` ne l'écrive, alors qu'elle est vidée au début du tour ; elle y lit
//! toujours 0, qui n'est aucune direction, et ne fait jamais rien : pas écrite.

use hadron_fx::{Angle, Fx32, Vec3};

use super::combat::{Combat, Fighting};
use super::{Profile, percent, percent_fx};
use crate::walk::Mover;
use crate::{Buttons, Rand};

/// B : la fin de la manœuvre 6 appuie sur B.
const B: u16 = 0x002;
/// Les bits de la croix : droite, gauche, haut, bas.
const RIGHT: u16 = 0x010;
const LEFT: u16 = 0x020;
const UP: u16 = 0x040;
const DOWN: u16 = 0x080;
/// La croix penche quand la direction voulue, vue de la caméra, dépasse ≈ 0,39 (`0x63F` exclu)
/// sur un axe : près de 22,5° d'un axe, une seule touche ; au-delà, une diagonale.
const TILT: i32 = 0x63F;

impl Combat {
    /// `AiJumpButtonStep` : A, et B à la fin de la manœuvre 6. Les deux attentes du profil se
    /// décomptent d'abord ; puis selon la manœuvre :
    /// - 0, 1 (et toute autre que 2 à 6), posé et prêt (`S + 0x2C & 2`, A pas tenu au tour
    ///   d'avant) : le saut au hasard quand son attente est écoulée, ou tout de suite devant un
    ///   sol qui blesse (manœuvre 2) ; en marche (1), A tenu si un mur est entre lui et le point
    ///   visé ; puis, hors saut, la fuite (manœuvre 5) au hasard devant une bombe ou un pod qui le
    ///   menace sous une poussée de saut (le dé est lancé même sans menace) ;
    /// - 2, en l'air avec un airdash : le second appui, au hasard quand son attente est écoulée,
    ///   ou tout de suite devant un sol qui blesse ou une balle à esquiver ;
    /// - 6 : quand A n'est plus tenu, B, et la manœuvre finit.
    ///
    /// Enfin, A tant que des pas de A tenu restent (décomptés).
    pub(super) fn jump(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut Rand,
    ) {
        if profile.can_move == 0 {
            return;
        }
        for wait in [&mut self.jump_wait, &mut self.air_press_wait] {
            if *wait > 0 {
                *wait -= 1;
            }
        }
        let me = view.me.mover;
        let pushes = view.here.jump_pushes;
        let ready = me.show_flags & 2 != 0 && !last_pad.contains(Buttons::A);
        let floor = self.senses.damage_floor_ahead;
        match self.maneuver {
            2 => {
                let dodge = self.bullet_dodge && self.bullet_hit_steps >= 0;
                if self.a_hold == 0
                    && me.airdashes > 0
                    && me.walker.flag == 2
                    && ready
                    && (self.air_press_wait == 0 || floor || dodge)
                {
                    self.air_press_wait = profile.air_press.steps;
                    if percent_fx(rand, profile.air_press.chance) || floor || dodge {
                        self.a_hold = i32::from(view.mover_params.airdash.dash_steps) << 1;
                    }
                }
            }
            3..=5 => {}
            6 => {
                if self.a_hold == 0 {
                    self.buttons |= B;
                    self.maneuver = 0;
                    self.maneuver_left = 0;
                }
            }
            _ => {
                let grounded = me.walker.flag == 0;
                if self.a_hold == 0 && grounded && ready {
                    if self.jump_wait == 0 || floor {
                        self.jump_wait = profile.random_jump.steps;
                        if percent_fx(rand, profile.random_jump.chance) || floor {
                            self.maneuver = 2;
                            self.a_hold = pushes * 3;
                        }
                    }
                    if self.maneuver == 1 && wall_ahead(view, self.route.target) {
                        self.a_hold = pushes * 3;
                    }
                }
                if self.maneuver != 2 && grounded && ready {
                    let t = &mut self.threats;
                    let mut chance = 0;
                    if t.pod_cooldown < 1 && t.pod && t.pod_min <= pushes {
                        t.pod_cooldown = profile.threat_scan_steps;
                        if profile.react_percent[3] > 0 {
                            chance = profile.react_percent[3];
                        }
                    }
                    if t.bomb_cooldown < 1 && t.bomb && t.bomb_min <= pushes {
                        t.bomb_cooldown = profile.threat_scan_steps;
                        chance = chance.max(profile.react_percent[2]);
                    }
                    if percent(rand, chance) {
                        self.start_evade(view, 0);
                    }
                }
            }
        }
        if self.a_hold > 0 {
            self.a_hold -= 1;
            self.buttons |= Buttons::A.bits();
        }
    }

    /// `AiSteerPadForManeuver` : la croix voulue (`+0x5BC`). La direction, à plat depuis le
    /// centre de son corps : marche et saut (1, 2) vers le point visé ; esquive de l'attaque
    /// chargée (3) sa direction ; airdash d'attaque et fuite (4, 5) selon la façon de mener
    /// (`+0x5C4`, ou `+0x5C8` quand un airdash en l'air est entamé) : 0 rien, 1 vers l'autre,
    /// 2 et 3 vers l'autre tourné de ±l'angle de la manœuvre, 4 vers le repère d'évasion. Puis
    /// vue de la caméra (l'inverse de sa rotation), normalisée, et chaque axe qui dépasse
    /// [`TILT`] penche la croix.
    pub(super) fn steer(&mut self, profile: &Profile, view: &Fighting) {
        if profile.can_move == 0 {
            return;
        }
        let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
        let here = flat(view.me.center);
        let dir = match self.maneuver {
            1 | 2 => flat(self.route.target) - here,
            3 => flat(self.evade.dir),
            4 | 5 => {
                let toward = flat(view.other.center) - here;
                let mode = if airdash_stock(view.me.mover, view) == 2 {
                    self.moving.steer[1]
                } else {
                    self.moving.steer[0]
                };
                let angle = self.moving.angle as u16;
                match mode {
                    0 => return,
                    2 => turn(toward, Angle::from_raw(angle)),
                    3 => turn(toward, Angle::from_raw(angle.wrapping_neg())),
                    4 => flat(self.moving.target.1) - here,
                    _ => toward,
                }
            }
            _ => return,
        };
        self.wish_dpad |= pad_toward(dir, view.me.camera);
    }
}

/// Les bits de la croix d'une direction du monde : vue de la caméra, normalisée, chaque axe qui
/// dépasse [`TILT`] penche la croix (aussi pour le pas de côté du pod).
pub(super) fn pad_toward(dir: Vec3, camera: Angle) -> u16 {
    let local = camera_local(dir, camera);
    let local = if local.is_nonzero() {
        local.normalize()
    } else {
        local
    };
    let (x, z) = (local.x.raw(), local.z.raw());
    [
        (x < -TILT, LEFT),
        (x > TILT, RIGHT),
        (z < -TILT, UP),
        (z > TILT, DOWN),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// Un mur entre ses pieds et le point visé : un rayon du bas de sa bulle (`RoboBubbleBottomHeight`)
/// vers le point visé monté d'autant (pas plus bas que le départ), comme l'examen d'un repère.
fn wall_ahead(view: &Fighting, target: Vec3) -> bool {
    let position = view.me.mover.walker.position;
    let from = Vec3::new(position.x, position.y + view.bubble_bottom, position.z);
    let to = Vec3::new(
        target.x,
        (target.y + view.bubble_bottom).max(from.y),
        target.z,
    );
    view.world.cast_ray(from, to).is_some()
}

/// `AiAirdashStockState` (`0x02107088`) : 0 au sol (ou dans un autre élan), 1 en l'air avec
/// tous ses airdashes, 2 en l'air avec un airdash entamé.
fn airdash_stock(me: &Mover, view: &Fighting) -> u8 {
    if me.walker.flag != 2 {
        0
    } else if me.airdashes == view.mover_params.airdash.count {
        1
    } else {
        2
    }
}

/// `MTX_RotY33` (sinus et cosinus de la table) puis `MTX_MultVec33` : sommes sur 64 bits,
/// tronquées.
pub(super) fn turn(v: Vec3, angle: Angle) -> Vec3 {
    rotate(v, rot_y(angle))
}

/// La direction vue de la caméra d'angle `camera` : `MTX_MultVec33` par `MTX_Inverse33` de sa
/// rotation (`MTX_RotY33`), l'inverse calculé comme le jeu (cofacteurs et division, pas une
/// simple transposée).
pub(super) fn camera_local(v: Vec3, camera: Angle) -> Vec3 {
    let r = rot_y(camera);
    let inverse =
        hadron_fx::billboard::inverse_4x3(&std::array::from_fn(|k| if k < 9 { r[k] } else { 0 }));
    match inverse {
        Some(m) => rotate(v, std::array::from_fn(|k| m[k])),
        None => v,
    }
}

/// `MTX_RotY33` : la matrice (ordre de la DS, vecteur ligne) de la rotation d'`angle` autour de y.
fn rot_y(angle: Angle) -> [i32; 9] {
    let (s, c) = (angle.sin().raw(), angle.cos().raw());
    [c, 0, -s, 0, 0x1000, 0, s, 0, c]
}

/// `MTX_RotY33` d'un sinus et d'un cosinus donnés (bruts), puis `MTX_MultVec33`.
pub(super) fn turn_raw(v: Vec3, sin: i32, cos: i32) -> Vec3 {
    rotate(v, [cos, 0, -sin, 0, 0x1000, 0, sin, 0, cos])
}

/// `MTX_MultVec33` : `v × m`, sommes sur 64 bits tronquées.
fn rotate(v: Vec3, m: [i32; 9]) -> Vec3 {
    let [x, y, z] = v.raw().map(i64::from);
    Vec3::from_raw(std::array::from_fn(|j| {
        let sum = x * i64::from(m[j]) + y * i64::from(m[3 + j]) + z * i64::from(m[6 + j]);
        (sum >> 12) as i32
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Caméra à l'angle 0 : devant (−z) = haut, droite (+x) = droite ; à 45°, une diagonale.
    #[test]
    fn the_pad_follows_the_camera() {
        let fx = |n: i32| Fx32::from_raw(n << 12);
        let bits = |dir: Vec3, camera: u16| pad_toward(dir, Angle::from_raw(camera));
        assert_eq!(bits(Vec3::new(Fx32::ZERO, Fx32::ZERO, fx(-10)), 0), UP);
        assert_eq!(bits(Vec3::new(fx(10), Fx32::ZERO, Fx32::ZERO), 0), RIGHT);
        assert_eq!(bits(Vec3::new(fx(10), Fx32::ZERO, fx(-10)), 0), UP | RIGHT);
        // Une caméra tournée d'un quart de tour : ce qui était à droite est devant ou derrière.
        assert_ne!(
            bits(Vec3::new(fx(10), Fx32::ZERO, Fx32::ZERO), 0x4000) & (UP | DOWN),
            0
        );
    }
}
