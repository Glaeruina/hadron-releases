//! `Fx32` : un nombre à virgule fixe 20.12, comme ceux du jeu.
//!
//! Image : une règle graduée dont l'unité est coupée en 4096 traits. On ne garde que le
//! **nombre de traits** (un entier) ; c'est le type qui se souvient qu'il faut diviser par 4096.

use std::fmt;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use crate::hardware;

/// Bits de fraction : 1,0 = 2¹² = 4096 traits. `[CRA][CONFIRMÉ EXP-010]`
pub const FRACTION_BITS: u32 = 12;

/// Un demi-trait de produit, ajouté avant de couper pour arrondir (`0x800` = 2048).
const HALF: i64 = 1 << (FRACTION_BITS - 1);

/// Un nombre 20.12 : 20 bits de partie entière (signe compris), 12 bits de fraction.
///
/// C'est un **newtype** : un `i32` enveloppé dans un type à lui. En mémoire, c'est
/// exactement un `i32` (aucun coût) ; mais le compilateur refuse de le mélanger avec un
/// entier ordinaire par erreur.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Fx32(i32);

impl Fx32 {
    /// 0,0.
    pub const ZERO: Self = Self(0);
    /// 1,0 (4096 traits).
    pub const ONE: Self = Self(1 << FRACTION_BITS);

    /// Un `Fx32` à partir de son nombre de traits, tel qu'on le lit dans la mémoire du jeu.
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    /// Le nombre de traits (la valeur telle que le jeu la range en mémoire).
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// Un nombre entier : `n` unités = `n × 4096` traits. Les bits qui sortent à gauche sont
    /// perdus, comme sur la console.
    pub const fn from_int(n: i32) -> Self {
        Self(n << FRACTION_BITS)
    }

    /// Valeur absolue, celle de `0x02033F38` : `−x` si `x < 0`. Comme sur la console,
    /// −2³¹ reste −2³¹ (il n'a pas d'opposé sur 32 bits).
    pub const fn wrapping_abs(self) -> Self {
        Self(self.0.wrapping_abs())
    }

    /// Multiplication **arrondie**, celle du code du combat (ov2) :
    /// `bas32((a·b + 0x800) >> 12)`. `[CRA][CONFIRMÉ EXP-010]`
    ///
    /// Un demi est arrondi vers le haut (vers +∞) : 4,5 traits → 5, −4,5 traits → −4.
    pub const fn mul_round(self, rhs: Self) -> Self {
        // `as i64` : agrandit sans rien perdre (un i32 tient toujours dans un i64).
        // Le produit de deux i32 tient dans un i64 (au plus 2⁶²) : aucun débordement.
        let product = self.0 as i64 * rhs.0 as i64;
        // `>>` sur un nombre signé arrondit vers −∞ ; `as i32` garde les 32 bits du bas,
        // exactement comme le `mov lsr #12 / orr lsl #20` du jeu.
        Self(((product + HALF) >> FRACTION_BITS) as i32)
    }

    /// Multiplication **tronquée**, celle de `VEC_MultAdd` : `bas32((a·b) >> 12)`.
    /// `[CRA][CONFIRMÉ EXP-010]`
    ///
    /// Attention : « tronquée » veut dire « coupée vers −∞ », pas « vers zéro » :
    /// −4,5 traits → −5.
    pub const fn mul_trunc(self, rhs: Self) -> Self {
        let product = self.0 as i64 * rhs.0 as i64;
        Self((product >> FRACTION_BITS) as i32)
    }

    /// Division, celle de `FX_Div` : `q = (a · 2³²) / b` arrondi vers zéro (diviseur matériel),
    /// puis `bas32((q + 2¹⁹) >> 20)`. `[CRA][CONFIRMÉ EXP-010]`
    ///
    /// Image : on décale `a` de 32 bits pour garder beaucoup de chiffres après la virgule
    /// pendant la division, puis on n'en garde que 12, en arrondissant.
    ///
    /// Par 0, le diviseur rend ±1 ([`hardware::div_trunc`]) : le résultat vaut **0**
    /// `[CRA][CONFIRMÉ EXP-024]` (`div0_probe.lua`, sur `FX_Div` du jeu).
    pub const fn div(self, rhs: Self) -> Self {
        let quotient = hardware::div_trunc((self.0 as i64) << 32, rhs.0 as i64);
        // 32 + 12 − 12 = 20 bits de trop ; 2¹⁹ = la moitié de 2²⁰.
        Self((quotient.wrapping_add(1 << 19) >> 20) as i32)
    }

