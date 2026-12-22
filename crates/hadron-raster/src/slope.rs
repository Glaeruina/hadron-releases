//! La pente d'un bord de polygone : où il passe sur chaque ligne de pixels `[DS]`.
//!
//! Image : on descend le long d'un bord, une ligne de l'écran à la fois. À chaque ligne, le
//! bord s'est décalé d'un peu en x (la « pente »). La puce garde ce décalage avec 18 bits après
//! la virgule et l'arrondit à sa façon : un bord gauche et un bord droit ne s'arrondissent pas
//! pareil, pour que deux polygones voisins ne se chevauchent pas et ne laissent pas de trou.
//! Un bord « couché » (plus large que haut, `x_major`) couvre plusieurs pixels par ligne.
//!
//! La pente porte aussi l'interpolateur du bord (en y, [`crate::interp`]) et donne, pour
//! l'anticrénelage, la part du pixel de bord que le polygone couvre (`coverage`).
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel, classe `Slope`, mesures de la communauté sur
//! console), écrites en nos mots ; ADR-0012 (code dérivé de melonDS).

use crate::interp::{Axis, Interpolator};

/// Le côté du bord dans le polygone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// Un bord en train d'être parcouru.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slope {
    side: Side,
    /// Décalage en x par ligne, 18 bits de fraction, toujours positif (voir `negative`).
    pub increment: i32,
    /// Le bord va vers la gauche en descendant.
    pub negative: bool,
    /// Plus de 1 pixel par ligne.
    pub x_major: bool,
    /// L'interpolateur le long du bord (facteur sur 9 bits).
    pub interp: Interpolator,
    x0: i32,
    x_min: i32,
    x_max: i32,
    x_len: i32,
    y_len: i32,
    /// Le décalage cumulé depuis `x0`, 18 bits de fraction.
    dx: i32,
    y: i32,
    /// Pour l'anticrénelage d'un bord couché : la couverture gagnée par pixel (10 bits).
    coverage_step: i32,
}

/// Un pixel du bord pour l'anticrénelage : combien de pixels le bord occupe sur la ligne, et
/// sa couverture (sur 5 bits pour un bord debout ; pour un bord couché, un mot qui porte la
/// couverture du premier pixel et le pas pour les suivants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeSpan {
    pub length: i32,
    pub coverage: i32,
}

impl Slope {
    /// Un bord réduit à un point (polygone d'une seule ligne) : x fixe, sans pente.
    pub fn dummy(side: Side, x0: i32, w_buffer: bool) -> (Self, i32) {
        let mut interp = Interpolator::new(Axis::Y, 0, 0, 0, 0, w_buffer);
        interp.set(0);
        let slope = Self {
            side,
            increment: 0,
            negative: false,
            x_major: false,
            interp,
            x0,
            x_min: x0,
            x_max: x0,
            x_len: 0,
            y_len: 0,
            dx: 0,
            y: 0,
            coverage_step: 0,
        };
        (slope, x0)
    }

