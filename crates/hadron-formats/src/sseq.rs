//! Les partitions : séquences `SSEQ` (une musique) et archives de séquences `SSAR` (une boîte
//! de bruitages qui partagent une même partition).
//!
//! Image : une partition, c'est une suite d'ordres (« joue un do pendant une noire »,
//! « change d'instrument », « saute à la mesure 12 »). Ici, on ne fait que **trouver** la
//! partition dans le fichier ; ses ordres sont lus par le séquenceur (`hadron-audio`,
//! palier 3), car ils n'ont de sens qu'en jouant.
//!
//! Format du NitroSDK `[DS][COMMUNAUTÉ]` ; vérifié sur les 53 `SSEQ` et les 5 `SSAR` de CRA
//! `[CONFIRMÉ EXP-057]` (test `rom_sdat.rs`) :
//! - en-tête de 16 octets (signature, `FF FE`, version, taille, taille de l'en-tête 0x10,
//!   1 bloc), puis le bloc `DATA` : signature, taille, adresse de la partition depuis le
//!   début du fichier ;
//! - `SSAR` seulement : après cette adresse, le nombre de séquences, puis 12 octets par
//!   séquence (adresse dans la partition, banque, volume, priorités, lecteur).
//!
//! Les sauts et appels de la partition visent des adresses **depuis le début de la
//! partition** `[DS][COMMUNAUTÉ]` : c'est pourquoi on rend ce morceau tel quel.

use binrw::binread;

use crate::FormatError;
use crate::nitro::read_at;

/// La partition d'un fichier `SSEQ` : les octets des ordres, depuis le premier.
///
/// Rend une fenêtre sur `bytes` (rien n'est copié).
pub fn read_sequence(bytes: &[u8]) -> Result<&[u8], FormatError> {
    let block: DataBlock = read_at(bytes, check_header(bytes, b"SSEQ")?)?;
    bytes
        .get(block.data_offset as usize..)
        .ok_or(FormatError::OutOfBounds("SSEQ, partition"))
}

/// Une archive `SSAR` : la partition commune et l'endroit où commence chaque bruitage.
#[derive(Debug, Clone)]
pub struct SequenceArchive<'a> {
    /// Partition commune, depuis son premier octet.
    pub data: &'a [u8],
    /// Les bruitages, rangés par numéro (celui que le jeu demande).
    pub sequences: Vec<ArchivedSequence>,
}

/// Un bruitage d'une archive : où commence sa partition, et comment la jouer.
#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct ArchivedSequence {
    /// Adresse du début, dans la partition commune.
    pub offset: u32,
    /// Numéro de la banque d'instruments (dans l'archive `SDAT`).
    pub bank: u16,
    pub volume: u8,
    pub channel_priority: u8,
    pub player_priority: u8,
    /// Numéro du lecteur qui le joue (10 = `PLAYER_SE` dans CRA).
    pub player: u8,
    #[br(temp)]
    _reserved: u16,
}

/// Lit une archive `SSAR`.
pub fn read_sequence_archive(bytes: &[u8]) -> Result<SequenceArchive<'_>, FormatError> {
    let block_at = check_header(bytes, b"SSAR")?;
    let block: DataBlock = read_at(bytes, block_at)?;
    // Juste après l'adresse de la partition : le nombre de bruitages, puis leurs fiches.
    let count: u32 = read_at(bytes, block_at + 12)?;
    let sequences = (0..count as usize)
        .map(|n| read_at(bytes, block_at + 16 + 12 * n))
        .collect::<Result<Vec<ArchivedSequence>, _>>()?;
    let data = bytes
        .get(block.data_offset as usize..)
        .ok_or(FormatError::OutOfBounds("SSAR, partition"))?;
    Ok(SequenceArchive { data, sequences })
}

/// Le début du bloc `DATA` : signature, taille, adresse de la partition.
#[binread]
#[br(little, magic = b"DATA")]
struct DataBlock {
    #[br(temp)]
    _size: u32,
    data_offset: u32,
}

/// L'en-tête commun des fichiers son (`SSEQ`, `SSAR`, `SBNK`, `SWAR`) : vérifie la
/// signature et rend l'adresse du premier bloc (juste après l'en-tête).
pub(crate) fn check_header(bytes: &[u8], magic: &[u8; 4]) -> Result<usize, FormatError> {
    let header: SoundHeader = read_at(bytes, 0)?;
    if &header.magic != magic {
        return Err(FormatError::WrongMagic {
            expected: String::from_utf8_lossy(magic).into_owned(),
        });
    }
    Ok(header.header_size as usize)
}

/// En-tête des fichiers son. Pas celui de `nitro.rs` : ici, aucun sommaire des blocs ne
/// suit, le premier bloc commence juste après.
#[binread]
#[br(little)]
struct SoundHeader {
    magic: [u8; 4],
    #[br(temp, assert(byte_order == 0xFEFF))]
    byte_order: u16,
    #[br(temp)]
    _version: u16,
    #[br(temp)]
    _file_size: u32,
    header_size: u16,
    #[br(temp)]
    _block_count: u16,
}
