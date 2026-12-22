//! Les formats **2D** de la NitroSystem : ce qu'affichent les deux moteurs 2D de la DS.
//!
//! Image simple : une mosaïque. Les **tuiles** (NCGR) sont les carreaux de 8 × 8 pixels,
//! peints avec des numéros de couleur ; la **palette** (NCLR) dit quelle couleur porte chaque
//! numéro ; la **carte de fond** (NSCR) dit quel carreau poser à chaque case de l'écran ;
//! une **cellule** (NCER) est un sprite fait de quelques morceaux (« OBJ ») collés ensemble ;
//! une **animation de cellules** (NANR) dit quelle cellule montrer, et combien d'images ;
//! une **multicellule** (NMCR) pose plusieurs animations de cellules ensemble, et son
//! animation (NMAR, même forme qu'un NANR) dit quelle multicellule montrer.
//!
//! Tous partagent le même conteneur (en-tête de 16 octets, puis des blocs les uns après les
//! autres) [DS][COMMUNAUTÉ Tinke, notes de formats Nitro]. Description complète et statuts :
//! `docs/re/formats/nitro-2d.md`.
//!
//! Les parties fixes sont décrites avec `binrw` (ADR-0006) ; le parcours des blocs et le
//! dessin sont écrits à la main.

mod nanr;
mod ncer;
mod ncgr;
mod nclr;
mod nftr;
mod nmcr;
mod nscr;
mod render;

pub use nanr::{
    AnimationBank, ElementKind, Frame, FrameElement, PlayMode, Sequence, Srt, read_animation_bank,
    read_multi_cell_animation_bank,
};
pub use ncer::{Cell, CellBank, CellBounds, CellMapping, Obj, ObjMode, read_cell_bank};
pub use ncgr::{CharFormat, CharPosition, ObjMapping, Tiles, read_tiles};
pub use nclr::{Palette, read_palette};
pub use nftr::{Font, GlyphWidth, read_font};
pub use nmcr::{MultiCell, MultiCellBank, MultiCellNode, read_multi_cell_bank};
pub use nscr::{Screen, ScreenEntry, ScreenFormat, read_screen};
pub use render::{CellPicture, Picture, render_cell, render_screen, render_tile_sheet};

use binrw::binread;

use crate::FormatError;
use crate::nitro::read_at;

/// Nombre de bits par pixel des tuiles, et donc taille d'une palette.
///
/// Le fichier range la valeur du type `GXTexFmt` du SDK : 3 = 16 couleurs, 4 = 256 couleurs
/// [DS][COMMUNAUTÉ] ; ce sont les mêmes numéros que les formats de texture 3D
/// [DS][SOURCE GBATEK, `TEXIMAGE_PARAM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColorDepth {
    /// 4 bits par pixel : 16 couleurs par palette, deux pixels par octet.
    Bpp4,
    /// 8 bits par pixel : 256 couleurs, un pixel par octet.
    Bpp8,
}

impl ColorDepth {
    /// Lit le numéro `GXTexFmt` du fichier.
    pub(crate) fn from_tex_format(field: &'static str, value: u32) -> Result<Self, FormatError> {
        match value {
            3 => Ok(ColorDepth::Bpp4),
            4 => Ok(ColorDepth::Bpp8),
            _ => Err(FormatError::UnknownValue { field, value }),
        }
    }

    /// Couleurs d'une palette : 16 ou 256.
    pub fn colors(self) -> usize {
        match self {
            ColorDepth::Bpp4 => 16,
            ColorDepth::Bpp8 => 256,
        }
    }

    /// Octets d'une tuile de 8 × 8 pixels : 32 (4 bits) ou 64 (8 bits).
    pub fn tile_bytes(self) -> usize {
        match self {
            ColorDepth::Bpp4 => 32,
            ColorDepth::Bpp8 => 64,
        }
    }
}

/// L'en-tête commun des fichiers 2D (16 octets) [DS][COMMUNAUTÉ].
///
/// Différence avec les fichiers 3D (`BMD0`…, voir `nitro.rs`) : pas de sommaire des blocs,
/// ils se suivent ; il faut donc les parcourir un par un.
#[binread]
#[br(little)]
struct FileHeader {
    /// Signature **à l'envers** : `RLCN` pour NCLR, `RGCN` pour NCGR… Le SDK l'écrit comme un
    /// nombre de 32 bits (`'NCLR'`), que l'ordre little-endian range octet faible d'abord.
    magic: [u8; 4],
    #[br(temp, assert(byte_order == 0xFEFF, "marque d'ordre des octets inattendue"))]
    byte_order: u16,
    /// `0x0100` ou `0x0101` [CRA][CONFIRMÉ, `tests/rom_2d.rs`].
    version: u16,
    #[br(temp)]
    _file_size: u32,
    /// Toujours 16 [CRA][CONFIRMÉ, `tests/rom_2d.rs`].
    #[br(assert(header_size == 16, "en-tête 2D de taille inattendue"))]
    header_size: u16,
    block_count: u16,
}

