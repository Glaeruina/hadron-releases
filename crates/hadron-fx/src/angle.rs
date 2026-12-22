//! Les angles du jeu et la table sinus / cosinus.
//!
//! Image : un tour complet est découpé en 65 536 crans (un entier de 16 bits). Pour trouver
//! le sinus, le jeu regarde dans un tableau de 4096 cases préparé d'avance : il lui suffit
//! d'enlever les 4 derniers bits de l'angle (`angle >> 4`) pour obtenir le numéro de la case.
//!
//! La table du jeu vaut **exactement** `round(4096 × sin)` et `round(4096 × cos)`
//! `[CRA][CONFIRMÉ EXP-010]`. On ne la copie donc pas : on la **recalcule pendant la
//! compilation** (`const fn`), de façon identique sur toutes les machines.

use std::ops::{Add, Sub};

use crate::Fx32;

/// Nombre de cases de la table : une par groupe de 16 crans. `[CRA][CONFIRMÉ EXP-010]`
pub const TABLE_SIZE: usize = 4096;

/// Un angle : 65 536 crans = un tour (`0x4000` = 90°, `0x8000` = 180°).
/// `[CRA][CONFIRMÉ EXP-010]`
///
/// Le jeu passe ses angles dans des registres de 32 bits ; nous les gardons sur 16 bits, qui
/// font le tour tout seuls. Un angle hors de 0 à 65 535 n'a jamais été observé (630 rotations,
/// EXP-010) ; ce que ferait le jeu dans ce cas est `[INCONNU]`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct Angle(u16);

impl Angle {
    /// 0°.
    pub const ZERO: Self = Self(0);
    /// 90°.
    pub const QUARTER: Self = Self(0x4000);
    /// 180°.
    pub const HALF: Self = Self(0x8000);

    /// Un angle à partir de son nombre de crans.
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    /// Le nombre de crans.
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// La case de la table : les 4 bits du bas de l'angle sont ignorés. `[CRA][CONFIRMÉ EXP-010]`
    pub const fn index(self) -> usize {
        (self.0 >> 4) as usize
    }

    /// Sinus, lu dans la table (1,0 = 4096 traits).
    pub fn sin(self) -> Fx32 {
        Fx32::from_raw(i32::from(SIN_COS[self.index()][0]))
    }

    /// Cosinus, lu dans la table.
    pub fn cos(self) -> Fx32 {
        Fx32::from_raw(i32::from(SIN_COS[self.index()][1]))
    }

    /// L'angle du point `(x, y)` vu depuis l'origine, comme `FX_Atan2` du jeu (`0x0206A564`,
    /// entrées `y` puis `x`) : 0 = vers les `x` positifs, `0x4000` = vers les `y` positifs.
    /// `[CRA][CONFIRMÉ EXP-017]`
    ///
    /// Image : on ramène le point dans le premier huitième de tour (entre 0° et 45°) en
    /// oubliant les signes, on y lit l'angle dans une petite table, puis on « replie » le
    /// résultat vers le bon huitième, comme on retrouverait une heure dans un miroir.
    ///
    /// En vrai : `t = ATAN[FX_Div(petit, grand) >> 5]` avec `petit` / `grand` = la plus
    /// petite / la plus grande des deux valeurs absolues ; `θ = t` si `|y| < |x|`, sinon
    /// `0x4000 − t` ; `x < 0` → `0x8000 − θ` ; `y < 0` → `−θ` (sur 16 bits). Le point
    /// `(0, 0)` donne 0. Les diagonales (`|x| = |y|`) tombent sur la case 128 = `0x2000`.
    pub fn atan2(y: Fx32, x: Fx32) -> Self {
        let (ay, ax) = (y.raw().wrapping_abs(), x.raw().wrapping_abs());
        if ay == 0 && ax == 0 {
            return Self::ZERO;
        }
        let (small, big) = if ay < ax { (ay, ax) } else { (ax, ay) };
        // Rapport petit / grand entre 0 et 1,0 (4096 traits) → case 0 à 128.
        let ratio = Fx32::from_raw(small).div(Fx32::from_raw(big)).raw();
        let t = ATAN[(ratio >> 5) as usize] as u16;
        let mut angle = if ay < ax { t } else { 0x4000 - t };
        if x.raw() < 0 {
            angle = 0x8000 - angle;
        }
        if y.raw() < 0 {
            angle = angle.wrapping_neg();
        }
        Self(angle)
    }

