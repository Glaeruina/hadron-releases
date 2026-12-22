//! L'interpolation d'une valeur entre deux sommets, en perspective approchée `[DS]`.
//!
//! Image : on veut la couleur (ou les coordonnées de texture) d'un point situé entre deux
//! sommets. En 3D, le milieu à l'écran n'est pas le milieu dans l'espace : ce qui est loin
//! (grand w) est tassé. La puce calcule donc un **facteur** entre 0 et 1, corrigé par les w des
//! deux bouts, puis l'applique à chaque valeur. Ce facteur n'a que 9 bits de précision le long
//! d'un bord (en y) et 8 bits le long d'une ligne (en x) : de petites erreurs d'arrondi, que
//! l'on reproduit telles quelles.
//!
//! Cas particulier : si les deux w sont égaux (et sans bits bas), l'interpolation est linéaire,
//! sans perte (utile au dessin en 2D).
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel, classe `Interpolator`, mesures de la
//! communauté sur console), écrites en nos mots ; ADR-0012 (code dérivé de melonDS).

/// Le sens d'une interpolation : le long d'un bord du polygone (en y) ou le long d'une ligne de
/// pixels (en x).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Le long d'un bord : facteur sur 9 bits, w divisés par 2.
    Y,
    /// Le long d'une ligne : facteur sur 8 bits.
    X,
}

/// Un interpolateur entre la position `x0` (valeur du premier bout) et `x1` (second bout).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interpolator {
    x0: i32,
    length: i32,
    /// La position courante, depuis `x0`.
    x: i32,
    shift: u32,
    linear: bool,
    w_buffer: bool,
    /// `2²² / longueur`, pour la profondeur en tampon Z.
    z_reciprocal: i32,
    /// Les w des deux bouts, préparés pour le facteur (numérateur, dénominateur).
    w0_num: i32,
    w0_den: i32,
    w1_den: i32,
    /// Le facteur courant (0 … 2^shift).
    factor: u32,
    axis_y: bool,
}

impl Interpolator {
    /// Prépare l'interpolation entre les positions `x0` et `x1`, de w `w0` et `w1` (w
    /// normalisés du polygone) ; `w_buffer` : la profondeur suit w.
    pub fn new(axis: Axis, x0: i32, x1: i32, w0: i32, w1: i32, w_buffer: bool) -> Self {
        let length = x1 - x0;
        let z_reciprocal = if length != 0 { (1 << 22) / length } else { 0 };
        // Linéaire si les deux w sont égaux et sans bits bas (bits 0 à 6 en x, 1 à 6 en y).
        let mask = match axis {
            Axis::Y => 0x7E,
            Axis::X => 0x7F,
        };
        let linear = w0 == w1 && w0 & mask == 0 && w1 & mask == 0;
        let (w0_num, w0_den, w1_den, shift) = match axis {
            // En y, les w sont divisés par 2 ; celui du premier bout est arrondi vers le haut
            // si son bit bas est à 1 et celui du second à 0.
            Axis::Y => (w0 >> 1, (w0 + ((w0 & !w1) & 1)) >> 1, w1 >> 1, 9),
            Axis::X => (w0, w0, w1, 8),
        };
        Self {
            x0,
            length,
            x: 0,
            shift,
            linear,
            w_buffer,
            z_reciprocal,
            w0_num,
            w0_den,
            w1_den,
            factor: 0,
            axis_y: axis == Axis::Y,
        }
    }

    /// Place l'interpolateur à la position `x` et calcule le facteur :
    /// `(x · w0) << shift / (x · w0 + (longueur − x) · w1)`, en 32 bits sans signe, une vraie
    /// division ; 0 si le dénominateur est nul.
    #[inline(always)]
    pub fn set(&mut self, x: i32) {
        let x = x - self.x0;
        self.x = x;
        if self.length != 0 && (!self.linear || self.w_buffer) {
            let num = (x.wrapping_mul(self.w0_num) as u32).wrapping_shl(self.shift);
            let den = x
                .wrapping_mul(self.w0_den)
                .wrapping_add((self.length - x).wrapping_mul(self.w1_den))
                as u32;
            self.factor = num.checked_div(den).unwrap_or(0);
        }
    }

