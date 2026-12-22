//! L'OAM du menu du Garage contre le jeu (EXP-067, Garage, G1 partie d) : aux états relevés par
//! `garage_film.lua`, les sprites de l'objet du menu, sur les deux écrans (moteur B : cases 0 à
//! 47 ; moteur A : toutes), les séances rejouées tour par tour.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::battle_data_top::{hidden, read_bytes};
use crate::files::rom;
use crate::garage_replay::{flushed, replay, states};
use crate::items_replay::game_oam;

/// L'OAM relevé à la fin d'une image est celle du tour dont la fin d'image est **avant** cette
/// image (`flushed`) : réglé sur le curseur (image 2860), à confirmer par les captures.
///
/// Les écarts entre deux OAM sur `range` : une case cachée des deux côtés est égale.
fn differences(
    ours: &[[u16; 4]; 128],
    game: &[[u16; 4]; 128],
    range: std::ops::Range<usize>,
) -> Vec<(usize, [u16; 3], [u16; 3])> {
    range
        .filter_map(|i| {
            let (a, b) = (&ours[i], &game[i]);
            let same = (hidden(a) && hidden(b)) || a[..3] == b[..3];
            (!same).then(|| (i, [a[0], a[1], a[2]], [b[0], b[1], b[2]]))
        })
        .collect()
}

#[test]
fn the_menu_sprites_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let mut bad = 0;
    for (film, frame, state) in &states {
        let raw = std::fs::read(state.join("oam.bin")).expect("oam");
        let Some(shot) = flushed(&shots, *film, *frame) else {
            continue;
        };
        let top = differences(&shot.top.entries, &game_oam(&raw, true), 0..48);
        let bottom = differences(&shot.bottom.entries, &game_oam(&raw, false), 0..128);
        if !top.is_empty() || !bottom.is_empty() {
            bad += 1;
            eprintln!("film {film}, image {frame} : haut {top:x?} ; bas {bottom:x?}");
        }
    }
    eprintln!(
        "{} états : OAM du menu identique sur {}",
        states.len(),
        states.len() - bad
    );
    assert_eq!(bad, 0, "OAM du menu différente du jeu");
}

/// Les textes du haut (noms des pièces, intitulés, diorama) : les sprites du texte (cases 48 à
/// 127 du moteur B) et les tuiles qu'ils lisent.
#[test]
fn the_top_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let mut bad = 0;
    for (film, frame, state) in &states {
        let raw = std::fs::read(state.join("oam.bin")).expect("oam");
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let Some(shot) = flushed(&shots, *film, *frame) else {
            continue;
        };
        let game = game_oam(&raw, true);
        let oam = differences(&shot.top.entries, &game, 48..128);
        let tiles: Vec<_> = read_bytes(&game, 48..128)
            .into_iter()
            .filter(|r| obj[r.clone()] != shot.obj_b[r.clone()])
            .collect();
        if !oam.is_empty() || !tiles.is_empty() {
            bad += 1;
            eprintln!("film {film}, image {frame} : OAM {oam:x?} ; tuiles {tiles:x?}");
        }
    }
    eprintln!(
        "{} états : textes du haut identiques sur {}",
        states.len(),
        states.len() - bad
    );
    assert_eq!(bad, 0, "textes du haut différents du jeu");
}
