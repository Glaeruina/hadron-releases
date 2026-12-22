//! L'archive son `SDAT` (`music/sound_data.sdat`) : le sommaire de tous les sons du jeu.
//!
//! Image : une bibliothèque. `SYMB` est le catalogue des titres (les noms), `INFO` les fiches
//! techniques (« la séquence n° 12 se joue avec la banque n° 40, au volume 100 »), `FAT` le
//! plan des rayons (où commence chaque fichier, quelle taille), `FILE` les rayons eux-mêmes
//! (les fichiers `SSEQ`, `SSAR`, `SBNK`, `SWAR`, lus par d'autres modules).
//!
//! Format du NitroSDK `[DS][COMMUNAUTÉ]` (documentation de la communauté, outils Tinke et
//! VGMToolbox) ; ce que CRA en fait : [docs/re/formats/sdat.md](../../../docs/re/formats/sdat.md).
//! Lus ici : séquences, archives de séquences, banques, archives d'ondes, lecteurs. Pas lus :
//! groupes, `PLAYER2` et flux `STRM` (1 groupe, 0 et 0 dans CRA, EXP-009 ; rien ne s'en sert).

use std::ops::Range;

use binrw::{BinRead, binread};

use crate::FormatError;
use crate::nitro::read_at;

/// Ce que dit l'archive : une liste par genre, rangée par numéro (celui que le jeu demande).
///
/// Une case vide (`None`) est un numéro sans fiche : l'archive en contient (12 lecteurs, dont
/// 3 seulement remplis dans CRA).
#[derive(Debug, Clone)]
pub struct SoundArchive {
    pub sequences: Vec<Option<Entry<SequenceInfo>>>,
    pub sequence_archives: Vec<Option<Entry<SequenceArchiveInfo>>>,
    pub banks: Vec<Option<Entry<BankInfo>>>,
    pub wave_archives: Vec<Option<Entry<FileInfo>>>,
    pub players: Vec<Option<Entry<PlayerInfo>>>,
    /// Plan des rayons : où se trouve chaque fichier, en octets depuis le début de l'archive.
    files: Vec<Range<usize>>,
}

/// Une fiche et son nom du catalogue (`None` si le catalogue n'en donne pas).
#[derive(Debug, Clone)]
pub struct Entry<T> {
    pub name: Option<String>,
    pub info: T,
}

/// Fiche d'une séquence (`SSEQ`) : la partition d'une musique ou d'un bruitage.
#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct SequenceInfo {
    /// Numéro du fichier `SSEQ` dans le plan des rayons.
    pub file: u16,
    #[br(temp)]
    _flags: u16,
    /// Numéro de la banque d'instruments qu'elle joue.
    pub bank: u16,
    /// Volume de la séquence (0 à 127).
    pub volume: u8,
    /// Priorité de ses notes quand les 16 canaux ne suffisent pas.
    pub channel_priority: u8,
    /// Priorité de la séquence sur son lecteur.
    pub player_priority: u8,
    /// Numéro du lecteur qui la joue (voir [`PlayerInfo`]).
    pub player: u8,
    #[br(temp)]
    _reserved: u16,
}

/// Fiche d'une archive de séquences (`SSAR`) : plusieurs petites partitions dans un fichier
/// (en général des bruitages) ; `names` donne le nom de chacune.
#[derive(Debug, Clone)]
pub struct SequenceArchiveInfo {
    pub file: u16,
    pub names: Vec<Option<String>>,
}

/// Fiche d'une banque d'instruments (`SBNK`) et des archives d'ondes où sont ses sons.
#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct BankInfo {
    pub file: u16,
    #[br(temp)]
    _flags: u16,
    /// Jusqu'à 4 archives d'ondes (`SWAR`) ; `0xFFFF` = case libre.
    pub wave_archives: [u16; 4],
}

/// Fiche qui ne contient qu'un numéro de fichier (archives d'ondes `SWAR`).
#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct FileInfo {
    pub file: u16,
    #[br(temp)]
    _flags: u16,
}

