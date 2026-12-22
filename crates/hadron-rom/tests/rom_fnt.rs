//! Tests d'intégration de la FNT sur la vraie ROM USA.
//!
//! Oracle : l'extraction de ndstool (EXP-002) dans `extracted/ndstool/data/`.
//! Sans ROM ou sans extraction, le test l'annonce et se termine sans rien vérifier.

use crate::files::{repo_root, rom};

/// 5 493 fichiers nommés ; les IDs 0 à 4 (overlays) n'ont pas de nom (EXP-002).
#[test]
fn named_files_cover_every_id_except_overlays() {
    let Some(rom) = rom() else { return };
    let mut ids: Vec<u16> = rom.files().map(|file| file.id).collect();
    assert_eq!(ids.len(), 5_493);
    ids.sort_unstable();
    let expected: Vec<u16> = (5..5_498).collect();
    assert_eq!(ids, expected);
}

/// Chaque fichier nommé existe au même chemin chez ndstool, avec le même contenu.
#[test]
fn named_files_match_ndstool_by_path() {
    let Some(rom) = rom() else { return };
    let data_dir = repo_root().join("extracted/ndstool/data");
    if !data_dir.exists() {
        eprintln!(
            "Extraction ndstool absente ({}) : test ignoré.",
            data_dir.display()
        );
        return;
    }

    let mut problems = Vec::new();
    for file in rom.files() {
        match std::fs::read(data_dir.join(file.path)) {
            Ok(theirs) if theirs == file.data => {}
            Ok(_) => problems.push(format!("contenu différent : {}", file.path)),
            Err(_) => problems.push(format!("absent chez ndstool : {}", file.path)),
        }
    }
    assert!(
        problems.is_empty(),
        "{} problèmes, dont : {:?}",
        problems.len(),
        &problems[..problems.len().min(5)]
    );
}

#[test]
fn finds_a_robo_model_by_path() {
    let Some(rom) = rom() else { return };
    let file = rom
        .file("model_hi/body_parts/AB_01_H.nsbmdlz")
        .expect("fichier présent");
    // Signature LZ10 puis `BMD0` vue lors du pré-examen d'EXP-004.
    assert_eq!(file.data[0], 0x10);
    assert_eq!(&file.data[5..9], b"BMD0");
}

/// La couche de remplacement : `file` et `files` rendent les octets remplacés, `file_data` (par
/// numéro) l'original ; un chemin inconnu n'est pas ajouté.
#[test]
fn replaced_files_shadow_the_rom() {
    // Une ROM à soi (celle des autres tests est partagée, en lecture seule).
    let Ok(bytes) = std::fs::read(crate::files::rom_path()) else {
        eprintln!("ROM absente : test ignoré.");
        return;
    };
    let mut rom = hadron_rom::Rom::from_bytes(bytes).expect("ROM lisible");
    let path = "msg/parts_name.cbmg";
    let id = rom.file(path).expect("fichier connu").id;
    assert!(rom.replace_file(path, b"remplace".to_vec()));
    assert_eq!(rom.file(path).unwrap().data, b"remplace");
    assert_eq!(rom.file(path).unwrap().id, id);
    let listed = rom.files().find(|f| f.path == path).unwrap();
    assert_eq!(listed.data, b"remplace");
    assert_ne!(rom.file_data(usize::from(id)).unwrap(), b"remplace");
    assert!(!rom.replace_file("msg/inconnu.cbmg", Vec::new()));
    assert!(rom.file("msg/inconnu.cbmg").is_none());
    // Une copie garde les remplacements ; retirés, l'original revient.
    let mut copy = rom.clone();
    assert_eq!(copy.file(path).unwrap().data, b"remplace");
    copy.clear_replacements();
    assert_eq!(
        copy.file(path).unwrap().data,
        rom.file_data(usize::from(id)).unwrap()
    );
}
