//! La prédiction de l'attaque chargée (Phase 10, sous-étape 10.4, palier 4d) : à chaque tour,
//! chaque cerveau se demande si l'attaque chargée de **son** Robo toucherait l'autre.
//!
//! Image : un brouillon de l'attaque, en deux traits. Le premier trait est l'élan (phase 0),
//! le second la ruée (phase 1) ; un mur raccourcit un trait. Pendant la ruée, la boule de
//! l'attaque balaie son trait, et l'autre Robo, une boule lui aussi, continue sur son élan :
//! se rencontrent-elles ? Alors l'attaque toucherait, en tant de pas.
//!
//! En vrai : `AiPredictChargeHit` (`0x0210211C`), appelée par `AiBrainsStep` pour les deux
//! cerveaux avant que le Robo 1 pense, sur les Robos tels que la fin du pas précédent les a
//! laissés `[CRA][code lu]`. L'autre cerveau la lit pour esquiver (`AiDodgeChargeAttackStep`,
//! palier 5).

use hadron_fx::{Angle, Fx32, Vec3};

use crate::charge::ChargeParams;
use crate::collision::{CollisionWorld, spheres_meet};

/// `AiBrain + 0x614` à `+0x63C` : la prédiction, refaite à chaque tour (les quatre premiers
/// champs remis à 0 d'abord ; le balayage garde sa dernière valeur quand il n'est pas refait).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChargeForecast {
    /// `+0x614` : l'attaque toucherait l'autre.
    pub would_hit: bool,
    /// `+0x618` : en combien de pas.
    pub hit_steps: i32,
    /// `+0x61C` : les pas de l'élan (phase 0) dans la prédiction.
    pub windup_steps: i32,
    /// `+0x620` : les pas de la ruée (phase 1).
    pub rush_steps: i32,
    /// `+0x624`, `+0x630` : le départ de la boule balayée pendant la ruée, et son déplacement.
    pub sweep_start: Vec3,
    pub sweep_move: Vec3,
    /// `+0x63C` : le rayon de cette boule.
    pub radius: Fx32,
}

/// Une attaque chargée en cours (`S + 4` = 8) : sa phase (`S + 5`), ses pas restants
/// (`S + 0x24`), sa direction (`S + 0xC4`).
#[derive(Clone, Copy, Debug)]
pub struct Rushing {
    pub phase: i8,
    pub left: i16,
    pub heading: Vec3,
}

/// Un Robo tel que la prédiction le lit.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    /// `S + 0x70`, `S + 0x7C`, `S + 0x308`.
    pub position: Vec3,
    pub velocity: Vec3,
    pub center: Vec3,
    /// Son attaque chargée en cours, s'il en a une.
    pub rushing: Option<Rushing>,
    /// Le rayon de sa bulle (`body + 0x234`) : un trait arrêté par un mur s'en tient à ce rayon.
    pub bubble_radius: Fx32,
    /// Sa vitesse maximale au sol (`S + 0x39F8`) et le rayon de sa sphère de touche
    /// (`body + 0x23C`) : la boule de l'autre, pour un cerveau sans fiche.
    pub max_speed: Fx32,
    pub touch_radius: Fx32,
}

