//! Les trois premières décisions du combat (palier 5b) : l'esquive de l'attaque chargée
//! (`AiDodgeChargeAttackStep`, `0x021053E0`), l'attaque en airdash (`AiAirdashAttackStep`,
//! `0x02105148`) et la fuite (`AiEscapeManeuverStep`, `0x02104FA4`).
//!
//! Image : un plan d'action qu'on suit plusieurs tours. Une manœuvre (`+0x5A8`) se lance quand
//! la situation s'y prête, tient A le temps qu'il faut (`+0x5C0`), puis se termine. 3 : esquiver
//! l'attaque chargée de l'autre ; 4 : sauter puis foncer sur lui en airdash ; 5 : sauter puis
//! fuir vers le repère d'évasion.
//!
//! Avant tout, quand l'attaque chargée de l'autre le toucherait, le cerveau « essaie en
//! pensée » cinq directions de fuite ([`Dodges`]) : quatre angles autour de la direction de
//! l'autre et sa propre lancée `[CRA][code lu]`.

use hadron_fx::{Fx32, Vec3};

use super::combat::{Combat, Fighting};
use super::{Profile, percent};
use crate::Buttons;
use crate::collision::{CollisionWorld, spheres_meet};
use crate::walk::Mover;

/// `0x7FFFFFFF` : la direction sondée n'est pas touchée.
pub const NEVER: i32 = i32::MAX;
/// La place libre sondée devant le Robo : 50,0.
const PROBE_REACH: Fx32 = Fx32::from_raw(0x32000);
/// Les quatre angles sondés autour de la direction de l'autre (sinus, cosinus de
/// `MTX_RotY33`) : environ ±130° et ±60°.
const PROBE_TURNS: [(i32, i32); 4] = [
    (-0xC42, -0xA49),
    (0xC42, -0xA49),
    (-0xDDB, 0x800),
    (0xDDB, 0x800),
];

/// `AiBrain + 0x640` à `+0x6A0` : les cinq directions sondées, la place libre devant chacune
/// et les pas avant que l'attaque chargée de l'autre y touche ([`NEVER`] : jamais).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dodges {
    pub dirs: [Vec3; 5],
    pub free: [Fx32; 5],
    pub steps: [i32; 5],
}

impl Default for Dodges {
    fn default() -> Self {
        Self {
            dirs: [Vec3::ZERO; 5],
            free: [Fx32::ZERO; 5],
            steps: [NEVER; 5],
        }
    }
}

/// Où en est une manœuvre lancée (`AiStartEvadeMove`, `AiStartAirdashMove`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Move {
    /// `+0x5C4`, `+0x5C8` : la façon de mener la croix (lue par `AiSteerPadForManeuver`).
    pub steer: [i32; 2],
    /// `+0x5CC` : l'angle de l'airdash d'attaque.
    pub angle: i16,
    /// `+0x5D0` à `+0x5DC` : le repère d'évasion visé par la fuite, et sa place.
    pub target: (i32, Vec3),
    /// `+0x5E0` : la distance de l'autre qui règle la manœuvre (fx32 brut, 0 : aucune).
    pub distance: i32,
    /// `+0x5E4` : 100 si l'airdash d'attaque doit être suivi d'un tir (`+0x5EC`).
    pub follow_shot: i32,
    /// `+0x5EC` : recopié de `follow_shot` à la fin de l'airdash d'attaque.
    pub shot_after: i32,
}

/// L'esquive de l'attaque chargée en cours (`+0x6A4` à `+0x6B8`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Evade {
    /// `+0x6A4` : la direction choisie (0 à 3 ; 4 : aucune).
    pub index: i32,
    /// `+0x6A8` : sa direction.
    pub dir: Vec3,
    /// `+0x6B4` : le saut d'esquive a été tenté ; `+0x6B8` : X a été tenté.
    pub tried_jump: bool,
    pub tried_x: bool,
}

