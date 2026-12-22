//! L'écran du bas d'Items contre le jeu (EXP-067, Items, partie d2) : la mémoire 2D du moteur A
//! aux états relevés par `items_film.lua`, les séances rejouées tour par tour depuis les carnets
//! (même minutage que le haut : le dessin du tour fini au plus tard à l'image N − 1).
//!
//! d2b : le texte de la pièce (nom dans sa plaque, description écrite 3 caractères par tour) :
//! les tuiles des cases de texte et les sprites du texte (cases d'OAM `0x20` à `0x7F`).
//! d2c : le panneau : le badge (cases d'OAM 0 à `0x1F`), les tuiles des sprites, leurs
//! palettes (standard et étendues) et la palette standard des fonds, la place de BG2 et BG3
//! (registres `BG2VOFS` et `BG3Y` relevés), qui glissent en caméra libre.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::items_scene::bottom_text;

use crate::files::rom;
use crate::items_replay::{bottom_text_tiles, flushed, game_oam, replay, states};

/// Une case d'OAM rangée hors de l'écran (y = 192, ou cachée).
fn hidden(entry: &[u16]) -> bool {
    entry[0] & 0xFF == 192 || entry[0] & 0x300 == 0x200
}

#[test]
fn the_bottom_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let text_oam = bottom_text::FIRST_OAM..bottom_text::FIRST_OAM + bottom_text::OAM_COUNT;
    let differs = |ours: &[[u16; 4]; 128], game: &[[u16; 4]; 128], i: usize| {
        let (a, b) = (&ours[i], &game[i]);
        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
    };
    let (mut checked, mut same, mut late) = (0, 0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let game_tiles = bottom_text_tiles(&obj);
        // Témoin : le dessin du tour d'avant (la description y a 3 caractères de moins).
        if flushed(&shots, *film, ours.frame_end - 1)
            .is_some_and(|before| before.bottom_text_tiles != game_tiles)
        {
            late += 1;
        }
        let tiles_ok = ours.bottom_text_tiles == game_tiles;
        let first_oam = text_oam
            .clone()
            .find(|&i| differs(&ours.bottom_oam, &oam, i));
        if tiles_ok && first_oam.is_none() {
            same += 1;
        } else {
            let first_tile = ours
                .bottom_text_tiles
                .iter()
                .zip(&game_tiles)
                .position(|(a, b)| a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?}, sprites \
                 {first_oam:?} (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{:#x}", t + bottom_text::FIRST_TILE * 128)),
                first_oam.map(|i| ours.bottom_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    assert!(
        late > 0,
        "le témoin passe : le juge ne voit pas le minutage"
    );
    eprintln!(
        "{checked} états : textes du bas identiques sur {same} (témoin : {late} différents un \
         tour plus tôt)"
    );
    assert_eq!(same, checked, "textes du bas différents du jeu");
}

/// Un registre du moteur A relevé dans `etat.txt` (ligne `R;A;<adresse>;<nom>;<valeur>`).
fn register(state: &std::path::Path, name: &str) -> u16 {
    std::fs::read_to_string(state.join("etat.txt"))
        .expect("etat")
        .lines()
        .find_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f.len() > 4 && f[0] == "R" && f[1] == "A" && f[3] == name)
                .then(|| u16::from_str_radix(f[4], 16).expect("hexa"))
        })
        .unwrap_or_else(|| panic!("{name} absent"))
}

#[test]
fn the_bottom_panel_is_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same, mut slid) = (0, 0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let ext = std::fs::read(state.join("extpal_G.bin")).expect("extpal_G");
        let pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let bg2 = register(state, "BG2VOFS") as i16 as i32;
        let bg3 = (u32::from(register(state, "BG3Y_L"))
            | u32::from(register(state, "BG3Y_H")) << 16) as i32
            >> 8;
        slid += usize::from(bg2 != 0);
        let first_oam = (0..0x20).find(|&i| {
            let (a, b) = (&ours.bottom_oam[i], &oam[i]);
            !((hidden(a) && hidden(b)) || a[..3] == b[..3])
        });
        let tiles_ok = ours.bottom_cell_tiles[..] == obj[..ours.bottom_cell_tiles.len()];
        let ext_ok = ours.bottom_obj_ext[..] == ext[..ours.bottom_obj_ext.len()];
        let first_pal = ours
            .bottom_palette
            .iter()
            .zip(&pal[..0x400])
            .position(|(a, b)| a != b);
        let scroll_ok = (ours.bg2_y, ours.bg3_y) == (bg2, bg3);
        if first_oam.is_none() && tiles_ok && ext_ok && first_pal.is_none() && scroll_ok {
            same += 1;
        } else {
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : sprites {first_oam:?} \
                 (nous {:04X?}, jeu {:04X?}), tuiles {tiles_ok}, palettes étendues {ext_ok}, \
                 palette {first_pal:x?}, fonds nous {:?} jeu {:?}",
                ours.image,
                first_oam.map(|i| ours.bottom_oam[i]),
                first_oam.map(|i| oam[i]),
                (ours.bg2_y, ours.bg3_y),
                (bg2, bg3),
            );
        }
    }
    assert!(
        slid > 0,
        "aucun état en caméra libre : le glissement n'est pas jugé"
    );
    eprintln!("{checked} états : panneau du bas identique sur {same} ({slid} en caméra libre)");
    assert_eq!(same, checked, "panneau du bas différent du jeu");
}
