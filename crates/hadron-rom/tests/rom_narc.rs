//! Tests d'intégration des archives NARC sur la vraie ROM USA.
//!
//! 1. **Cohérence interne** : chaque archive (fichier `*lz` qui se décompresse en `NARC`)
//!    s'ouvre ; la taille qu'elle annonce (octets 8–11) est la bonne ; chaque fichier
//!    de la `BTAF` porte un nom.
//! 2. **Oracle externe** : les modèles et animations (`BMD0`, `BCA0`, `BTA0`) rangés dans
//!    les archives sont identiques, octet pour octet, à des fichiers écrits par apicula.
//!
//! Sans ROM ou sans extraction, le test l'annonce et se termine sans rien vérifier.

use std::collections::HashSet;

use hadron_rom::{NARC_MAGIC, Narc, Rom, decompress_lz10};

use crate::files::{repo_root, rom};

/// Toutes les archives NARC de la ROM, ouvertes : (chemin dans la ROM, archive).
fn all_narcs(rom: &Rom) -> Vec<(String, Narc)> {
    rom.files()
        .filter(|file| file.path.ends_with("lz"))
        .map(|file| (file.path, decompress_lz10(file.data).expect("LZ10 valide")))
        .filter(|(_, bytes)| bytes.starts_with(NARC_MAGIC))
        .map(|(path, bytes)| {
            let announced = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
            assert_eq!(announced, bytes.len(), "{path} : taille annoncée fausse");
            let narc = Narc::from_bytes(bytes).unwrap_or_else(|e| panic!("{path} : {e}"));
            (path.to_owned(), narc)
        })
        .collect()
}

#[test]
fn every_narc_opens() {
    let Some(rom) = rom() else { return };
    let narcs = all_narcs(rom);

    // Relevé du 2026-11-14 (EXP-003) : 1 242 archives, toutes compressées en LZ10.
    assert_eq!(narcs.len(), 1242);

    let mut total = 0;
    for (path, narc) in &narcs {
        assert_eq!(
            narc.files().count(),
            narc.file_count(),
            "{path} : fichier sans nom"
        );
        total += narc.file_count();
    }
    eprintln!("{} archives, {total} fichiers à l'intérieur.", narcs.len());
    assert_eq!(total, 12_903);
}

#[test]
fn inner_models_match_apicula() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("extracted/apicula");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!(
            "Extraction apicula absente ({}) : test ignoré.",
            dir.display()
        );
        return;
    };
    let apicula: HashSet<Vec<u8>> = entries
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();

    let mut compared = 0;
    for (narc_path, narc) in all_narcs(rom) {
        for file in narc.files() {
            if [b"BMD0", b"BCA0", b"BTA0"]
                .iter()
                .any(|magic| file.data.starts_with(*magic))
            {
                assert!(
                    apicula.contains(file.data),
                    "{narc_path} → {} : absent chez apicula",
                    file.path
                );
                compared += 1;
            }
        }
    }
    eprintln!("{compared} fichiers d'archives identiques à ceux d'apicula.");
    assert_eq!(compared, 520);
}

/// Les 14 fichiers d'apicula que nous ne produisons pas (relevé du 2026-11-14).
///
/// Ce sont des variantes abîmées de modèles et d'animations rangés dans `stage/*.lz` :
/// même taille, 5 à 1 800 octets différents, absentes de la ROM telle quelle. Pour
/// `stage030_BEG`, notre version contient une suite régulière (0, 1, 2, 3… sur 2 octets)
/// que la variante casse, et apicula écrit aussi notre version (`stage030_BEG.003`).
/// Origine côté apicula : [INCONNU] (probablement un flux décodé sans ce qui le précède).
const APICULA_ARTEFACTS: [&str; 14] = [
    "empty_model_file.nsbmd",
    "empty_model_file.001.nsbmd",
    "empty_model_file.002.nsbmd",
    "empty_model_file.003.nsbmd",
    "empty_model_file.004.nsbmd",
    "stage029_HIT.001.nsbmd",
    "stage030_BEG.nsbca",
    "stage030_BEG.001.nsbca",
    "stage030_BEG.002.nsbca",
    "stage031_BEG.nsbca",
    "stage031_BEG.001.nsbca",
    "stage031_BEG.002.nsbca",
    "stage032_BEG.nsbca",
    "stage032_BEG.001.nsbca",
];

/// Dans l'autre sens : chaque fichier écrit par apicula se retrouve chez nous, soit
/// brut, soit comme fichier `*lz` décompressé, soit à l'intérieur d'une archive.
/// Seules exceptions : les 14 [`APICULA_ARTEFACTS`].
#[test]
fn apicula_finds_nothing_we_miss() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("extracted/apicula");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!(
            "Extraction apicula absente ({}) : test ignoré.",
            dir.display()
        );
        return;
    };

    // Nos contenus : fichiers bruts, fichiers `*lz` décompressés, fichiers des archives.
    let mut ours: HashSet<Vec<u8>> = HashSet::new();
    for file in rom.files() {
        ours.insert(file.data.to_vec());
        if file.path.ends_with("lz") {
            ours.insert(decompress_lz10(file.data).expect("LZ10 valide"));
        }
    }
    for (_, narc) in all_narcs(rom) {
        ours.extend(narc.files().map(|file| file.data.to_vec()));
    }

    let mut missing: Vec<String> = Vec::new();
    let mut total = 0;
    for entry in entries {
        let entry = entry.unwrap();
        total += 1;
        if !ours.contains(&std::fs::read(entry.path()).unwrap()) {
            missing.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    eprintln!(
        "{total} fichiers apicula, {} introuvables chez nous.",
        missing.len()
    );
    missing.sort();
    let mut expected = APICULA_ARTEFACTS.map(String::from).to_vec();
    expected.sort();
    assert_eq!(missing, expected);
}
