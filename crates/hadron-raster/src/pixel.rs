//! La couleur d'un pixel de polygone, son mélange avec ce qui est déjà dessiné, et les tests
//! de profondeur `[DS]`.
//!
//! Image : pour chaque pixel couvert, la puce a deux ingrédients, la couleur des sommets
//! (fondue d'un coin à l'autre) et le texel de la texture. Le « mode » du polygone dit comment
//! les mêler : les multiplier (modulation), coller la texture par-dessus selon son opacité
//! (decal), remplacer la couleur par une table de teintes (toon) ou l'ajouter (surbrillance).
//! Ensuite, si le pixel est transparent, il est fondu avec le pixel déjà dessiné (mélange
//! alpha). Avant tout cela, le test de profondeur dit si le pixel est devant ou derrière.
//!
//! Couleurs du dessin : 6 bits par canal (0 à 63), rangées dans un mot de 32 bits, rouge dans
//! les bits 0 à 5, vert 8 à 13, bleu 16 à 21, alpha (0 à 31) 24 à 28 `[DS][SOURCE melonDS]`.
//! Une couleur 15 bits (texture, palette, table) passe à 6 bits par `(c << 1) + 1`, sauf 0
//! qui reste 0.
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel : `RenderPixel`, `AlphaBlend`, `DepthTest_*`),
//! écrites en nos mots ; ADR-0012 (code dérivé de melonDS).

use crate::polygon::Polygon;
use crate::texture::{TextureMemory, lookup};

/// Un canal de 5 bits passé à 6 bits : `(c << 1) + 1`, 0 reste 0.
fn widen(c5: u32) -> u32 {
    let c = (c5 << 1) & 0x3E;
    if c != 0 { c + 1 } else { 0 }
}

/// Une couleur 15 bits (rouge dans les bits 0 à 4) passée à 6 bits par canal.
pub fn rgb6(color: u16) -> [u32; 3] {
    let c = u32::from(color);
    [widen(c), widen(c >> 5), widen(c >> 10)]
}

/// Ce qui ne change pas d'un pixel à l'autre pendant une image : les réglages de la puce et
/// la mémoire des textures.
#[derive(Clone, Copy, Debug)]
pub struct Shading<'a> {
    /// `DISP3DCNT` du dessin : texture (bit 0), surbrillance au lieu de toon (1), test alpha
    /// (2), mélange alpha (3), anticrénelage (4), contour (5), brouillard sans couleur (6),
    /// brouillard (7), pas du brouillard (8 à 11), image d'arrière-plan (14).
    pub disp_cnt: u32,
    /// La table des teintes (`TOON_TABLE`, 32 couleurs 15 bits).
    pub toon_table: &'a [u16; 32],
    pub textures: TextureMemory<'a>,
}

