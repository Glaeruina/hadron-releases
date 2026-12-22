//! Modèles NitroSystem `BMD0` (fichiers `.nsbmd`) [DS][COMMUNAUTÉ GBATEK, apicula].
//!
//! Pour l'instant, on ne lit que la **liste** des textures et des palettes rangées dans
//! le bloc `TEX0` du modèle (Phase 3, sous-étape 1). Les pixels viendront ensuite.
//!
//! Un NSBMD n'est pas une suite de champs lus dans l'ordre, comme nos fiches `perform` :
//! c'est un **sommaire** d'adresses (« le bloc TEX0 est à l'octet 32 568 »). On lit donc
//! chaque morceau avec `binrw`, mais c'est nous qui sautons d'une adresse à l'autre.
//! Lecture seule : nous n'aurons pas à réécrire de modèles.
//!
//! Description et preuves : `docs/re/formats/nsbmd.md`.

use std::collections::HashMap;

use binrw::binread;

use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::{FormatError, text};

mod model;
mod pose;

pub use model::{Bone, Material, Model, Piece, RenderCommand, Rotation, fx_to_f32, read_models};
pub(crate) use model::{from_ds_order, pivot_matrix};
pub use pose::{Affine, DrawCall, Skeleton};

/// Le format d'une texture : la façon dont ses pixels sont rangés [DS][SOURCE GBATEK].
///
/// La DS en connaît 7. CRA n'en emploie que 3 (`A3I5`, `Palette16`, `Palette256`) :
/// les 4 autres ne sont reconnus que pour être nommés, pas décodés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureFormat {
    /// 1 octet par pixel : 5 bits de numéro de couleur, 3 bits de transparence.
    A3I5,
    /// 2 bits par pixel : 4 couleurs.
    Palette4,
    /// 4 bits par pixel : 16 couleurs.
    Palette16,
    /// 8 bits par pixel : 256 couleurs.
    Palette256,
    /// Blocs de 4×4 pixels compressés.
    Compressed4x4,
    /// 1 octet par pixel : 3 bits de numéro de couleur, 5 bits de transparence.
    A5I3,
    /// 16 bits par pixel : la couleur elle-même, sans palette.
    Direct,
}

impl TextureFormat {
    /// Le format désigné par le numéro 1 à 7 du mot de paramètres ; 0 = « pas de texture ».
    fn from_number(number: u32) -> Option<TextureFormat> {
        match number {
            1 => Some(TextureFormat::A3I5),
            2 => Some(TextureFormat::Palette4),
            3 => Some(TextureFormat::Palette16),
            4 => Some(TextureFormat::Palette256),
            5 => Some(TextureFormat::Compressed4x4),
            6 => Some(TextureFormat::A5I3),
            7 => Some(TextureFormat::Direct),
            _ => None,
        }
    }

    /// Nombre de bits occupés par un pixel dans les données de texture.
    pub fn bits_per_pixel(self) -> u32 {
        match self {
            TextureFormat::Palette4 | TextureFormat::Compressed4x4 => 2,
            TextureFormat::Palette16 => 4,
            TextureFormat::A3I5 | TextureFormat::Palette256 | TextureFormat::A5I3 => 8,
            TextureFormat::Direct => 16,
        }
    }
}

/// Une texture du modèle, telle que la décrit la liste du bloc `TEX0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureInfo {
    /// Nom de la texture (16 octets au plus) : `tex_kataL`…
    pub name: String,
    pub format: TextureFormat,
    pub width: u32,
    pub height: u32,
    /// Largeur et hauteur **utiles** de l'image (second mot de l'entrée, bits 0–10 et 11–21).
    /// Égales à `width` et `height` sauf pour une texture (`Lgu_sniper` : 30 utiles sur 32)
    /// [CRA][relevé du 2026-11-14 sur les 1 886 textures]. La DS, elle, échantillonne la
    /// texture de `width` texels : les coordonnées se divisent par `width`, pas par celle-ci.
    pub used_width: u32,
    pub used_height: u32,
    /// Vrai si le numéro de couleur 0 veut dire « transparent » (bit 29).
    pub color0_transparent: bool,
    /// Début des pixels, compté depuis le début des données de texture du bloc.
    pub data_offset: usize,
    /// Numéro de sa palette dans `TextureSet::palettes`, trouvé par les matériaux du
    /// modèle (bloc `MDL0`). `None` si aucun matériau ne relie la texture à une palette.
    pub palette: Option<usize>,
    /// Numéros des matériaux qui emploient cette texture (dans `Model::materials`).
    pub materials: Vec<u8>,
}