impl ChargeForecast {
    /// La prédiction de l'attaque de `me` (réglages `params` : fiche du corps `+0x280` à
    /// `+0x2A0`) contre `other`. `reach_factor` : le facteur de portée de la fiche
    /// `commander` (`+0x3A0`), `None` pour un cerveau sans fiche ; avec une fiche, l'autre
    /// continue sur son élan, et les rayons changent.
    pub fn predict(
        &mut self,
        me: Side,
        params: &ChargeParams,
        other: Side,
        reach_factor: Option<Fx32>,
        world: &CollisionWorld,
    ) {
        (self.would_hit, self.hit_steps) = (false, 0);
        (self.windup_steps, self.rush_steps) = (0, 0);
        let toward = other.position - me.position;
        let toward = Vec3::new(toward.x, Fx32::ZERO, toward.z);
        // `VEC_NormalizeOrKeep` rend 0 pour un vecteur nul : rien à prédire.
        if !toward.is_nonzero() {
            return;
        }
        let toward = toward.normalize();
        // En pleine attaque : sa direction et sa phase, depuis les centres ; sinon vers l'autre,
        // depuis les centres avancés d'un pas d'élan (et un pas de plus à compter).
        let (heading, phase, start, other_start) = match me.rushing {
            Some(r) => (r.heading, r.phase, me.center, other.center),
            None => {
                self.hit_steps += 1;
                (
                    toward,
                    0,
                    me.center + me.velocity,
                    other.center + other.velocity,
                )
            }
        };
        let follows = reach_factor.is_some();
        // L'autre continue sur son élan pendant `steps` pas (cerveau doté d'une fiche).
        let drift = |from: Vec3, steps: i32| {
            if !follows {
                return from;
            }
            let to = Vec3::mul_add(Fx32::from_raw(steps << 12), other.velocity, from);
            stop_at_wall(world, from, to, other.bubble_radius)
        };
        let (from, other_from) = match (phase, me.rushing) {
            (0, rushing) => {
                self.windup_steps = match rushing {
                    Some(r) => i32::from(r.left) + 1,
                    None => i32::from(params.phase_steps[0]) + 1,
                };
                let reach = self.windup_steps.wrapping_mul(params.phase_speed[0].raw());
                let tilted = tilt(heading, params.phase_angle[0]);
                let to = Vec3::mul_add(Fx32::from_raw(reach), tilted, start);
                let from = stop_at_wall(world, start, to, me.bubble_radius);
                self.rush_steps = i32::from(params.phase_steps[1]) - 1;
                (from, drift(other_start, self.windup_steps))
            }
            (1, Some(r)) => {
                self.rush_steps = i32::from(r.left) - 1;
                (start, other_start)
            }
            _ => return,
        };
        if self.rush_steps < 0 {
            return;
        }
        let reach = self.rush_steps.wrapping_mul(params.phase_speed[1].raw());
        let tilted = tilt(heading, params.phase_angle[1]);
        let to = Vec3::mul_add(Fx32::from_raw(reach), tilted, from);
        let sweep_move = stop_at_wall(world, from, to, me.bubble_radius) - from;
        let mut sweep_start = Vec3::mul_add(params.sphere_forward, heading, from);
        sweep_start.y += params.sphere_lift;
        let other_move = drift(other_from, self.rush_steps) - other_from;
        let (radius, other_radius) = match reach_factor {
            None => (
                params.phase_speed[1] + params.sphere_radius,
                other.max_speed + other.touch_radius,
            ),
            Some(f) => (params.sphere_radius.mul_round(f), other.touch_radius),
        };
        let meet = spheres_meet(
            sweep_start,
            sweep_move,
            radius,
            other_from,
            other_move,
            other_radius,
        );
        // Une rencontre compte si rien ne sépare le départ de la ruée de l'autre.
        if let Some(t) = meet.filter(|_| world.cast_ray(from, other_from).is_none()) {
            self.would_hit = true;
            // `Div32Signed` (vers zéro) de `ruée × t + 0xFFF` par 1,0 : arrondi vers le haut.
            let rush = self.rush_steps.wrapping_mul(t.raw()).wrapping_add(0xFFF) / 0x1000;
            self.hit_steps += self.windup_steps + rush;
        }
        (self.sweep_start, self.sweep_move, self.radius) = (sweep_start, sweep_move, radius);
    }
}

/// La direction d'une phase : `heading` (à plat) × cos de l'inclinaison, sa hauteur
/// remplacée par le sinus (`VEC_Scale`, puis `y` = sin).
fn tilt(heading: Vec3, angle: Angle) -> Vec3 {
    let mut v = heading.scale(angle.cos());
    v.y = angle.sin();
    v
}

/// Un trait de `from` à `to` arrêté par un mur : le point touché, écarté du mur du rayon de
/// la bulle le long de sa normale (`VEC_MultAdd`).
fn stop_at_wall(world: &CollisionWorld, from: Vec3, to: Vec3, bubble: Fx32) -> Vec3 {
    match world.cast_ray(from, to) {
        Some(hit) => Vec3::mul_add(bubble, hit.normal, hit.point),
        None => to,
    }
}