impl Shading<'_> {
    /// La teinte de la table toon pour un rouge de sommet `vr` (6 bits : un rang par paire).
    ///
    /// Un rouge au-delà de 63 (couleur extrapolée par un polygone tordu) tomberait hors de la
    /// table : melonDS y lit la mémoire voisine `[INCONNU]` ; nous prenons 0 (noir), sans
    /// planter.
    fn toon(&self, vr: u8) -> [u32; 3] {
        rgb6(
            self.toon_table
                .get(usize::from(vr >> 1))
                .copied()
                .unwrap_or(0),
        )
    }

    /// La couleur (6 bits par canal) et l'alpha (5 bits) d'un pixel du polygone `poly`, de
    /// couleur de sommet `vr`, `vg`, `vb` (6 bits) et de coordonnées de texture `s`, `t`.
    ///
    /// Étapes `[DS][SOURCE melonDS]` :
    /// - mode 2 (toon / surbrillance) : en surbrillance (bit 1 de `DISP3DCNT`), le vert et le
    ///   bleu du sommet prennent la valeur du rouge ; en toon, la couleur du sommet est
    ///   remplacée par la teinte de la table au rang `rouge / 2` ;
    /// - avec une texture (bit 0 de `DISP3DCNT` et format ≠ 0) : decal (modes 1 et 3) =
    ///   couleur du sommet si le texel est transparent, du texel s'il est opaque, sinon
    ///   `(texel · a + sommet · (31 − a)) >> 5` ; alpha du polygone ; modulation (modes 0 et
    ///   2) = `((texel + 1) · (sommet + 1) − 1) >> 6`, et de même pour l'alpha sur 5 bits ;
    /// - sans texture : la couleur du sommet et l'alpha du polygone ;
    /// - surbrillance : la teinte de la table (au rang du rouge d'origine) est ajoutée, bornée à
    ///   63 ;
    /// - fil de fer (alpha du polygone 0) : alpha 31.
    #[inline(always)]
    pub fn render_pixel(&self, poly: &Polygon, vr: u8, vg: u8, vb: u8, s: i16, t: i16) -> u32 {
        let mode = (poly.attr >> 4) & 0x3;
        let poly_alpha = poly.alpha();
        let highlight = self.disp_cnt & (1 << 1) != 0;
        let mut v = [u32::from(vr), u32::from(vg), u32::from(vb)];
        if mode == 2 {
            if highlight {
                v = [v[0]; 3];
            } else {
                v = self.toon(vr);
            }
        }

        let tex_format = (poly.tex_param >> 26) & 0x7;
        let (mut rgb, alpha) = if self.disp_cnt & 1 != 0 && tex_format != 0 {
            let texel = lookup(&self.textures, poly.tex_param, poly.tex_palette, s, t);
            let tc = rgb6(texel.color);
            let ta = u32::from(texel.alpha);
            if mode & 1 != 0 {
                // Decal.
                let rgb = match ta {
                    0 => v,
                    31 => tc,
                    _ => [0, 1, 2].map(|i| (tc[i] * ta + v[i] * (31 - ta)) >> 5),
                };
                (rgb, poly_alpha)
            } else {
                // Modulation.
                let rgb = [0, 1, 2].map(|i| ((tc[i] + 1) * (v[i] + 1) - 1) >> 6);
                (rgb, ((ta + 1) * (poly_alpha + 1) - 1) >> 5)
            }
        } else {
            (v, poly_alpha)
        };

        if mode == 2 && highlight {
            let add = self.toon(vr);
            rgb = [0, 1, 2].map(|i| (rgb[i] + add[i]).min(63));
        }
        let alpha = if poly_alpha == 0 { 31 } else { alpha };
        rgb[0] | (rgb[1] << 8) | (rgb[2] << 16) | (alpha << 24)
    }

    /// Le mélange d'un pixel transparent `src` d'alpha `alpha` avec le pixel déjà dessiné
    /// `dst`.
    ///
    /// Étapes `[DS][SOURCE melonDS]` : si `dst` a un alpha nul, `src` passe tel quel ; sinon,
    /// avec le mélange alpha (bit 3 de `DISP3DCNT`), chaque canal vaut
    /// `(src · (a + 1) + dst · (31 − a)) >> 5` ; l'alpha gardé est le plus grand des deux.
    #[inline(always)]
    pub fn alpha_blend(&self, src: u32, dst: u32, alpha: u32) -> u32 {
        let dst_alpha = dst >> 24;
        if dst_alpha == 0 {
            return src;
        }
        let mut rgb = [src & 0x3F, (src >> 8) & 0x3F, (src >> 16) & 0x3F];
        if self.disp_cnt & (1 << 3) != 0 {
            let d = [dst & 0x3F, (dst >> 8) & 0x3F, (dst >> 16) & 0x3F];
            let a = alpha + 1;
            rgb = [0, 1, 2].map(|i| (rgb[i] * a + d[i] * (32 - a)) >> 5);
        }
        rgb[0] | (rgb[1] << 8) | (rgb[2] << 16) | (alpha.max(dst_alpha) << 24)
    }
}

