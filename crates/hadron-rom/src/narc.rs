//! NARC : une archive, c'est-à-dire plusieurs fichiers rangés dans un seul.
//!
//! Format [DS][COMMUNAUTÉ] (Tinke, apicula, documentation NitroSystem diffusée) :
//!
//! - **En-tête** (16 octets) : `NARC`, marque d'ordre des octets `FF FE`, version (`u16`),
//!   taille du fichier (`u32`), taille de l'en-tête (`u16`, 0x10), nombre de sections (`u16`, 3).
//! - **Sections**, chacune = signature (4 octets) + taille (`u32`, ces 8 octets compris) + contenu :
//!   - `BTAF` : `u16` nombre de fichiers, `u16` réservé, puis une entrée de 8 octets par
//!     fichier (début, fin), **comme la FAT de la ROM**, comptées depuis le début des données ;
//!   - `BTNF` : les noms, **même format que la FNT de la ROM** ;
//!   - `GMIF` : les données des fichiers, collées les unes aux autres.
//!
//! [CRA][CONFIRMÉ EXP-003] : les 1 242 archives NARC du jeu sont compressées en LZ10,
//! ont ces 3 sections dans cet ordre, et portent toutes des noms.

use std::ops::Range;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::fat::{FAT_ENTRY_SIZE, FatEntry, parse_fat};
use crate::fnt::{FntError, NamedFile, parse_fnt};
use crate::rom::RomFile;

/// Signature d'une archive NARC.
pub const NARC_MAGIC: &[u8; 4] = b"NARC";

/// Taille minimale de l'en-tête : on lit jusqu'au nombre de sections (0x0E–0x0F).
const MIN_HEADER_SIZE: usize = 0x10;

/// Signature + taille, au début de chaque section.
const SECTION_HEADER_SIZE: usize = 8;