/// Un fichier 2D découpé en blocs, sans les interpréter.
pub(crate) struct Container<'a> {
    /// Version du fichier (`0x0100`, `0x0101`).
    pub(crate) version: u16,
    /// (signature telle qu'écrite dans le fichier, contenu après les 8 octets d'en-tête du bloc).
    pub(crate) blocks: Vec<([u8; 4], &'a [u8])>,
}

impl<'a> Container<'a> {
    /// Lit l'en-tête, vérifie la signature (`magic` à l'endroit : `b"NCLR"`), puis découpe les blocs.
    pub(crate) fn read(bytes: &'a [u8], magic: &[u8; 4]) -> Result<Self, FormatError> {
        let header: FileHeader = read_at(bytes, 0)?;
        if header.magic != reversed(magic) {
            return Err(FormatError::WrongMagic {
                expected: String::from_utf8_lossy(magic).into_owned(),
            });
        }
        let mut blocks = Vec::with_capacity(usize::from(header.block_count));
        let mut offset = usize::from(header.header_size);
        for _ in 0..header.block_count {
            // Chaque bloc : signature (4 octets), taille **en-tête compris** (4 octets), contenu.
            let head = bytes
                .get(offset..offset + 8)
                .ok_or(FormatError::OutOfBounds("en-tête de bloc 2D"))?;
            let block_magic = [head[0], head[1], head[2], head[3]];
            let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            let content = bytes
                .get(offset + 8..offset + size.max(8))
                .ok_or(FormatError::OutOfBounds("bloc 2D"))?;
            blocks.push((block_magic, content));
            offset += size.max(8);
        }
        Ok(Container {
            version: header.version,
            blocks,
        })
    }

    /// Le contenu du bloc `magic` (écrit à l'endroit : `b"PLTT"`), s'il existe.
    pub(crate) fn block(&self, magic: &[u8; 4]) -> Option<&'a [u8]> {
        let stored = reversed(magic);
        self.blocks
            .iter()
            .find(|(m, _)| *m == stored)
            .map(|&(_, content)| content)
    }

    /// Comme `block`, mais le bloc est obligatoire.
    pub(crate) fn require(
        &self,
        magic: &'static [u8; 4],
        name: &'static str,
    ) -> Result<&'a [u8], FormatError> {
        self.block(magic).ok_or(FormatError::MissingBlock(name))
    }

    /// Les signatures des blocs, à l'endroit (`PLTT`, `PCMP`…).
    pub(crate) fn names(&self) -> Vec<String> {
        self.blocks
            .iter()
            .map(|(m, _)| String::from_utf8_lossy(&reversed(m)).into_owned())
            .collect()
    }
}

/// La signature lue à l'endroit : `RLCN` → `NCLR`.
fn reversed(magic: &[u8; 4]) -> [u8; 4] {
    [magic[3], magic[2], magic[1], magic[0]]
}

/// La signature du fichier et celles de ses blocs, à l'endroit : `("NCLR", ["PLTT", "PCMP"])`.
///
/// Sert aux inventaires : un fichier 2D de signature inconnue est quand même découpé.
pub fn list_blocks(bytes: &[u8]) -> Result<(String, Vec<String>), FormatError> {
    let header: FileHeader = read_at(bytes, 0)?;
    let magic = reversed(&header.magic);
    let container = Container::read(bytes, &magic)?;
    Ok((
        String::from_utf8_lossy(&magic).into_owned(),
        container.names(),
    ))
}

