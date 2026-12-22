//! L'écran du bas de Battle Data contre le jeu (EXP-067, Battle Data, partie d2) : la mémoire 2D
//! du moteur A aux états relevés par `battle_data_film.lua`, les séances rejouées tour par tour.
//!
//! d2b : le nom et la description de la pièce (`GarageInfoWritePartText`) : les sprites du texte
//! (cases d'OAM `0x20` à `0x7F`) et les tuiles qu'ils lisent.
//! d2c : le panneau (icône, jauges, étiquette du style, badge) : les cases d'OAM 0 à `0x1F`,
//! la mémoire des sprites sous les cases de texte, les palettes standard et étendues des sprites.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::items_scene::bottom_text;

use crate::battle_data_replay::{flushed, replay, states};
use crate::battle_data_top::{hidden, read_bytes};
use crate::files::rom;
use crate::items_replay::game_oam;

#[test]
fn the_bottom_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let text_oam = bottom_text::FIRST_OAM..bottom_text::FIRST_OAM + bottom_text::OAM_COUNT;
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let first_oam = text_oam.clone().find(|&i| {
            let (a, b) = (&ours.bottom_oam[i], &oam[i]);
            !((hidden(a) && hidden(b)) || a[..3] == b[..3])
        });
        let first_tile = read_bytes(&ours.bottom_oam, text_oam.clone())
            .into_iter()
            .flat_map(|r| r.clone())
            .find(|&at| ours.bottom_obj[at] != obj[at]);
        if first_oam.is_none() && first_tile.is_none() {
            same += 1;
        } else {
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?}, sprites {:?} \
                 (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{t:#x}")),
                first_oam,
                first_oam.map(|i| ours.bottom_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    // Témoin : le dessin de l'état d'avant (une autre pièce) diffère du jeu sur des états.
    let stale = states
        .windows(2)
        .filter(|w| {
            let ((film, before, _), (film_now, _, state)) = (&w[0], &w[1]);
            let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
            film == film_now
                && flushed(&shots, *film, *before - 1).is_some_and(|old| {
                    read_bytes(&old.bottom_oam, text_oam.clone())
                        .into_iter()
                        .flat_map(|r| r.clone())
                        .any(|at| old.bottom_obj[at] != obj[at])
                })
        })
        .count();
    assert!(
        stale > 0,
        "le témoin passe : le juge ne voit pas les textes"
    );
    eprintln!(
        "{checked} états : textes du bas identiques sur {same} (témoin : {stale} différents avec l'état d'avant)"
    );
    assert_eq!(same, checked, "textes du bas différents du jeu");
}

#[test]
fn the_bottom_panel_is_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let differs = |ours: &[[u16; 4]; 128], game: &[[u16; 4]; 128], i: usize| {
        let (a, b) = (&ours[i], &game[i]);
        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
    };
    let cells = bottom_text::FIRST_TILE * 128;
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let ext = std::fs::read(state.join("extpal_G.bin")).expect("extpal_G");
        let pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let first_oam = (0..bottom_text::FIRST_OAM).find(|&i| differs(&ours.bottom_oam, &oam, i));
        let tiles_ok = ours.bottom_obj[..cells] == obj[..cells];
        let pal_ok = ours.bottom_palette[0x200..0x400] == pal[0x200..0x400];
        let ext_ok = ours.bottom_obj_ext[..] == ext[..ours.bottom_obj_ext.len()];
        if first_oam.is_none() && tiles_ok && pal_ok && ext_ok {
            same += 1;
        } else {
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : sprites {:?} (nous {:04X?}, jeu {:04X?}), tuiles {tiles_ok}, palette {pal_ok}, étendues {ext_ok}",
                ours.image,
                first_oam,
                first_oam.map(|i| ours.bottom_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    // Témoin : le panneau de l'état d'avant (un autre genre, d'autres jauges) diffère du jeu.
    let stale = states
        .windows(2)
        .filter(|w| {
            let ((film, before, _), (film_now, _, state)) = (&w[0], &w[1]);
            let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
            film == film_now
                && flushed(&shots, *film, *before - 1).is_some_and(|old| {
                    (0..bottom_text::FIRST_OAM).any(|i| differs(&old.bottom_oam, &oam, i))
                })
        })
        .count();
    assert!(
        stale > 0,
        "le témoin passe : le juge ne voit pas le panneau"
    );
    eprintln!(
        "{checked} états : panneau du bas identique sur {same} (témoin : {stale} différents avec l'état d'avant)"
    );
    assert_eq!(same, checked, "panneau du bas différent du jeu");
}
