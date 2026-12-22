//! Le suivi du sol : juste après le glissement, `UpdateRobo` cherche le sol sous le Robo et
//! décide s'il s'y pose (`0x020F93C0`–`0x020F96E0`, ov2) `[CRA][CONFIRMÉ EXP-018]` (code lu ;
//! pas relevés reproduits : `hadron-assets/tests/ground_trace.rs`).
//!
//! Image : un fil à plomb. On le laisse tomber d'un peu au-dessus du centre de la bulle
//! (+ 8,0) jusqu'à bien sous les pieds (− 256,0). S'il touche quelque chose d'assez haut, le
//! Robo s'y pose ; sinon, il est en l'air. Au sol, « assez haut » laisse une petite marge
//! (hauteur de la bulle − rayon ≈ 3,5) : c'est ce qui colle le Robo au sol quand il descend
//! une petite marche, au lieu de le faire sauter.

use hadron_fx::{Fx32, Vec3};

use crate::collision::CollisionWorld;
use crate::vertical::fall_intensity;

/// Le haut du fil à plomb : 8,0 au-dessus du centre de la bulle.
const PLUMB_TOP: Fx32 = Fx32::from_raw(0x8000);
/// Le bas du fil à plomb : 256,0 sous les pieds.
const PLUMB_DEPTH: Fx32 = Fx32::from_raw(0x10_0000);

/// L'état d'un Robo que le suivi du sol lit et corrige.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Footing {
    /// Position (`S + 0x70`), après le glissement.
    pub position: Vec3,
    /// Élan (`S + 0x7C`).
    pub velocity: Vec3,
    /// En l'air (drapeau `S + 1` = 2).
    pub airborne: bool,
    /// Le « haut » du sol sous le Robo (`S + 0xB8`), que lit `IntegrateMotion`.
    pub ground: Vec3,
    /// La poussée du sol (`S + 0xA0`) : nulle ici ; un sol qui bouge (tapis, bloc, muret) la
    /// remplit dans `Mover` (`walk.rs`, entraînement de l'objet plus tapis, `0x02026790`)
    /// `[CRA][CONFIRMÉ EXP-036]`.
    pub push: Vec3,
    /// L'objet que le fil à plomb a touché, s'il a touché quelque chose (le bloc résultat
    /// du monde garde alors ses drapeaux, EXP-036).
    pub touched: Option<usize>,
}

/// Ce que le fil à plomb a décidé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Rien sous le Robo : en l'air (la poussée n'est pas touchée).
    NoGround,
    /// Le sol est trop bas : en l'air, poussée remise à zéro.
    TooLow,
    /// Pendant un airdash, ou en montant : la hauteur est seulement bloquée au sol.
    Blocked,
    /// Déjà au sol, il y reste (posé sur le point touché).
    Standing,
    /// Il arrive de l'air : posé, avec l'intensité de la chute (`S + 0x38`). L'appelant
    /// rend les airdashes.
    Landed { intensity: Fx32 },
}

/// Les réglages du suivi du sol pour un Robo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundParams {
    /// La marge sous les pieds au sol : hauteur de la bulle − rayon (`[sp + 0x58]`).
    pub step_down: Fx32,
    /// Gravité et chute de référence, pour l'intensité de la chute.
    pub gravity: Fx32,
    pub reference_fall: Fx32,
}

/// Un pas de suivi du sol. `probe_top` = la hauteur du centre de la bulle que le glissement
/// a laissée (`[sp + 0x200]`) ; `airdashing` = état 6 ou 7 (`S + 4`).
pub fn follow_ground(
    world: &CollisionWorld,
    state: &mut Footing,
    probe_top: Fx32,
    airdashing: bool,
    params: &GroundParams,
) -> Outcome {
    let pos = state.position;
    let from = Vec3::new(pos.x, probe_top + PLUMB_TOP, pos.z);
    let to = Vec3::new(pos.x, pos.y - PLUMB_DEPTH, pos.z);
    let Some(hit) = world.cast_ray(from, to) else {
        state.airborne = true;
        return Outcome::NoGround;
    };
    state.touched = Some(hit.object);
    // Assez haut ? Au sol avec la marge, en l'air sans.
    let limit = if state.airborne {
        pos.y
    } else {
        pos.y - params.step_down
    };
    if limit > hit.point.y {
        state.airborne = true;
        state.push = Vec3::ZERO;
        return Outcome::TooLow;
    }
    if airdashing || (state.airborne && state.velocity.y.raw() > 0) {
        if hit.point.y > state.position.y {
            state.position.y = hit.point.y;
        }
        return Outcome::Blocked;
    }
    // Posé : le point touché devient la position (le fil est vertical : x et z ne changent
    // pas).
    state.position = hit.point;
    let mut outcome = Outcome::Standing;
    if state.airborne {
        let intensity = fall_intensity(state.velocity.y, params.gravity, params.reference_fall);
        state.airborne = false;
        // L'élan perd ce qui rentre dans le sol.
        let into = state.velocity.dot(hit.normal);
        state.velocity = Vec3::mul_add(-into, hit.normal, state.velocity);
        outcome = Outcome::Landed { intensity };
    }
    state.ground = hit.normal;
    state.push = Vec3::ZERO;
    state.velocity.y = Fx32::ZERO;
    outcome
}