/// Les noms du bloc `LABL` (étiquettes des cellules ou des séquences), s'il existe.
///
/// Forme [DS][COMMUNAUTÉ] : `count` adresses `u32`, comptées depuis la fin de la table, puis
/// les textes terminés par `00`. Le bloc ne dit pas combien il y a d'adresses : on prend
/// `count` (nombre de cellules ou de séquences) et on s'arrête à la première adresse
/// impossible. Une étiquette illisible arrête la liste.
pub(crate) fn read_labels(container: &Container<'_>, count: usize) -> Vec<String> {
    let Some(block) = container.block(b"LABL") else {
        return Vec::new();
    };
    // Combien d'adresses tiennent avant le premier texte : la première vaut 0 et désigne le
    // début des textes, donc la table s'arrête là où commencerait ce texte.
    let mut offsets = Vec::new();
    for i in 0..count {
        let Some(word) = block.get(4 * i..4 * i + 4) else {
            break;
        };
        let offset = u32::from_le_bytes([word[0], word[1], word[2], word[3]]) as usize;
        if offset >= block.len() {
            break;
        }
        offsets.push(offset);
    }
    let strings = 4 * offsets.len();
    let mut labels = Vec::with_capacity(offsets.len());
    for offset in offsets {
        let Some(rest) = block.get(strings + offset..) else {
            break;
        };
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        let text = &rest[..end];
        if text.is_empty() || !text.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
            break;
        }
        labels.push(String::from_utf8_lossy(text).into_owned());
    }
    labels
}

/// Lit un `u16` little-endian à `offset`, ou une erreur nommée `what`.
pub(crate) fn u16_at(bytes: &[u8], offset: usize, what: &'static str) -> Result<u16, FormatError> {
    bytes
        .get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or(FormatError::OutOfBounds(what))
}

/// Des octets à partir de `offset`, `len` octets, ou une erreur nommée `what`.
pub(crate) fn slice_at<'a>(
    bytes: &'a [u8],
    offset: usize,
    len: usize,
    what: &'static str,
) -> Result<&'a [u8], FormatError> {
    bytes
        .get(offset..offset + len)
        .ok_or(FormatError::OutOfBounds(what))
}

/// Fabrique un fichier 2D pour les tests : en-tête, puis les blocs donnés (signature à l'endroit).
#[cfg(test)]
pub(crate) fn build_file(magic: &[u8; 4], blocks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (block_magic, content) in blocks {
        body.extend_from_slice(&reversed(block_magic));
        body.extend_from_slice(&((content.len() + 8) as u32).to_le_bytes());
        body.extend_from_slice(content);
    }
    let mut file = Vec::new();
    file.extend_from_slice(&reversed(magic));
    file.extend_from_slice(&0xFEFFu16.to_le_bytes());
    file.extend_from_slice(&0x0100u16.to_le_bytes());
    file.extend_from_slice(&((body.len() + 16) as u32).to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(&(blocks.len() as u16).to_le_bytes());
    file.extend(body);
    file
}

/// Écrit des `u16` et des `u32` little-endian à la suite (aide des tests).
#[cfg(test)]
pub(crate) fn le(words: &[(u32, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(value, size) in words {
        out.extend_from_slice(&value.to_le_bytes()[..size]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_reads_blocks_in_order() {
        let file = build_file(b"NCLR", &[(b"PLTT", vec![1, 2, 3]), (b"PCMP", vec![4])]);
        // La signature du fichier est bien écrite à l'envers.
        assert_eq!(&file[..4], b"RLCN");
        let container = Container::read(&file, b"NCLR").unwrap();
        assert_eq!(container.version, 0x0100);
        assert_eq!(container.block(b"PLTT"), Some(&[1u8, 2, 3][..]));
        assert_eq!(container.block(b"PCMP"), Some(&[4u8][..]));
        assert_eq!(container.names(), ["PLTT", "PCMP"]);
        assert_eq!(
            list_blocks(&file).unwrap(),
            (
                "NCLR".to_owned(),
                vec!["PLTT".to_owned(), "PCMP".to_owned()]
            )
        );
    }

    #[test]
    fn container_rejects_wrong_magic_and_truncation() {
        let file = build_file(b"NCLR", &[(b"PLTT", vec![0; 4])]);
        assert!(matches!(
            Container::read(&file, b"NCGR"),
            Err(FormatError::WrongMagic { .. })
        ));
        // Le bloc annonce 12 octets, il n'en reste que 10.
        assert!(matches!(
            Container::read(&file[..file.len() - 2], b"NCLR"),
            Err(FormatError::OutOfBounds(_))
        ));
    }

    #[test]
    fn labels_are_read_after_the_offset_table() {
        // Deux adresses (0, 4), puis « abc\0 » et « de\0 ».
        let mut labl = le(&[(0, 4), (4, 4)]);
        labl.extend_from_slice(b"abc\0de\0\0");
        let file = build_file(b"NCER", &[(b"LABL", labl)]);
        let container = Container::read(&file, b"NCER").unwrap();
        assert_eq!(read_labels(&container, 2), ["abc", "de"]);
        // Aucune demandée : aucune lue.
        assert_eq!(read_labels(&container, 0), Vec::<String>::new());
    }
}