/// Ce qui peut empêcher d'ouvrir une archive NARC.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NarcError {
    /// Moins de 16 octets, ou la signature n'est pas `NARC`.
    #[error("pas une archive NARC")]
    NotNarc,

    /// Une section déborde de l'archive.
    #[error("section à l'offset 0x{offset:X} hors de l'archive")]
    SectionOutOfBounds { offset: usize },

    /// Une des trois sections attendues est absente.
    #[error("section {magic} absente")]
    MissingSection { magic: &'static str },

    /// La section `BTAF` annonce plus d'entrées qu'elle n'en contient.
    #[error("BTAF tronquée : {count} fichiers annoncés")]
    TruncatedFat { count: usize },

    /// Une entrée de la `BTAF` sort de la zone de données.
    #[error("entrée {id} de la BTAF invalide : début 0x{start:X}, fin 0x{end:X}")]
    BadFatEntry { id: usize, start: u32, end: u32 },

    /// La section des noms est illisible.
    #[error("noms illisibles")]
    Fnt(#[from] FntError),

    /// Un nom désigne un ID absent de la `BTAF`.
    #[error("{path} : ID de fichier {id} absent de la BTAF")]
    NamedFileOutOfFat { path: String, id: u16 },
}

/// Une archive NARC en mémoire, déjà lue et vérifiée.
///
/// Comme [`crate::Rom`], elle **possède** ses octets et prête ses fichiers sans copie.
pub struct Narc {
    data: Vec<u8>,
    fat: Vec<FatEntry>,
    named_files: Vec<NamedFile>,
    /// Où commence le contenu de `GMIF` dans `data` : les entrées de la FAT comptent depuis là.
    images_start: usize,
}

impl Narc {
    /// Lit l'en-tête et les trois sections, et vérifie que tout reste dans l'archive.
    pub fn from_bytes(data: Vec<u8>) -> Result<Narc, NarcError> {
        if data.len() < MIN_HEADER_SIZE || !data.starts_with(NARC_MAGIC) {
            return Err(NarcError::NotNarc);
        }
        let header_size = usize::from(read_u16_le(&data, 0x0C));
        let section_count = usize::from(read_u16_le(&data, 0x0E));

        let sections = list_sections(&data, header_size, section_count)?;
        let fat_body = &data[find(&sections, "BTAF")?];
        let fnt_body = &data[find(&sections, "BTNF")?];
        let images = find(&sections, "GMIF")?;

        // BTAF : un compteur, 2 octets réservés, puis les entrées.
        let count = usize::from(read_u16_le_checked(fat_body, 0)?);
        let entries = fat_body
            .get(4..4 + count * FAT_ENTRY_SIZE)
            .ok_or(NarcError::TruncatedFat { count })?;
        let fat = parse_fat(entries);

        for (id, entry) in fat.iter().enumerate() {
            if entry.start > entry.end || entry.end as usize > images.len() {
                return Err(NarcError::BadFatEntry {
                    id,
                    start: entry.start,
                    end: entry.end,
                });
            }
        }

        let named_files = parse_fnt(fnt_body)?;
        if let Some(bad) = named_files.iter().find(|f| usize::from(f.id) >= fat.len()) {
            return Err(NarcError::NamedFileOutOfFat {
                path: bad.path.clone(),
                id: bad.id,
            });
        }

        Ok(Narc {
            images_start: images.start,
            data,
            fat,
            named_files,
        })
    }

    /// Nombre de fichiers déclarés dans la `BTAF`.
    pub fn file_count(&self) -> usize {
        self.fat.len()
    }

    /// Le contenu du fichier numéro `id`, ou `None` si cet ID n'existe pas.
    pub fn file_data(&self, id: usize) -> Option<&[u8]> {
        let entry = self.fat.get(id)?;
        // Limites vérifiées dans `from_bytes` : cet indexage ne peut pas paniquer.
        let start = self.images_start + entry.start as usize;
        let end = self.images_start + entry.end as usize;
        Some(&self.data[start..end])
    }

    /// Les fichiers nommés, un par un, dans l'ordre de la `BTNF`.
    pub fn files(&self) -> impl Iterator<Item = RomFile<'_>> {
        self.named_files.iter().map(|named| RomFile {
            path: &named.path,
            id: named.id,
            data: self.file_data(usize::from(named.id)).expect("ID vérifié"),
        })
    }

    /// Le fichier dont le chemin est `path`, à l'intérieur de l'archive.
    pub fn file(&self, path: &str) -> Option<RomFile<'_>> {
        self.files().find(|file| file.path == path)
    }
}

/// Une section : sa signature et la plage de son **contenu** (sans les 8 octets d'en-tête).
struct Section {
    magic: [u8; 4],
    body: Range<usize>,
}

/// Parcourt les sections l'une après l'autre : chacune dit sa taille, donc où commence la suivante.
fn list_sections(data: &[u8], header_size: usize, count: usize) -> Result<Vec<Section>, NarcError> {
    let mut sections = Vec::with_capacity(count);
    let mut offset = header_size;

    for _ in 0..count {
        let out_of_bounds = NarcError::SectionOutOfBounds { offset };
        let header = data
            .get(offset..offset + SECTION_HEADER_SIZE)
            .ok_or(out_of_bounds.clone())?;
        let size = read_u32_le(header, 4) as usize;
        let end = offset.checked_add(size).ok_or(out_of_bounds.clone())?;
        if size < SECTION_HEADER_SIZE || end > data.len() {
            return Err(out_of_bounds);
        }

        sections.push(Section {
            magic: header[0..4].try_into().expect("4 octets"),
            body: offset + SECTION_HEADER_SIZE..end,
        });
        offset = end;
    }
    Ok(sections)
}

/// La plage du contenu de la section `magic`, ou `MissingSection`.
fn find(sections: &[Section], magic: &'static str) -> Result<Range<usize>, NarcError> {
    sections
        .iter()
        .find(|s| s.magic == magic.as_bytes())
        .map(|s| s.body.clone())
        .ok_or(NarcError::MissingSection { magic })
}

