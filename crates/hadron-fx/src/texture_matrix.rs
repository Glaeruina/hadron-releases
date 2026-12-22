//! La matrice de texture que la NitroSystem envoie à la puce pour un matériau, dans le mode
//! « Maya » (le seul de CRA), telle que CRA la calcule `[CRA][code lu : TexMtxMayaSend
//! 0x020A9A0C et ses huit calculs 0x020A9B54 à 0x020A9F00]`.
//!
//! Image : une diapositive (la texture) derrière un cadre (le polygone). Pour la faire tourner,
//! glisser ou grossir, on ne touche pas au cadre : on donne à la puce une **règle de
//! conversion** des coordonnées de texture de chaque sommet. Cette règle, c'est une matrice
//! 4 × 4 ; la puce en applique une partie à chaque `TEXCOORD` (mode « TexCoord » de
//! `TEXIMAGE_PARAM`).
//!
//! La règle, en mots, avec `u = s / largeur` et `v = t / hauteur` (0 à 1 sur l'image, T vers
//! le bas comme sur la DS) :
//! 1. **rotation** autour du centre (½, ½) :
//!    `u₁ = cos·(u − ½) + sin·(v − ½) + ½`, `v₁ = −sin·(u − ½) + cos·(v − ½) + ½` ;
//! 2. **déplacement** en fractions de la texture (1,0 = toute la largeur ou toute la hauteur) :
//!    `u₂ = u₁ − déplacement S`, `v₂ = v₁ + déplacement T` (signes opposés : l'axe T de Maya
//!    monte) ;
//! 3. **échelle** autour du bord gauche pour S et du bord **bas** pour T :
//!    `u' = échelle S · u₂`, `v' = 1 − échelle T · (1 − v₂)`.
//!
//! Le jeu ne calcule pas cela en flottants : il remplit six cases de la matrice avec des
//! produits en virgule fixe (voir [`texture_matrix`]) ; c'est ce calcul-là, au bit près, que
//! reproduit ce module. Fiche : [docs/re/formats/nsbta.md], section « Matrice de texture
//! envoyée à la puce ».
//!
//! [docs/re/formats/nsbta.md]: ../../../docs/re/formats/nsbta.md

use crate::Fx32;
use crate::geometry::Matrix44;

/// 1,0 en 4.12.
const ONE: i32 = 4096;

/// Ce que la NitroSystem range dans le bloc résultat d'un matériau pour bâtir sa matrice de
/// texture `[CRA][code lu]` (bloc + 0x18 à + 0x37).
///
/// `None` = le drapeau « partie neutre » du bloc (bits 0, 1, 2 : échelle 1, sans rotation,
/// sans déplacement) : le jeu prend alors un raccourci, qui donne **exactement** le calcul
/// général avec la valeur neutre (vérifié sur ses huit raccourcis, wrapping compris). On peut
/// donc aussi passer `Some` de la valeur neutre : le résultat est le même.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexSrt {
    /// Échelle S, T (4.12 ; 1,0 = 4 096) : bloc + 0x18, + 0x1C.
    pub scale: Option<[i32; 2]>,
    /// Rotation, **sinus puis cosinus** (4.12, 16 bits) : bloc + 0x20, + 0x22.
    pub rotation: Option<[i16; 2]>,
    /// Déplacement S, T (4.12 ; 1,0 = toute la texture) : bloc + 0x24, + 0x28.
    pub translation: Option<[i32; 2]>,
    /// Largeur et hauteur de la texture en texels : bloc + 0x2C, + 0x2E, recopiés du matériau
    /// du modèle (matériau + 0x20, + 0x22) `[CRA][code lu : 0x020A5A20]`.
    pub size: [u16; 2],
    /// Facteurs d'agrandissement de la largeur et de la hauteur (4.12) : bloc + 0x30, + 0x34,
    /// recopiés du matériau + 0x24, + 0x28. Toujours 4 096 (sans effet) dans les matériaux
    /// texturés de CRA `[CRA][relevé du 2026-11-20 sur les modèles extraits]`.
    pub magnify: [i32; 2],
}

impl TexSrt {
    /// Une matrice neutre pour une texture de taille `size` : ni échelle, ni rotation, ni
    /// déplacement, facteurs à 1,0. On remplit ensuite les champs voulus.
    pub const fn identity(size: [u16; 2]) -> Self {
        TexSrt {
            scale: None,
            rotation: None,
            translation: None,
            size,
            magnify: [ONE, ONE],
        }
    }
}

