//! Le « conteneur » commun des fichiers NitroSystem : `BMD0` (modèles), `BCA0` (animations)…
//!
//! Tous commencent par le même en-tête (signature, puis le sommaire des blocs) et rangent
//! leurs éléments dans les mêmes listes nommées (« dictionnaires ») [DS][COMMUNAUTÉ GBATEK,
//! apicula]. Ces outils servent donc à tous les formats Nitro de la crate.

use std::io::Cursor;

use binrw::{BinRead, binread};

use crate::FormatError;

/// Lit l'en-tête d'un fichier et vérifie sa signature (`b"BMD0"`, `b"BCA0"`…).
pub(crate) fn read_header(bytes: &[u8], magic: &[u8; 4]) -> Result<FileHeader, FormatError> {
    let header: FileHeader = read_at(bytes, 0)?;
    if &header.magic != magic {
        return Err(FormatError::WrongMagic {
            expected: String::from_utf8_lossy(magic).into_owned(),
        });
    }
    Ok(header)
}

/// Lit un `T` qui commence à l'octet `offset` du fichier.
///
/// `Cursor` est un « marque-page » posé sur les octets : `set_position` le place,
/// puis `binrw` lit à partir de là.
pub(crate) fn read_at<T>(bytes: &[u8], offset: usize) -> Result<T, FormatError>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    let mut reader = Cursor::new(bytes);
    reader.set_position(offset as u64);
    Ok(T::read_le(&mut reader)?)
}

/// L'en-tête du fichier : signature, puis le sommaire des blocs.
#[binread]
#[br(little)]
pub(crate) struct FileHeader {
    /// Signature du fichier : `BMD0` (modèles), `BCA0` (animations)…
    pub(crate) magic: [u8; 4],
    /// Marque d'ordre des octets : `FF FE` = little-endian.
    #[br(temp, assert(byte_order == 0xFEFF))]
    byte_order: u16,
    #[br(temp)]
    _version: u16,
    #[br(temp)]
    _file_size: u32,
    #[br(temp)]
    _header_size: u16,
    #[br(temp)]
    block_count: u16,
    /// Adresse de chaque bloc (`MDL0`, `TEX0`), depuis le début du fichier.
    #[br(count = block_count)]
    pub(crate) block_offsets: Vec<u32>,
}

/// L'adresse du bloc dont la signature est `magic`, d'après le sommaire du fichier.
pub(crate) fn find_block(bytes: &[u8], header: &FileHeader, magic: &[u8; 4]) -> Option<usize> {
    header
        .block_offsets
        .iter()
        .map(|&offset| offset as usize)
        .find(|&offset| bytes.get(offset..offset + 4) == Some(magic.as_slice()))
}

/// Une liste nommée du NitroSystem (« dictionnaire ») : des entrées, puis leurs noms.
///
/// Avant les entrées se trouve un arbre de recherche (arbre de Patricia) qui sert au jeu à
/// trouver vite une texture par son nom. Nous avons déjà les noms : on le saute.
///
/// `T` est le type d'une entrée (texture, palette, adresse…) : la même forme de liste sert à tout.
#[binread]
#[br(little)]
pub(crate) struct Dict<T>
where
    T: for<'a> BinRead<Args<'a> = ()> + 'static,
{
    #[br(temp, assert(_dummy == 0))]
    _dummy: u8,
    #[br(temp)]
    count: u8,
    #[br(temp)]
    _dict_size: u16,
    #[br(temp, assert(tree_header_size == 8))]
    tree_header_size: u16,
    /// Les entrées commencent `tree_size` octets après le début de la liste ; nous en
    /// avons déjà lu 8 [CRA][CONFIRMÉ : vrai pour les 1 946 listes des modèles].
    #[br(temp, assert(tree_size >= 8))]
    tree_size: u16,
    #[br(temp, pad_before = tree_size - 8, assert(usize::from(entry_size) == size_of::<T>()))]
    entry_size: u16,
    #[br(temp)]
    _entries_size: u16,
    #[br(count = count)]
    pub(crate) entries: Vec<T>,
    /// Un nom de 16 octets par entrée, complété par des `00`.
    #[br(count = count)]
    pub(crate) names: Vec<[u8; 16]>,
}

/// Une entrée de liste qui n'est qu'une adresse (4 octets) : modèles du bloc `MDL0`, os…
#[binread]
#[br(little)]
pub(crate) struct OffsetEntry {
    /// Adresse de l'élément ; le point de départ dépend de la liste.
    pub(crate) offset: u32,
}
