//! L'IA factice de l'adversaire (Phase 7, sous-étape 5, palier 3 ; choix du développeur) :
//! **écrite par nous**, ce n'est pas l'IA du jeu (Phase 10). Fidélité : L2 au mieux.
//!
//! Image : un sparring-partner qui suit un emploi du temps de 3 secondes. Il tourne autour de
//! toi en gardant ses distances, s'arrête pour tirer une rafale, saute de temps en temps, et
//! change de sens à chaque tour d'emploi du temps. S'il ne te voit pas, il avance vers toi en
//! biais pour contourner l'obstacle.
//!
//! En vrai : comme l'IA du jeu, elle ne commande le Robo que par une **manette virtuelle**
//! (`S + 0x3ABC`…, EXP-022) : elle rend des boutons tenus, que la lecture de manette
//! ([`crate::Pad::read`]) transforme en appuis, exactement comme les nôtres. Aucun tirage
//! aléatoire : elle ne touche pas au générateur du combat.

use hadron_fx::{Angle, Fx32, Vec3};

use crate::Buttons;
use crate::direction::wish_direction;

/// La durée d'un tour d'emploi du temps, en pas (≈ 3 s).
pub const CYCLE: u32 = 90;
/// Pas d'attente avant la première rafale (≈ 1 s), puis entre deux rafales (≈ 1,5 s).
pub const FIRST_SHOT: u32 = 30;
pub const RELOAD: u32 = 45;
/// Pas immobiles à partir du tir (B tenu, puis la bulle de tir).
const HOLD: u32 = 12;
/// Le pas du saut, un tour sur deux.
const JUMP_AT: u32 = 75;
/// Tous les combien de pas il vérifie qu'il avance, et de combien au moins.
const STUCK_EVERY: u32 = 15;
const STUCK_BELOW: Fx32 = Fx32::ONE;
/// En deçà, il recule ; au-delà, il avance (unités de l'arène, 1,0 = 4096).
const NEAR: Fx32 = Fx32::from_int(30);
const FAR: Fx32 = Fx32::from_int(70);

/// Les huit positions de la croix.
const CROSS: [Buttons; 8] = [
    Buttons::UP,
    Buttons::from_bits(Buttons::UP.bits() | Buttons::RIGHT.bits()),
    Buttons::RIGHT,
    Buttons::from_bits(Buttons::DOWN.bits() | Buttons::RIGHT.bits()),
    Buttons::DOWN,
    Buttons::from_bits(Buttons::DOWN.bits() | Buttons::LEFT.bits()),
    Buttons::LEFT,
    Buttons::from_bits(Buttons::UP.bits() | Buttons::LEFT.bits()),
];

/// L'IA factice : son horloge, son sens de rotation, son temps de recharge, et le point d'où
/// elle mesure si elle avance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DummyAi {
    /// Pas faits depuis le début.
    pub clock: u32,
    /// Sens de rotation autour de la cible (change à chaque tour d'emploi du temps, ou quand
    /// elle est coincée).
    pub clockwise: bool,
    /// Pas avant de pouvoir tirer à nouveau.
    pub reload: u32,
    /// Pas depuis la dernière rafale (immobile pendant [`HOLD`] pas).
    pub since_shot: u32,
    /// Sa position il y a au plus [`STUCK_EVERY`] pas.
    pub anchor: Option<Vec3>,
}

impl Default for DummyAi {
    fn default() -> Self {
        Self {
            clock: 0,
            clockwise: false,
            reload: FIRST_SHOT,
            since_shot: HOLD,
            anchor: None,
        }
    }
}

impl DummyAi {
    /// Les boutons tenus pour ce pas. `own` = sa position, `target` = la nôtre, `sees` = la
    /// ligne de vue, `camera` = l'angle avec lequel le jeu lira sa croix (dans l'arène de test,
    /// celui de notre caméra : EXP-026, relevé 5).
    pub fn decide(&mut self, own: Vec3, target: Vec3, sees: bool, camera: Angle) -> Buttons {
        let t = self.clock % CYCLE;
        self.clock = self.clock.wrapping_add(1);
        if t == CYCLE - 1 {
            self.clockwise = !self.clockwise;
        }
        // Coincée (contre un muret, la caisse) : elle change de sens.
        if self.clock.is_multiple_of(STUCK_EVERY) {
            if let Some(anchor) = self.anchor {
                let moved = Vec3::new(own.x - anchor.x, Fx32::ZERO, own.z - anchor.z);
                if moved.length() < STUCK_BELOW && self.since_shot >= HOLD {
                    self.clockwise = !self.clockwise;
                }
            }
            self.anchor = Some(own);
        }
        // La rafale : dès qu'elle nous voit, une fois rechargée (B tenu 2 pas).
        self.reload = self.reload.saturating_sub(1);
        self.since_shot = self.since_shot.saturating_add(1);
        let fire = sees && self.reload == 0;
        if fire {
            self.reload = RELOAD;
            self.since_shot = 0;
        }

        // Vers la cible, à plat ; et le côté (à angle droit), selon le sens de rotation.
        let to = Vec3::new(target.x - own.x, Fx32::ZERO, target.z - own.z);
        let distance = to.length();
        let ahead = to.normalize_or_up();
        let up = Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO);
        let side = if self.clockwise {
            ahead.cross(up)
        } else {
            up.cross(ahead)
        };
        let shooting = self.since_shot < HOLD;
        let wish = if shooting {
            Vec3::ZERO
        } else if !sees {
            ahead + side
        } else if distance > FAR {
            Vec3::mul_add(Fx32::from_raw(0x800), side, ahead)
        } else if distance < NEAR {
            side - ahead
        } else {
            side
        };