impl Combat {
    /// `AiJumpButtonReady` (`0x02107054`) : A n'était pas tenu, A n'est pas déjà tenu par une
    /// manœuvre, et le Robo est prêt (`S + 0x2C & 3`).
    pub(super) fn jump_ready(&self, me: &Mover, last_pad: Buttons) -> bool {
        !last_pad.contains(Buttons::A)
            && self.a_hold == 0
            && me.show_flags & crate::walk::SHOW_READY == crate::walk::SHOW_READY
    }

    /// `AiStartEvadeMove` (`0x021050DC`) : la fuite (manœuvre 5) vers le repère d'évasion, A
    /// tenu 3 poussées de saut.
    pub(super) fn start_evade(&mut self, view: &Fighting, distance: i32) {
        self.maneuver = 5;
        self.a_hold = view.here.jump_pushes * 3;
        self.moving.steer = [4, 4];
        self.moving.target = (view.survey.escape, view.survey.escape_point);
        self.moving.distance = distance;
        self.moving.follow_shot = 0;
    }

    /// `AiStartAirdashMove` (`0x02105320`) : l'attaque en airdash (manœuvre 4). Sans angle,
    /// la croix vise l'autre (`steer` 1, puis 1 pour un corps qui n'a pas l'airdash simple) ;
    /// avec un angle, elle tourne du côté où l'autre se trouve (`AiSideOfLineXZ` depuis
    /// l'origine : 2 ou 3).
    fn start_airdash(&mut self, view: &Fighting, angle: i16, distance: i32, follow_shot: i32) {
        self.maneuver = 4;
        self.moving.steer = if angle == 0 {
            [1, i32::from(view.mover_params.airdash.body_type.0 != 0)]
        } else if side_of_line(Vec3::ZERO, view.me.center, view.other.center) < 1 {
            [2, 2]
        } else {
            [3, 3]
        };
        self.a_hold = view.here.jump_pushes * 3;
        self.moving.angle = angle;
        self.moving.distance = distance;
        self.moving.follow_shot = follow_shot;
    }

    /// Les trois premières décisions, dans l'ordre du jeu.
    pub(super) fn maneuvers(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut crate::Rand,
    ) {
        self.dodge_charge(profile, view, last_pad, rand);
        self.airdash_attack(profile, view, last_pad);
        self.escape(profile, view, last_pad);
    }

    /// `AiDodgeChargeAttackStep` : hors manœuvre (0 ou 1), la sonde, et l'esquive (3) si l'autre
    /// est dans son attaque chargée et qu'elle le toucherait ; pendant l'esquive, un saut de
    /// fuite (`react_percent[4]`) ou X (`[5]`), une seule fois chacun. Fin de l'esquive quand
    /// l'autre n'est plus dans son attaque ou n'est plus de classe 5 `[CRA][code lu]` (jamais
    /// vue : notre Robo ne charge pas dans les films).
    fn dodge_charge(
        &mut self,
        profile: &Profile,
        view: &Fighting,
        last_pad: Buttons,
        rand: &mut crate::Rand,
    ) {
        let me = view.me.mover;
        let charging = view.other.mover.charging.is_some();
        match self.maneuver {
            0 | 1 => {
                self.dodges.probe(view);
                if charging && view.other_charge.would_hit {
                    // La direction la plus tardive à être touchée, à égalité la plus libre.
                    let (mut best, mut best_free, mut index, mut dir) =
                        (i32::MIN, i32::MIN, 4, Vec3::ZERO);
                    for i in 0..4 {
                        let (steps, free) = (self.dodges.steps[i], self.dodges.free[i].raw());
                        if best <= steps && (best != steps || best_free < free) {
                            (best, best_free, index, dir) =
                                (steps, free, i as i32, self.dodges.dirs[i]);
                        }
                    }
                    let c = &view.other_charge;
                    self.maneuver = 3;
                    self.maneuver_left = c.windup_steps + 1 + c.rush_steps;
                    self.evade = Evade {
                        index,
                        dir,
                        tried_jump: false,
                        tried_x: false,
                    };
                }
            }
            3 if charging && self.senses.foe_motion == 5 => {
                self.dodges.probe(view);
                if !view.other_charge.would_hit {
                    return;
                }
                if !self.evade.tried_jump
                    && self.jump_ready(me, last_pad)
                    && self.dodges.steps[4] == NEVER
                {
                    self.evade.tried_jump = true;
                    if percent(rand, profile.react_percent[4]) {
                        self.start_evade(view, 0);
                        return;
                    }
                }
                if !self.evade.tried_x && me.show_flags & crate::walk::SHOW_IDLE != 0 {
                    self.evade.tried_x = true;
                    if percent(rand, profile.react_percent[5]) {
                        self.buttons |= 0x400;
                        self.maneuver = 0;
                        self.maneuver_left = 0;
                    }
                }
            }
            3 => {
                self.maneuver = 0;
                self.maneuver_left = 0;
                self.clamp_delays(profile, me);
            }
            _ => {}
        }
    }