/// Un `u16` à `offset`, ou une erreur si la `BTAF` est trop courte.
fn read_u16_le_checked(bytes: &[u8], offset: usize) -> Result<u16, NarcError> {
    if bytes.len() < offset + 2 {
        return Err(NarcError::TruncatedFat { count: 0 });
    }
    Ok(read_u16_le(bytes, offset))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une section : signature, taille (en-tête compris), contenu.
    fn section(magic: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = magic.to_vec();
        out.extend_from_slice(&((body.len() + 8) as u32).to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    /// Une archive minuscule : deux fichiers, `a.txt` (« hi ») et `d/b.txt` (« yo! »).
    fn tiny_narc() -> Vec<u8> {
        // BTAF : 2 fichiers, [0, 2) et [4, 7) dans GMIF (2 octets de bourrage entre les deux).
        let mut btaf = vec![2, 0, 0, 0];
        for (start, end) in [(0u32, 2u32), (4, 7)] {
            btaf.extend_from_slice(&start.to_le_bytes());
            btaf.extend_from_slice(&end.to_le_bytes());
        }

        // BTNF : 2 dossiers (racine, `d`), puis leurs sous-tables.
        let mut btnf = Vec::new();
        btnf.extend_from_slice(&[16, 0, 0, 0, 0, 0, 2, 0]); // racine : sous-table à 16, fichier 0, 2 dossiers
        btnf.extend_from_slice(&[30, 0, 0, 0, 1, 0, 0, 0xF0]); // `d` : sous-table à 30, fichier 1, parent racine
        btnf.extend_from_slice(&[5, b'a', b'.', b't', b'x', b't']); // 16 : fichier `a.txt`
        btnf.extend_from_slice(&[0x81, b'd', 0x01, 0xF0, 0]); // sous-dossier `d` (ID 0xF001), fin
        btnf.extend_from_slice(&[0, 0, 0]); // bourrage pour arriver à 30
        btnf.extend_from_slice(&[5, b'b', b'.', b't', b'x', b't', 0]); // 30 : `b.txt`, fin

        let gmif = b"hi\0\0yo!";

        let mut body = section(b"BTAF", &btaf);
        body.extend(section(b"BTNF", &btnf));
        body.extend(section(b"GMIF", gmif));

        let mut narc = NARC_MAGIC.to_vec();
        narc.extend_from_slice(&[0xFE, 0xFF, 0x00, 0x01]);
        narc.extend_from_slice(&((16 + body.len()) as u32).to_le_bytes());
        narc.extend_from_slice(&[0x10, 0, 3, 0]);
        narc.extend(body);
        narc
    }

    #[test]
    fn reads_files_by_path() {
        let narc = Narc::from_bytes(tiny_narc()).unwrap();
        assert_eq!(narc.file_count(), 2);
        let files: Vec<_> = narc.files().map(|f| (f.path, f.data)).collect();
        assert_eq!(files, vec![("a.txt", &b"hi"[..]), ("d/b.txt", &b"yo!"[..])]);
        assert_eq!(narc.file("d/b.txt").unwrap().id, 1);
    }

    #[test]
    fn rejects_other_magic() {
        let mut bytes = tiny_narc();
        bytes[0] = b'X';
        assert_eq!(Narc::from_bytes(bytes).err(), Some(NarcError::NotNarc));
    }

    #[test]
    fn rejects_entry_outside_images() {
        let mut bytes = tiny_narc();
        // Fin du 2ᵉ fichier (BTAF, entrée 1, octets 4–7) : 7 → 99, au-delà de GMIF.
        let end_of_second = 16 + 8 + 4 + 8 + 4;
        bytes[end_of_second] = 99;
        assert_eq!(
            Narc::from_bytes(bytes).err(),
            Some(NarcError::BadFatEntry {
                id: 1,
                start: 4,
                end: 99
            })
        );
    }

    #[test]
    fn rejects_section_past_end() {
        let mut bytes = tiny_narc();
        bytes.truncate(bytes.len() - 1); // GMIF annonce un octet de plus qu'il n'en reste
        assert!(matches!(
            Narc::from_bytes(bytes),
            Err(NarcError::SectionOutOfBounds { .. })
        ));
    }
}