    /// Inverse `1 / self`, celui de `FX_Inv` : exactement `Fx32::ONE.div(self)`.
    /// `[CRA][CONFIRMÉ EXP-010]`
    pub const fn inv(self) -> Self {
        Self::ONE.div(self)
    }

    /// Racine carrée, celle de `FX_Sqrt` : 0 si `self ≤ 0` ; sinon `r = ⌊√(x · 2³²)⌋`
    /// (racine matérielle), puis `(r + 0x200) >> 10`. `[CRA][CONFIRMÉ EXP-010]`
    /// (le cas `≤ 0` est lu dans le code, jamais observé).
    ///
    /// Pourquoi 10 : `√(x · 2³²) = √x · 2¹⁶`, et un `Fx32` attend `√(x / 2¹²) · 2¹² = √x · 2⁶` :
    /// il reste 2¹⁰ de trop.
    pub const fn sqrt(self) -> Self {
        if self.0 <= 0 {
            return Self::ZERO;
        }
        let root = hardware::sqrt_floor((self.0 as u64) << 32);
        // `root` < 2³² ; `+ 0x200` ne peut déborder que si `root` > 2³² − 512, impossible ici
        // (√(2³¹ · 2³²) ≈ 3,04 · 10⁹ < 2³² − 512).
        Self(((root + 0x200) >> 10) as i32)
    }

    /// La valeur en nombre à virgule, **pour l'affichage seulement** (journaux, débogage).
    pub fn to_f64(self) -> f64 {
        f64::from(self.0) / f64::from(1 << FRACTION_BITS)
    }
}

// ---- Opérateurs ----------------------------------------------------------------------
//
// Sur la console, un dépassement « fait le tour » sans bruit (0x7FFFFFFF + 1 = −0x80000000).
// En Rust, `i32 + i32` qui déborde fait PANIQUER le programme en mode debug. On écrit donc
// `wrapping_add` : le même tour que la console, dans tous les modes.

impl Add for Fx32 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0.wrapping_add(rhs.0))
    }
}

impl Sub for Fx32 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0.wrapping_sub(rhs.0))
    }
}

impl Neg for Fx32 {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.wrapping_neg())
    }
}

impl AddAssign for Fx32 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Fx32 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

/// `a * b` : la multiplication **arrondie** du code du combat, la plus fréquente dans le
/// gameplay (EXP-010). Les autres règles ont un nom explicite (`mul_trunc`…), pour qu'on ne
/// puisse pas les confondre.
impl Mul for Fx32 {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        self.mul_round(rhs)
    }
}

// ---- Affichage -----------------------------------------------------------------------

/// `{:?}` montre les deux faces : `Fx32(6144 = 1.5)`.
impl fmt::Debug for Fx32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fx32({} = {})", self.0, self.to_f64())
    }
}

