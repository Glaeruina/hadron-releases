//! Les mots d'état du processeur 3D de la DS qui disent **comment peindre** un polygone :
//! couleurs du matériau (`DIF_AMB`, `SPE_EMI`) et attributs du polygone (`POLYGON_ATTR`).
//!
//! Image : avant de dicter les points d'une forme (`gx.rs`), on règle le pinceau. « Ce
//! plastique est rouge à la lumière, gris foncé dans l'ombre ; la lampe 0 l'éclaire ; on
//! peint les deux faces ; il est à moitié transparent. » Chacun de ces réglages tient dans
//! quelques bits d'un mot de 32 bits.
//!
//! Ici, on ne fait que **découper** ces mots en champs nommés. Chaque type enveloppe le mot
//! brut (un « newtype », comme une `struct` C++ à un seul membre, mais que le compilateur
//! distingue d'un `u32` ordinaire : impossible de passer un `SPE_EMI` là où on attend un
//! `DIF_AMB`). Le mot reste accessible tel quel par `.0`.
//!
//! Formats [DS][SOURCE GBATEK, « DS 3D Polygon Light Parameters » et « DS 3D Polygon
//! Attributes »]. Dans CRA, ces mots se trouvent dans les matériaux des modèles NSBMD
//! (`docs/re/formats/nsbmd.md`, section « Matériaux (suite) »).

/// Une couleur `BGR555` : trois nombres de 5 bits (0 à 31) dans un mot de 16 bits
/// [DS][SOURCE GBATEK] : bits 0 à 4 = rouge, 5 à 9 = vert, 10 à 14 = bleu.
///
/// Le bit 15 n'appartient pas à la couleur : dans `DIF_AMB` et `SPE_EMI`, c'est un drapeau
/// à part, que ce type ne garde pas (il est toujours à 0 ici).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bgr555(pub u16);

impl Bgr555 {
    /// Rouge, vert, bleu, de 0 à 31 chacun : la précision exacte de la DS.
    pub fn channels(self) -> [u8; 3] {
        // `[0, 5, 10].map(...)` : pour chaque décalage, on garde les 5 bits du champ.
        [0, 5, 10].map(|shift| (self.0 >> shift & 0x1F) as u8)
    }
}

/// Prend les 15 bits de couleur qui commencent au bit `shift` d'un mot de 32 bits.
fn color_at(word: u32, shift: u32) -> Bgr555 {
    Bgr555((word >> shift & 0x7FFF) as u16)
}

/// Le mot `DIF_AMB` (commande GX `0x30`) : couleurs **diffuse** et **ambiante** du matériau.
///
/// - diffuse : la couleur que prend la face quand une lumière la frappe de face ;
/// - ambiante : la part de la couleur de la lumière qui éclaire toujours, même de dos.
///
/// Disposition [DS][SOURCE GBATEK] : bits 0 à 14 diffuse, bit 15 « diffuse employée comme
/// couleur de sommet », bits 16 à 30 ambiante, bit 31 inutilisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DiffuseAmbient(pub u32);

impl DiffuseAmbient {
    /// Couleur diffuse (bits 0 à 14).
    pub fn diffuse(self) -> Bgr555 {
        color_at(self.0, 0)
    }

    /// Bit 15 : la diffuse devient aussi la **couleur de sommet** courante, comme si une
    /// commande `COLOR` l'avait donnée [DS][SOURCE GBATEK]. Sans lumière (pas de `NORMAL`),
    /// c'est donc la couleur des sommets qui suivent, tant qu'aucun `COLOR` ne la remplace.
    pub fn diffuse_is_vertex_color(self) -> bool {
        self.0 >> 15 & 1 == 1
    }

    /// Couleur ambiante (bits 16 à 30).
    pub fn ambient(self) -> Bgr555 {
        color_at(self.0, 16)
    }
}

/// Le mot `SPE_EMI` (commande GX `0x31`) : couleurs **spéculaire** et **émise** du matériau.
///
/// - spéculaire : le reflet brillant, qui dépend de l'angle entre la lumière et la vue ;
/// - émise : une couleur ajoutée sans aucune lumière (la face « brille d'elle-même »).
///
/// Disposition [DS][SOURCE GBATEK] : bits 0 à 14 spéculaire, bit 15 « table SHININESS
/// employée », bits 16 à 30 émise, bit 31 inutilisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SpecularEmission(pub u32);

impl SpecularEmission {
    /// Couleur spéculaire (bits 0 à 14).
    pub fn specular(self) -> Bgr555 {
        color_at(self.0, 0)
    }

