//! L'intégration du mouvement d'un Robo, une fois par pas (EXP-017, fonction `0x020F9D18`,
//! notre nom `IntegrateMotion`).
//!
//! Image : le Robo a un **élan** (sa vitesse) et une **envie** (la vitesse que ses jambes
//! voudraient atteindre, décidée ailleurs par la machine à états). À chaque pas :
//! 1. l'envie est couchée sur le sol (on retire ce qui pointe dans le sol), sans changer sa
//!    longueur ;
//! 2. l'élan perd aussi ce qui pointe dans le sol ;
//! 3. si l'élan est déjà assez proche de l'envie, il la prend d'un coup ; sinon il s'en
//!    rapproche d'une fraction `blend` de l'écart ;
//! 4. une poussée extérieure s'ajoute ;
//! 5. la position avance de l'élan.
//!
//! Écrit d'après notre lecture du code (EXP-017), avec les fonctions de `hadron-fx`, chacune
//! avec l'arrondi de la fonction du jeu qu'elle imite.

use hadron_fx::{Fx32, Vec3};

/// Le drapeau rangé à `S + 1` et passé par adresse : `0` = élan égal à l'envie au dernier pas,
/// `1` = élan encore loin de l'envie, `2` = intégration simplifiée (seulement
/// `position += élan` ; sens exact `[INCONNU]`, vu 71 fois sur 499 dans EXP-017).
pub type MotionFlag = u8;

/// Les réglages passés à chaque appel (lus dans la structure du Robo par l'appelant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionParams {
    /// Écart d'élan au-delà duquel on ne saute pas d'un coup à l'envie (`S + 0x3C`).
    pub limit: Fx32,
    /// Fraction de l'écart rattrapée à chaque pas quand il est grand (`S + 0x40`).
    pub blend: Fx32,
    /// Gravité de pente (`S + 0x64`) : toujours 0 dans EXP-017 (branche non écrite).
    pub slope_gravity: Fx32,
    /// Poussée extérieure ajoutée à l'élan (vecteur à `S + 0xA0`).
    pub push: Vec3,
}

/// Un pas de mouvement. `wish` = l'envie, `normal` = le « haut » du sol sous le Robo.
///
/// # Panique
///
/// Si `slope_gravity` n'est pas nul : cette branche fait tourner un vecteur autour d'un axe
/// (`0x02033D80`, pas encore lue) et n'a jamais été relevée. Mieux vaut s'arrêter net que
/// d'inventer un résultat.
pub fn integrate(
    position: &mut Vec3,
    velocity: &mut Vec3,
    flag: &mut MotionFlag,
    wish: Vec3,
    normal: Vec3,
    params: MotionParams,
) {
    if *flag != 2 {
        // 1. L'envie couchée sur le sol, même longueur.
        let mut target = wish;
        let length = target.length();
        if length > Fx32::ZERO {
            let along_normal = target.dot(normal);
            target = Vec3::mul_add(-along_normal, normal, target);
            target = target.normalize_or_up().scale(length);
        }

        // 2. L'élan perd ce qui pointe dans le sol.
        if velocity.is_nonzero() {
            let along_normal = velocity.dot(normal);
            *velocity = Vec3::mul_add(-along_normal, normal, *velocity);
        }

        // 3. Rattraper l'envie : d'un coup si l'écart est petit, sinon d'une fraction.
        let gap = target - *velocity;
        *flag = if gap.length() > params.limit { 1 } else { 0 };
        *velocity = if *flag == 0 {
            target
        } else {
            Vec3::mul_add(params.blend, gap, *velocity)
        };

        assert!(
            params.slope_gravity == Fx32::ZERO,
            "gravité de pente non nulle : branche non relevée (EXP-017, 0x02033D80)"
        );

        // 4. La poussée extérieure.
        *velocity += params.push;
    }
    // 5. Avancer.
    *position += *velocity;
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Vec3 = Vec3::from_raw([0, 0x1000, 0]);
    const ONE_ONE: MotionParams = MotionParams {
        limit: Fx32::ONE,
        blend: Fx32::ONE,
        slope_gravity: Fx32::ZERO,
        push: Vec3::ZERO,
    };

    #[test]
    fn a_small_gap_is_closed_at_once() {
        // Premier appel relevé (EXP-017) : tombe à −1202 par pas, envie nulle → arrêt net.
        let mut p = Vec3::from_raw([0x165D, 0xE205, 0x555B]);
        let mut v = Vec3::from_raw([0, -1202, 0]);
        let mut flag = 0;
        integrate(&mut p, &mut v, &mut flag, Vec3::ZERO, Vec3::ZERO, ONE_ONE);
        assert_eq!((v, flag), (Vec3::ZERO, 0));
        assert_eq!(p.raw(), [0x165D, 0xE205, 0x555B]);
    }

    #[test]
    fn flag_two_only_moves() {
        let mut p = Vec3::ZERO;
        let mut v = Vec3::from_raw([10, 20, 30]);
        let mut flag = 2;
        integrate(
            &mut p,
            &mut v,
            &mut flag,
            Vec3::from_raw([999, 0, 0]),
            UP,
            ONE_ONE,
        );
        assert_eq!((p.raw(), v.raw(), flag), ([10, 20, 30], [10, 20, 30], 2));
    }

    #[test]
    fn the_wish_is_laid_on_the_ground() {
        // Une envie qui pointe en partie dans le sol devient horizontale.
        let mut p = Vec3::ZERO;
        let mut v = Vec3::ZERO;
        let mut flag = 0;
        let wish = Vec3::from_raw([0x300, -0x400, 0]);
        integrate(&mut p, &mut v, &mut flag, wish, UP, ONE_ONE);
        assert_eq!(v.y, Fx32::ZERO);
        assert!(v.x.raw() > 0x300); // même longueur, couchée sur x
    }
}