/// Fiche d'un lecteur : combien de séquences il joue à la fois, sur quels canaux.
#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct PlayerInfo {
    pub max_sequences: u8,
    #[br(temp)]
    _padding: u8,
    /// Les canaux matériels qu'il a le droit de prendre (bit n = canal n) `[DS][COMMUNAUTÉ]`.
    /// Vaut 0 dans les 3 lecteurs de CRA : aucun masque imposé (NitroSystem ne le transmet aux
    /// pistes que s'il est non nul, `NNSi_SndPlayerPrepareSeq`) `[CRA][code lu, EXP-057]`.
    pub channel_mask: u16,
    /// Mémoire réservée au lecteur, en octets.
    pub heap_size: u32,
}

/// L'en-tête de l'archive : la signature, puis l'adresse et la taille de chaque bloc.
#[binread]
#[br(little, magic = b"SDAT")]
struct Header {
    #[br(temp, assert(byte_order == 0xFEFF))]
    byte_order: u16,
    #[br(temp)]
    _version: u16,
    #[br(temp)]
    _file_size: u32,
    #[br(temp)]
    _header_size: u16,
    #[br(temp)]
    _block_count: u16,
    symb: Span,
    info: Span,
    fat: Span,
}

/// Une adresse et une taille, en octets.
#[binread]
#[br(little)]
#[derive(Debug, Clone, Copy)]
struct Span {
    offset: u32,
    size: u32,
}

/// Une liste « nombre, puis autant d'adresses » : la forme de chaque genre dans `SYMB` et
/// `INFO`. Les adresses partent du début du bloc ; 0 = case vide.
#[binread]
#[br(little)]
struct Table {
    #[br(temp)]
    count: u32,
    #[br(count = count)]
    offsets: Vec<u32>,
}

/// Les genres, dans l'ordre où `SYMB` et `INFO` rangent leurs 8 listes.
const SEQUENCES: usize = 0;
const SEQUENCE_ARCHIVES: usize = 1;
const BANKS: usize = 2;
const WAVE_ARCHIVES: usize = 3;
const PLAYERS: usize = 4;

