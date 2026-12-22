//! Les matrices 3×3 de la NitroSDK, comme le jeu les calcule (EXP-034, palier 3, pas 3a).
//!
//! Image : une matrice 3×3 est une **orientation** : ses trois lignes disent où pointent les
//! trois axes d'un objet (ici, un dé). Tourner l'objet, c'est multiplier sa matrice par une
//! matrice de rotation.
//!
//! Rangement du jeu `[CRA]` (code lu) : neuf mots 20.12, **ligne par ligne** (`m[3 × ligne +
//! colonne]`). Toutes les opérations sont en entiers, produits exacts sur 64 bits :
//! - `0x02068AC0`, `0x02068ADC`, `0x02068AF8` (Thumb) : rotations autour de X, Y, Z, depuis
//!   un sinus et un cosinus ;
//! - `0x02069028` : rotation autour d'un axe (formule de Rodrigues) ;
//! - `0x02068B94` : produit de deux matrices.

use crate::{Fx32, Vec3};

/// Une matrice 3×3 en 20.12, rangée ligne par ligne comme dans le jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matrix33(pub [i32; 9]);

/// `(a × b) >> 12` sur 64 bits, gardé sur 32 bits (le `lsr #12 | hi << 20` du jeu).
const fn shift12(product: i64) -> i32 {
    (product >> 12) as i32
}

impl Matrix33 {
    /// L'identité : l'objet n'est pas tourné.
    pub const IDENTITY: Self = Self([4096, 0, 0, 0, 4096, 0, 0, 0, 4096]);

    /// Rotation autour de X (`0x02068AC0`) : `[1 0 0 ; 0 c s ; 0 −s c]`.
    pub const fn rot_x(sin: Fx32, cos: Fx32) -> Self {
        let (s, c) = (sin.raw(), cos.raw());
        Self([4096, 0, 0, 0, c, s, 0, -s, c])
    }

    /// Rotation autour de Y (`0x02068ADC`) : `[c 0 −s ; 0 1 0 ; s 0 c]`.
    pub const fn rot_y(sin: Fx32, cos: Fx32) -> Self {
        let (s, c) = (sin.raw(), cos.raw());
        Self([c, 0, -s, 0, 4096, 0, s, 0, c])
    }

    /// Rotation autour de Z (`0x02068AF8`) : `[c s 0 ; −s c 0 ; 0 0 1]`.
    pub const fn rot_z(sin: Fx32, cos: Fx32) -> Self {
        let (s, c) = (sin.raw(), cos.raw());
        Self([c, s, 0, -s, c, 0, 0, 0, 4096])
    }

    /// Rotation autour de l'axe `axis` (supposé de longueur 1), d'un angle donné par son
    /// sinus et son cosinus (`0x02069028`). Avec `t = 1 − c` :
    ///
    /// ```text
    /// [ t·x·x + c    t·x·y + s·z   t·x·z − s·y ]
    /// [ t·x·y − s·z  t·y·y + c     t·y·z + s·x ]
    /// [ t·x·z + s·y  t·y·z − s·x   t·z·z + c   ]
    /// ```
    ///
    /// Les termes en `t` sont des produits de trois nombres, exacts sur 64 bits, décalés de
    /// 24 bits en une fois ; les termes en `s`, des produits de deux, décalés de 12.
    pub fn rot_axis(axis: Vec3, sin: Fx32, cos: Fx32) -> Self {
        let [x, y, z] = axis.raw();
        let (x, y, z) = (x as i64, y as i64, z as i64);
        let (s, c) = (sin.raw() as i64, cos.raw());
        let t = 4096 - c as i64;
        // Produits triples : exacts (|t| ≤ 2¹³, composantes ≤ 2¹² : moins de 2³⁸).
        let t3 = |a: i64, b: i64| ((t * a * b) >> 24) as i32;
        let s2 = |a: i64| ((s * a) >> 12) as i32;
        let (txx, tyy, tzz) = (t3(x, x), t3(y, y), t3(z, z));
        let (txy, txz, tyz) = (t3(x, y), t3(x, z), t3(y, z));
        let (sx, sy, sz) = (s2(x), s2(y), s2(z));
        Self([
            txx + c,
            txy + sz,
            txz - sy,
            txy - sz,
            tyy + c,
            tyz + sx,
            txz + sy,
            tyz - sx,
            tzz + c,
        ])
    }

    /// Le produit `self × other` (`0x02068B94`) : chaque case est la somme des trois produits
    /// (ligne de `self`, colonne de `other`), sur 64 bits, décalée **une** fois de 12 bits.
    pub const fn concat(self, other: Self) -> Self {
        let (a, b) = (self.0, other.0);
        let mut out = [0; 9];
        let mut i = 0;
        while i < 3 {
            let mut j = 0;
            while j < 3 {
                let sum = a[3 * i] as i64 * b[j] as i64
                    + a[3 * i + 1] as i64 * b[3 + j] as i64
                    + a[3 * i + 2] as i64 * b[6 + j] as i64;
                out[3 * i + j] = shift12(sum);
                j += 1;
            }
            i += 1;
        }
        Self(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Angle;

    #[test]
    fn a_quarter_turn_about_y_is_rot_y() {
        // 90° (0x4000) : sinus 1,0, cosinus 0.
        let q = Angle::from_raw(0x4000);
        let (s, c) = (q.sin(), q.cos());
        let up = Vec3::from_raw([0, 4096, 0]);
        // Rodrigues autour de Y : `[c 0 −s ; 0 1 0 ; s 0 c]`, exactement `rot_y`.
        assert_eq!(Matrix33::rot_axis(up, s, c), Matrix33::rot_y(s, c));
    }

    #[test]
    fn identity_is_neutral() {
        let q = Angle::from_raw(0x1234);
        let m = Matrix33::rot_x(q.sin(), q.cos());
        assert_eq!(m.concat(Matrix33::IDENTITY), m);
        assert_eq!(Matrix33::IDENTITY.concat(m), m);
    }
}
