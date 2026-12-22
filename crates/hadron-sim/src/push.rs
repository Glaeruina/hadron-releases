//! Deux Robos qui se touchent se repoussent (EXP-021).
//! Référence : `docs/experiments/EXP-021-robo-contre-robo.md`.
//!
//! Image : deux ballons mous. À la fin de chaque pas, après les deux Robos et leurs pistolets,
//! le jeu (`PushRobos`, `0x020F3F78`, appelé par `0x020E6D60`) regarde, **vus de dessus**, deux
//! cercles autour des Robos. S'ils se chevauchent, chacun recule d'un petit bout du
//! chevauchement (≈ 9 %), à l'opposé de l'autre. Ce n'est pas un mur : un Robo qui fonce sur
//! l'autre peut le traverser, la poussée ne fait que les écarter peu à peu.

use hadron_fx::{Fx32, Vec3};

/// Un Robo tel que la poussée le voit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Body {
    /// Sa position (`S + 0x70`) : c'est elle que la poussée déplace.
    pub position: Vec3,
    /// Le centre de son cercle (`[objet + 4]` = `S + 0x308`, le point visé ; seuls x et z
    /// comptent).
    pub center: Vec3,
    /// Le rayon de son cercle (`fx32 [fiche body + 0x238]` : 4,0 pour `SP_05` et `SP_07`).
    pub radius: Fx32,
    /// `s8 S + 4` = 8 : un sous-état où **l'autre** Robo n'est pas poussé (rôle `[INCONNU]`).
    pub holds_other: bool,
}

/// La moitié, puis 0,1875 : la part du chevauchement que chaque Robo rattrape par pas.
const HALF: Fx32 = Fx32::from_raw(0x800);
const SHARE: Fx32 = Fx32::from_raw(0x300);

/// Écarte deux Robos qui se chevauchent (`0x020F3F78`) `[CRA]` (code lu) ; positions après la
/// poussée `[CONFIRMÉ EXP-021]` (relevé 1).
///
/// 1. les deux centres ramenés à plat (y = 0) ; `d` = leur distance ;
/// 2. si `d` ≥ somme des rayons : rien ;
/// 3. `poussée = (chevauchement × 0,5) × 0,1875`, deux multiplications arrondies ;
/// 4. `a` recule de `poussée` le long de la direction a → b, `b` avance d'autant.
///
/// Le jeu teste ensuite chaque déplacement contre le décor (`0x0202F650`) et garde le point
/// touché si la réponse vaut 4 ; mais cette fonction ne rend que 2 ou 3 (EXP-018) : le décor
/// n'arrête donc jamais la poussée `[CRA][code lu ; CONFIRMÉ EXP-018]`, et on ne fait pas ce test.
/// Rend `true` si les deux cercles se chevauchaient **et** si les deux centres sont à moins
/// d'une somme des rayons l'un de l'autre en hauteur : le « contact » qui transmet la saleté
/// (`RoboContact`, `0x020493E8`, les autres conditions chez l'appelant : EXP-073, 12.5).
pub fn push_apart(a: &mut Body, b: &mut Body) -> bool {
    let flat = |v: Vec3| Vec3::new(v.x, Fx32::ZERO, v.z);
    let gap = flat(b.center) - flat(a.center);
    let distance = gap.length();
    let reach = a.radius + b.radius;
    if distance >= reach {
        return false;
    }
    let touching = (b.center.y - a.center.y).raw().wrapping_abs() < reach.raw();
    let direction = gap.normalize_or_up();
    let push = ((reach - distance) * HALF) * SHARE;
    if !b.holds_other {
        a.position = Vec3::mul_add(-push, direction, a.position);
    }
    if !a.holds_other {
        b.position = Vec3::mul_add(push, direction, b.position);
    }
    touching
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(x: i32, z: i32) -> Body {
        let at = Vec3::from_raw([x << 12, 410, z << 12]);
        Body {
            position: at,
            center: Vec3::from_raw([x << 12, 7 << 12, z << 12]),
            radius: Fx32::from_raw(0x4000),
            holds_other: false,
        }
    }

    /// Loin : rien. À 6 l'un de l'autre (rayons 4 + 4) : chevauchement 2, poussée
    /// 2 × 0,5 × 0,1875 = 0,1875 chacun, à l'opposé l'un de l'autre.
    #[test]
    fn overlapping_robots_drift_apart() {
        let (mut a, mut b) = (body(0, 0), body(10, 0));
        push_apart(&mut a, &mut b);
        assert_eq!((a, b), (body(0, 0), body(10, 0)));
        let (mut a, mut b) = (body(0, 0), body(6, 0));
        push_apart(&mut a, &mut b);
        assert_eq!(a.position.x.raw(), -0x300);
        assert_eq!(b.position.x.raw(), (6 << 12) + 0x300);
        assert_eq!((a.position.z, b.position.z), (Fx32::ZERO, Fx32::ZERO));
    }

    /// La hauteur ne compte pas : un Robo au-dessus de l'autre est poussé de côté.
    #[test]
    fn height_is_ignored() {
        let (mut a, mut b) = (body(0, 0), body(6, 0));
        b.center.y = Fx32::from_raw(100 << 12);
        push_apart(&mut a, &mut b);
        assert_eq!(a.position.x.raw(), -0x300);
    }
}