    /// La valeur entre `y0` (premier bout) et `y1` (second bout) à la position courante. On
    /// part toujours du plus petit des deux, pour que l'arrondi tombe du même côté.
    ///
    /// Le produit écart × facteur se fait en 32 bits **sans signe** (le facteur l'est, et le C
    /// convertit l'écart) : identique au calcul signé tant que tout reste petit, mais fidèle
    /// aussi au-delà.
    #[inline(always)]
    pub fn interpolate(&self, y0: i32, y1: i32) -> i32 {
        if self.length == 0 || y0 == y1 {
            return y0;
        }
        if !self.linear {
            let one = 1u32 << self.shift;
            if y0 < y1 {
                let d = (y1.wrapping_sub(y0) as u32).wrapping_mul(self.factor) >> self.shift;
                y0.wrapping_add(d as i32)
            } else {
                let d = (y0.wrapping_sub(y1) as u32).wrapping_mul(one.wrapping_sub(self.factor))
                    >> self.shift;
                y1.wrapping_add(d as i32)
            }
        } else if y0 < y1 {
            y0 + (i64::from(y1 - y0) * i64::from(self.x) / i64::from(self.length)) as i32
        } else {
            y1 + (i64::from(y0 - y1) * i64::from(self.length - self.x) / i64::from(self.length))
                as i32
        }
    }

    /// La profondeur entre `z0` et `z1` à la position courante : comme [`Self::interpolate`]
    /// en tampon W (sur 64 bits) ; en tampon Z, linéaire avec l'inverse de la longueur.
    #[inline(always)]
    pub fn interpolate_z(&self, z0: i32, z1: i32) -> i32 {
        if self.length == 0 || z0 == z1 {
            return z0;
        }
        if self.w_buffer {
            // Sur 64 bits ; le complément du facteur reste un 32 bits sans signe.
            let f = i64::from(self.factor);
            let rest = i64::from((1u32 << self.shift).wrapping_sub(self.factor));
            return if z0 < z1 {
                z0.wrapping_add(((i64::from(z1 - z0) * f) >> self.shift) as i32)
            } else {
                z1.wrapping_add(((i64::from(z0 - z1) * rest) >> self.shift) as i32)
            };
        }
        let (base, mut disp, factor) = if z0 < z1 {
            (z0, z1 - z0, self.x)
        } else {
            (z1, z0 - z1, self.length - self.x)
        };
        let recip = i64::from(self.z_reciprocal);
        if self.axis_y {
            let mut shift = 0;
            while disp > 0x3FF {
                disp >>= 1;
                shift += 1;
            }
            base + ((((i64::from(disp) * i64::from(factor) * recip) >> 22) as i32) << shift)
        } else {
            disp >>= 9;
            base + ((i64::from(disp) * i64::from(factor) * recip) >> 13) as i32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_w_is_linear_and_exact() {
        let mut i = Interpolator::new(Axis::X, 0, 10, 0x1000, 0x1000, false);
        i.set(5);
        assert_eq!(i.interpolate(0, 100), 50);
        assert_eq!(i.interpolate(100, 0), 50);
        i.set(3);
        assert_eq!(i.interpolate(0, 100), 30);
    }

    #[test]
    fn far_end_is_squeezed() {
        // Le second bout est 3 fois plus loin (w × 3) : au milieu de l'écran, on n'a fait
        // qu'un quart du chemin dans l'espace.
        let mut i = Interpolator::new(Axis::X, 0, 10, 0x1000, 0x3000, false);
        i.set(5);
        assert_eq!(i.interpolate(0, 256), 64);
    }

    #[test]
    fn ends_along_x_are_exact() {
        let mut i = Interpolator::new(Axis::X, 0, 8, 0x2345, 0x1234, true);
        i.set(0);
        assert_eq!(i.interpolate(7, 99), 7);
        i.set(8);
        assert_eq!(i.interpolate(7, 99), 99);
    }

    /// En y, les w sont divisés par 2 et celui du premier bout arrondi vers le haut (ici
    /// 0x2345 impair, 0x1234 pair) : au second bout, le facteur vaut 511/512 et non 1, et la
    /// valeur s'arrête un cran avant (98 au lieu de 99). C'est l'approximation de la puce.
    #[test]
    fn far_end_along_y_falls_one_short() {
        let mut i = Interpolator::new(Axis::Y, 0, 8, 0x2345, 0x1234, true);
        i.set(0);
        assert_eq!(i.interpolate(7, 99), 7);
        i.set(8);
        assert_eq!(i.interpolate(7, 99), 98);
    }
}
