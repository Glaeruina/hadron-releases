//! Lire un fichier de la ROM « en clair » : décompressé, et sorti de son archive au besoin.

use hadron_rom::{LZ10_MAGIC, Narc, Rom, decompress_lz10};

use crate::AssetError;

/// Les noms des fiches d'une famille de `perform/`, dans l'ordre : `"gun"` → `gun001`,
/// `gun002`… (les fichiers `perform/gun/*.bin`, sans le dossier ni l'extension). C'est par ce
/// nom de fichier que le jeu demande une pièce `[CRA][CONFIRMÉ EXP-026]` ; le nom affiché
/// (`GU_BASIC`), lui, se répète d'une copie à l'autre.
pub fn sheet_names(rom: &Rom, family: &str) -> Vec<String> {
    let prefix = format!("perform/{family}/");
    let mut names: Vec<String> = rom
        .files()
        .filter_map(|f| f.path.strip_prefix(&prefix)?.strip_suffix(".bin"))
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// Les octets en clair d'un fichier de la ROM (décompressés s'il est en LZ10), y compris dans
/// une archive NARC : `diorama/DIO00_4.lz/dio.nsbmd` = chemin de l'archive, puis chemin dans
/// l'archive.
pub fn plain_file(rom: &Rom, path: &str) -> Result<Vec<u8>, AssetError> {
    // Décompresse si les octets commencent par la signature LZ10, sinon les copie.
    // `name` : le chemin à citer dans l'erreur.
    let unwrap = |data: &[u8], name: &str| -> Result<Vec<u8>, AssetError> {
        if data.first() == Some(&LZ10_MAGIC) {
            decompress_lz10(data).map_err(|source| AssetError::Lz10 {
                path: name.to_owned(),
                source,
            })
        } else {
            Ok(data.to_vec())
        }
    };

    if let Some(file) = rom.file(path) {
        return unwrap(file.data, path);
    }
    // Sinon : chercher une archive au début du chemin (`a/b.lz` puis `c.nsbmd`).
    for (i, _) in path.match_indices('/') {
        let (archive, inner) = (&path[..i], &path[i + 1..]);
        if let Some(file) = rom.file(archive) {
            let narc = Narc::from_bytes(unwrap(file.data, archive)?).map_err(|source| {
                AssetError::Narc {
                    path: archive.to_owned(),
                    source,
                }
            })?;
            let inner_file = narc
                .file(inner)
                .ok_or_else(|| AssetError::MissingInArchive {
                    archive: archive.to_owned(),
                    inner: inner.to_owned(),
                })?;
            return unwrap(inner_file.data, path);
        }
    }
    Err(AssetError::MissingFile(path.to_owned()))
}

/// Le fichier `inner` de l'archive NARC `archive` (décompressée au besoin), **tel quel** : sans
/// chercher à le décompresser. Pour les membres bruts dont le premier octet peut valoir
/// `0x10` par hasard (texels de saleté `.ntft` : [`plain_file`] les prendrait pour du LZ10).
pub fn archive_member(rom: &Rom, archive: &str, inner: &str) -> Result<Vec<u8>, AssetError> {
    let narc = Narc::from_bytes(plain_file(rom, archive)?).map_err(|source| AssetError::Narc {
        path: archive.to_owned(),
        source,
    })?;
    narc.file(inner)
        .map(|f| f.data.to_vec())
        .ok_or_else(|| AssetError::MissingInArchive {
            archive: archive.to_owned(),
            inner: inner.to_owned(),
        })
}
