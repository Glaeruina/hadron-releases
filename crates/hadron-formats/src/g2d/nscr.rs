//! NSCR : la carte d'un fond 2D (« quel carreau poser à chaque case »).
//!
//! Bloc `SCRN` : une entrée par case de 8 × 8 pixels. Pour un fond « texte » (le cas
//! courant), l'entrée fait 16 bits : numéro de tuile, retournements, numéro de palette.

use binrw::binread;

use super::{ColorDepth, Container, slice_at};
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `SCRN` (après ses 8 octets d'en-tête) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct ScrnHead {
    /// Largeur en pixels.
    width: u16,
    /// Hauteur en pixels.
    height: u16,
    /// 0 = 16 palettes de 16 couleurs, 1 = une palette de 256, 2 = 16 palettes de 256
    /// (palettes étendues) [DS][COMMUNAUTÉ, `NNSG2dScreenColorMode`].
    color_mode: u16,
    /// 0 = texte, 1 = affine, 2 = affine étendu.
    format: u16,
    /// Octets d'entrées (elles suivent).
    data_size: u32,
}

/// Les trois sortes de fonds 2D [DS][SOURCE GBATEK, « BG Map »].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScreenFormat {
    /// Fond « texte » : entrées de 16 bits, rangées par blocs de 32 × 32 cases.
    Text,
    /// Fond affine (tourné, agrandi) : entrées de 8 bits (le numéro de tuile seul), d'un
    /// seul tenant.
    Affine,
    /// Fond affine étendu : entrées de 16 bits comme le texte, d'un seul tenant.
    AffineExt,
}

/// Une case de la carte [DS][SOURCE GBATEK, « BG Map », mode texte] :
/// bits 0–9 tuile, bit 10 retournement horizontal, bit 11 vertical, bits 12–15 palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenEntry {
    /// Numéro de la tuile (0 à 1 023).
    pub tile: u16,
    /// Miroir gauche-droite.
    pub hflip: bool,
    /// Miroir haut-bas.
    pub vflip: bool,
    /// Numéro de palette (0 à 15).
    pub palette: u8,
}

impl ScreenEntry {
    /// Découpe un mot de 16 bits.
    pub fn from_word(word: u16) -> ScreenEntry {
        ScreenEntry {
            tile: word & 0x3FF,
            hflip: word & 0x400 != 0,
            vflip: word & 0x800 != 0,
            palette: (word >> 12) as u8,
        }
    }
}

/// Une carte de fond décodée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Version du fichier.
    pub version: u16,
    /// Largeur en pixels.
    pub width: u16,
    /// Hauteur en pixels.
    pub height: u16,
    /// 16 ou 256 couleurs.
    pub depth: ColorDepth,
    /// Palettes étendues (mode 2) : en 256 couleurs, le numéro de palette de chaque case
    /// compte (sinon il est ignoré [DS][SOURCE GBATEK]).
    pub extended_palettes: bool,
    /// Texte, affine, affine étendu.
    pub format: ScreenFormat,
    /// Les entrées dans l'ordre du fichier (celles d'un fond affine, de 8 bits, élargies).
    pub entries: Vec<u16>,
    /// Signatures des blocs, à l'endroit.
    pub blocks: Vec<String>,
}

impl Screen {
    /// Largeur en cases.
    pub fn columns(&self) -> usize {
        usize::from(self.width) / 8
    }

    /// Hauteur en cases.
    pub fn rows(&self) -> usize {
        usize::from(self.height) / 8
    }

    /// La case (`column`, `row`), ou `None` si le fichier n'en a pas autant.
    ///
    /// Fond texte : la mémoire de la DS range la carte par **blocs de 32 × 32 cases** (un
    /// bloc = 256 × 256 pixels) ; un fond de 512 de large = bloc de gauche puis bloc de
    /// droite [DS][SOURCE GBATEK, « BG Map »]. Les fichiers de CRA rangent leurs entrées dans
    /// ce même ordre [CRA][CONFIRMÉ, `BG_stage018` : la rangée 1 du bloc de gauche suit sa
    /// rangée 0 dans le fichier, et les tuiles s'enchaînent ainsi sans saut]. Fonds affines :
    /// d'un seul tenant, ligne par ligne [DS][SOURCE GBATEK].
    pub fn entry(&self, column: usize, row: usize) -> Option<ScreenEntry> {
        let (columns, rows) = (self.columns(), self.rows());
        if column >= columns || row >= rows {
            return None;
        }
        let index = match self.format {
            ScreenFormat::Text => {
                // Taille d'un bloc : 32 × 32, ou moins si la carte entière est plus petite.
                let (block_w, block_h) = (columns.min(32), rows.min(32));
                let blocks_across = columns.div_ceil(block_w);
                let block = (row / block_h) * blocks_across + column / block_w;
                block * block_w * block_h + (row % block_h) * block_w + column % block_w
            }
            ScreenFormat::Affine | ScreenFormat::AffineExt => row * columns + column,
        };
        let word = *self.entries.get(index)?;
        Some(match self.format {
            ScreenFormat::Affine => ScreenEntry {
                tile: word,
                hflip: false,
                vflip: false,
                palette: 0,
            },
            _ => ScreenEntry::from_word(word),
        })
    }
}

