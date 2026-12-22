//! La mémoire 2D de l'écran Items contre le jeu (EXP-067, Items, partie d1) : les états relevés
//! par `items_film.lua` (`traces/menus/items/items_<N>/`, `traces/menus/items_unlock/…`).
//!
//! d1a : les fonds de l'écran du haut (moteur B) posés comme le jeu (`ItemsTopArt::place`) :
//! toute la mémoire des fonds (128 Kio) et des palettes étendues (32 Kio), aux états où l'écran
//! est installé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::{repo_root, rom};

/// Les états relevés où Items est installé (après son fondu d'entrée, avant celui de sortie) :
/// film `items` (images 300 à 1 690, puis la réouverture, 1 960 à 2 140) et `items_unlock`
/// (300 à 2 690).
pub fn items_states() -> Vec<std::path::PathBuf> {
    let base = 1011;
    let mut out = Vec::new();
    for (film, frames) in [
        ("items", (300..=1690).chain(1960..=2140).collect::<Vec<_>>()),
        ("items_unlock", (300..=2690).collect()),
    ] {
        let dir = repo_root().join("traces/menus").join(film);
        for frame in frames {
            let path = dir.join(format!("items_{}", base + frame));
            if path.join("etat.txt").exists() {
                out.push(path);
            }
        }
    }
    out
}

/// Les plages où deux mémoires diffèrent, (début, fin) en octets.
pub fn spans(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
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
    let states = items_states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_items_top(rom).expect("fonds du haut");
    let mut bg = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x8000];
    art.place(&mut bg, &mut ext);
    // Témoin : les fonds du haut de System, posés à la place, diffèrent à chaque état.
    let mut witness_bg = vec![0u8; 0x20000];
    let mut witness_ext = vec![0u8; 0x8000];
    hadron_assets::load_system_top(rom)
        .expect("fonds de System")
        .place(&mut witness_bg, &mut witness_ext);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let game_ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        assert!(
            witness_bg != game_bg && witness_ext != game_ext,
            "{} : le témoin passe",
            state.display()
        );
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

/// La liste d'Items lue dans le catalogue, contre les captures des deux films : la sauvegarde du
/// développeur (drapeaux de la ligne `D` du carnet) et tous les objets (`0x0F` partout).
#[test]
fn the_item_list_matches_the_films() {
    let Some(rom) = rom() else { return };
    let names = |flags: &[u8]| -> Vec<String> {
        hadron_assets::item_rows(rom, flags)
            .expect("liste")
            .into_iter()
            .map(|r| r.name)
            .collect()
    };
    let mut flags = [0u8; 30];
    for k in [4, 8, 9, 12, 23] {
        flags[k] = 0x0F;
    }
    assert_eq!(
        names(&flags),
        [
            "Cleaning Cloth",
            "Garage",
            "School ID Badge",
            "Cell Phone",
            "School Map"
        ]
    );
    let all = names(&[0x0F; 30]);
    assert_eq!(all.len(), 29, "item_nd sans groupe");
    assert_eq!(
        all[..5],
        [
            "Bronze Trophy",
            "Silver Trophy",
            "Gold Trophy",
            "Tournament Award",
            "Cleaning Cloth"
        ]
    );
    // L'apostrophe droite : la police du jeu la dessine courbe.
    assert_eq!(all[28], "Father's Key");
}

/// d2a : les fonds de l'écran du bas (moteur A) posés comme le jeu (`ItemsBottomArt::place`) :
/// toute la mémoire des fonds (64 Kio) et la palette standard des fonds, aux états où l'écran
/// est installé.
#[test]
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = items_states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_items_bottom(rom).expect("fonds du bas");
    let mut bg = vec![0u8; 0x10000];
    let mut palette = vec![0u8; 0x400];
    art.place(&mut bg, &mut palette);
    // Témoin : sans la seconde copie de `item_back` (le pointeur avancé deux fois), la palette
    // diffère à chaque état.
    let mut once = palette.clone();
    once[0x180..0x200].copy_from_slice(&art.panel_palette[0x580..0x600]);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_a.bin")).expect("bg_a");
        let game_pal = std::fs::read(state.join("pal.bin")).expect("pal");
        assert_ne!(
            once[..0x200],
            game_pal[..0x200],
            "{} : le témoin passe",
            state.display()
        );
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&palette[..0x200], &game_pal[..0x200]) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!("{} : écarts {bad:x?}", state.display());
        }
    }
    eprintln!(
        "{} états : fonds du bas identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fonds du bas différents du jeu");
}
