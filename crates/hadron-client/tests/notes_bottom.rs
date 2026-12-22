//! L'écran du bas de Notes contre le jeu (EXP-067, Notes, partie d2) : la mémoire 2D du moteur B
//! aux états relevés par `notes_film.lua`, les séances rejouées tour par tour depuis les carnets.
//!
//! d2a : les fonds (toute la mémoire des fonds du moteur B, 128 Kio, et ses palettes étendues,
//! la banque H) : `down_char`, `down_bg3`, la carte de BG1 (`down_bg1_adv` avec le compteur de
//! pages dessiné en cases, ou `down_bg1_chr` en *Characters*) et les tuiles du compteur.
//!
//! d2b : les textes (la fiche de l'entrée, écrite 3 caractères par tour) : les tuiles des cases
//! de texte du bas et les sprites du texte (cases d'OAM 0 à 59 du moteur B).
//!
//! d2c1 : les cellules (flèches L et R des pages, cellules 2 et 3) : les tuiles de `char.NCGR`
//! en `0x10000`, les palettes étendues des sprites (banque I) et les cases d'OAM 76 à 127 du
//! moteur B.
//!
//! d2c3 : le portrait (ses tuiles au début de la mémoire des sprites du bas, sa palette dans
//! la palette étendue 0, ses sprites dans les cases 60 à 75).
//!
//! d2d : l'écran du bas rendu par notre moteur 2D contre les captures de BizHawk (moitié basse),
//! pixel par pixel, sur toutes les images des séances.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::rom;
use crate::notes_replay::{flushed, game_oam, replay, states, top_text_tiles};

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
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let (our_bg, our_ext) = &*ours.bottom;
        let mut bad = spans(our_bg, &bg);
        for (a, b) in spans(our_ext, &ext) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if bad.is_empty() {
            same += 1;
        } else {
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : écarts {bad:x?}",
                ours.image
            );
        }
    }
    eprintln!("{checked} états : fonds du bas identiques sur {same}");
    assert_eq!(same, checked, "fonds du bas différents du jeu");
}

#[test]
fn the_bottom_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.bottom_text_tiles == top_text_tiles(&obj);
        let bad_oam: Vec<usize> = (0..60)
            .filter(|&i| ours.bottom_oam[i][..3] != oam[i][..3])
            .collect();
        if tiles_ok && bad_oam.is_empty() {
            same += 1;
        } else {
            let first = bad_oam.first().copied();
            let first_tile = ours
                .bottom_text_tiles
                .iter()
                .zip(top_text_tiles(&obj))
                .position(|(a, b)| *a != b);
            // L'encre posée de part et d'autre : une lettre de plus ou de moins se voit.
            let ink = |t: &[u8]| t.iter().filter(|b| **b != 0).count();
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?} (encre {} / {}), \
                 sprites {bad_oam:?} (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{:#x}", t + 0x18280)),
                ink(&ours.bottom_text_tiles),
                ink(&top_text_tiles(&obj)),
                first.map(|i| ours.bottom_oam[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!("{checked} états : textes du bas identiques sur {same}");
    assert_eq!(same, checked, "textes du bas différents du jeu");
}

#[test]
fn the_bottom_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same, mut shown) = (0, 0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.bottom_cell_tiles[0x10000..] == obj[0x10000..0x18000];
        // La palette 0 est celle du portrait (`AdvPortraitQueueGfx`, partie d2c3) : jugées ici
        // les palettes 1 et suivantes (`plt.NCLR`, celles des cellules).
        let ext_ok = ours.bottom_obj_ext[0x200..] == ext[0x200..0x2000];
        // Une case cachée jugée par son seul attribut 0, comme en haut.
        let bad_oam: Vec<usize> = (0x4C..0x80)
            .filter(|&i| {
                if oam[i][0] == 0x00C0 {
                    ours.bottom_oam[i][0] != oam[i][0]
                } else {
                    ours.bottom_oam[i][..3] != oam[i][..3]
                }
            })
            .collect();
        if oam[0x4C][0] != 0x00C0 {
            shown += 1;
        }
        if tiles_ok && ext_ok && bad_oam.is_empty() {
            same += 1;
        } else {
            let first = bad_oam.first().copied();
            let ext_at = ours.bottom_obj_ext[0x200..]
                .iter()
                .zip(&ext[0x200..])
                .position(|(a, b)| a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {tiles_ok}, palettes {ext_at:?}, sprites {bad_oam:?} (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first.map(|i| ours.bottom_oam[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!(
        "{checked} états : cellules du bas identiques sur {same} ({shown} avec des cellules)"
    );
    // Témoin : des états montrent les flèches (sinon le test ne jugerait que des cases cachées).
    assert!(shown > 0, "aucun état avec les flèches des pages");
    assert_eq!(same, checked, "cellules du bas différentes du jeu");
}

#[test]
fn the_portrait_is_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same, mut shown) = (0, 0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.bottom_cell_tiles[..0x10000] == obj[..0x10000];
        let palette_ok = ours.bottom_obj_ext[..0x200] == ext[..0x200];
        let bad_oam: Vec<usize> = (0x3C..0x4C)
            .filter(|&i| {
                if oam[i][0] == 0x00C0 {
                    ours.bottom_oam[i][0] != oam[i][0]
                } else {
                    ours.bottom_oam[i][..3] != oam[i][..3]
                }
            })
            .collect();
        // Montré : un de ses sprites à l'écran (x < 256).
        if (0x3C..0x4C).any(|i| oam[i][0] != 0x00C0 && oam[i][1] & 0x1FF < 0x100) {
            shown += 1;
        }
        if tiles_ok && palette_ok && bad_oam.is_empty() {
            same += 1;
        } else {
            let first = bad_oam.first().copied();
            let tile_at = ours
                .bottom_cell_tiles
                .iter()
                .zip(&obj)
                .position(|(a, b)| a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {tile_at:x?}, \
                 palette {palette_ok}, sprites {bad_oam:x?} (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first.map(|i| ours.bottom_oam[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!("{checked} états : portrait identique sur {same} ({shown} avec le portrait montré)");
    assert!(shown > 0, "aucun état avec le portrait à l'écran");
    assert_eq!(same, checked, "portrait différent du jeu");
}

#[test]
#[ignore = "lent (≈ 32 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_bottom_screen_matches_the_captures() {
    crate::notes_replay::judge_captures(crate::notes_replay::Screen::Bottom);
}
