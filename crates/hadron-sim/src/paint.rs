//! La peinture des matériaux d'un Robo, dessin par dessin (Phase 9, sous-étape 5, EXP-051).
//! Écrite à partir du code lu (`UpdateRobo`, `0x020F9968..0x020F9AE0` et `0x020F9C24..`
//! `0x020F9C70` ; `ApplyPartTint`, `0x020F4668` ; `SoulGoldMaterials`, `0x021017A4` ;
//! `WalkTextureDict`, `0x020A294C` ; rien de copié).
//!
//! Image : un acteur maquillé juste avant d'entrer en scène, démaquillé juste après. Le jeu
//! change les couleurs des matériaux du corps et des quatre pièces **en mémoire**, juste avant
//! le dessin du Robo ; juste après, il les remet (`ResetRoboColors`) et les recalcule selon la
//! saleté (`ApplyPartTint`) : ce sont ces couleurs-là que verra le dessin **suivant**.
//!
//! Ce qui change d'un dessin à l'autre :
//! - pendant la Fusion pure (la jauge rend 4) : la dorure (diffuse = ambiante = (16, 11, 6),
//!   spéculaire (31, 21, 13)), la lampe 2 seule, les textures détachées ;
//! - à la fin de la Fusion (la jauge rend 5) : les textures rattachées, les couleurs remises
//!   puis teintées, les lampes 0 et 1, avant le dessin ;
//! - sinon : la teinte de saleté calculée après le dessin d'avant.

use crate::dirt::Dirt;

/// La diffuse et l'ambiante de la dorure (`0x1970` : (16, 11, 6)) `[CRA][code lu]`.
pub const GOLD_DIFFUSE: u16 = 0x1970;
/// La spéculaire de la dorure (`0x36BF` : (31, 21, 13)) `[CRA][code lu]`.
pub const GOLD_SPECULAR: u16 = 0x36BF;

/// Les lampes allumées hors Fusion (`MdlSetLightEnable(…, 3)` : lampes 0 et 1)
/// `[CRA][CONFIRMÉ EXP-038]`.
pub const LIGHTS_NORMAL: u32 = 0b0011;
/// Les lampes allumées pendant la Fusion (`MdlSetLightEnable(…, 4)` : la lampe 2 seule, celle
/// qui suit la caméra) `[CRA][CONFIRMÉ EXP-038]`.
pub const LIGHTS_FUSION: u32 = 0b0100;

/// Ce que `WalkTextureDict` garde de `TEXIMAGE_PARAM` quand il détache une texture
/// (`0xC00F0000` : mode de la matrice de texture, répétition et miroir) ; le format (bits 26 à
/// 28) tombe à 0, « sans texture » `[CRA][code lu]`.
pub const DETACHED_TEXTURE_MASK: u32 = 0xC00F_0000;

/// La couleur de départ des cinq modèles (`c0` d'`ApplyPartTint` : `S + 0xB..0xD` pour le
/// corps, l'octet 0 à 2 de chaque objet de pièce) : (25, 25, 25) dans tous les relevés
/// `[CRA][CONFIRMÉ EXP-038]`.
pub const START_COLOR: [u8; 3] = [25, 25, 25];

/// Les couleurs d'un modèle (tous ses matériaux) : trois couleurs de la puce sur 15 bits
/// (5 bits par canal, rouge en bas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub diffuse: u16,
    pub ambient: u16,
    pub specular: u16,
}

impl Colors {
    /// Les couleurs de départ (`ResetRoboColors` puis `ApplyPartTint` au niveau 1) : diffuse
    /// (25, 25, 25), ambiante (15, 15, 15), spéculaire nulle `[CRA][CONFIRMÉ EXP-038]`.
    pub const START: Colors = Colors {
        diffuse: 0x6739,
        ambient: 0x3DEF,
        specular: 0,
    };