/// Le test de profondeur d'un polygone : le pixel passe-t-il devant ce qui est déjà dessiné ?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthTest {
    /// Profondeur égale (bit 14 de `POLYGON_ATTR`), tampon Z : à ± `0x200` près.
    EqualZ,
    /// Profondeur égale, tampon W : à ± `0xFF` près.
    EqualW,
    /// Strictement devant (polygone vu de dos).
    LessThan,
    /// Polygone vu de face : strictement devant, ou à égalité sur un pixel opaque vu de dos.
    LessThanFrontFacing,
}

impl DepthTest {
    /// Le test du polygone `poly` `[DS][SOURCE melonDS]`.
    pub fn of(poly: &Polygon) -> Self {
        if poly.attr & (1 << 14) != 0 {
            if poly.w_buffer {
                Self::EqualW
            } else {
                Self::EqualZ
            }
        } else if poly.facing_view {
            Self::LessThanFrontFacing
        } else {
            Self::LessThan
        }
    }

    /// Le pixel de profondeur `z` passe-t-il devant le pixel rangé (profondeur `dst_z`,
    /// attributs `dst_attr`) ? Comparaisons en 32 bits signés, écarts en 32 bits sans signe,
    /// comme la puce imitée.
    pub fn pass(self, dst_z: u32, z: i32, dst_attr: u32) -> bool {
        let dst_z = dst_z as i32;
        let diff = dst_z.wrapping_sub(z);
        match self {
            Self::EqualZ => (diff.wrapping_add(0x200) as u32) <= 0x400,
            Self::EqualW => (diff.wrapping_add(0xFF) as u32) <= 0x1FE,
            Self::LessThan => z < dst_z,
            Self::LessThanFrontFacing => {
                // Bit 22 : translucide ; bit 4 : vu de dos.
                if dst_attr & 0x0040_0010 == 0x0000_0010 {
                    z <= dst_z
                } else {
                    z < dst_z
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::{Attributes, Vertex};
    use crate::texture::{PALETTE_SIZE, TEXTURE_SIZE};

    fn poly(attr: u32, tex_param: u32) -> Polygon {
        let v = Vertex::default();
        Polygon::new(
            Attributes {
                attr,
                tex_param,
                ..Attributes::default()
            },
            vec![v, v, v],
            false,
        )
    }

    fn split(c: u32) -> [u32; 4] {
        [c & 0x3F, (c >> 8) & 0x3F, (c >> 16) & 0x3F, c >> 24]
    }

    #[test]
    fn widening() {
        assert_eq!(rgb6(0), [0, 0, 0]);
        assert_eq!(rgb6(0x7FFF), [63, 63, 63]);
        assert_eq!(rgb6(1 | (2 << 5) | (3 << 10)), [3, 5, 7]);
    }

    #[test]
    fn vertex_color_and_modulation() {
        let mut tex = vec![0; TEXTURE_SIZE];
        let pal = vec![0; PALETTE_SIZE];
        // Texel direct (0, 0) : rouge 31, vert 15, bleu 0, opaque.
        tex[0..2].copy_from_slice(&(0x8000u16 | 31 | (15 << 5)).to_le_bytes());
        let toon = [0; 32];
        let textures = TextureMemory::new(&tex, &pal).unwrap();
        let shade = |disp_cnt| Shading {
            disp_cnt,
            toon_table: &toon,
            textures,
        };
        let p = poly(0x001F_0000, 7 << 26);
        // Sans texture (bit 0 à 0) : la couleur du sommet.
        assert_eq!(
            split(shade(0).render_pixel(&p, 10, 20, 30, 0, 0)),
            [10, 20, 30, 31]
        );
        // Modulation par un sommet blanc : la couleur du texel (63, 31, 0).
        assert_eq!(
            split(shade(1).render_pixel(&p, 63, 63, 63, 0, 0)),
            [63, 31, 0, 31]
        );
        // Sommet gris 31 : (64 · 32 − 1) >> 6 = 31 ; (32 · 32 − 1) >> 6 = 15.
        assert_eq!(
            split(shade(1).render_pixel(&p, 31, 31, 31, 0, 0)),
            [31, 15, 0, 31]
        );
        // Polygone d'alpha 15 : ((31 + 1) · (15 + 1) − 1) >> 5 = 15.
        let p15 = poly(0x000F_0000, 7 << 26);
        assert_eq!(split(shade(1).render_pixel(&p15, 63, 63, 63, 0, 0))[3], 15);
    }

    #[test]
    fn decal_and_toon() {
        let tex = vec![0; TEXTURE_SIZE];
        let pal = vec![0; PALETTE_SIZE];
        let mut toon = [0u16; 32];
        toon[5] = 31 << 10; // bleu
        let textures = TextureMemory::new(&tex, &pal).unwrap();
        let shade = |disp_cnt| Shading {
            disp_cnt,
            toon_table: &toon,
            textures,
        };
        // Decal sur un texel transparent (couleur directe, bit 15 à 0) : la couleur du sommet,
        // alpha du polygone.
        let decal = poly(0x0014_0010, 7 << 26);
        assert_eq!(
            split(shade(1).render_pixel(&decal, 1, 2, 3, 0, 0)),
            [1, 2, 3, 20]
        );
        // Toon : rouge 11 → rang 5 de la table.
        let toon_poly = poly(0x001F_0020, 0);
        assert_eq!(
            split(shade(0).render_pixel(&toon_poly, 11, 0, 0, 0, 0)),
            [0, 0, 63, 31]
        );
        // Surbrillance : couleur du sommet avec vert = bleu = rouge, plus la teinte.
        assert_eq!(
            split(shade(2).render_pixel(&toon_poly, 11, 0, 0, 0, 0)),
            [11, 11, 63, 31]
        );
        // Fil de fer : alpha 31.
        let wire = poly(0x0000_0000, 0);
        assert_eq!(split(shade(0).render_pixel(&wire, 0, 0, 0, 0, 0))[3], 31);
    }

    #[test]
    fn blending() {
        let tex = vec![0; TEXTURE_SIZE];
        let pal = vec![0; PALETTE_SIZE];
        let toon = [0; 32];
        let textures = TextureMemory::new(&tex, &pal).unwrap();
        let shade = |disp_cnt| Shading {
            disp_cnt,
            toon_table: &toon,
            textures,
        };
        let red = 63 | (31 << 24);
        let blue = (63 << 16) | (15 << 24);
        // Fond d'alpha nul : la source passe telle quelle.
        assert_eq!(shade(8).alpha_blend(blue, 0, 15), blue);
        // Moitié : (63 · 16 + 0 · 16) >> 5 = 31 ; alpha gardé 31.
        assert_eq!(split(shade(8).alpha_blend(blue, red, 15)), [31, 0, 31, 31]);
        // Sans le bit 3 : pas de mélange, mais l'alpha gardé est le plus grand.
        assert_eq!(split(shade(0).alpha_blend(blue, red, 15)), [0, 0, 63, 31]);
    }

    #[test]
    fn depth_tests() {
        assert!(DepthTest::LessThan.pass(100, 99, 0));
        assert!(!DepthTest::LessThan.pass(100, 100, 0));
        assert!(!DepthTest::LessThanFrontFacing.pass(100, 100, 0));
        // Opaque vu de dos : l'égalité passe.
        assert!(DepthTest::LessThanFrontFacing.pass(100, 100, 0x10));
        // Translucide vu de dos : non.
        assert!(!DepthTest::LessThanFrontFacing.pass(100, 100, 0x0040_0010));
        assert!(DepthTest::EqualW.pass(0x1000, 0x1000 + 0xFF, 0));
        assert!(!DepthTest::EqualW.pass(0x1000, 0x1000 + 0x100, 0));
        assert!(DepthTest::EqualZ.pass(0x1000, 0x1000 - 0x200, 0));
        assert!(!DepthTest::EqualZ.pass(0x1000, 0x1000 - 0x201, 0));
    }
}
