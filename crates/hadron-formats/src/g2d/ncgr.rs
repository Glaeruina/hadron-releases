//! NCGR : les tuiles 2D (« les carreaux de la mosaïque »).
//!
//! Bloc `CHAR` : des pixels de 4 ou 8 bits, qui sont des **numéros de couleur** dans une
//! palette (NCLR). Le plus souvent rangés en tuiles de 8 × 8 pixels l'une après l'autre ;
//! parfois en image d'un seul tenant (« bitmap »). Bloc facultatif `CPOS` : la place de ces
//! tuiles dans une image plus grande d'où elles ont été découpées.

use binrw::binread;

use super::{ColorDepth, Container, slice_at};
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `CHAR` (après ses 8 octets d'en-tête) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct CharHead {
    /// Hauteur en tuiles ; `0xFFFF` = inconnue (tuiles de sprites, découpées par les cellules).
    height: u16,
    /// Largeur en tuiles ; `0xFFFF` = inconnue.
    width: u16,
    /// `GXTexFmt` : 3 = 4 bits par pixel, 4 = 8 bits.
    depth: u32,
    /// Mode de mappage des sprites, aux bits du registre `DISPCNT`.
    mapping: u32,
    /// Octet faible : 0 = tuiles, 1 = bitmap [DS][COMMUNAUTÉ] ; le reste est gardé brut.
    format: u32,
    /// Octets de pixels.
    data_size: u32,
    /// Début des pixels, compté depuis le contenu du bloc (24 en pratique).
    data_offset: u32,
}

/// Le bloc `CPOS` : 8 octets, quatre `u16` en tuiles [DS][COMMUNAUTÉ] ; vu sur les 323
/// fichiers qui en ont, par exemple `0, 0, 64, 12` pour `BG_stage018` (= ses dimensions).
#[binread]
#[br(little)]
struct CposHead {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
}

/// Comment les pixels sont rangés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CharFormat {
    /// Tuiles de 8 × 8 pixels, l'une après l'autre (chaque tuile ligne par ligne).
    Tiled,
    /// Une seule image, ligne par ligne, de `width × 8` pixels de large.
    Bitmap,
}

/// Mappage des tuiles des sprites dans la mémoire vidéo [DS][SOURCE GBATEK, `DISPCNT`].
///
/// Le fichier range les bits du registre `DISPCNT` : bit 4 = 1D, bits 20–21 = écart entre
/// deux numéros de tuile en 1D (32, 64, 128 ou 256 octets). Que le fichier range ces bits
/// est [DS][COMMUNAUTÉ] (valeurs `GX_OBJVRAMMODE_CHAR_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ObjMapping {
    /// 2D : la mémoire est une image de 32 tuiles (de 32 octets) de large ; un sprite de
    /// plusieurs lignes de tuiles saute de 32 tuiles à chaque ligne.
    TwoD,
    /// 1D : les tuiles d'un sprite se suivent ; le numéro de tuile compte des pas de
    /// `boundary` octets.
    OneD { boundary: u32 },
}

impl ObjMapping {
    /// Lit le mot du fichier.
    pub fn from_word(word: u32) -> ObjMapping {
        if word & 0x10 == 0 {
            ObjMapping::TwoD
        } else {
            ObjMapping::OneD {
                boundary: 32 << ((word >> 20) & 3),
            }
        }
    }
}

/// La place des tuiles dans l'image d'origine (bloc `CPOS`), en tuiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharPosition {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// Des tuiles décodées (les pixels restent bruts : des numéros de couleur).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tiles {
    /// Version du fichier.
    pub version: u16,
    /// 4 ou 8 bits par pixel.
    pub depth: ColorDepth,
    /// Largeur en tuiles, si le fichier la donne.
    pub width: Option<u16>,
    /// Hauteur en tuiles, si le fichier la donne.
    pub height: Option<u16>,
    /// Mot de mappage brut (bits de `DISPCNT`) ; voir `obj_mapping`.
    pub mapping_word: u32,
    /// Tuiles ou bitmap.
    pub format: CharFormat,
    /// Mot de format brut (pour les bits au-delà de l'octet faible, de rôle [INCONNU]).
    pub format_word: u32,
    /// Les pixels, tels qu'écrits (deux pixels par octet en 4 bits : pixel de gauche dans
    /// les 4 bits faibles [DS][SOURCE GBATEK]).
    pub data: Vec<u8>,
    /// Bloc `CPOS`, s'il existe.
    pub position: Option<CharPosition>,
    /// Signatures des blocs, à l'endroit.
    pub blocks: Vec<String>,
}

impl Tiles {
    /// Le mappage des sprites lu dans le mot du fichier.
    pub fn obj_mapping(&self) -> ObjMapping {
        ObjMapping::from_word(self.mapping_word)
    }

    /// Nombre de tuiles entières dans les pixels.
    pub fn tile_count(&self) -> usize {
        self.data.len() / self.depth.tile_bytes()
    }

    /// Le numéro de couleur du pixel (`x`, `y`) d'une tuile qui commence à l'octet `start`.
    ///
    /// `x` et `y` vont de 0 à 7. Une tuile = 8 lignes de 8 pixels, chaque ligne de 4 octets
    /// (4 bits) ou de 8 octets (8 bits) [DS][SOURCE GBATEK]. `None` hors des pixels.
    pub fn index_at(&self, start: usize, x: usize, y: usize) -> Option<u8> {
        pixel(&self.data, self.depth, start, x, y)
    }