        let mut held = cross_toward(wish, camera);
        if self.since_shot < 2 {
            held = held | Buttons::B;
        }
        if t == JUMP_AT && self.clockwise {
            held = held | Buttons::A;
        }
        held
    }
}

/// La position de la croix qui mène le plus près de `wish`, lue avec l'angle de caméra
/// `camera` (comme le fait `WishDirectionFromPad`), ou rien.
pub fn cross_toward(wish: Vec3, camera: Angle) -> Buttons {
    if !wish.is_nonzero() {
        return Buttons::NONE;
    }
    let mut best = (Buttons::NONE, Fx32::from_raw(i32::MIN));
    for held in CROSS {
        let Some(direction) = wish_direction(held, camera) else {
            continue;
        };
        let score = direction.dot(wish);
        if score > best.1 {
            best = (held, score);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, z: i32) -> Vec3 {
        Vec3::new(Fx32::from_int(x), Fx32::ZERO, Fx32::from_int(z))
    }

    /// La croix choisie mène bien vers l'envie, quelle que soit la caméra (on ne suppose rien :
    /// on vérifie avec `wish_direction`, comme le jeu lira la croix).
    #[test]
    fn the_cross_points_toward_the_wish() {
        for camera in [Angle::ZERO, Angle::from_raw(0x2E00)] {
            for wish in [at(0, 10), at(10, 0), at(-7, -7), at(3, -9)] {
                let held = cross_toward(wish, camera);
                let direction = wish_direction(held, camera).expect("une direction");
                // À moins de 22,5° : cos > 0,92 (3 780 / 4 096).
                let cos = direction.dot(wish.normalize_or_up());
                assert!(cos > Fx32::from_raw(3780), "{wish:?} → {held:?}");
            }
        }
        assert_eq!(cross_toward(Vec3::ZERO, Angle::ZERO), Buttons::NONE);
    }

    /// L'emploi du temps : la première rafale au bout de 30 pas, puis toutes les 45 (B tenu
    /// 2 pas), immobile pendant le tir, jamais sans nous voir ; un saut au pas 75 d'un tour
    /// sur deux.
    #[test]
    fn the_schedule() {
        let (own, target) = (at(0, 0), at(0, 50));
        let mut ai = DummyAi::default();
        let held: Vec<Buttons> = (0..2 * CYCLE)
            .map(|_| ai.decide(own, target, true, Angle::ZERO))
            .collect();
        let with = |b: Buttons| -> Vec<u32> {
            (0..2 * CYCLE)
                .filter(|&i| held[i as usize].contains(b))
                .collect()
        };
        assert_eq!(with(Buttons::B), [29, 30, 74, 75, 119, 120, 164, 165]);
        assert_eq!(held[35], Buttons::NONE);
        let mut blind = DummyAi::default();
        assert!((0..CYCLE).all(|_| {
            !blind
                .decide(own, target, false, Angle::ZERO)
                .contains(Buttons::B)
        }));
    }

    /// Le saut : au pas 75 du tour où elle tourne dans le sens des aiguilles.
    #[test]
    fn the_jump() {
        let (own, target) = (at(0, 0), at(0, 50));
        let mut ai = DummyAi::default();
        let jumps: Vec<u32> = (0..2 * CYCLE)
            .filter(|_| {
                ai.decide(own, target, false, Angle::ZERO)
                    .contains(Buttons::A)
            })
            .collect();
        assert_eq!(jumps, [CYCLE + 75]);
    }

    /// Coincée sur place (et sans tirer), elle change de sens toutes les 15 pas.
    #[test]
    fn a_stuck_dummy_turns_around() {
        let (own, target) = (at(0, 0), at(0, 50));
        let mut ai = DummyAi::default();
        let first = ai.decide(own, target, false, Angle::ZERO);
        let flips = (1..60)
            .map(|_| ai.decide(own, target, false, Angle::ZERO))
            .filter(|&held| held != first)
            .count();
        assert!(flips > 0);
    }
}
