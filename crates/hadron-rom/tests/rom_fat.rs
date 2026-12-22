//! Tests d'intégration de la FAT sur la vraie ROM USA.
//!
//! Oracle : l'extraction de ndstool (EXP-002) dans `extracted/ndstool/`.
//! Sans ROM ou sans extraction, le test l'annonce et se termine sans rien vérifier.

use std::path::Path;

use crate::files::{repo_root, rom};

#[test]
fn fat_has_one_entry_per_file() {
    let Some(rom) = rom() else { return };
    // 5 493 fichiers nommés + 5 overlays (EXP-002).
    assert_eq!(rom.file_count(), 5_498);
}

/// Chaque fichier découpé par notre FAT existe, identique, dans l'extraction ndstool.
///
/// Les noms ne sont pas encore connus (il faut la FNT) : on compare donc les deux
/// collections **triées par contenu**. Si elles sont égales, chaque fichier a son jumeau.
#[test]
fn fat_files_match_ndstool_extraction() {
    let Some(rom) = rom() else { return };
    let ndstool = repo_root().join("extracted/ndstool");
    if !ndstool.exists() {
        eprintln!(
            "Extraction ndstool absente ({}) : test ignoré.",
            ndstool.display()
        );
        return;
    }

    let mut ours: Vec<&[u8]> = (0..rom.file_count())
        .map(|id| rom.file_data(id).expect("ID valide"))
        .collect();

    let mut theirs: Vec<Vec<u8>> = Vec::new();
    collect_files(&ndstool.join("data"), &mut theirs);
    collect_files(&ndstool.join("overlay"), &mut theirs);

    assert_eq!(ours.len(), theirs.len(), "nombre de fichiers différent");

    ours.sort_unstable();
    theirs.sort_unstable();
    let mismatches = ours
        .iter()
        .zip(&theirs)
        .filter(|(a, b)| **a != b.as_slice())
        .count();
    assert_eq!(mismatches, 0, "{mismatches} fichiers diffèrent de ndstool");
}

/// Ajoute à `out` le contenu de tous les fichiers sous `dir`, sous-dossiers compris.
fn collect_files(dir: &Path, out: &mut Vec<Vec<u8>>) {
    for entry in std::fs::read_dir(dir).expect("dossier lisible") {
        let path = entry.expect("entrée lisible").path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(std::fs::read(&path).expect("fichier lisible"));
        }
    }
}