/// Lit le sommaire de l'archive `bytes` (le fichier `SDAT` entier).
pub fn read_sound_archive(bytes: &[u8]) -> Result<SoundArchive, FormatError> {
    let header: Header = read_at(bytes, 0)?;
    // `SYMB` est facultatif dans le format (adresse 0) : CRA en a un, mais restons prudents.
    let symb = (header.symb.offset != 0).then_some(header.symb.offset as usize);
    let info = header.info.offset as usize;

    // Le plan des rayons : « FAT », taille, nombre, puis 16 octets par fichier (adresse,
    // taille, 8 octets que le jeu remplit en mémoire : l'adresse où il a chargé le fichier).
    let fat = header.fat.offset as usize;
    let count: u32 = read_at(bytes, fat + 8)?;
    let files = (0..count as usize)
        .map(|n| {
            let span: Span = read_at(bytes, fat + 12 + 16 * n)?;
            let range = span.offset as usize..(span.offset + span.size) as usize;
            // Un fichier qui déborde de l'archive : archive abîmée, on refuse tout de suite.
            match range.end <= bytes.len() {
                true => Ok(range),
                false => Err(FormatError::OutOfBounds("SDAT, FAT")),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Les noms d'un genre (genre `kind`), ou une liste vide si l'archive n'a pas de catalogue.
    let names = |kind: usize| -> Result<Vec<Option<String>>, FormatError> {
        let Some(symb) = symb else {
            return Ok(Vec::new());
        };
        let table: Table = read_at(bytes, symb + table_offset(bytes, symb, kind)?)?;
        table
            .offsets
            .iter()
            .map(|&at| name(bytes, symb, at))
            .collect()
    };

    // Les fiches d'un genre `kind`, lues comme des `T`, avec leur nom.
    fn entries<T: for<'a> BinRead<Args<'a> = ()>>(
        bytes: &[u8],
        info: usize,
        kind: usize,
        names: &[Option<String>],
    ) -> Result<Vec<Option<Entry<T>>>, FormatError> {
        let table: Table = read_at(bytes, info + table_offset(bytes, info, kind)?)?;
        let mut out = Vec::with_capacity(table.offsets.len());
        for (n, &at) in table.offsets.iter().enumerate() {
            out.push(match at {
                0 => None,
                _ => Some(Entry {
                    name: names.get(n).cloned().flatten(),
                    info: read_at(bytes, info + at as usize)?,
                }),
            });
        }
        Ok(out)
    }

    // Les archives de séquences ont une forme à part : dans le catalogue, chaque case est une
    // paire (nom de l'archive, liste des noms de ses séquences) ; dans `INFO`, un simple
    // numéro de fichier.
    let mut archive_names = Vec::new();
    let mut archive_sequence_names = Vec::new();
    if let Some(symb) = symb {
        let at = symb + table_offset(bytes, symb, SEQUENCE_ARCHIVES)?;
        let count: u32 = read_at(bytes, at)?;
        for n in 0..count as usize {
            let name_at: u32 = read_at(bytes, at + 4 + 8 * n)?;
            let list_at: u32 = read_at(bytes, at + 8 + 8 * n)?;
            archive_names.push(name(bytes, symb, name_at)?);
            archive_sequence_names.push(match list_at {
                0 => Vec::new(),
                _ => {
                    let list: Table = read_at(bytes, symb + list_at as usize)?;
                    list.offsets
                        .iter()
                        .map(|&a| name(bytes, symb, a))
                        .collect::<Result<_, _>>()?
                }
            });
        }
    }
    let sequence_archives = entries::<FileInfo>(bytes, info, SEQUENCE_ARCHIVES, &archive_names)?
        .into_iter()
        .enumerate()
        .map(|(n, entry)| {
            entry.map(|e| Entry {
                name: e.name,
                info: SequenceArchiveInfo {
                    file: e.info.file,
                    names: archive_sequence_names.get(n).cloned().unwrap_or_default(),
                },
            })
        })
        .collect();

    Ok(SoundArchive {
        sequences: entries(bytes, info, SEQUENCES, &names(SEQUENCES)?)?,
        sequence_archives,
        banks: entries(bytes, info, BANKS, &names(BANKS)?)?,
        wave_archives: entries(bytes, info, WAVE_ARCHIVES, &names(WAVE_ARCHIVES)?)?,
        players: entries(bytes, info, PLAYERS, &names(PLAYERS)?)?,
        files,
    })
}

impl SoundArchive {
    /// Les octets du fichier n° `file` (numéro du plan des rayons), pris dans l'archive `sdat`.
    ///
    /// `'a` : le résultat est un morceau de `sdat`, il vit aussi longtemps qu'elle.
    pub fn file<'a>(&self, sdat: &'a [u8], file: u16) -> Option<&'a [u8]> {
        sdat.get(self.files.get(file as usize)?.clone())
    }

    /// Nombre de fichiers du plan des rayons.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

/// L'adresse (depuis le début du bloc) de la liste du genre `kind` : les blocs `SYMB` et
/// `INFO` commencent par leur signature, leur taille, puis les adresses des 8 listes.
fn table_offset(bytes: &[u8], block: usize, kind: usize) -> Result<usize, FormatError> {
    let at: u32 = read_at(bytes, block + 8 + 4 * kind)?;
    Ok(at as usize)
}

/// Le nom qui commence à `at` octets du début de `SYMB`, jusqu'au premier `00` ; `None` si
/// `at` vaut 0 (case sans nom).
fn name(bytes: &[u8], symb: usize, at: u32) -> Result<Option<String>, FormatError> {
    if at == 0 {
        return Ok(None);
    }
    let text = bytes
        .get(symb + at as usize..)
        .ok_or(FormatError::OutOfBounds("SDAT, SYMB"))?;
    Ok(Some(crate::text(text)))
}
