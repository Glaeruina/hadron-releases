//! `Vec3` : un vecteur 3D de `Fx32` (une position, une vitesse, une direction…), et les
//! fonctions vectorielles du jeu (`VEC_*` dans nos noms, EXP-010).
//!
//! Chaque méthode reproduit **une** fonction du jeu avec **sa** règle d'arrondi : elles ne
//! sont pas interchangeables (par exemple, `dot` n'arrondit qu'une fois, sur la somme).
//! Règles et preuves : docs/re/systems/arithmetic.md `[CRA][CONFIRMÉ EXP-010]`.

use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use crate::{Angle, Fx32, hardware};

/// Un vecteur 3D : x, y (la hauteur, dans les arènes), z.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Vec3 {
    pub x: Fx32,
    pub y: Fx32,
    pub z: Fx32,
}

/// Un demi-trait de produit (`0x800`), pour arrondir avant de couper 12 bits.
const HALF: i64 = 0x800;

/// Produit exact de deux `Fx32`, sur 64 bits (rien n'est encore coupé).
const fn wide(a: Fx32, b: Fx32) -> i64 {
    a.raw() as i64 * b.raw() as i64
}

/// Une composante de `normalize` : `((t·c >> 32) + 0x1000) >> 13`, sur les 32 bits du haut
/// du produit (le jeu ne garde que le mot du haut, puis y ajoute 0x1000 avant `asr #13`).
const fn scale(t: i64, c: Fx32) -> Fx32 {
    let high = (t.wrapping_mul(c.raw() as i64) >> 32) as i32;
    Fx32::from_raw(high.wrapping_add(0x1000) >> 13)
}

/// `bas32((p + 0x800) >> 12)` : arrondir un produit (ou une somme de produits) exact.
const fn round12(p: i64) -> Fx32 {
    Fx32::from_raw((p.wrapping_add(HALF) >> 12) as i32)
}

impl Vec3 {
    /// (0, 0, 0).
    pub const ZERO: Self = Self::new(Fx32::ZERO, Fx32::ZERO, Fx32::ZERO);
    /// (0, 0, 1) : la réponse de `normalize_or_up` pour un vecteur nul.
    pub const UP_Z: Self = Self::new(Fx32::ZERO, Fx32::ZERO, Fx32::ONE);

    pub const fn new(x: Fx32, y: Fx32, z: Fx32) -> Self {
        Self { x, y, z }
    }

    /// À partir des nombres de traits, tels qu'en mémoire (3 `fx32` consécutifs).
    pub const fn from_raw([x, y, z]: [i32; 3]) -> Self {
        Self::new(Fx32::from_raw(x), Fx32::from_raw(y), Fx32::from_raw(z))
    }

    /// Les nombres de traits.
    pub const fn raw(self) -> [i32; 3] {
        [self.x.raw(), self.y.raw(), self.z.raw()]
    }

    /// `x² + y² + z²`, exact sur 64 bits (les débordements font le tour, comme `SMLAL`).
    const fn square_sum(self) -> i64 {
        wide(self.x, self.x)
            .wrapping_add(wide(self.y, self.y))
            .wrapping_add(wide(self.z, self.z))
    }

    /// Produit scalaire, celui de `VEC_DotProduct` : `bas32((Σ aᵢ·bᵢ + 0x800) >> 12)`.
    /// **Un seul** arrondi, sur la somme exacte.
    pub const fn dot(self, rhs: Self) -> Fx32 {
        let sum = wide(self.x, rhs.x)
            .wrapping_add(wide(self.y, rhs.y))
            .wrapping_add(wide(self.z, rhs.z));
        round12(sum)
    }

    /// Produit vectoriel, celui de `VEC_CrossProduct` : chaque composante
    /// `bas32((a·b − c·d + 0x800) >> 12)`.
    pub const fn cross(self, rhs: Self) -> Self {
        let (a, b) = (self, rhs);
        Self::new(
            round12(wide(a.y, b.z).wrapping_sub(wide(a.z, b.y))),
            round12(wide(a.z, b.x).wrapping_sub(wide(a.x, b.z))),
            round12(wide(a.x, b.y).wrapping_sub(wide(a.y, b.x))),
        )
    }

    /// Longueur, celle de `VEC_Mag` : `r = ⌊√(4S)⌋` (racine matérielle), puis `(r + 1) >> 1`.
    ///
    /// Image : on calcule la racine de **4 fois** la somme, soit **2 fois** la longueur, pour
    /// gagner un bit de précision ; puis on divise par 2 en arrondissant.
    pub const fn length(self) -> Fx32 {
        // `<< 2` sur 64 bits : les 2 bits du haut sont perdus, comme dans le jeu.
        let root = hardware::sqrt_floor((self.square_sum() as u64) << 2);
        // `+ 1` sur 32 bits, puis décalage arithmétique (`asr #1`) : relu en signé.
        Fx32::from_raw((root.wrapping_add(1) as i32) >> 1)
    }

