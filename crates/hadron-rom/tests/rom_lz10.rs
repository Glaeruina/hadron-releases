//! Tests d'intégration de la décompression LZ10 sur la vraie ROM USA.
//!
//! Deux vérifications :
//! 1. **Cohérence interne** : chaque fichier `*lz` se décompresse sans erreur, à la
//!    taille annoncée ; quand le résultat a un en-tête Nitro (marque `FF FE` aux
//!    octets 4–5), la taille que le fichier annonce lui-même (octets 8–11) est la bonne.
//! 2. **Oracle externe** : les modèles et animations (`BMD0`, `BCA0`, `BTA0`) que nous
//!    décompressons sont identiques, octet pour octet, à des fichiers écrits par
//!    apicula (`extracted/apicula/`, EXP-004).
//!
//! Sans ROM ou sans extraction, le test l'annonce et se termine sans rien vérifier.

use std::collections::HashSet;

use hadron_rom::{Rom, decompress_lz10};

use crate::files::{repo_root, rom};

/// Taille décompressée annoncée par l'en-tête LZ10 (octets 1 à 3).
fn announced_size(compressed: &[u8]) -> usize {
    usize::from(compressed[1]) | usize::from(compressed[2]) << 8 | usize::from(compressed[3]) << 16
}

/// Tous les fichiers `*lz` de la ROM, décompressés : (chemin, octets).
fn decompress_all(rom: &Rom) -> Vec<(String, Vec<u8>)> {
    rom.files()
        .filter(|file| file.path.ends_with("lz"))
        .map(|file| {
            let out = decompress_lz10(file.data).unwrap_or_else(|e| panic!("{} : {e}", file.path));
            (file.path.to_owned(), out)
        })
        .collect()
}

#[test]
fn every_lz_file_is_consistent() {
    let Some(rom) = rom() else { return };
    let rom_files: Vec<_> = rom.files().filter(|f| f.path.ends_with("lz")).collect();
    let all = decompress_all(rom);

    // EXP-004 : 4 081 fichiers au suffixe `lz` dans la ROM USA.
    assert_eq!(all.len(), 4081);

    let mut nitro_checked = 0;
    for ((path, out), file) in all.iter().zip(&rom_files) {
        assert_eq!(
            out.len(),
            announced_size(file.data),
            "{path} : mauvaise taille"
        );

        if out.len() >= 12 && out[4..6] == [0xFF, 0xFE] {
            let self_size = u32::from_le_bytes(out[8..12].try_into().unwrap()) as usize;
            assert_eq!(self_size, out.len(), "{path} : taille Nitro incohérente");
            nitro_checked += 1;
        }
    }
    eprintln!(
        "{} fichiers décompressés, dont {nitro_checked} avec en-tête Nitro vérifié.",
        all.len()
    );
}

#[test]
fn models_match_apicula() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("extracted/apicula");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!(
            "Extraction apicula absente ({}) : test ignoré.",
            dir.display()
        );
        return;
    };

    // Tous les fichiers d'apicula, rangés par contenu : on demande seulement
    // « ce contenu existe-t-il chez apicula ? », quel que soit le nom.
    let apicula: HashSet<Vec<u8>> = entries
        .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
        .collect();

    let mut compared = 0;
    for (path, out) in decompress_all(rom) {
        if [b"BMD0", b"BCA0", b"BTA0"]
            .iter()
            .any(|magic| out.starts_with(*magic))
        {
            assert!(apicula.contains(&out), "{path} : absent chez apicula");
            compared += 1;
        }
    }
    eprintln!("{compared} fichiers identiques à ceux d'apicula.");
    // EXP-004 : 1 266 modèles + 753 animations squelettiques + 24 animations de texture.
    assert_eq!(compared, 1266 + 753 + 24);
}
