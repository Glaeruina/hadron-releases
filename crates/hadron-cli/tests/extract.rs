//! Jalon M0 : `hadron extract` produit **exactement** les mêmes fichiers que
//! `ndstool -x` (EXP-002) : même liste de chemins, mêmes octets.
//!
//! Le test lance le vrai exécutable `hadron`, comme on le ferait dans un terminal.
//! Sans ROM ou sans extraction ndstool, il l'annonce et se termine sans rien vérifier.

#[path = "../../hadron-rom/tests/files.rs"]
mod files;

use std::path::Path;
use std::process::Command;

use crate::files::{repo_root, rom_path};

/// Tous les fichiers sous `root`, en chemins relatifs avec `/`, triés.
fn list_files(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files.sort();
    files
}

#[test]
fn extraction_matches_ndstool() {
    let rom = rom_path();
    let oracle = repo_root().join("extracted/ndstool");
    if !rom.exists() || !oracle.exists() {
        eprintln!("ROM ou extraction ndstool absente : test ignoré.");
        return;
    }

    let out = std::env::temp_dir().join("hadron-extract-test");
    let _ = std::fs::remove_dir_all(&out);

    // `CARGO_BIN_EXE_hadron` : le chemin de l'exécutable, fourni par cargo aux tests.
    let status = Command::new(env!("CARGO_BIN_EXE_hadron"))
        .arg("extract")
        .arg(&rom)
        .arg(&out)
        .status()
        .expect("hadron lancé");
    assert!(status.success());

    let ours = list_files(&out);
    let theirs = list_files(&oracle);
    assert_eq!(ours, theirs, "listes de fichiers différentes");

    for relative in &theirs {
        let a = std::fs::read(out.join(relative)).unwrap();
        let b = std::fs::read(oracle.join(relative)).unwrap();
        assert!(a == b, "{relative} : contenu différent");
    }
    eprintln!("{} fichiers identiques à ndstool.", theirs.len());
    // 5 493 fichiers nommés + 5 overlays + 6 fichiers système.
    assert_eq!(theirs.len(), 5504);

    std::fs::remove_dir_all(&out).ok();
}
