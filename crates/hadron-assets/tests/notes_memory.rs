//! La mémoire 2D de l'écran Notes contre le jeu (EXP-067, Notes, partie d) : les états relevés
//! par `notes_film.lua` (`traces/menus/notes/notes_<N>/`, `traces/menus/notes_unlock/…`).
//!
//! d1a : les fonds de l'écran du haut (moteur A) posés comme le jeu (`NotesScreenArt::place`) :
//! toute la mémoire des fonds du moteur A (128 Kio) et ses palettes étendues 2 et 3 (la banque
//! G), aux états où l'écran est installé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::path::PathBuf;

use crate::files::{repo_root, rom};

/// L'image de l'émulateur au départ des films (`explo-map.State`).
const BASE: i64 = 1011;
const FILMS: [&str; 2] = ["traces/menus/notes", "traces/menus/notes_unlock"];

/// Les états relevés pendant une séance de l'écran (entre ses lignes `A` et `E` du carnet).
pub fn notes_states() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for film in FILMS {
        let dir = repo_root().join(film);
        let Ok(log) = std::fs::read_to_string(dir.join("notes.log")) else {
            continue;
        };
        let mut sessions = Vec::new();
        let mut start = None;
        for line in log.lines() {
            let f: Vec<&str> = line.split(';').collect();
            match f[0] {
                "A" => start = f[1].parse::<i64>().ok(),
                "E" => {
                    if let (Some(a), Ok(e)) = (start.take(), f[1].parse::<i64>()) {
                        sessions.push((a, e));
                    }
                }
                _ => {}
            }
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut states: Vec<(i64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let n: i64 = name.strip_prefix("notes_")?.parse().ok()?;
                Some((n - BASE, e.path()))
            })
            .filter(|(n, _)| sessions.iter().any(|&(a, e)| *n > a && *n < e))
            .collect();
        states.sort();
        out.extend(states.into_iter().map(|(_, p)| p));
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
    let states = notes_states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_notes_top(rom).expect("fonds du haut");
    let mut bg = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x8000];
    art.place(&mut bg, &mut ext, &hadron_assets::notes_place::TOP_SLOTS);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_a.bin")).expect("bg_a");
        // La banque G : les emplacements 2 et 3 des palettes étendues des fonds du moteur A.
        let game_ext = std::fs::read(state.join("extpal_G.bin")).expect("extpal_G");
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&ext[0x4000..], &game_ext) {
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