    /// Bit 15 : la force du reflet passe par la table de 128 valeurs réglée par la commande
    /// `SHININESS` (`0x34`) ; sans ce bit, elle est employée telle quelle
    /// [DS][SOURCE GBATEK].
    pub fn shininess_table(self) -> bool {
        self.0 >> 15 & 1 == 1
    }

    /// Couleur émise (bits 16 à 30).
    pub fn emission(self) -> Bgr555 {
        color_at(self.0, 16)
    }
}

/// Les couleurs d'éclairage d'un matériau : ses deux mots, tels qu'ils sont rangés dans le
/// fichier (matériau + 0x04 et + 0x08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MaterialLight {
    pub diffuse_ambient: DiffuseAmbient,
    pub specular_emission: SpecularEmission,
}

/// La façon dont la couleur de la texture se mêle à celle du sommet (bits 4 et 5 de
/// `POLYGON_ATTR`) [DS][SOURCE GBATEK].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PolygonMode {
    /// 0 : texture × couleur du sommet (le cas courant).
    Modulation,
    /// 1 : la texture recouvre la couleur du sommet selon sa propre opacité.
    Decal,
    /// 2 : ombrage « toon » ou « surbrillance » ; lequel des deux dépend d'un bit d'un
    /// autre registre (`DISP3DCNT`, bit 1), pas du matériau.
    ToonHighlight,
    /// 3 : polygone d'ombre (sert à dessiner des ombres portées avec le tampon de pochoir).
    Shadow,
}

/// Le mot `POLYGON_ATTR` (commande GX `0x29`) : lumières, mode, faces, opacité…
///
/// Disposition [DS][SOURCE GBATEK] :
///
/// | bits | rôle |
/// |---|---|
/// | 0 à 3 | lumières 0 à 3 allumées pour ce polygone |
/// | 4, 5 | mode (`PolygonMode`) |
/// | 6 | dessiner l'envers (face arrière) |
/// | 7 | dessiner l'endroit (face avant) |
/// | 8 à 10 | inutilisés |
/// | 11 | un pixel translucide écrit sa profondeur (sinon il garde l'ancienne) |
/// | 12 | dessiner (coupé) un polygone qui traverse le plan lointain (sinon le cacher) |
/// | 13 | dessiner les polygones d'un seul point derrière `DISP_1DOT_DEPTH` |
/// | 14 | test de profondeur « égale » au lieu de « plus proche » |
/// | 15 | brouillard |
/// | 16 à 20 | opacité, 0 à 31 (0 = fil de fer, 31 = opaque) |
/// | 21 à 23 | inutilisés |
/// | 24 à 29 | numéro de polygone (0 à 63) |
/// | 30, 31 | inutilisés |
///
/// Le mot prend effet au **prochain** `BEGIN_VTXS` [DS][SOURCE GBATEK].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PolygonAttr(pub u32);

impl PolygonAttr {
    /// Un bit du mot, vrai s'il vaut 1.
    fn bit(self, n: u32) -> bool {
        self.0 >> n & 1 == 1
    }

    /// Les quatre lumières, dans l'ordre 0 à 3 : `true` = allumée pour ce polygone.
    pub fn lights(self) -> [bool; 4] {
        std::array::from_fn(|i| self.bit(i as u32))
    }

    /// Les quatre bits des lumières en un nombre de 0 à 15 (bit 0 = lumière 0).
    pub fn light_mask(self) -> u8 {
        (self.0 & 0xF) as u8
    }

    /// Le mode du polygone (bits 4 et 5).
    pub fn mode(self) -> PolygonMode {
        match self.0 >> 4 & 3 {
            0 => PolygonMode::Modulation,
            1 => PolygonMode::Decal,
            2 => PolygonMode::ToonHighlight,
            // Deux bits ne peuvent valoir que 0 à 3 : le seul cas restant est 3.
            _ => PolygonMode::Shadow,
        }
    }

    /// Bit 6 : l'envers (face arrière) est dessiné.
    pub fn draws_back(self) -> bool {
        self.bit(6)
    }

    /// Bit 7 : l'endroit (face avant) est dessiné.
    pub fn draws_front(self) -> bool {
        self.bit(7)
    }

    /// Bit 11 : un pixel translucide remplace la profondeur déjà écrite.
    pub fn translucent_writes_depth(self) -> bool {
        self.bit(11)
    }

    /// Bit 12 : un polygone qui traverse le plan lointain est dessiné (coupé), pas caché.
    pub fn draws_far_plane_crossing(self) -> bool {
        self.bit(12)
    }

    /// Bit 13 : un polygone réduit à un point est dessiné même derrière `DISP_1DOT_DEPTH`.
    pub fn draws_far_dots(self) -> bool {
        self.bit(13)
    }