    /// L'angle dont le cosinus vaut `c`, entre 0 et un demi-tour, comme `0x02033B54` du jeu
    /// (notre nom : `FX_Acos`). `[CRA][CONFIRMÉ EXP-017]` (relevé 20 : code lu, vérifié à
    /// travers les 153 pas de la caméra REAR, pas isolément).
    ///
    /// Image : un cosinus `c` et son sinus `s` sont les deux côtés d'un triangle de grande
    /// diagonale 1. On calcule `s = √(1 − c²)`, puis on mesure l'angle de ce triangle avec
    /// [`Angle::atan2`], qu'on retourne en partant de la verticale (`0x4000 − …`).
    ///
    /// En vrai : `|c| > 1,0` → 0 ; `s = FX_Sqrt(1,0 − arrondi(c·c))` ; `s ≠ 0` →
    /// `0x4000 − FX_Atan2(c, s)` ; sinon `c > 0` → 0, `c ≤ 0` → `0x8000`.
    pub fn acos(c: Fx32) -> Self {
        if c.wrapping_abs().raw() > Fx32::ONE.raw() {
            return Self::ZERO;
        }
        let s = (Fx32::ONE - c.mul_round(c)).sqrt();
        if s.raw() != 0 {
            Self::QUARTER - Self::atan2(c, s)
        } else if c.raw() > 0 {
            Self::ZERO
        } else {
            Self::HALF
        }
    }
}

/// Tourner plus loin : au-delà d'un tour, on repart de 0 (comme une aiguille de montre).
impl Add for Angle {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0.wrapping_add(rhs.0))
    }
}

impl Sub for Angle {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0.wrapping_sub(rhs.0))
    }
}

// ---- La table, calculée pendant la compilation -----------------------------------------
//
// `static` (et non `const`) : une seule copie de la table dans le programme. Une `const` de
// cette taille serait recopiée à chaque endroit où on l'utilise.

/// `SIN_COS[case] = [sin, cos]`, en traits (s16), comme la table du jeu à `0x020B1ECC`.
pub static SIN_COS: [[i16; 2]; TABLE_SIZE] = build_table();

/// Sinus de `k / 4096` de tour, pour `k` de 0 à 1024 (le premier quart de tour seulement),
/// par la série de Taylor : `x − x³/3! + x⁵/5! − …`.
///
/// Sur un quart de tour (`x ≤ π/2`), 15 termes donnent une précision bien meilleure que ce
/// qu'il faut pour arrondir au trait près (le dernier terme vaut moins de 10⁻²⁰).
const fn sin_first_quarter(k: usize) -> f64 {
    let x = k as f64 * (2.0 * std::f64::consts::PI / TABLE_SIZE as f64);
    let mut term = x;
    let mut sum = x;
    let mut n = 1.0;
    while n < 30.0 {
        // Terme suivant : multiplier par −x² / ((n + 1)(n + 2)).
        term = -term * x * x / ((n + 1.0) * (n + 2.0));
        sum += term;
        n += 2.0;
    }
    sum
}

/// Le sinus de la case `i`, à partir du premier quart de tour (symétries du cercle).
const fn sin_from_quarter(quarter: &[i16; TABLE_SIZE / 4 + 1], i: usize) -> i16 {
    let q = TABLE_SIZE / 4;
    let r = i % q;
    match i / q {
        0 => quarter[r],      // 0° à 90° : tel quel
        1 => quarter[q - r],  // 90° à 180° : en miroir
        2 => -quarter[r],     // 180° à 270° : négatif
        _ => -quarter[q - r], // 270° à 360° : négatif, en miroir
    }
}

/// Construit la table entière. `const fn` : c'est le **compilateur** qui l'exécute.
const fn build_table() -> [[i16; 2]; TABLE_SIZE] {
    // 1. Le premier quart de tour, arrondi au trait le plus proche (valeurs ≥ 0 : `+ 0,5`
    //    puis on coupe, c'est l'arrondi au plus proche).
    let mut quarter = [0i16; TABLE_SIZE / 4 + 1];
    let mut k = 0;
    while k < quarter.len() {
        quarter[k] = (sin_first_quarter(k) * 4096.0 + 0.5) as i16;
        k += 1;
    }
    // 2. Le reste par symétrie ; cos(case) = sin(case + un quart de tour).
    let mut table = [[0i16; 2]; TABLE_SIZE];
    let mut i = 0;
    while i < TABLE_SIZE {
        table[i] = [
            sin_from_quarter(&quarter, i),
            sin_from_quarter(&quarter, (i + TABLE_SIZE / 4) % TABLE_SIZE),
        ];
        i += 1;
    }
    table
}

// ---- La table de l'arc tangente ----------------------------------------------------------

/// Nombre de cases de la table d'arc tangente : rapports 0/128 à 128/128. `[CRA][CONFIRMÉ EXP-017]`
pub const ATAN_SIZE: usize = 129;

/// `ATAN[k] = round(atan(k / 128) × 32768 / π)` en crans (0 à `0x2000` = 45°), comme la table
/// du jeu à `0x020B5ECC` (juste après la table sinus). `[CRA][CONFIRMÉ EXP-017]`
pub static ATAN: [i16; ATAN_SIZE] = build_atan_table();

