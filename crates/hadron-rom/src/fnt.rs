//! FNT (File Name Table) : les noms des fichiers et l'arborescence des dossiers.
//!
//! Format [DS][SOURCE GBATEK], en deux parties, toutes deux au début de la FNT :
//!
//! 1. **Table des dossiers** : une entrée de 8 octets par dossier, le dossier racine en premier.
//!    - `u32` : position de la sous-table de ce dossier (comptée depuis le début de la FNT) ;
//!    - `u16` : ID du premier fichier de ce dossier ;
//!    - `u16` : ID du dossier parent ; pour la racine, **nombre total de dossiers**.
//!
//!    Un dossier a pour ID `0xF000 + son rang` dans cette table.
//!
//! 2. **Sous-tables** : pour chaque dossier, la liste de son contenu. Chaque élément commence
//!    par un octet « type et longueur » :
//!    - `0x00` : fin de la liste ;
//!    - `0x01` à `0x7F` : un fichier, dont le nom fait ce nombre d'octets ;
//!    - `0x81` à `0xFF` : un sous-dossier, nom de (octet − 0x80) octets, suivi de son ID (`u16`) ;
//!    - `0x80` : réservé.
//!
//!    Les fichiers d'un dossier ont des IDs consécutifs, à partir du « premier fichier ».

use crate::bytes::{read_u16_le, read_u32_le};

/// Les IDs de dossiers commencent à cette valeur [DS][SOURCE GBATEK].
pub const DIR_ID_BASE: u16 = 0xF000;

/// Taille d'une entrée de la table des dossiers [DS][SOURCE GBATEK].
const DIR_ENTRY_SIZE: usize = 8;

/// Un fichier nommé : son chemin complet (`dossier/sous-dossier/nom`) et son ID dans la FAT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedFile {
    pub path: String,
    pub id: u16,
}

/// La FNT ne peut pas être lue : où (offset dans la FNT) et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("FNT invalide à l'offset 0x{offset:X} : {reason}")]
pub struct FntError {
    pub offset: usize,
    pub reason: &'static str,
}

/// Lit toute l'arborescence et rend la liste des fichiers nommés, dans l'ordre de la FNT.
pub(crate) fn parse_fnt(fnt: &[u8]) -> Result<Vec<NamedFile>, FntError> {
    // L'entrée de la racine porte le nombre total de dossiers (octets 6 et 7).
    let dir_count = usize::from(read_u16(fnt, 6)?);
    if dir_count == 0 || fnt.len() < dir_count * DIR_ENTRY_SIZE {
        return Err(FntError {
            offset: 0,
            reason: "table des dossiers incomplète",
        });
    }

    let mut files = Vec::new();
    let walker = Walker { fnt, dir_count };
    walker.walk_dir(0, "", 0, &mut files)?;
    Ok(files)
}

/// Ce dont la visite a besoin à chaque étage : la FNT et le nombre de dossiers.
struct Walker<'a> {
    fnt: &'a [u8],
    dir_count: usize,
}

impl Walker<'_> {
    /// Visite le dossier n° `dir_index` (rang dans la table), dont le chemin est `prefix`,
    /// et ajoute ses fichiers à `out`. S'appelle elle-même pour chaque sous-dossier.
    fn walk_dir(
        &self,
        dir_index: usize,
        prefix: &str,
        depth: usize,
        out: &mut Vec<NamedFile>,
    ) -> Result<(), FntError> {
        // Plus d'étages que de dossiers : on tourne en rond (FNT corrompue).
        if depth > self.dir_count {
            return Err(FntError {
                offset: dir_index * DIR_ENTRY_SIZE,
                reason: "boucle dans l'arborescence",
            });
        }

        let entry = dir_index * DIR_ENTRY_SIZE;
        let mut pos = read_u32_le(self.fnt, entry) as usize;
        let mut next_file_id = read_u16_le(self.fnt, entry + 4);

        loop {
            let kind = read_u8(self.fnt, pos)?;
            pos += 1;

            match kind {
                0x00 => return Ok(()),
                0x80 => {
                    return Err(FntError {
                        offset: pos - 1,
                        reason: "type 0x80 réservé",
                    });
                }
                0x01..=0x7F => {
                    let name = read_name(self.fnt, pos, usize::from(kind))?;
                    pos += usize::from(kind);
                    out.push(NamedFile {
                        path: join(prefix, &name),
                        id: next_file_id,
                    });
                    next_file_id = next_file_id.checked_add(1).ok_or(FntError {
                        offset: pos,
                        reason: "trop de fichiers dans un dossier",
                    })?;
                }
                0x81..=0xFF => {
                    let name_len = usize::from(kind - 0x80);
                    let name = read_name(self.fnt, pos, name_len)?;
                    pos += name_len;
                    let sub_id = read_u16(self.fnt, pos)?;
                    pos += 2;

                    let sub_index = usize::from(sub_id.wrapping_sub(DIR_ID_BASE));
                    if sub_id < DIR_ID_BASE || sub_index >= self.dir_count {
                        return Err(FntError {
                            offset: pos - 2,
                            reason: "ID de sous-dossier hors de la table",
                        });
                    }
                    self.walk_dir(sub_index, &join(prefix, &name), depth + 1, out)?;
                }
            }
        }
    }
}