/// `{}` montre la valeur : `1.5`.
impl fmt::Display for Fx32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.to_f64(), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Raccourci : un `Fx32` à partir de son nombre de traits.
    fn fx(raw: i32) -> Fx32 {
        Fx32::from_raw(raw)
    }

    #[test]
    fn one_is_4096_traits() {
        assert_eq!(Fx32::ONE.raw(), 4096);
        assert_eq!(Fx32::from_int(3).raw(), 3 * 4096);
        assert_eq!(Fx32::from_int(-2).to_f64(), -2.0);
        assert_eq!(format!("{:?}", fx(6144)), "Fx32(6144 = 1.5)");
    }

    #[test]
    fn exact_products_do_not_depend_on_rounding() {
        // 1,5 × 1,5 = 2,25 : tombe juste, les deux règles sont d'accord.
        let a = fx(6144);
        assert_eq!((a * a).raw(), 9216);
        assert_eq!(a.mul_trunc(a).raw(), 9216);
    }

    #[test]
    fn half_trait_goes_up_when_rounding() {
        // 3 traits × 1,5 = 4,5 traits : arrondi → 5, tronqué → 4.
        assert_eq!((fx(3) * fx(6144)).raw(), 5);
        assert_eq!(fx(3).mul_trunc(fx(6144)).raw(), 4);
        // −3 traits × 1,5 = −4,5 traits : arrondi vers le HAUT → −4 ; tronqué vers le BAS → −5.
        assert_eq!((fx(-3) * fx(6144)).raw(), -4);
        assert_eq!(fx(-3).mul_trunc(fx(6144)).raw(), -5);
    }

    #[test]
    fn division_rounds_like_fx_div() {
        // 1,5 / 0,5 = 3 (tombe juste).
        assert_eq!(fx(6144).div(fx(2048)).raw(), 3 * 4096);
        // 1 / 3 = 1365,33… traits → 1365 ; −1 / 3 → −1365 (symétrique : quotient vers zéro).
        assert_eq!(Fx32::ONE.div(Fx32::from_int(3)).raw(), 1365);
        assert_eq!((-Fx32::ONE).div(Fx32::from_int(3)).raw(), -1365);
        // Relevés réels (EXP-010, partie B) : a, b → résultat du jeu.
        assert_eq!(fx(-17992).div(fx(-3105)).raw(), 23734);
        assert_eq!(fx(-335872).div(fx(-3709)).raw(), 370917);
        assert_eq!(fx(-1001387520).div(fx(104857600)).raw(), -39117);
    }

    /// Par 0 : 0, comme `FX_Div` du jeu forcé à 0 (`div0_probe.lua` : ±12 345 / 0 → 0) ;
    /// `FX_Inv(0)` aussi.
    #[test]
    fn division_by_zero_gives_zero() {
        assert_eq!(fx(12345).div(Fx32::ZERO), Fx32::ZERO);
        assert_eq!(fx(-12345).div(Fx32::ZERO), Fx32::ZERO);
        assert_eq!(Fx32::ZERO.inv(), Fx32::ZERO);
    }

    #[test]
    fn inverse_is_one_divided() {
        assert_eq!(Fx32::from_int(2).inv().raw(), 2048);
        // Relevés réels : 1 / 1,5 et 1 / (4095 traits).
        assert_eq!(fx(6144).inv().raw(), 2731);
        assert_eq!(fx(4095).inv().raw(), 4097);
    }

    #[test]
    fn square_root_like_fx_sqrt() {
        assert_eq!(Fx32::from_int(4).sqrt().raw(), 2 * 4096);
        // √2 = 1,41421… × 4096 = 5792,6 → 5793.
        assert_eq!(Fx32::from_int(2).sqrt().raw(), 5793);
        // Négatif ou nul → 0 (lu dans le code).
        assert_eq!(Fx32::from_int(-4).sqrt(), Fx32::ZERO);
        // Relevés réels : √(2 traits) et √(4045 traits).
        assert_eq!(fx(2).sqrt().raw(), 91);
        assert_eq!(fx(4045).sqrt().raw(), 4070);
    }

    #[test]
    fn overflow_wraps_like_the_console() {
        // Addition : 0x7FFFFFFF + 1 fait le tour (un `i32` ordinaire paniquerait en debug).
        assert_eq!((fx(i32::MAX) + fx(1)).raw(), i32::MIN);
        assert_eq!((fx(i32::MIN) - fx(1)).raw(), i32::MAX);
        // Produit trop grand : 1000 × 1000 = 1 000 000 ne tient pas en 20.12 (max ≈ 524 287) ;
        // on garde les 32 bits du bas, comme le jeu : 4 096 000 000 − 2³² = −198 967 296.
        let thousand = Fx32::from_int(1000);
        assert_eq!((thousand * thousand).raw(), -198_967_296);
    }
}