    /// `AiAirdashAttackStep` : hors manœuvre (0, 1 ou 3), prêt à sauter, posé (`S + 1` = 0),
    /// l'autre ni à terre ni invulnérable et à bonne distance : l'attaque en airdash. Pendant
    /// elle (4) : A tenu le temps d'un airdash (`2 ×` ses pas) quand il a encore tous ses
    /// airdashes en l'air, qu'une balle arrive, ou que l'autre est trop loin ; sinon, à la fin
    /// de l'élan, la manœuvre finit (et le tir qui la suit est préparé).
    fn airdash_attack(&mut self, profile: &Profile, view: &Fighting, last_pad: Buttons) {
        let me = view.me.mover;
        let a = &profile.airdash;
        match self.maneuver {
            0 | 1 | 3 => {
                if !self.jump_ready(me, last_pad) || me.walker.flag != 0 || a.mode == 0 {
                    return;
                }
                // Mode 1 : seulement si un coup de son pistolet ferait déborder le seau d'usure
                // de l'autre : l'usure du coup (`+0x1A` de la fiche du coup) la plus petite
                // des phases du bloc « en l'air » (la phase 0, puis les phases 1 et 2 qui
                // durent) `[CRA][code lu]` (`0x02105148`).
                let o = &view.other;
                if a.mode == 1
                    && let Some(gun) = view.gun
                {
                    let phases = &gun.params.air.phases;
                    let wear = phases[1..]
                        .iter()
                        .filter(|p| p.duration > 0)
                        .fold(phases[0].hit.hit_1a, |w, p| w.min(p.hit.hit_1a));
                    if i32::from(o.wear) + i32::from(wear) <= i32::from(o.endurance) {
                        return;
                    }
                }
                // L'autre ni à terre ni intouchable (`S + 0x2A & 0x500` = 0).
                let dist = self.senses.foe_flat_distance.raw();
                if !o.mover.down_flag
                    && !o.mover.closed_flag
                    && a.min_distance <= dist
                    && dist <= a.max_distance
                {
                    let follow = if a.flag == 0 { 0 } else { 100 };
                    self.start_airdash(view, a.angle, a.param, follow);
                }
            }
            4 => {
                let left = me.airdashes > 0;
                let full = me.walker.flag == 2 && me.airdashes == view.mover_params.airdash.count;
                let far = self.moving.distance != 0
                    && self.moving.distance < self.senses.foe_flat_distance.raw();
                if (full && self.a_hold >= 0)
                    || (self.bullet_hit_steps >= 0 && left)
                    || (far && left)
                {
                    if self.jump_ready(me, last_pad) {
                        self.a_hold = i32::from(view.mover_params.airdash.dash_steps) << 1;
                    }
                } else if rush_steps(me) == 0 {
                    self.maneuver = 0;
                    self.a_hold = 0;
                    if self.moving.follow_shot > 0 {
                        self.moving.shot_after = self.moving.follow_shot;
                        self.delays.gun = 0;
                    }
                }
            }
            _ => {}
        }
    }