    /// Le bord du sommet (`x0`, `y0`, w `w0`) au sommet (`x1`, `y1`, `w1`), placé sur la
    /// ligne `y` ; rend aussi le x de cette ligne.
    ///
    /// Étapes : `x_min`, `x_max` (le dernier pixel est `x1 − 1` ou `x0 − 1` selon le sens) ;
    /// pente = `(x1 − x0) · (2¹⁸ / (y1 − y0))` (la puce calcule l'inverse de la hauteur, puis
    /// multiplie), exactement 1,0 si le bord est à 45° ; décalage de départ selon le côté et le
    /// sens (un demi-pixel ou un pixel entier) ; l'interpolateur du bord décalé d'une ligne pour
    /// les bords couchés du « mauvais » côté.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        side: Side,
        x0: i32,
        x1: i32,
        y0: i32,
        y1: i32,
        w0: i32,
        w1: i32,
        y: i32,
        w_buffer: bool,
    ) -> (Self, i32) {
        let (x_min, x_max, negative) = if x1 > x0 {
            (x0, x1 - 1, false)
        } else if x1 < x0 {
            (x1, x0 - 1, true)
        } else {
            (x0, x0, false)
        };
        let x_len = x_max + 1 - x_min;
        let y_len = y1 - y0;
        let increment = if y_len == 0 {
            0
        } else if y_len == x_len && x_len != 1 {
            0x40000
        } else {
            let y_reciprocal = (1 << 18) / y_len;
            ((x1 - x0).wrapping_mul(y_reciprocal)).wrapping_abs()
        };
        let x_major = increment > 0x40000;
        let right = side == Side::Right;
        let mut dx = match (right, x_major, increment != 0, negative) {
            // Bord droit couché : un demi-pixel avant la fin de son premier pas (ou un pixel
            // et demi s'il va vers la gauche).
            (true, true, _, true) => 0x20000 + 0x40000,
            (true, true, _, false) => increment - 0x20000,
            // Bord gauche couché.
            (false, true, _, true) => (increment - 0x20000) + 0x40000,
            (false, true, _, false) => 0x20000,
            // Bord debout et penché : un pixel entier s'il va vers la gauche.
            (_, false, true, true) => 0x40000,
            _ => 0,
        };
        dx = dx.wrapping_add((y - y0).wrapping_mul(increment));
        let offset = i32::from(increment >= 0x40000 && (right ^ negative));
        let mut interp = Interpolator::new(Axis::Y, y0 - offset, y1 - offset, w0, w1, w_buffer);
        interp.set(y);
        let coverage_step = if x_major { (y_len << 10) / x_len } else { 0 };
        let slope = Self {
            side,
            increment,
            negative,
            x_major,
            interp,
            x0,
            x_min,
            x_max,
            x_len,
            y_len,
            dx,
            y,
            coverage_step,
        };
        let x = slope.x();
        (slope, x)
    }

    /// Descend d'une ligne ; rend le nouveau x.
    pub fn step(&mut self) -> i32 {
        self.dx = self.dx.wrapping_add(self.increment);
        self.y += 1;
        self.interp.set(self.y);
        self.x()
    }

    /// Le x du bord sur la ligne courante, borné au segment.
    pub fn x(&self) -> i32 {
        let x = if self.negative {
            self.x0 - (self.dx >> 18)
        } else {
            self.x0 + (self.dx >> 18)
        };
        x.clamp(self.x_min, self.x_max)
    }

    /// Le pixel de bord pour l'anticrénelage, sur la ligne courante. `swapped` : les deux bords
    /// ont été échangés sur cette ligne (le gauche passe à droite du droit).
    pub fn edge_span(&self, swapped: bool) -> EdgeSpan {
        let right = self.side == Side::Right;
        if self.x_major {
            let mut length = 0;
            if !swapped || right {
                length = if right ^ self.negative {
                    (self.dx >> 18) - (self.dx.wrapping_sub(self.increment) >> 18)
                } else {
                    (self.dx.wrapping_add(self.increment) >> 18) - (self.dx >> 18)
                };
            }
            let mut start = self.dx >> 18;
            if self.negative {
                start = self.x_len - start;
            }
            if right {
                start = start - length + 1;
            }
            let start_coverage = (((start << 10) + 0x1FF) * self.y_len) / self.x_len;
            let coverage = (1u32 << 31) as i32
                | ((start_coverage & 0x3FF) << 12)
                | (self.coverage_step & 0x3FF);
            EdgeSpan {
                length: if swapped { 1 } else { length },
                coverage,
            }
        } else {
            let coverage = if self.increment == 0 {
                // Un bord vertical : couvert en entier (inversé si les bords sont échangés).
                if swapped { 0 } else { 31 }
            } else {
                let mut c = ((self.dx >> 9) + (self.increment >> 10)) >> 4;
                if (c >> 5) != (self.dx >> 18) {
                    c = 31;
                }
                c &= 0x1F;
                let flip = if swapped {
                    right ^ self.negative
                } else {
                    !(right ^ self.negative)
                };
                if flip { 0x1F - c } else { c }
            };
            EdgeSpan {
                length: 1,
                coverage,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_edge_stays_put() {
        let (mut s, x) = Slope::new(Side::Left, 10, 10, 0, 20, 0x1000, 0x1000, 0, false);
        assert_eq!(x, 10);
        assert_eq!(s.step(), 10);
        assert_eq!(s.edge_span(false).coverage, 31);
    }

    #[test]
    fn diagonal_moves_one_pixel_per_line() {
        // 45° vers la droite : pente exactement 1,0.
        let (mut s, x) = Slope::new(Side::Left, 0, 20, 0, 20, 0x1000, 0x1000, 0, false);
        assert_eq!(s.increment, 0x40000);
        assert_eq!(x, 0);
        assert_eq!(s.step(), 1);
        assert_eq!(s.step(), 2);
    }

    #[test]
    fn x_major_edge_is_flagged() {
        // 40 pixels de large pour 10 de haut : couché, 4 pixels par ligne.
        let (s, _) = Slope::new(Side::Right, 0, 40, 0, 10, 0x1000, 0x1000, 0, false);
        assert!(s.x_major);
        assert_eq!(s.increment, 40 * ((1 << 18) / 10));
    }
}
