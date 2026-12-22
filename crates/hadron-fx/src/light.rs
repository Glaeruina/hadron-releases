//! La lumière de la puce 3D de la DS : la couleur d'un sommet, calculée à chaque commande
//! `NORMAL` `[DS]`.
//!
//! Image : chaque sommet porte une petite flèche (sa normale) qui dit vers où regarde la
//! surface. Pour chaque lampe allumée, la puce mesure à quel point la flèche regarde la lampe
//! (un « produit scalaire ») : de face, toute la couleur diffuse ; de dos, rien. Elle ajoute la
//! couleur ambiante (qui ne dépend pas de la flèche), un reflet (spéculaire), et la couleur
//! propre du matériau (émise). Le total, plafonné à 31, est la couleur du sommet.
//!
//! Le détail, en entiers, tel que le calcule melonDS (le cœur de BizHawk, donc celui de nos
//! captures ; formule revue en septembre 2024, « Improve calculation of light colors »)
//! `[DS][SOURCE GBATEK, melonDS]` :
//! - normale et direction des lampes en 1.0.9 (10 bits signés : 1,0 = 512) ;
//! - la normale tourne par la **matrice des directions** (`vector` de la puce géométrique), le
//!   résultat est gardé sur 11 bits signés ;
//! - une lampe est tournée **au moment de `LIGHT_VECTOR`** par la matrice des directions de cet
//!   instant, puis **retournée** (on garde « vers la lampe ») ;
//! - les couleurs sont sur 5 bits (0 à 31) ; les sommes se font en 14 bits de fraction, puis
//!   `>> 14`.
//!
//! Le code est le nôtre, écrit d'après la description des étapes ; chaque arrondi est celui de
//! melonDS (mesures de la communauté sur la vraie console). La comparaison aux captures
//! (EXP-038, paliers 3 et 4) dira si BizHawk calcule bien ainsi.

use crate::geometry::Matrix44;

/// Une couleur de la puce : rouge, vert, bleu, de 0 à 31.
pub type Rgb5 = [u8; 3];

/// Garde les 11 bits du bas de `v`, lus comme un nombre signé (de −1 024 à 1 023) : ce que fait
/// la puce quand un résultat n'a que 11 bits de place. `(v << 21) >> 21` en C.
fn s11(v: i32) -> i32 {
    v.wrapping_shl(21) >> 21
}

/// Garde les 14 bits du bas de `v`, lus comme un nombre signé.
fn s14(v: i32) -> i32 {
    v.wrapping_shl(18) >> 18
}

/// Les trois champs de 10 bits signés d'un mot `NORMAL` ou `LIGHT_VECTOR` (x en bits 0 à 9, y en
/// 10 à 19, z en 20 à 29), chacun de −512 à 511.
pub fn unpack_vector(word: u32) -> [i32; 3] {
    [0, 10, 20].map(|shift| ((word >> shift) as i32).wrapping_shl(22) >> 22)
}

/// Tasse une direction 20.12 en mot `LIGHT_VECTOR` pour la lampe `lamp` (0 à 3), comme le
/// réglage de la NitroSystem (`0x020A3518`) : chaque composante devient `(v >> 3) & 0x3FF`, le
/// numéro de la lampe va dans les bits 30 et 31 `[CRA][CONFIRMÉ EXP-038]` (code lu ; relevé :
/// (2 365, −2 365, −2 365) → `2D8B6127`).
pub fn pack_light_vector(lamp: u8, direction: [i32; 3]) -> u32 {
    let field = |v: i32| ((v >> 3) as u32) & 0x3FF;
    field(direction[0])
        | field(direction[1]) << 10
        | field(direction[2]) << 20
        | u32::from(lamp & 3) << 30
}

/// Le mot `LIGHT_VECTOR` de la lampe `lamp` dirigée selon `v` (20.12, de longueur
/// quelconque), comme le jeu le prépare : `VEC_NormalizeOrUp` (`0x02024900`), toute composante
/// ≥ 1,0 ramenée à `0xFFF` (le format n'a pas de place pour +1,0), puis [`pack_light_vector`].
/// Recette commune aux lampes de la fiche d'arène (`ApplyStageLights`, `0x020245E8`) et à la
/// lampe 2 dirigée de l'œil vers notre Robo (`SetLightToward`, `0x020E8F14`)
/// `[CRA][CONFIRMÉ EXP-038]` (code lu ; `tests/light_trace.rs`).
pub fn aimed_light_vector(lamp: u8, v: crate::Vec3) -> u32 {
    let unit = v.normalize_or_up().raw();
    pack_light_vector(lamp, unit.map(|c| c.min(0xFFF)))
}

