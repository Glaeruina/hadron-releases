//! Le diviseur et la racine **matériels** de la DS, imités en Rust.
//!
//! Image : à côté du processeur, la DS a une petite calculatrice. Le jeu y écrit deux nombres,
//! attend qu'elle ait fini, puis lit le résultat. Ici, pas de calculatrice : on fait le même
//! calcul en Rust, avec le même arrondi.
//!
//! Ce que fait le matériel vient de GBATEK `[DS][SOURCE GBATEK]` ; que le jeu s'en serve, et
//! comment, vient d'EXP-010 `[CRA][CONFIRMÉ EXP-010]`.

/// Division signée 64 bits, quotient arrondi **vers zéro** (le diviseur matériel, modes 64/32
/// et 64/64, ceux de `FX_Div`, `FX_Inv` et `VEC_Normalize`). `[DS][SOURCE GBATEK]`, cohérent
/// avec les 13 671 relevés d'EXP-010.
///
/// Les deux débordements du matériel `[DS][SOURCE GBATEK]` (« Division Overflows ») :
/// - **division par 0** : le quotient vaut ±1, de signe **opposé** au numérateur (−1 pour un
///   numérateur positif ou nul, +1 pour un négatif). Vérifié sur les fonctions du jeu dans
///   melonDS `[CRA][CONFIRMÉ EXP-024]` (`div0_probe.lua` : `FX_Div(±12 345, 0)` = 0 et
///   `VEC_Normalize(0)` = (0, 0, 0), comme ces formules le prédisent ; bit « division par 0 »
///   de `DIVCNT` levé). Le mode 32/32, qui inverse en plus les 32 bits du haut, n'est pas
///   écrit ici (aucune de nos fonctions ne l'emploie) ;
/// - **−MAX / −1** : le quotient vaut −MAX, ce que fait `wrapping_div`.
///
/// Image : la calculatrice ne plante pas sur un 0 ; elle répond un petit nombre convenu, que
/// les formules du jeu transforment ensuite en 0.
pub const fn div_trunc(num: i64, den: i64) -> i64 {
    if den == 0 {
        return if num < 0 { 1 } else { -1 };
    }
    // L'opérateur `/` de Rust arrondit déjà vers zéro, comme le matériel.
    num.wrapping_div(den)
}

/// Racine carrée d'un entier 64 bits non signé, arrondie **vers le bas** (la racine
/// matérielle, mode 64 bits). `[DS][SOURCE GBATEK]` ; le résultat tient toujours sur 32 bits.
pub const fn sqrt_floor(x: u64) -> u32 {
    // `isqrt` : racine entière exacte (sans passer par un flottant).
    x.isqrt() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn division_rounds_toward_zero() {
        assert_eq!(div_trunc(7, 2), 3);
        assert_eq!(div_trunc(-7, 2), -3); // vers zéro, et non −4
        assert_eq!(div_trunc(7, -2), -3);
    }

    /// Par 0 : ±1, de signe opposé au numérateur (GBATEK).
    #[test]
    fn division_by_zero_gives_the_opposite_sign() {
        assert_eq!(div_trunc(1, 0), -1);
        assert_eq!(div_trunc(0, 0), -1);
        assert_eq!(div_trunc(-1, 0), 1);
        assert_eq!(div_trunc(i64::MIN, -1), i64::MIN);
    }

    #[test]
    fn square_root_rounds_down() {
        assert_eq!(sqrt_floor(15), 3);
        assert_eq!(sqrt_floor(16), 4);
        assert_eq!(sqrt_floor(u64::MAX), u32::MAX);
    }
}