    /// La dorure de la Fusion pure (`MdlSetDiffuse`, `MdlSetAmbient`, `MdlSetSpecular` du
    /// corps, `SoulGoldMaterials` des pièces) `[CRA][code lu]`.
    pub const GOLD: Colors = Colors {
        diffuse: GOLD_DIFFUSE,
        ambient: GOLD_DIFFUSE,
        specular: GOLD_SPECULAR,
    };

    /// Les deux mots envoyés à la puce : `DIF_AMB` (diffuse en bits 0 à 14, ambiante en bits
    /// 16 à 30) et `SPE_EMI` (spéculaire en bits 0 à 14, émission nulle). Le bit 15 de
    /// `DIF_AMB` (« la diffuse devient la couleur des sommets ») est celui du matériau du
    /// fichier, que `MdlSetDiffuse` ne touche pas (vérifié : code lu, `MatSetDiffuse` à 0x020A73E0, qui ne
    /// remplace que les 15 bits du bas) : levé sur les Robos
    /// (`3DEFE739`, EXP-038). Sans effet visible : chaque sommet d'un Robo a sa normale, qui
    /// remplace cette couleur (EXP-051).
    pub fn words(self) -> (u32, u32) {
        let dif_amb =
            u32::from(self.diffuse & 0x7FFF) | 0x8000 | (u32::from(self.ambient & 0x7FFF) << 16);
        (dif_amb, u32::from(self.specular & 0x7FFF))
    }
}

/// La peinture d'un Robo pour un dessin : les couleurs de ses cinq modèles (corps, pistolet,
/// bombe, pod, jambes), ses lampes, ses textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    /// Corps, pistolet, bombe, pod, jambes.
    pub colors: [Colors; 5],
    /// Les lampes allumées (bits 0 à 3 de `POLYGON_ATTR`).
    pub lights: u32,
    /// Les textures sont attachées (sinon, détachées : `TEXIMAGE_PARAM` masqué par
    /// [`DETACHED_TEXTURE_MASK`]).
    pub textured: bool,
}

impl Paint {
    /// La peinture de départ : couleurs de départ, lampes 0 et 1, textures attachées.
    pub const START: Paint = Paint {
        colors: [Colors::START; 5],
        lights: LIGHTS_NORMAL,
        textured: true,
    };

    /// La peinture d'un dessin pendant la Fusion pure : dorure, lampe 2 seule, textures
    /// détachées (au tour 31 de la scène, rattachées à la fin de la fusion).
    pub const GOLD: Paint = Paint {
        colors: [Colors::GOLD; 5],
        lights: LIGHTS_FUSION,
        textured: false,
    };
}

impl Default for Paint {
    fn default() -> Self {
        Paint::START
    }
}

/// La couleur de saleté maximale de chaque modèle (`c1` d'`ApplyPartTint`), lue dans les
/// fiches : corps `+0x24C`, pistolet `+0xA8`, bombe `+0x94`, pod `+0xFC`, jambes `+0xC4`
/// (trois octets : rouge, vert, bleu) `[CRA][code lu]`.
pub const DIRT_COLOR_AT: [usize; 5] = [0x24C, 0xA8, 0x94, 0xFC, 0xC4];

/// Les niveaux de saleté qui teintent les cinq modèles (`ApplyPartTint`) : le niveau du corps
/// (`+0x17`), du pistolet, de la bombe, du pod (`+3`) et de la paire de jambes (`+6`).
pub fn tint_levels(dirt: &Dirt) -> [i8; 5] {
    [
        dirt.body.level,
        dirt.gun.level,
        dirt.bomb.level,
        dirt.pod.level,
        dirt.legs.level,
    ]
}

