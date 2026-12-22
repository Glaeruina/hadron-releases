//! La mémoire 2D de l'écran System contre le jeu (EXP-067, System, partie d1) : les 39 états
//! relevés par `system_film.lua` (`traces/menus/system/system_<N>/`).
//!
//! d1a : les fonds de l'écran du haut (moteur B) posés comme le jeu (`SystemTopArt::place`) :
//! toute la mémoire des fonds (128 Kio) et des palettes étendues (32 Kio), aux états où l'écran
//! System est installé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::{repo_root, rom};

/// Les états relevés où l'écran System est installé (après son ouverture, avant sa sortie) :
/// ceux de la première séance (images du film 280 à 1 400) et de la seconde (1 600 à 2 100).
fn system_states() -> Vec<std::path::PathBuf> {
    let base = 1011;
    let dir = repo_root().join("traces/menus/system");
    let mut out = Vec::new();
    for frame in (280..=1400).chain(1600..=2100) {
        let path = dir.join(format!("system_{}", base + frame));
        if path.join("etat.txt").exists() {
            out.push(path);
        }
    }
    out
}

/// Les plages où deux mémoires diffèrent, (début, fin) en octets.
fn spans(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in (0..a.len().min(b.len())).filter(|&i| a[i] != b[i]) {
        match out.last_mut() {
            Some((_, end)) if *end + 64 >= i => *end = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

#[test]
fn the_top_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = system_states();
    if states.is_empty() {
        eprintln!("traces/menus/system absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_system_top(rom).expect("fonds du haut");
    let mut bg = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x8000];
    art.place(&mut bg, &mut ext);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let game_ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        // La mémoire entière des fonds du moteur B et ses palettes étendues : le texte et les
        // cellules sont des sprites.
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&ext, &game_ext) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!("{} : écarts {bad:x?}", state.display());
        }
    }
    eprintln!(
        "{} états : fonds du haut identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fonds du haut différents du jeu");
}