impl TextureInfo {
    /// Un nom de fichier sûr : tout caractère autre qu'une lettre ou un chiffre ASCII, `_`
    /// ou `-` devient `_`. Certains noms du jeu contiennent un point, une espace, une
    /// tabulation ou des octets non ASCII (`KOSI.`, `DIO09_2Boar` + 2 octets…), interdits ou
    /// gênants dans un nom de fichier. C'est aussi la règle d'apicula [CONFIRMÉ, relevé du
    /// 2026-11-14 sur les 8 textures concernées].
    pub fn file_name(&self) -> String {
        self.name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    /// Taille des pixels, en octets : largeur × hauteur × bits par pixel / 8.
    pub fn data_len(&self) -> usize {
        (self.width * self.height * self.format.bits_per_pixel() / 8) as usize
    }
}

/// Une palette du modèle : un nom et l'endroit où commencent ses couleurs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteInfo {
    pub name: String,
    /// Début des couleurs, compté depuis le début des données de palette du bloc.
    pub data_offset: usize,
}

/// Le contenu du bloc `TEX0` : les deux listes, et où se trouvent les données.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextureSet {
    pub textures: Vec<TextureInfo>,
    pub palettes: Vec<PaletteInfo>,
    /// Zone des pixels dans le fichier : (début, taille), en octets.
    pub texture_data: (usize, usize),
    /// Zone des couleurs de palette dans le fichier : (début, taille), en octets.
    pub palette_data: (usize, usize),
}

impl TextureSet {
    /// Les octets des couleurs d'une palette, **empruntés** au fichier `file`.
    ///
    /// La liste ne donne pas la longueur d'une palette, seulement son début : on rend tout,
    /// de ce début jusqu'à la fin de la zone des couleurs. La texture prendra ce qu'il lui
    /// faut (256, 32 ou 16 couleurs selon son format). Rend `None` si la zone sort du fichier.
    ///
    /// `'a` dit au compilateur : « le résultat vit aussi longtemps que `file` », pas que
    /// `self`. Avec deux références en entrée, il ne peut pas le deviner tout seul.
    pub fn palette_bytes<'a>(&self, file: &'a [u8], palette: &PaletteInfo) -> Option<&'a [u8]> {
        let (start, len) = self.palette_data;
        file.get(start + palette.data_offset..start + len)
    }

    /// Les octets des pixels d'une texture, empruntés au fichier `file` (même idée).
    pub fn texture_bytes<'a>(&self, file: &'a [u8], texture: &TextureInfo) -> Option<&'a [u8]> {
        let start = self.texture_data.0 + texture.data_offset;
        file.get(start..start + texture.data_len())
    }
}