    /// Le numéro de couleur du pixel (`x`, `y`) d'un fichier bitmap (`x` sur toute la largeur).
    pub fn bitmap_index(&self, x: usize, y: usize) -> Option<u8> {
        let row_pixels = usize::from(self.width?) * 8;
        let pixel = y * row_pixels + x;
        match self.depth {
            ColorDepth::Bpp4 => {
                let byte = *self.data.get(pixel / 2)?;
                Some(if pixel.is_multiple_of(2) {
                    byte & 0x0F
                } else {
                    byte >> 4
                })
            }
            ColorDepth::Bpp8 => self.data.get(pixel).copied(),
        }
    }
}

/// Le numéro de couleur du pixel (`x`, `y`) d'une tuile de profondeur `depth` qui commence à
/// l'octet `start` de `data`. La profondeur est donnée à part : un sprite dit lui-même s'il
/// est en 16 ou 256 couleurs.
pub(crate) fn pixel(
    data: &[u8],
    depth: ColorDepth,
    start: usize,
    x: usize,
    y: usize,
) -> Option<u8> {
    match depth {
        ColorDepth::Bpp4 => {
            let byte = *data.get(start + y * 4 + x / 2)?;
            // Pixel pair = 4 bits faibles, pixel impair = 4 bits forts.
            Some(if x.is_multiple_of(2) {
                byte & 0x0F
            } else {
                byte >> 4
            })
        }
        ColorDepth::Bpp8 => data.get(start + y * 8 + x).copied(),
    }
}

/// `0xFFFF` = dimension inconnue.
fn dimension(value: u16) -> Option<u16> {
    (value != 0xFFFF).then_some(value)
}

/// Lit un fichier NCGR (déjà décompressé).
pub fn read_tiles(bytes: &[u8]) -> Result<Tiles, FormatError> {
    let container = Container::read(bytes, b"NCGR")?;
    let block = container.require(b"CHAR", "CHAR")?;
    let head: CharHead = read_at(block, 0)?;
    let depth = ColorDepth::from_tex_format("NCGR : profondeur", head.depth)?;
    let format = match head.format & 0xFF {
        0 => CharFormat::Tiled,
        1 => CharFormat::Bitmap,
        value => {
            return Err(FormatError::UnknownValue {
                field: "NCGR : format",
                value,
            });
        }
    };
    let data = slice_at(
        block,
        head.data_offset as usize,
        head.data_size as usize,
        "NCGR : pixels",
    )?
    .to_vec();
    let position = match container.block(b"CPOS") {
        Some(cpos) => {
            let p: CposHead = read_at(cpos, 0)?;
            Some(CharPosition {
                x: p.x,
                y: p.y,
                width: p.width,
                height: p.height,
            })
        }
        None => None,
    };
    Ok(Tiles {
        version: container.version,
        depth,
        width: dimension(head.width),
        height: dimension(head.height),
        mapping_word: head.mapping,
        format,
        format_word: head.format,
        data,
        position,
        blocks: container.names(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{build_file, le};
    use super::*;

    /// Un NCGR de deux tuiles 4 bits, 2 × 1 tuiles, mappage `mapping`.
    pub(crate) fn ncgr(mapping: u32) -> Vec<u8> {
        let mut block = le(&[
            (1, 2),
            (2, 2),
            (3, 4),
            (mapping, 4),
            (0, 4),
            (64, 4),
            (24, 4),
        ]);
        // Tuile 0 : chaque octet `0x21` → pixels 1, 2, 1, 2… ; tuile 1 : tout à 0xF.
        block.extend([0x21u8; 32]);
        block.extend([0xFFu8; 32]);
        build_file(b"NCGR", &[(b"CHAR", block)])
    }

    #[test]
    fn reads_tiles_and_nibbles() {
        let tiles = read_tiles(&ncgr(0)).unwrap();
        assert_eq!((tiles.width, tiles.height), (Some(2), Some(1)));
        assert_eq!(tiles.tile_count(), 2);
        assert_eq!(tiles.format, CharFormat::Tiled);
        // Pixel de gauche = 4 bits faibles.
        assert_eq!(tiles.index_at(0, 0, 0), Some(1));
        assert_eq!(tiles.index_at(0, 1, 0), Some(2));
        assert_eq!(tiles.index_at(32, 7, 7), Some(15));
        assert_eq!(tiles.index_at(64, 0, 0), None);
    }

    #[test]
    fn mapping_word_follows_dispcnt() {
        assert_eq!(ObjMapping::from_word(0), ObjMapping::TwoD);
        assert_eq!(
            ObjMapping::from_word(0x10),
            ObjMapping::OneD { boundary: 32 }
        );
        assert_eq!(
            ObjMapping::from_word(0x10_0010),
            ObjMapping::OneD { boundary: 64 }
        );
        assert_eq!(
            ObjMapping::from_word(0x30_0010),
            ObjMapping::OneD { boundary: 256 }
        );
    }

    #[test]
    fn bitmap_reads_rows_across_the_width() {
        let mut tiles = read_tiles(&ncgr(0)).unwrap();
        tiles.format = CharFormat::Bitmap;
        // Largeur 2 tuiles = 16 pixels par ligne = 8 octets par ligne.
        assert_eq!(tiles.bitmap_index(1, 0), Some(2));
        // Ligne 4 → octet 32 : les octets `0xFF` de la seconde moitié.
        assert_eq!(tiles.bitmap_index(0, 4), Some(15));
        // Ligne 8 → octet 64 : au-delà des pixels.
        assert_eq!(tiles.bitmap_index(0, 8), None);
    }
}