/// Les couleurs d'un modèle teinté par sa saleté (`ApplyPartTint`, `0x020F4668`), au bit près
/// `[CRA][code lu]` :
/// - le cran `n` = niveau − 1, gardé sur 16 bits sans signe ; pour le corps (`body`), un
///   niveau au-delà de 4 compte pour 3 crans ;
/// - diffuse, par canal : `c0 + n × ((c1 − c0) / 3)`, division arrondie vers zéro ; les trois
///   canaux assemblés en 16 bits (rouge, puis vert × 32, puis bleu × 1 024), puis gardés sur
///   15 bits : un canal qui déborde déborde sur le suivant, comme dans le jeu ;
/// - ambiante : le gris `15 − 3n`, chaque canal sur 16 bits, **additionnés** puis gardés sur
///   15 bits ;
/// - spéculaire : celle de départ (`ResetRoboColors`), nulle.
pub fn tinted(level: i8, body: bool, c0: [u8; 3], c1: [u8; 3]) -> Colors {
    let n: u32 = if body && level > 4 {
        3
    } else {
        // `sub r0, r0, #1` puis `lsl #16` / `lsr #16` : le cran sur 16 bits.
        (i32::from(level) - 1) as u32 & 0xFFFF
    };
    // Un canal : `mla r0, n, (c1 − c0) / 3, c0`, en 32 bits.
    let channel = |k: usize| {
        (n as i32).wrapping_mul((i32::from(c1[k]) - i32::from(c0[k])) / 3) + i32::from(c0[k])
    };
    let r = channel(0) as u32 & 0xFFFF;
    let rg = (r | (channel(1) as u32) << 5) & 0xFFFF;
    let diffuse = ((rg | (channel(2) as u32) << 10) & 0xFFFF & 0x7FFF) as u16;
    let grey = 15u32.wrapping_sub(3u32.wrapping_mul(n)) & 0xFFFF;
    let ambient =
        ((grey << 10).wrapping_add(grey << 5).wrapping_add(grey) & 0xFFFF & 0x7FFF) as u16;
    Colors {
        diffuse,
        ambient,
        specular: 0,
    }
}

/// Les couleurs des cinq modèles teintés par la saleté `dirt` (`ApplyPartTint` entier) ;
/// `dirt_colors` = les `c1` des cinq fiches ([`DIRT_COLOR_AT`]).
pub fn tint(dirt: &Dirt, dirt_colors: &[[u8; 3]; 5]) -> [Colors; 5] {
    let levels = tint_levels(dirt);
    std::array::from_fn(|k| tinted(levels[k], k == 0, START_COLOR, dirt_colors[k]))
}

/// Un modèle grisé d'un cran (`ModelAddGrey`, `0x020F44DC`, appelé par `AddPartsGrey` avec
/// `delta` = −1) `[CRA][code lu]` : pour chacune des trois couleurs, le **canal rouge** seul,
/// plus `delta` (sur 16 bits signés), borné à 0..15, devient un gris (les trois canaux
/// égaux). Une diffuse de 25 tombe donc à 15 dès le premier cran.
pub fn add_grey(colors: Colors, delta: i16) -> Colors {
    let grey = |c: u16| {
        let red = ((c & 0x1F) as i16).wrapping_add(delta).clamp(0, 15) as u16;
        red | red << 5 | red << 10
    };
    Colors {
        diffuse: grey(colors.diffuse),
        ambient: grey(colors.ambient),
        specular: grey(colors.specular),
    }
}

/// Le premier tour de la scène où `AddPartsGrey` grise le Robo, après son dessin (tours 13
/// à 30 de `FusionScene`) `[CRA][code lu]`.
pub const SCENE_GREY_FROM: i32 = 13;
/// Le dernier tour où il le grise.
pub const SCENE_GREY_TO: i32 = 30;
/// Le tour de la dorure : couleurs remises, textures détachées, dorure, **après** le dessin
/// de ce tour ; lampes inchangées `[CRA][code lu]`.
pub const SCENE_GOLD_TURN: i32 = 31;