    /// Distance entre deux points, celle de `VEC_Distance` : la longueur de `self − other`.
    pub const fn distance(self, other: Self) -> Fx32 {
        Self::new(
            Fx32::from_raw(self.x.raw().wrapping_sub(other.x.raw())),
            Fx32::from_raw(self.y.raw().wrapping_sub(other.y.raw())),
            Fx32::from_raw(self.z.raw().wrapping_sub(other.z.raw())),
        )
        .length()
    }

    /// `b + f·a` composante par composante, celui de `VEC_MultAdd` : produit **tronqué**.
    pub const fn mul_add(f: Fx32, a: Self, b: Self) -> Self {
        Self::new(
            Fx32::from_raw(b.x.raw().wrapping_add(f.mul_trunc(a.x).raw())),
            Fx32::from_raw(b.y.raw().wrapping_add(f.mul_trunc(a.y).raw())),
            Fx32::from_raw(b.z.raw().wrapping_add(f.mul_trunc(a.z).raw())),
        )
    }

    /// Le vecteur ramené à une longueur de 1, celui de `VEC_Normalize`.
    ///
    /// Le jeu lance en même temps une division 64/64 `q = 2⁵⁶ / S` et une racine
    /// `r = ⌊√(4S)⌋`, puis `t = q·r` (≈ 2⁵⁷ / longueur) ; chaque composante devient
    /// `((t·c >> 32) + 0x1000) >> 13`.
    ///
    /// Le vecteur nul reste nul : `q` = −1 (division par 0, [`hardware::div_trunc`]) mais
    /// `r` = 0, donc `t` = 0 `[CRA][CONFIRMÉ EXP-024]` (`div0_probe.lua`, sur `VEC_Normalize`
    /// du jeu). Voir [`Vec3::normalize_or_up`], que le jeu emploie le plus (75 appels dans le
    /// combat), et qui rend alors (0, 0, 1).
    pub const fn normalize(self) -> Self {
        let s = self.square_sum();
        let q = hardware::div_trunc(1 << 56, s);
        // La racine est relue en **signé** par le jeu (`asr #31` pour l'étendre à 64 bits).
        let r = hardware::sqrt_floor((s as u64) << 2) as i32;
        let t = q.wrapping_mul(r as i64);
        Self::new(scale(t, self.x), scale(t, self.y), scale(t, self.z))
    }

    /// Comme [`Vec3::normalize`], mais un vecteur nul (`S ≤ 0`) donne `(0, 0, 1)` :
    /// la fonction `0x02024900` (notre nom : `VEC_NormalizeOrUp`).
    pub const fn normalize_or_up(self) -> Self {
        if self.square_sum() <= 0 {
            return Self::UP_Z;
        }
        self.normalize()
    }

    /// Tourne autour de l'axe Y (vertical), celui de `0x02024BB4` (`VEC_RotateY`) :
    /// `x' = sin·z + cos·x`, `z' = cos·z − sin·x`, **chaque produit** arrondi.
    pub fn rotate_y(self, angle: Angle) -> Self {
        let (s, c) = (angle.sin(), angle.cos());
        Self::new(s * self.z + c * self.x, self.y, c * self.z - s * self.x)
    }

    /// Chaque composante multipliée par `f`, celui de `0x02033804` (notre nom : `VEC_Scale`) :
    /// produit **arrondi** (`+0x800` avant `>> 12`), comme le `*` de [`Fx32`] (EXP-017).
    pub fn scale(self, f: Fx32) -> Self {
        Self::new(self.x * f, self.y * f, self.z * f)
    }

    /// Vrai si une composante n'est pas nulle, celui de `0x02024AC4` (`x | y | z`).
    pub const fn is_nonzero(self) -> bool {
        self.x.raw() | self.y.raw() | self.z.raw() != 0
    }

    /// Tourne autour d'un axe quelconque, celui de `0x02033EC4` (notre nom : `VEC_RotateAxis`,
    /// cœur en `0x02033D80`). `[CRA][CONFIRMÉ EXP-017]`
    ///
    /// Image : on construit deux flèches à angle droit dans le plan perpendiculaire à l'axe
    /// (`e2` du côté du vecteur, `e1` à 90° de lui), et on fait tourner la partie du vecteur
    /// qui est dans ce plan, comme une aiguille ; la partie le long de l'axe ne bouge pas.
    ///
    /// En vrai : `k = Normalize(axe)` ; `e1 = Normalize(k × v)` ; `e2 = e1 × k` ; `d = v · e2` ;
    /// résultat = `MultAdd(arrondi(cos·d), e2) + MultAdd(arrondi(sin·d), e1) + MultAdd(v·k, k)`.
    /// `None` si l'axe est nul ou si `v` est parallèle à l'axe : le jeu ne touche alors pas à la
    /// sortie.
    pub fn rotate_axis(self, axis: Self, angle: Angle) -> Option<Self> {
        if !axis.is_nonzero() {
            return None;
        }
        let k = axis.normalize();
        let side = k.cross(self);
        if !side.is_nonzero() {
            return None;
        }
        let e1 = side.normalize();
        let e2 = e1.cross(k);
        let d = self.dot(e2);
        let mut out = Self::mul_add(angle.cos() * d, e2, Self::ZERO);
        out = Self::mul_add(angle.sin() * d, e1, out);
        Some(Self::mul_add(self.dot(k), k, out))
    }

