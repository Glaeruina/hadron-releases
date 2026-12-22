//! L'image de la carte posée dans la mémoire du moteur du haut, contre le jeu (EXP-065, partie
//! c3) : pour chaque état 2D relevé par `map_film.lua` (`traces/map/film/map_<N>/`), les tuiles,
//! les feuilles `high` et `low` et les palettes étendues de BG1 et BG2 doivent être celles du
//! jeu, octet pour octet.
//!
//! Image : le jeu a photographié sa « réserve » de petits carreaux et ses deux plans de pose ;
//! on remplit la nôtre depuis la ROM et on compare.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::path::PathBuf;

use hadron_assets::{load_map_picture, map_top};

use crate::files::{repo_root, rom};

const DIR: &str = "traces/map/film";

/// Les dossiers des états 2D relevés.
fn dumps() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(repo_root().join(DIR)) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("bg_b.bin").exists())
        .collect();
    dirs.sort();
    dirs
}

#[test]
fn the_map_memory_matches_the_game() {
    let Some(rom) = rom() else { return };
    let dirs = dumps();
    if dirs.is_empty() {
        eprintln!("{DIR}/map_* absents : test ignoré.");
        return;
    }
    let picture = load_map_picture(rom, "all_map000").expect("image de all_map000");
    let mut bg = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x8000];
    picture.place(&mut bg, &mut ext);
    // Les tuiles occupent 0x10000 octets : jusqu'aux tuiles de la mer (BG3, 0x18000).
    let regions = [
        ("high", map_top::HIGH_AT, 0x2000),
        ("low", map_top::LOW_AT, 0x2000),
        ("tuiles", map_top::TILES_AT, 0x10000),
    ];
    for dir in &dirs {
        let game_bg = std::fs::read(dir.join("bg_b.bin")).expect("bg_b.bin");
        let game_ext = std::fs::read(dir.join("extpal_H.bin")).expect("extpal_H.bin");
        for (name, at, len) in regions {
            assert!(
                bg[at..at + len] == game_bg[at..at + len],
                "{} : {name} diffère du jeu",
                dir.display()
            );
        }
        for at in [map_top::BG1_EXT_PALETTE_AT, map_top::BG2_EXT_PALETTE_AT] {
            assert!(
                ext[at..at + 0x2000] == game_ext[at..at + 0x2000],
                "{} : palette étendue en {at:#X} diffère du jeu",
                dir.display()
            );
        }
    }
    eprintln!(
        "{} états 2D : mémoire de la carte identique au jeu",
        dirs.len()
    );
}