/// `prefix/name`, ou `name` seul à la racine.
fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

/// Un octet à `pos`, ou une erreur si la FNT s'arrête avant.
fn read_u8(fnt: &[u8], pos: usize) -> Result<u8, FntError> {
    fnt.get(pos).copied().ok_or(FntError {
        offset: pos,
        reason: "FNT tronquée",
    })
}

/// Un `u16` little-endian à `pos`, ou une erreur si la FNT s'arrête avant.
fn read_u16(fnt: &[u8], pos: usize) -> Result<u16, FntError> {
    let two = fnt.get(pos..pos + 2).ok_or(FntError {
        offset: pos,
        reason: "FNT tronquée",
    })?;
    Ok(read_u16_le(two, 0))
}

/// Un nom de `len` octets à `pos` (ASCII attendu).
fn read_name(fnt: &[u8], pos: usize, len: usize) -> Result<String, FntError> {
    let bytes = fnt.get(pos..pos + len).ok_or(FntError {
        offset: pos,
        reason: "nom tronqué",
    })?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une mini-FNT faite à la main :
    /// racine → `a.bin` (ID 7) et dossier `sub` → `b.bin` (ID 8).
    fn tiny_fnt() -> Vec<u8> {
        let mut fnt = Vec::new();
        // Table des dossiers (2 × 8 octets).
        // Racine : sous-table à 16, premier fichier 7, 2 dossiers au total.
        fnt.extend_from_slice(&[16, 0, 0, 0, 7, 0, 2, 0]);
        // `sub` (ID 0xF001) : sous-table à 29, premier fichier 8, parent 0xF000.
        fnt.extend_from_slice(&[29, 0, 0, 0, 8, 0, 0x00, 0xF0]);
        // Sous-table de la racine (offset 16).
        fnt.push(5);
        fnt.extend_from_slice(b"a.bin");
        fnt.push(0x80 + 3);
        fnt.extend_from_slice(b"sub");
        fnt.extend_from_slice(&[0x01, 0xF0]);
        fnt.push(0x00);
        // Sous-table de `sub` (offset 29).
        fnt.push(5);
        fnt.extend_from_slice(b"b.bin");
        fnt.push(0x00);
        fnt
    }

    #[test]
    fn walks_tree() {
        let files = parse_fnt(&tiny_fnt()).unwrap();
        assert_eq!(
            files,
            vec![
                NamedFile {
                    path: "a.bin".into(),
                    id: 7
                },
                NamedFile {
                    path: "sub/b.bin".into(),
                    id: 8
                },
            ]
        );
    }

    #[test]
    fn detects_loop() {
        // Une racine qui se contient elle-même : `x` pointe vers 0xF000.
        let fnt = [8, 0, 0, 0, 0, 0, 1, 0, 0x81, b'x', 0x00, 0xF0, 0x00];
        let err = parse_fnt(&fnt).unwrap_err();
        assert_eq!(err.reason, "boucle dans l'arborescence");
    }

    #[test]
    fn detects_truncation() {
        let mut fnt = tiny_fnt();
        fnt.truncate(20); // coupe au milieu du nom `a.bin`
        assert!(parse_fnt(&fnt).is_err());
    }
}