/// `atan(t)` pour `0 ≤ t ≤ 1`, par la série `t − t³/3 + t⁵/5 − …`.
///
/// Près de 1, la série avance trop lentement ; on utilise alors `atan(t) = π/4 + atan(u)` avec
/// `u = (t − 1) / (t + 1)`, qui reste entre −1/3 et 0. Avec `|t| ≤ 1/2`, 40 termes laissent
/// une erreur bien plus petite que 10⁻²⁰.
const fn atan_unit(t: f64) -> f64 {
    let (u, base) = if t <= 0.5 {
        (t, 0.0)
    } else {
        ((t - 1.0) / (t + 1.0), std::f64::consts::FRAC_PI_4)
    };
    let mut power = u; // u^(2n+1)
    let mut sum = 0.0;
    let mut n = 0;
    while n < 40 {
        let term = power / (2 * n + 1) as f64;
        sum += if n % 2 == 0 { term } else { -term };
        power *= u * u;
        n += 1;
    }
    base + sum
}

/// Construit la table d'arc tangente pendant la compilation.
const fn build_atan_table() -> [i16; ATAN_SIZE] {
    let mut table = [0i16; ATAN_SIZE];
    let mut k = 0;
    while k < ATAN_SIZE {
        let turns = atan_unit(k as f64 / 128.0) * (32768.0 / std::f64::consts::PI);
        table[k] = (turns + 0.5) as i16; // valeurs ≥ 0 : + 0,5 puis on coupe = arrondi
        k += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atan_table_matches_rounded_atan() {
        for (k, &ours) in ATAN.iter().enumerate() {
            let exact = (k as f64 / 128.0).atan() * 32768.0 / std::f64::consts::PI;
            assert_eq!(i32::from(ours), exact.round() as i32, "case {k}");
            assert!(
                (exact - exact.floor() - 0.5).abs() > 1e-6,
                "case {k} : trop près d'un demi"
            );
        }
        assert_eq!(ATAN[128], 0x2000);
    }

    #[test]
    fn atan2_axes_and_diagonals() {
        let at = |y: i32, x: i32| Angle::atan2(Fx32::from_raw(y), Fx32::from_raw(x)).raw();
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(0, 5), 0);
        assert_eq!(at(5, 0), 0x4000);
        assert_eq!(at(0, -5), 0x8000);
        assert_eq!(at(-5, 0), 0xC000);
        assert_eq!(at(7, 7), 0x2000);
        assert_eq!(at(7, -7), 0x6000);
        assert_eq!(at(-7, -7), 0xA000);
        assert_eq!(at(-7, 7), 0xE000);
    }

    #[test]
    fn remarkable_angles() {
        assert_eq!(Angle::ZERO.sin(), Fx32::ZERO);
        assert_eq!(Angle::ZERO.cos(), Fx32::ONE);
        assert_eq!(Angle::QUARTER.sin(), Fx32::ONE);
        assert_eq!(Angle::QUARTER.cos(), Fx32::ZERO);
        assert_eq!(Angle::HALF.cos(), -Fx32::ONE);
        // 45° = 0x2000 crans (case 512) → sin = cos = √2 / 2 × 4096 = 2896,3 → 2896 traits.
        assert_eq!(Angle::from_raw(0x2000).sin().raw(), 2896);
        assert_eq!(Angle::from_raw(0x2000).cos().raw(), 2896);
    }

    #[test]
    fn low_four_bits_are_ignored() {
        assert_eq!(Angle::from_raw(0x10F).index(), 0x10);
        assert_eq!(Angle::from_raw(0x10F).sin(), Angle::from_raw(0x100).sin());
    }

    #[test]
    fn a_turn_wraps_around() {
        assert_eq!(Angle::from_raw(0xFFFF) + Angle::from_raw(1), Angle::ZERO);
        assert_eq!(Angle::ZERO - Angle::QUARTER, Angle::from_raw(0xC000));
    }

    #[test]
    fn table_matches_rounded_sine_everywhere() {
        // Contrôle par le sinus de la bibliothèque standard, case par case. On s'assure aussi
        // qu'aucune valeur n'est trop près d'un « demi » (sinon l'arrondi serait fragile).
        for (k, [sin, cos]) in SIN_COS.iter().enumerate() {
            let turn = 2.0 * std::f64::consts::PI * k as f64 / TABLE_SIZE as f64;
            for (ours, exact) in [(*sin, turn.sin() * 4096.0), (*cos, turn.cos() * 4096.0)] {
                assert_eq!(i32::from(ours), exact.round() as i32, "case {k}");
                let distance_to_half = (exact - exact.floor() - 0.5).abs();
                assert!(distance_to_half > 1e-6, "case {k} : trop près d'un demi");
            }
        }
    }
}