/// La peinture du Robo dessiné au tour `turn` de la scène de la Fusion pure, ses cinq
/// modèles partis des couleurs `start` (celles d'après le dernier dessin du combat) et des
/// lampes `lights` : chaque tour de 13 à 30 le grise d'un cran **après** son dessin
/// ([`add_grey`]) ; au tour 31, toujours après le dessin, la dorure et les textures détachées.
/// Les lampes ne changent pas pendant la scène (la lampe 2 seule attend le premier pas de la
/// fusion) `[CRA][code lu]`.
pub fn scene_paint(turn: i32, start: [Colors; 5], lights: u32) -> Paint {
    if turn > SCENE_GOLD_TURN {
        return Paint {
            lights,
            ..Paint::GOLD
        };
    }
    let greyed = (turn - SCENE_GREY_FROM).clamp(0, SCENE_GREY_TO - SCENE_GREY_FROM + 1);
    let colors = start.map(|mut c| {
        for _ in 0..greyed {
            c = add_grey(c, -1);
        }
        c
    });
    Paint {
        colors,
        lights,
        textured: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Au niveau 1 (propre), la teinte rend les couleurs de départ, quelle que soit `c1`.
    #[test]
    fn a_clean_part_keeps_the_start_colors() {
        for body in [false, true] {
            assert_eq!(tinted(1, body, START_COLOR, [31, 0, 7]), Colors::START);
        }
    }

    /// Les mots envoyés hors Fusion : `3DEFE739` et 0 (EXP-038) ; pendant la fusion :
    /// diffuse et ambiante `0x1970`, spéculaire `0x36BF`.
    #[test]
    fn the_words_match_the_relevés() {
        assert_eq!(Colors::START.words(), (0x3DEF_E739, 0));
        assert_eq!(Colors::GOLD.words(), (0x1970_9970, 0x36BF));
    }

    /// Un cran : c0 + (c1 − c0) / 3 par canal (division vers zéro), ambiante 12.
    #[test]
    fn one_step_of_dirt() {
        // (25 + (10 − 25) / 3, 25 + (31 − 25) / 3, 25 + (0 − 25) / 3) = (20, 27, 17).
        let c = tinted(2, false, START_COLOR, [10, 31, 0]);
        assert_eq!(c.diffuse, 20 | 27 << 5 | 17 << 10);
        assert_eq!(c.ambient, 12 | 12 << 5 | 12 << 10);
    }

    /// Le gris de la scène : la diffuse (25) tombe à 15 au premier cran, l'ambiante (15) à 14 ;
    /// la spéculaire nulle reste nulle ; au 18ᵉ cran (dessin du tour 31), tout est noir.
    #[test]
    fn the_scene_greys_from_turn_13() {
        let start = [Colors::START; 5];
        assert_eq!(scene_paint(13, start, LIGHTS_NORMAL).colors, start);
        let one = scene_paint(14, start, LIGHTS_NORMAL).colors[0];
        assert_eq!(one.diffuse, 15 | 15 << 5 | 15 << 10);
        assert_eq!(one.ambient, 14 | 14 << 5 | 14 << 10);
        assert_eq!(one.specular, 0);
        assert_eq!(scene_paint(31, start, LIGHTS_NORMAL).colors[4].diffuse, 0);
        let gold = scene_paint(32, start, LIGHTS_NORMAL);
        assert_eq!(
            (gold.colors, gold.lights, gold.textured),
            ([Colors::GOLD; 5], 3, false)
        );
    }

    /// Le corps plafonne à 3 crans ; une pièce, non (son ambiante passe sous 0 et déborde).
    #[test]
    fn the_body_caps_at_three_steps() {
        assert_eq!(
            tinted(7, true, START_COLOR, [10, 10, 10]),
            tinted(4, true, START_COLOR, [10, 10, 10])
        );
        assert_ne!(
            tinted(7, false, START_COLOR, [10, 10, 10]),
            tinted(4, false, START_COLOR, [10, 10, 10])
        );
    }
}