    /// Bit 14 : un pixel n'est dessiné que si sa profondeur est **égale** à celle déjà
    /// écrite (au lieu de « plus proche »).
    pub fn depth_equal(self) -> bool {
        self.bit(14)
    }

    /// Bit 15 : le brouillard s'applique.
    pub fn fog(self) -> bool {
        self.bit(15)
    }

    /// Opacité de 0 à 31 (bits 16 à 20) : 31 = opaque, 1 à 30 = translucide, 0 = fil de fer.
    pub fn alpha(self) -> u8 {
        (self.0 >> 16 & 0x1F) as u8
    }

    /// Numéro de polygone de 0 à 63 (bits 24 à 29), qui sert aux contours, au brouillard
    /// translucide et aux ombres [DS][SOURCE GBATEK].
    pub fn polygon_id(self) -> u8 {
        (self.0 >> 24 & 0x3F) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgr555_channels() {
        // Rouge 1, vert 2, bleu 3 : 1 | 2 << 5 | 3 << 10.
        assert_eq!(Bgr555(1 | 2 << 5 | 3 << 10).channels(), [1, 2, 3]);
        assert_eq!(Bgr555(0x7FFF).channels(), [31, 31, 31]);
    }

    #[test]
    fn diffuse_ambient_fields() {
        // Diffuse blanche (0x7FFF) + bit 15, ambiante bleue (0x7C00), bit 31 à 1 pour
        // vérifier qu'il n'entre dans aucune couleur.
        let word = DiffuseAmbient(0x8000_0000 | 0x7C00 << 16 | 0x8000 | 0x7FFF);
        assert_eq!(word.diffuse(), Bgr555(0x7FFF));
        assert!(word.diffuse_is_vertex_color());
        assert_eq!(word.ambient(), Bgr555(0x7C00));
        assert_eq!(word.ambient().channels(), [0, 0, 31]);

        // Sans le bit 15 : la diffuse ne touche pas à la couleur des sommets.
        let word = DiffuseAmbient(0x001F << 16 | 0x03E0);
        assert!(!word.diffuse_is_vertex_color());
        assert_eq!(word.diffuse().channels(), [0, 31, 0]);
        assert_eq!(word.ambient().channels(), [31, 0, 0]);
    }

    #[test]
    fn specular_emission_fields() {
        let word = SpecularEmission(0x4210 << 16 | 0x8000 | 0x0421);
        assert_eq!(word.specular().channels(), [1, 1, 1]);
        assert!(word.shininess_table());
        assert_eq!(word.emission().channels(), [16, 16, 16]);
        assert!(!SpecularEmission(0x7FFF).shininess_table());
    }

    #[test]
    fn polygon_attr_fields() {
        // Lumières 0 et 2, mode toon, deux faces, brouillard, opacité 20, numéro 63.
        let word = PolygonAttr(0b0101 | 2 << 4 | 1 << 6 | 1 << 7 | 1 << 15 | 20 << 16 | 63 << 24);
        assert_eq!(word.lights(), [true, false, true, false]);
        assert_eq!(word.light_mask(), 0b0101);
        assert_eq!(word.mode(), PolygonMode::ToonHighlight);
        assert!(word.draws_back() && word.draws_front());
        assert!(word.fog());
        assert!(!word.translucent_writes_depth());
        assert!(!word.draws_far_plane_crossing() && !word.draws_far_dots());
        assert!(!word.depth_equal());
        assert_eq!(word.alpha(), 20);
        assert_eq!(word.polygon_id(), 63);
    }

    #[test]
    fn polygon_attr_other_bits() {
        // Chaque drapeau isolé ne répond qu'à son bit.
        assert!(PolygonAttr(1 << 11).translucent_writes_depth());
        assert!(PolygonAttr(1 << 12).draws_far_plane_crossing());
        assert!(PolygonAttr(1 << 13).draws_far_dots());
        assert!(PolygonAttr(1 << 14).depth_equal());
        assert_eq!(PolygonAttr(1 << 4).mode(), PolygonMode::Decal);
        assert_eq!(PolygonAttr(3 << 4).mode(), PolygonMode::Shadow);
        assert_eq!(PolygonAttr(0).mode(), PolygonMode::Modulation);
        // Les bits inutilisés (8 à 10, 21 à 23, 30, 31) ne changent aucun champ.
        let noise = PolygonAttr(0b111 << 8 | 0b111 << 21 | 0b11 << 30);
        assert_eq!(noise.alpha(), 0);
        assert_eq!(noise.polygon_id(), 0);
        assert_eq!(noise.light_mask(), 0);
        assert!(!noise.translucent_writes_depth() && !noise.draws_front());
    }
}