    /// `AiEscapeManeuverStep` : hors manœuvre (0, 1 ou 3), prêt, posé, un repère d'évasion
    /// connu et l'autre assez près : la fuite (mode 0 : jamais ; mode 2 : toujours). Pendant
    /// elle (5), une fois prêt : un airdash en l'air tant que l'autre reste trop près ; sinon,
    /// fin de la fuite.
    fn escape(&mut self, profile: &Profile, view: &Fighting, last_pad: Buttons) {
        let me = view.me.mover;
        let e = &profile.escape;
        match self.maneuver {
            0 | 1 | 3 => {
                if !self.jump_ready(me, last_pad) || me.walker.flag != 0 || view.survey.escape < 0 {
                    return;
                }
                if self.senses.foe_flat_distance.raw() > e.distance || e.mode == 0 {
                    return;
                }
                // Mode 1 : seulement si l'autre n'a pas pris les coups à son pas (bit `0x400`)
                // sans être dans son attaque chargée (`0x20`), et pas s'il est à terre avec plus
                // de 10 pas restants (`0x100`, `S + 0x24`) `[CRA][code lu]` (`0x02104FA4`).
                let o = view.other.mover;
                if e.mode == 1
                    && ((o.down_flag && o.countdown() > 10) || !o.closed_flag || o.charge_flag)
                {
                    return;
                }
                self.start_evade(view, e.param);
            }
            5 => {
                if !self.jump_ready(me, last_pad) {
                    return;
                }
                let near = self.moving.distance < 1
                    || self.senses.foe_flat_distance.raw() < self.moving.distance;
                if near && me.airdashes > 0 && me.walker.flag == 2 {
                    self.a_hold = i32::from(view.mover_params.airdash.dash_steps) << 1;
                    return;
                }
                self.maneuver = 0;
                self.maneuver_left = 0;
                self.clamp_delays(profile, me);
            }
            _ => {}
        }
    }
}

impl Dodges {
    /// `AiProbeChargeDodges` (`0x02101C00`) : les pas de touche remis à [`NEVER`] ; puis, si
    /// l'attaque chargée prédite de l'autre le toucherait, les cinq sondes.
    fn probe(&mut self, view: &Fighting) {
        self.steps = [NEVER; 5];
        if !view.other_charge.would_hit {
            return;
        }
        let me = view.me;
        let toward = view.other.center - me.center;
        let toward = Vec3::new(toward.x, Fx32::ZERO, toward.z);
        if !toward.is_nonzero() {
            return;
        }
        let toward = toward.normalize();
        let max_speed = view.mover_params.walk.max_speed;
        for (i, (sin, cos)) in PROBE_TURNS.into_iter().enumerate() {
            let dir = rot_y(toward, sin, cos);
            // La vitesse de fuite : la vitesse maximale × (1 + cos de l'angle avec la marche) / 2.
            let along = (me.mover.walker.direction.dot(dir).raw() + 0x1000) / 2;
            let speed = Fx32::from_raw(along).mul_round(max_speed);
            self.sound(i, view, dir, speed);
        }
        // Sa lancée : l'élan, la hauteur remplacée par une poussée de saut.
        let v = me.mover.walker.velocity;
        let jump = view.mover_params.jump;
        let pushes = i32::from(jump.extra_pushes);
        let rise = if pushes == 0 {
            0
        } else {
            jump.height.raw() / pushes
        };
        let v = Vec3::new(v.x, Fx32::from_raw(rise), v.z);
        let speed = v.length();
        if v.is_nonzero() {
            self.sound(4, view, v.normalize(), speed);
        }
    }