/// Lit un fichier NSCR (déjà décompressé).
pub fn read_screen(bytes: &[u8]) -> Result<Screen, FormatError> {
    let container = Container::read(bytes, b"NSCR")?;
    let block = container.require(b"SCRN", "SCRN")?;
    let head: ScrnHead = read_at(block, 0)?;
    let (depth, extended_palettes) = match head.color_mode {
        0 => (ColorDepth::Bpp4, false),
        1 => (ColorDepth::Bpp8, false),
        2 => (ColorDepth::Bpp8, true),
        value => {
            return Err(FormatError::UnknownValue {
                field: "NSCR : couleurs",
                value: value.into(),
            });
        }
    };
    let format = match head.format {
        0 => ScreenFormat::Text,
        1 => ScreenFormat::Affine,
        2 => ScreenFormat::AffineExt,
        value => {
            return Err(FormatError::UnknownValue {
                field: "NSCR : sorte de fond",
                value: value.into(),
            });
        }
    };
    let data = slice_at(block, 12, head.data_size as usize, "NSCR : entrées")?;
    let entries = match format {
        // Une entrée = un octet.
        ScreenFormat::Affine => data.iter().map(|&b| u16::from(b)).collect(),
        _ => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| u16::from_le_bytes(p))
            .collect(),
    };
    Ok(Screen {
        version: container.version,
        width: head.width,
        height: head.height,
        depth,
        extended_palettes,
        format,
        entries,
        blocks: container.names(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{build_file, le};
    use super::*;

    /// Un NSCR texte de `width × height` pixels dont l'entrée n° i vaut i.
    pub(crate) fn nscr(width: u16, height: u16) -> Vec<u8> {
        let count = usize::from(width / 8) * usize::from(height / 8);
        let mut block = le(&[
            (width.into(), 2),
            (height.into(), 2),
            (0, 2),
            (0, 2),
            ((count * 2) as u32, 4),
        ]);
        block.extend((0..count as u16).flat_map(|i| i.to_le_bytes()));
        build_file(b"NSCR", &[(b"SCRN", block)])
    }

    #[test]
    fn entry_bits_follow_gbatek() {
        let entry = ScreenEntry::from_word(0b1010_1100_0000_0011);
        assert_eq!(entry.tile, 3);
        assert!(entry.hflip && entry.vflip);
        assert_eq!(entry.palette, 0b1010);
    }

    #[test]
    fn small_screen_is_row_by_row() {
        let screen = read_screen(&nscr(256, 192)).unwrap();
        assert_eq!((screen.columns(), screen.rows()), (32, 24));
        assert_eq!(screen.entry(0, 1).unwrap().tile, 32);
        assert_eq!(screen.entry(31, 23).unwrap().tile, 32 * 24 - 1);
        assert_eq!(screen.entry(32, 0), None);
    }

    #[test]
    fn wide_screen_is_two_blocks_side_by_side() {
        // 512 × 256 : bloc de gauche (entrées 0 à 1 023), puis bloc de droite.
        let screen = read_screen(&nscr(512, 256)).unwrap();
        assert_eq!(screen.entry(31, 0).unwrap().tile, 31);
        assert_eq!(screen.entry(0, 1).unwrap().tile, 32);
        // Case 32 de la rangée 0 : 1ʳᵉ case du bloc de droite = entrée n° 1 024 (sa valeur
        // 1 024 = 0x400 se lit « tuile 0, miroir horizontal », peu importe ici).
        assert_eq!(screen.entry(32, 0).unwrap(), ScreenEntry::from_word(1024));
    }
}