    /// Le point situé à la fraction `t` du chemin entre `self` (t = 0) et `other` (t = 1,0),
    /// celui de `0x020352C8` (notre nom : `VEC_Lerp`) : `a·(1 − t) + b·t`, **chaque produit**
    /// arrondi. `[CRA][CONFIRMÉ EXP-017]`
    pub fn lerp(self, other: Self, t: Fx32) -> Self {
        let keep = Fx32::ONE - t;
        Self::new(
            self.x * keep + other.x * t,
            self.y * keep + other.y * t,
            self.z * keep + other.z * t,
        )
    }

    /// Tourne autour de l'axe X, celui de `0x02024C54` (`VEC_RotateX`) :
    /// `y' = cos·y − sin·z`, `z' = sin·y + cos·z`, chaque produit arrondi.
    pub fn rotate_x(self, angle: Angle) -> Self {
        let (s, c) = (angle.sin(), angle.cos());
        Self::new(self.x, c * self.y - s * self.z, s * self.y + c * self.z)
    }

    /// Tourne autour de l'axe Z, celui de `0x02024ADC` (notre nom : `VEC_RotateZ`) :
    /// `x' = cos·x − sin·y`, `y' = sin·x + cos·y`, chaque produit arrondi `[CRA][code lu]`.
    ///
    /// Curiosité du jeu : `x`, `y`, le sinus et le cosinus passent chacun par un flottant
    /// simple avant le calcul (`IntToFloat` puis `FloatToInt`). L'aller-retour ne change rien
    /// en dessous de 2²⁴ ; au-delà, il perd les derniers bits, et nous le refaisons pareil.
    pub fn rotate_z(self, angle: Angle) -> Self {
        let through = |v: Fx32| Fx32::from_raw((v.raw() as f32) as i32);
        let (s, c) = (through(angle.sin()), through(angle.cos()));
        let (x, y) = (through(self.x), through(self.y));
        Self::new(c * x - s * y, s * x + c * y, self.z)
    }
}

// ---- Opérateurs : composante par composante (ceux de `Fx32`, qui font le tour) ----------

impl Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl SubAssign for Vec3 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3::new(Fx32::from_int(x), Fx32::from_int(y), Fx32::from_int(z))
    }

    #[test]
    fn length_and_distance() {
        assert_eq!(v(3, 4, 0).length(), Fx32::from_int(5));
        assert_eq!(v(1, 2, 3).distance(v(4, 6, 3)), Fx32::from_int(5));
    }

    #[test]
    fn normalize_gives_unit_vectors() {
        assert_eq!(v(2, 0, 0).normalize(), v(1, 0, 0));
        assert_eq!(v(0, -7, 0).normalize(), v(0, -1, 0));
        assert_eq!(Vec3::ZERO.normalize_or_up(), Vec3::UP_Z);
    }

    /// Comme `VEC_Normalize` du jeu forcé à zéro (`div0_probe.lua`).
    #[test]
    fn normalize_of_zero_is_zero() {
        assert_eq!(Vec3::ZERO.normalize(), Vec3::ZERO);
    }

    #[test]
    fn dot_and_cross() {
        assert_eq!(v(1, 2, 3).dot(v(4, 5, 6)), Fx32::from_int(32));
        assert_eq!(v(1, 0, 0).cross(v(0, 1, 0)), v(0, 0, 1));
    }

    #[test]
    fn dot_rounds_once_on_the_sum() {
        // Trois produits de 0,25 trait chacun : un arrondi par produit donnerait 0,
        // un seul arrondi sur la somme (0,75 trait) donne 1.
        let a = Vec3::from_raw([1, 1, 1]);
        let b = Vec3::from_raw([1024, 1024, 1024]);
        assert_eq!(a.dot(b).raw(), 1);
    }

    #[test]
    fn mul_add_truncates() {
        // 3 traits × 1,5 = 4,5 traits : tronqué → 4 (l'arrondi donnerait 5).
        let r = Vec3::mul_add(Fx32::from_raw(6144), Vec3::from_raw([3, 0, 0]), Vec3::ZERO);
        assert_eq!(r.raw(), [4, 0, 0]);
    }

    #[test]
    fn quarter_turns() {
        // Autour de Y, un quart de tour envoie x sur −z… et z sur x.
        assert_eq!(v(1, 0, 0).rotate_y(Angle::QUARTER), v(0, 0, -1));
        assert_eq!(v(0, 0, 1).rotate_y(Angle::QUARTER), v(1, 0, 0));
        // Autour de X : y part vers z.
        assert_eq!(v(0, 1, 0).rotate_x(Angle::QUARTER), v(0, 0, 1));
    }
}