/// Lit la liste des textures et des palettes d'un modèle NSBMD (déjà décompressé).
///
/// Un modèle sans bloc `TEX0` (sans texture) donne une liste vide.
pub fn read_textures(bytes: &[u8]) -> Result<TextureSet, FormatError> {
    let header = read_header(bytes, b"BMD0")?;
    let Some(tex0) = find_block(bytes, &header, b"TEX0") else {
        return Ok(TextureSet::default());
    };
    let block: Tex0Header = read_at(bytes, tex0)?;

    // Les adresses du bloc sont comptées depuis son début : on ajoute `tex0`.
    let textures: Dict<TextureEntry> = read_at(bytes, tex0 + block.texture_dict as usize)?;
    let palettes: Dict<PaletteEntry> = read_at(bytes, tex0 + block.palette_dict as usize)?;

    let mut set = TextureSet {
        textures: textures
            .entries
            .iter()
            .zip(&textures.names)
            .map(|(entry, name)| entry.to_info(text(name)))
            .collect::<Result<_, _>>()?,
        palettes: palettes
            .entries
            .iter()
            .zip(&palettes.names)
            .map(|(entry, name)| PaletteInfo {
                name: text(name),
                data_offset: usize::from(entry.offset_div8) * 8,
            })
            .collect(),
        texture_data: (
            tex0 + block.texture_data as usize,
            usize::from(block.texture_data_size_div8) * 8,
        ),
        palette_data: (
            tex0 + block.palette_data as usize,
            block.palette_data_size_div8 as usize * 8,
        ),
    };
    if let Some(mdl0) = find_block(bytes, &header, b"MDL0") {
        link_palettes(bytes, mdl0, &mut set)?;
    }
    Ok(set)
}

/// Remplit `TextureInfo::palette` en lisant les **matériaux** du bloc `MDL0`.
///
/// Image : un matériau est une fiche « peinture » du modèle. Deux listes disent quelles
/// fiches utilisent chaque texture, et quelles fiches utilisent chaque palette. Une texture
/// et une palette qui partagent une fiche vont ensemble.
///
/// En vrai [DS][COMMUNAUTÉ apicula], relevé le 2026-11-14 sur nos modèles :
/// - `MDL0` + 8 : liste nommée des modèles, entrée = adresse du modèle (depuis `MDL0`) ;
/// - modèle + 8 : adresse de la section des matériaux (depuis le modèle) ;
/// - section + 0 et + 2 : adresses des listes « textures → matériaux » et
///   « palettes → matériaux » ; chaque entrée donne où lire ses numéros de matériaux
///   (un octet chacun) et combien il y en a.
///
/// Chaque texture des 1 883 n'a qu'une palette [CRA][relevé du 2026-11-14] ; si une
/// texture en avait plusieurs, on garderait la première.
fn link_palettes(bytes: &[u8], mdl0: usize, set: &mut TextureSet) -> Result<(), FormatError> {
    let models: Dict<OffsetEntry> = read_at(bytes, mdl0 + 8)?;
    for model in &models.entries {
        let model_start = mdl0 + model.offset as usize;
        let header: model::ModelHeader = read_at(bytes, model_start)?;
        let section = model_start + header.materials as usize;
        let links: MaterialLinks = read_at(bytes, section)?;
        let texture_links: Dict<MaterialLink> =
            read_at(bytes, section + usize::from(links.texture_links))?;
        let palette_links: Dict<MaterialLink> =
            read_at(bytes, section + usize::from(links.palette_links))?;

        // Pour chaque numéro de matériau : le nom de sa palette.
        let mut palette_of_material = HashMap::new();
        for (link, name) in palette_links.entries.iter().zip(&palette_links.names) {
            for &material in link.materials(bytes, section)? {
                palette_of_material.insert(material, text(name));
            }
        }

        // Pour chaque texture : ses matériaux, et la palette du premier qui en a une.
        for (link, name) in texture_links.entries.iter().zip(&texture_links.names) {
            let texture_name = text(name);
            let materials = link.materials(bytes, section)?;
            let Some(texture) = set.textures.iter_mut().find(|t| t.name == texture_name) else {
                continue;
            };
            texture.materials = materials.to_vec();
            let palette_name = materials
                .iter()
                .find_map(|material| palette_of_material.get(material));
            if let Some(palette_name) = palette_name {
                texture.palette = set.palettes.iter().position(|p| &p.name == palette_name);
            }
        }
    }
    Ok(())
}