    /// `AiDodgeChargeProbe` (`0x02101FA0`) : la bulle lancée sur 50,0 dans `dir` (la place
    /// libre : jusqu'au décor) ; le Robo y fuirait à `speed` pendant l'élan puis la ruée de
    /// l'attaque de l'autre, borné par la place libre ; s'il rencontre la boule balayée, les
    /// pas de touche.
    fn sound(&mut self, i: usize, view: &Fighting, dir: Vec3, speed: Fx32) {
        let from = view.me.center;
        let world: &CollisionWorld = view.world;
        let reach = Vec3::mul_add(PROBE_REACH, dir, from);
        let free = world
            .sweep_sphere(from, reach, view.mover_params.bubble_radius)
            .map_or(PROBE_REACH, |hit| hit.distance);
        let c = &view.other_charge;
        let windup = speed.raw().wrapping_mul(c.windup_steps).min(free.raw());
        let rush = speed
            .raw()
            .wrapping_mul(c.rush_steps)
            .wrapping_add(windup)
            .min(free.raw());
        let a = Vec3::mul_add(Fx32::from_raw(windup), dir, from);
        let b = Vec3::mul_add(Fx32::from_raw(rush), dir, from);
        let steps = spheres_meet(
            a,
            b - a,
            view.hit_radius,
            c.sweep_start,
            c.sweep_move,
            c.radius,
        )
        .map_or(NEVER, |t| {
            c.windup_steps + (c.rush_steps.wrapping_mul(t.raw()) >> 12)
        });
        self.dirs[i] = dir;
        self.free[i] = free;
        self.steps[i] = steps;
    }
}

/// `MTX_RotY33` puis `MTX_MultVec33` (NitroSDK) : sommes sur 64 bits, tronquées.
fn rot_y(v: Vec3, sin: i32, cos: i32) -> Vec3 {
    let [x, y, z] = v.raw().map(i64::from);
    let (s, c) = (i64::from(sin), i64::from(cos));
    Vec3::from_raw([
        ((x * c + z * s) >> 12) as i32,
        y as i32,
        ((z * c - x * s) >> 12) as i32,
    ])
}

/// `AiSideOfLineXZ` (`0x021070E8`) : de quel côté de la ligne de `a` vers `b` se trouve `p`,
/// à plat (−1, 0, 1 ; produits arrondis).
fn side_of_line(p: Vec3, a: Vec3, b: Vec3) -> i32 {
    let (d, e) = (b - a, p - a);
    let m = |u: Fx32, v: Fx32| u.mul_round(v).raw();
    (m(d.x, e.z).wrapping_sub(m(d.z, e.x))).signum()
}

/// `S + 0x18` : les pas d'élan de l'airdash en cours, sinon les poussées de saut qui restent.
/// `[CRA][hypothèse vérifiée EXP-062]` : seize films de l'IA identiques au jeu.
pub fn rush_steps(me: &Mover) -> u16 {
    me.airdash
        .map_or(u16::from(me.vertical.pushes_left), |a| a.dash_left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot_y_turns_like_nitro() {
        // (1, 0, 0) tourné de cos 0,5 / sin 0,866 : x = cos, z = −sin.
        let v = rot_y(Vec3::from_raw([0x1000, 0, 0]), 0xDDB, 0x800);
        assert_eq!(v.raw(), [0x800, 0, -0xDDB]);
    }

    #[test]
    fn side_of_line_signs() {
        let a = Vec3::ZERO;
        let b = Vec3::from_raw([0x1000, 0, 0]);
        assert_eq!(side_of_line(Vec3::from_raw([0, 0, 0x1000]), a, b), 1);
        assert_eq!(side_of_line(Vec3::from_raw([0, 0, -0x1000]), a, b), -1);
        assert_eq!(side_of_line(Vec3::from_raw([0x2000, 0, 0]), a, b), 0);
    }
}