/// `bas32((a·b) >> décalage)` : un produit sur 64 bits, coupé vers −∞, gardé sur 32 bits
/// (le `smull` suivi de `lsr` / `orr` du jeu).
fn product_shift(a: i32, b: i32, shift: u32) -> i32 {
    ((i64::from(a) * i64::from(b)) >> shift) as i32
}

/// Les 16 mots de la matrice de texture que le jeu envoie (`MTX_LOAD_4x4` en mode 3),
/// rangés ligne par ligne comme [`Matrix44`] : seules les cases 0, 1, 4, 5 (rotation et
/// échelle), 12, 13 (déplacement) et 15 (1,0) ne sont pas nulles.
///
/// Unités : les cases 0, 1, 4, 5 sont des facteurs 20.12 ; les cases 12 et 13 sont un
/// déplacement en **1/65 536 de texel** (la puce les ajoute telles quelles à `s · m0`, où `s`
/// est en 1/16 de texel et `m0` en 1/4 096).
///
/// Le calcul, dans l'ordre du jeu `[CRA][code lu]` (toutes les multiplications 32 bits
/// « font le tour » comme sur la console) :
/// - les rapports `hauteur / largeur` et `largeur / hauteur` par la division de `FX_Div`
///   (tailles décalées de 12 bits) ;
/// - quatre produits tronqués (64 bits, `>> 12`) : `échelle S · cos`, `échelle S · sin`,
///   `échelle T · sin`, `échelle T · cos` ;
/// - m0 = `échelle S · cos` ; m5 = `échelle T · cos` ;
/// - m1 = `(−(échelle T · sin) × (hauteur / largeur)) >> 12`, produit sur 32 bits ;
/// - m4 = `((échelle S · sin) × (largeur / hauteur)) >> 12`, produit sur 32 bits ;
/// - m12 = `((échelle S − (échelle S · sin + échelle S · cos)) × largeur) << 3`
///   `− largeur × ((échelle S × déplacement S) >> 8)` ;
/// - m13 = `hauteur × ((échelle T × déplacement T) >> 8)`
///   `+ (((échelle T · sin − échelle T · cos) − échelle T + 2,0) × hauteur) << 3` ;
/// - enfin m0, m1, m12 multipliés (produit tronqué) par le facteur de largeur, m4, m5, m13 par
///   celui de hauteur (le jeu saute ce pas pour un facteur de 1,0, ce qui revient au même).
pub fn texture_matrix(srt: &TexSrt) -> Matrix44 {
    let [scale_s, scale_t] = srt.scale.unwrap_or([ONE, ONE]);
    let [sin, cos] = srt
        .rotation
        .map_or([0, ONE], |[s, c]| [i32::from(s), i32::from(c)]);
    let [move_s, move_t] = srt.translation.unwrap_or([0, 0]);
    let width = i32::from(srt.size[0]);
    let height = i32::from(srt.size[1]);

    // Les rapports de forme : une rotation sur une texture non carrée doit rester une rotation
    // à l'écran ; le jeu passe donc par les coordonnées 0 à 1. Par une taille nulle, `FX_Div`
    // rend 0 (jamais vu : la rotation n'a lieu que sur des matériaux texturés).
    let height_per_width = Fx32::from_raw(height << 12)
        .div(Fx32::from_raw(width << 12))
        .raw();
    let width_per_height = Fx32::from_raw(width << 12)
        .div(Fx32::from_raw(height << 12))
        .raw();

    let s_cos = product_shift(scale_s, cos, 12);
    let s_sin = product_shift(scale_s, sin, 12);
    let t_sin = product_shift(scale_t, sin, 12);
    let t_cos = product_shift(scale_t, cos, 12);

    let mut m = [0i32; 16];
    m[0] = s_cos;
    m[5] = t_cos;
    m[1] = t_sin.wrapping_neg().wrapping_mul(height_per_width) >> 12;
    m[4] = s_sin.wrapping_mul(width_per_height) >> 12;
    // Le centre de la rotation et le bord de l'échelle : un demi (`<< 3` sur une valeur déjà
    // multipliée par 4 096 et par la taille : × 2¹⁵ = ½ × 2¹⁶). `<<` ne déborde jamais en
    // Rust : les bits qui sortent sont perdus, comme sur la console.
    let center_s = (scale_s.wrapping_sub(s_sin.wrapping_add(s_cos))).wrapping_mul(width) << 3;
    // Le déplacement : produit 64 bits `>> 8` (4.12 × 4.12 → 1/65 536), puis × la taille.
    m[12] = center_s.wrapping_sub(width.wrapping_mul(product_shift(scale_s, move_s, 8)));
    let center_t = t_sin
        .wrapping_sub(t_cos)
        .wrapping_sub(scale_t)
        .wrapping_add(2 * ONE)
        .wrapping_mul(height)
        << 3;
    m[13] = height
        .wrapping_mul(product_shift(scale_t, move_t, 8))
        .wrapping_add(center_t);
    m[15] = ONE;

    // Les facteurs d'agrandissement : sur m0, m1, m12 (largeur) et m4, m5, m13 (hauteur).
    // Un facteur de 1,0 laisse tout intact ((x · 4 096) >> 12 = x).
    let [mag_w, mag_h] = srt.magnify;
    for i in [0, 1, 12] {
        m[i] = product_shift(mag_w, m[i], 12);
    }
    for i in [4, 5, 13] {
        m[i] = product_shift(mag_h, m[i], 12);
    }
    Matrix44(m)
}