/// Les cinq composantes d'une couleur BGR555 (`0bbbbbgggggrrrrr`).
pub fn unpack_bgr555(word: u16) -> Rgb5 {
    [0, 5, 10].map(|shift| ((word >> shift) & 0x1F) as u8)
}

/// Une lampe, telle que la puce la garde après `LIGHT_VECTOR` et `LIGHT_COLOR`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lamp {
    /// La direction **vers** la lampe, tournée par la matrice des directions, sur 11 bits
    /// signés (1,0 = 512).
    pub toward: [i32; 3],
    /// L'inverse servant au reflet (`2¹⁸ / (1 − z)`, 0 si le dénominateur est nul).
    pub specular_reciprocal: i32,
    pub color: Rgb5,
}

impl Lamp {
    /// La lampe réglée par le mot `LIGHT_VECTOR` `word` (sans son numéro), la matrice des
    /// directions étant `vector` à cet instant, et la couleur `color`.
    ///
    /// Étapes `[DS][SOURCE melonDS]` : direction × matrice (`>> 12`), retournée, gardée sur
    /// 11 bits ; pour le reflet, la composante z prise sur 11 bits **avant** d'enlever les 12
    /// bits du bas (`(… << 9) >> 21`), retournée, plus 1,0 (512).
    pub fn new(word: u32, vector: &Matrix44, color: Rgb5) -> Self {
        let d = unpack_vector(word);
        let m = &vector.0;
        // La colonne c de la matrice : la composante c de la direction tournée (avant `>> 12`).
        let turned = |c: usize| {
            d[0].wrapping_mul(m[c])
                .wrapping_add(d[1].wrapping_mul(m[4 + c]))
                .wrapping_add(d[2].wrapping_mul(m[8 + c]))
        };
        let toward = [0, 1, 2].map(|c| s11((turned(c) >> 12).wrapping_neg()));
        let denominator = -(turned(2).wrapping_shl(9) >> 21) + (1 << 9);
        // La division entière de C (vers zéro) : celle de Rust.
        let specular_reciprocal = if denominator == 0 {
            0
        } else {
            (1 << 18) / denominator
        };
        Self {
            toward,
            specular_reciprocal,
            color,
        }
    }
}

/// Les couleurs d'éclairage d'un matériau (`DIF_AMB`, `SPE_EMI`), sur 5 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paint {
    pub diffuse: Rgb5,
    pub ambient: Rgb5,
    pub specular: Rgb5,
    pub emission: Rgb5,
    /// Bit 15 de `SPE_EMI` : le reflet passe par la table `SHININESS`.
    pub shininess_table: bool,
}

impl Paint {
    /// La peinture des mots `DIF_AMB` et `SPE_EMI` tels que la puce les reçoit.
    pub fn from_words(diffuse_ambient: u32, specular_emission: u32) -> Self {
        let low = |w: u32| unpack_bgr555(w as u16);
        let high = |w: u32| unpack_bgr555((w >> 16) as u16);
        Self {
            diffuse: low(diffuse_ambient),
            ambient: high(diffuse_ambient),
            specular: low(specular_emission),
            emission: high(specular_emission),
            shininess_table: specular_emission & 0x8000 != 0,
        }
    }
}

/// La normale `normal` (1.0.9, telle que décodée d'un mot `NORMAL`) tournée par la matrice des
/// directions, gardée sur 11 bits signés : `((Σ nᵢ·mᵢ) << 9) >> 21` `[DS][SOURCE melonDS]`.
pub fn turn_normal(normal: [i32; 3], vector: &Matrix44) -> [i32; 3] {
    let m = &vector.0;
    [0, 1, 2].map(|c| {
        let sum = normal[0]
            .wrapping_mul(m[c])
            .wrapping_add(normal[1].wrapping_mul(m[4 + c]))
            .wrapping_add(normal[2].wrapping_mul(m[8 + c]));
        sum.wrapping_shl(9) >> 21
    })
}