/// L'en-tête du bloc `TEX0` (0x3C octets) : où sont les listes et les données.
///
/// Les tailles « `_div8` » sont stockées divisées par 8. Les zones du format 4×4 compressé
/// (0x1C à 0x2B) sont sautées : aucun modèle de CRA ne s'en sert.
#[binread]
#[br(little, magic = b"TEX0")]
struct Tex0Header {
    #[br(temp)]
    _block_size: u32,
    /// 0x0C (après 4 octets inutilisés) : taille des pixels, divisée par 8.
    #[br(pad_before = 4)]
    texture_data_size_div8: u16,
    /// 0x0E : adresse de la liste des textures.
    texture_dict: u16,
    /// 0x14 : adresse des pixels.
    #[br(pad_before = 4)]
    texture_data: u32,
    /// 0x30 : taille des couleurs de palette, divisée par 8.
    #[br(pad_before = 0x30 - 0x18)]
    palette_data_size_div8: u32,
    /// 0x34 : adresse de la liste des palettes.
    palette_dict: u32,
    /// 0x38 : adresse des couleurs.
    palette_data: u32,
}

/// Le début de la section des matériaux : les adresses des deux listes de liens.
#[binread]
#[br(little)]
struct MaterialLinks {
    texture_links: u16,
    palette_links: u16,
}

/// Une entrée d'une liste de liens (4 octets) : où sont les numéros de matériaux.
#[binread]
#[br(little)]
struct MaterialLink {
    /// Adresse des numéros, depuis le début de la section des matériaux.
    offset: u16,
    count: u8,
    /// Toujours 0 dans les 3 765 listes relevées ; rôle [INCONNU].
    _flag: u8,
}

impl MaterialLink {
    /// Les numéros de matériaux (un octet chacun), empruntés au fichier.
    fn materials<'a>(&self, bytes: &'a [u8], section: usize) -> Result<&'a [u8], FormatError> {
        let start = section + usize::from(self.offset);
        bytes
            .get(start..start + usize::from(self.count))
            .ok_or(FormatError::OutOfBounds("numéros de matériaux"))
    }
}

/// Une entrée de la liste des textures (8 octets).
#[binread]
#[br(little)]
#[derive(Debug, Clone, Copy)]
struct TextureEntry {
    /// Le mot de paramètres de la texture, tel que le matériel 3D le reçoit
    /// (`TEXIMAGE_PARAM`) [DS][SOURCE GBATEK] :
    /// - bits 0 à 15 : début des pixels, divisé par 8 ;
    /// - bits 20 à 22 : largeur = 8 × 2ⁿ ; bits 23 à 25 : hauteur = 8 × 2ⁿ ;
    /// - bits 26 à 28 : format (1 à 7) ; bit 29 : couleur 0 transparente.
    params: u32,
    /// Second mot : bits 0–10 = largeur utile, bits 11–21 = hauteur utile ; bit 31 à 1 sauf
    /// quand la largeur utile diffère (rôle exact [INCONNU]).
    extra: u32,
}

impl TextureEntry {
    /// Découpe le mot de paramètres en champs lisibles.
    fn to_info(self, name: String) -> Result<TextureInfo, FormatError> {
        let p = self.params;
        let number = (p >> 26) & 0b111;
        let format =
            TextureFormat::from_number(number).ok_or(FormatError::UnknownTextureFormat {
                texture: name.clone(),
                number,
            })?;
        Ok(TextureInfo {
            name,
            format,
            width: 8 << ((p >> 20) & 0b111),
            used_width: self.extra & 0x7FF,
            used_height: (self.extra >> 11) & 0x7FF,
            height: 8 << ((p >> 23) & 0b111),
            color0_transparent: (p >> 29) & 1 == 1,
            data_offset: (p & 0xFFFF) as usize * 8,
            palette: None,         // rempli ensuite par `link_palettes`
            materials: Vec::new(), // idem
        })
    }
}

/// Une entrée de la liste des palettes (4 octets).
#[binread]
#[br(little)]
#[derive(Debug, Clone, Copy)]
struct PaletteEntry {
    /// Début des couleurs, divisé par 8.
    offset_div8: u16,
    /// 0 dans 1 977 cas sur 1 978 (6 une fois) ; rôle [INCONNU].
    _flags: u16,
}