/// Une coordonnée de texture (`TEXCOORD`, 12.4 : 1/16 de texel) passée par la matrice de
/// texture `m`, comme la puce le fait dans le mode « TexCoord » (bits 30-31 de
/// `TEXIMAGE_PARAM` = 1) `[DS][SOURCE GBATEK, melonDS]` :
/// `s' = (s·m0 + t·m4 + m8 + m12) >> 12`, `t' = (s·m1 + t·m5 + m9 + m13) >> 12`, sommes sur
/// 64 bits, coupées vers −∞ ; le résultat est gardé sur 16 bits (il « boucle »)
/// `[CRA][CONFIRMÉ EXP-038]` pour l'échelle seule.
pub fn transform_texcoord(m: &Matrix44, st: [i16; 2]) -> [i16; 2] {
    let m = &m.0;
    let (s, t) = (i64::from(st[0]), i64::from(st[1]));
    [0, 1].map(|j| {
        let sum = s * i64::from(m[j])
            + t * i64::from(m[4 + j])
            + i64::from(m[8 + j])
            + i64::from(m[12 + j]);
        (sum >> 12) as i16
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une matrice qui n'a que les six cases utiles (et m15 = 1,0).
    fn six(m0: i32, m1: i32, m4: i32, m5: i32, m12: i32, m13: i32) -> Matrix44 {
        let mut m = [0; 16];
        m[0] = m0;
        m[1] = m1;
        m[4] = m4;
        m[5] = m5;
        m[12] = m12;
        m[13] = m13;
        m[15] = ONE;
        Matrix44(m)
    }

    /// Un texel en 12.4.
    const TEXEL: i16 = 16;

    #[test]
    fn nothing_gives_the_identity_of_s_and_t() {
        // Pas tout à fait `Matrix44::IDENTITY` : le jeu laisse m10 à 0 (seules S et T comptent
        // en mode « TexCoord »).
        let m = texture_matrix(&TexSrt::identity([32, 128]));
        assert_eq!(m, six(ONE, 0, 0, ONE, 0, 0));
        assert_ne!(m, Matrix44::IDENTITY);
        // Les valeurs neutres données en clair font la même chose que les drapeaux.
        let explicit = TexSrt {
            scale: Some([ONE, ONE]),
            rotation: Some([0, ONE as i16]),
            translation: Some([0, 0]),
            ..TexSrt::identity([32, 128])
        };
        assert_eq!(texture_matrix(&explicit), m);
        assert_eq!(transform_texcoord(&m, [123, -45]), [123, -45]);
    }

    #[test]
    fn translation_is_counted_in_whole_textures() {
        // Les flammes de `GUN_FIRE` : 32 × 128, un quart de texture (1 024) de chaque côté.
        let srt = TexSrt {
            translation: Some([1024, 1024]),
            ..TexSrt::identity([32, 128])
        };
        let m = texture_matrix(&srt);
        // S : −¼ × 32 = −8 texels ; T : +¼ × 128 = +32 texels ; en 1/65 536 de texel.
        assert_eq!(m, six(ONE, 0, 0, ONE, -8 << 16, 32 << 16));
        assert_eq!(transform_texcoord(&m, [0, 0]), [-8 * TEXEL, 32 * TEXEL]);
        // Un tour entier (4 096) décale d'une texture entière, quelle que soit sa taille.
        let whole = TexSrt {
            translation: Some([-ONE, ONE]),
            ..TexSrt::identity([64, 256])
        };
        assert_eq!(
            texture_matrix(&whole),
            six(ONE, 0, 0, ONE, 64 << 16, 256 << 16)
        );
    }

    #[test]
    fn scale_holds_the_left_and_bottom_edges() {
        // × 2 sur S (autour de s = 0), × ½ sur T (autour du bas, t = 64).
        let srt = TexSrt {
            scale: Some([2 * ONE, ONE / 2]),
            ..TexSrt::identity([64, 64])
        };
        let m = texture_matrix(&srt);
        // T : (1 − ½) × 64 = 32 texels de décalage.
        assert_eq!(m, six(2 * ONE, 0, 0, ONE / 2, 0, 32 << 16));
        // Le bas de l'image (t = 64) reste en place ; le haut (t = 0) descend au milieu.
        assert_eq!(
            transform_texcoord(&m, [10 * TEXEL, 64 * TEXEL]),
            [20 * TEXEL, 64 * TEXEL]
        );
        assert_eq!(transform_texcoord(&m, [0, 0]), [0, 32 * TEXEL]);
    }

    #[test]
    fn rotation_turns_around_the_center_of_a_wide_texture() {
        // Un quart de tour (sinus 1, cosinus 0) sur une texture 64 × 32 : u' = v, v' = 1 − u.
        let srt = TexSrt {
            rotation: Some([ONE as i16, 0]),
            ..TexSrt::identity([64, 32])
        };
        let m = texture_matrix(&srt);
        // m1 = −1 × (32 / 64) ; m4 = 1 × (64 / 32) ; t' décalé d'une hauteur (32 texels).
        assert_eq!(m, six(0, -ONE / 2, 2 * ONE, 0, 0, 32 << 16));
        // Le centre (32, 16) ne bouge pas.
        assert_eq!(
            transform_texcoord(&m, [32 * TEXEL, 16 * TEXEL]),
            [32 * TEXEL, 16 * TEXEL]
        );
        // Le coin haut gauche (0, 0) part en bas à gauche (0, 32).
        assert_eq!(transform_texcoord(&m, [0, 0]), [0, 32 * TEXEL]);
    }

    #[test]
    fn everything_at_once_follows_the_fixed_point_steps() {
        // Échelle 2 × 1,5, 45° (sinus = cosinus = 2 896), déplacement ⅛ et −1/16,
        // texture 128 × 64. Valeurs calculées à part, pas à pas (produits tronqués, `FX_Div`).
        let srt = TexSrt {
            scale: Some([2 * ONE, 6144]),
            rotation: Some([2896, 2896]),
            translation: Some([512, -256]),
            ..TexSrt::identity([128, 64])
        };
        let m = texture_matrix(&srt);
        // m12 : 128 × 2 × ((1 − 2 × 0,707) / 2 − ⅛) ≈ −85 texels.
        assert_eq!(m, six(5792, -2172, 11584, 4344, -5_570_560, 655_360));
        assert_eq!(transform_texcoord(&m, [0, 0]), [-1360, 160]);
        assert_eq!(
            transform_texcoord(&m, [128 * TEXEL, 64 * TEXEL]),
            [4432, 160]
        );
        // Une coordonnée négative est coupée vers −∞.
        assert_eq!(transform_texcoord(&m, [37, -5]), [-1322, 135]);
    }

    #[test]
    fn magnify_scales_rows_s_and_t_apart() {
        // Facteur 2 sur la largeur seulement : m0, m1, m12 doublés.
        let srt = TexSrt {
            magnify: [2 * ONE, ONE],
            ..TexSrt::identity([32, 32])
        };
        assert_eq!(texture_matrix(&srt), six(2 * ONE, 0, 0, ONE, 0, 0));
        // Le cas combiné, facteurs 1,5 et ½ : m0, m1, m12 × 1,5 ; m4, m5, m13 × ½ (tronqués).
        let both = TexSrt {
            scale: Some([2 * ONE, 6144]),
            rotation: Some([2896, 2896]),
            translation: Some([512, -256]),
            size: [128, 64],
            magnify: [6144, 2048],
        };
        assert_eq!(
            texture_matrix(&both),
            six(8688, -3258, 5792, 2172, -8_355_840, 327_680)
        );
    }
}