/// La couleur du sommet que donne la commande `NORMAL` de la normale `normal`, la matrice des
/// directions étant `vector`, avec les lampes allumées `enabled` (bits 0 à 3 de
/// `POLYGON_ATTR`), la peinture `paint` et la table `shininess` (128 valeurs).
///
/// Sans lampe allumée, la couleur est l'émise `[DS][SOURCE melonDS]`.
pub fn vertex_color(
    normal: [i32; 3],
    vector: &Matrix44,
    enabled: u8,
    lamps: &[Lamp; 4],
    paint: &Paint,
    shininess: &[u8; 128],
) -> Rgb5 {
    let n = turn_normal(normal, vector);
    // Les sommes, en 14 bits de fraction, sur 32 bits sans signe (débordements compris).
    let mut sum = paint.emission.map(|e| u32::from(e) << 14);
    for (i, lamp) in lamps.iter().enumerate() {
        if enabled & (1 << i) == 0 {
            continue;
        }
        let light = lamp.color.map(u32::from);
        // Le produit scalaire : chaque produit perd ses 9 bits du bas avant la somme.
        let mut dot: i32 = (0..3).map(|c| lamp.toward[c].wrapping_mul(n[c]) >> 9).sum();
        let mut shine: i32 = 0;
        if dot > 0 {
            // La diffuse : le produit sur 11 bits signés ; chaque terme gardé sur 20 bits.
            let level = s11(dot);
            for c in 0..3 {
                let term = i32::from(paint.diffuse[c])
                    .wrapping_mul(light[c] as i32)
                    .wrapping_mul(level);
                sum[c] = sum[c].wrapping_add(term as u32 & 0xF_FFFF);
            }
            // Le reflet : le même produit plus la composante z de la normale, sur 11 bits, au
            // carré (gardé sur 10 bits), fois l'inverse de la lampe, moins 1,0.
            dot = s11(dot + n[2]);
            dot = (dot.wrapping_mul(dot) >> 10) & 0x3FF;
            shine = (dot.wrapping_mul(lamp.specular_reciprocal) >> 8) - (1 << 9);
            shine = if shine < 0 {
                0
            } else {
                s14(shine).clamp(0, 0x1FF)
            };
        }
        if paint.shininess_table {
            shine = i32::from(shininess[(shine >> 2) as usize]) << 1;
        }
        // Le reflet et l'ambiante (simple décalage), fois la couleur de la lampe.
        for c in 0..3 {
            let term = (u32::from(paint.specular[c]) * shine as u32
                + (u32::from(paint.ambient[c]) << 9))
                .wrapping_mul(light[c]);
            sum[c] = sum[c].wrapping_add(term);
        }
    }
    sum.map(|s| (s >> 14).min(31) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_TABLE: [u8; 128] = [0; 128];

    /// La lampe 0 des arènes, telle que le jeu l'envoie (relevé `light_probe.lua`), blanche,
    /// la matrice des directions étant l'identité (`GlbFlushP`).
    fn lamp0() -> Lamp {
        Lamp::new(0x2D8B6127, &Matrix44::IDENTITY, [31, 31, 31])
    }

    /// La peinture des Robos en combat : `DIF_AMB` = `3DEFE739`, `SPE_EMI` = 0 (relevé).
    fn robo_paint() -> Paint {
        Paint::from_words(0x3DEF_E739, 0)
    }

    #[test]
    fn vectors_unpack_and_pack() {
        assert_eq!(unpack_vector(0x2D8B6127), [295, -296, -296]);
        assert_eq!(pack_light_vector(0, [2365, -2365, -2365]), 0x2D8B6127);
        assert_eq!(pack_light_vector(1, [-2365, -2365, -2365]), 0x6D8B62D8);
        assert_eq!(pack_light_vector(3, [-2365, -2365, -2365]), 0xED8B62D8);
    }

    #[test]
    fn robo_paint_reads_like_the_game() {
        let p = robo_paint();
        assert_eq!((p.diffuse, p.ambient), ([25; 3], [15; 3]));
        assert_eq!(
            (p.specular, p.emission, p.shininess_table),
            ([0; 3], [0; 3], false)
        );
    }

    #[test]
    fn lamp_points_back_toward_the_light() {
        // La lampe éclaire vers (+x, −y, −z) : « vers la lampe » = (−x, +y, +z).
        assert_eq!(lamp0().toward, [-295, 296, 296]);
    }

    #[test]
    fn no_lamp_gives_the_emission() {
        let paint = Paint::from_words(0x3DEF_E739, 0x7C00_0000); // émise (0, 0, 31)
        let lamps = [lamp0(); 4];
        let c = vertex_color(
            [0, 511, 0],
            &Matrix44::IDENTITY,
            0,
            &lamps,
            &paint,
            &NO_TABLE,
        );
        assert_eq!(c, [0, 0, 31]);
    }

    /// Une normale tournée le dos à la lampe : seule l'ambiante, 15 × 31 × 512 >> 14 = 14.
    #[test]
    fn back_facing_gets_ambient_only() {
        let lamps = [lamp0(), Lamp::default(), Lamp::default(), Lamp::default()];
        let normal = [295, -296, -296]; // dans le sens de la lumière : dos à la lampe
        let c = vertex_color(
            normal,
            &Matrix44::IDENTITY,
            1,
            &lamps,
            &robo_paint(),
            &NO_TABLE,
        );
        assert_eq!(c, [14; 3]);
    }

    /// Une normale face à la lampe : la diffuse et l'ambiante dépassent 31, plafonné.
    #[test]
    fn facing_the_lamp_saturates_at_31() {
        let lamps = [lamp0(), Lamp::default(), Lamp::default(), Lamp::default()];
        let normal = [-295, 296, 296];
        let c = vertex_color(
            normal,
            &Matrix44::IDENTITY,
            1,
            &lamps,
            &robo_paint(),
            &NO_TABLE,
        );
        // dot = 169 + 171 + 171 = 511 ; diffuse 25 × 31 × 511 = 396 025, gardé sur 20 bits
        // (< 2²⁰) ; ambiante 15 × 512 × 31 = 238 080 ; (396 025 + 238 080) >> 14 = 38 → 31.
        assert_eq!(c, [31; 3]);
    }

    /// De biais (normale vers le haut, la lampe vient d'en haut à 54,7°) : la diffuse compte à
    /// moitié environ.
    #[test]
    fn upward_normal_is_partly_lit() {
        let lamps = [lamp0(), Lamp::default(), Lamp::default(), Lamp::default()];
        let c = vertex_color(
            [0, 511, 0],
            &Matrix44::IDENTITY,
            1,
            &lamps,
            &robo_paint(),
            &NO_TABLE,
        );
        // n = (0, 511, 0) ; dot = (296 × 511) >> 9 = 295 ; diffuse 25 × 31 × 295 = 228 625 ;
        // + ambiante 238 080 = 466 705 ; >> 14 = 28.
        assert_eq!(c, [28; 3]);
    }

    /// Une lampe noire n'ajoute rien, même l'ambiante (multipliée par la couleur de la lampe).
    #[test]
    fn black_lamp_adds_nothing() {
        let black = Lamp::new(0x6D8B62D8, &Matrix44::IDENTITY, [0, 0, 0]);
        let lamps = [Lamp::default(), black, Lamp::default(), Lamp::default()];
        let c = vertex_color(
            [0, 511, 0],
            &Matrix44::IDENTITY,
            2,
            &lamps,
            &robo_paint(),
            &NO_TABLE,
        );
        assert_eq!(c, [0; 3]);
    }

    /// La matrice des directions tourne la normale : un quart de tour autour de z envoie
    /// (511, 0, 0) sur (0, 511, 0) environ (convention « point × matrice », ligne 0 = image de x).
    #[test]
    fn normal_is_turned_by_the_vector_matrix() {
        let quarter = Matrix44([
            0, 4096, 0, 0, //
            -4096, 0, 0, 0, //
            0, 0, 4096, 0, //
            0, 0, 0, 4096,
        ]);
        assert_eq!(turn_normal([511, 0, 0], &quarter), [0, 511, 0]);
    }
}
