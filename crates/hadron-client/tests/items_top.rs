//! L'écran du haut d'Items contre le jeu (EXP-067, Items, partie d1) : la mémoire 2D du moteur B
//! aux états relevés par `items_film.lua`, les séances rejouées tour par tour depuis les carnets.
//!
//! d1b : les lignes de la liste : les tuiles des cases de texte et les sprites du texte (cases
//! d'OAM 0 à 89).
//! d1c : les cellules : le curseur de la liste (cases 90 à 95), les cellules (96 à 127), le
//! groupe affine 0 (la barre de défilement), les tuiles des cellules et les palettes étendues
//! des sprites (la couleur qui pulse comprise).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::items_scene::{cells, top_text};

use crate::files::rom;
use crate::items_replay::{flushed, game_oam, replay, states, top_text_tiles};

// La mémoire relevée à la fin de l'image N montre le dessin (OAM, cases de texte, couleur qui
// pulse) du dernier tour dont la fin d'image (`FrameEnd`, ligne `R`) est passée au plus tard à
// N − 1 `[CRA][CONFIRMÉ EXP-067]` : avec « au plus tard à N », les deux états pris à l'image même
// d'une fin de tour où une animation change de page (le curseur à 1 266, la flèche du bas à 560)
// montrent la page d'avant.

/// Une case d'OAM rangée hors de l'écran (y = 192 : `OamManagersClearAll`, ou notre `HIDDEN`).
fn hidden(entry: &[u16]) -> bool {
    entry[0] & 0xFF == 192 || entry[0] & 0x300 == 0x200
}

#[test]
fn the_top_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let text_oam = top_text::FIRST_OAM..top_text::FIRST_OAM + top_text::OAM_COUNT;
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.top_text_tiles == top_text_tiles(&obj);
        let oam_ok = text_oam.clone().all(|i| {
            let (a, b) = (&ours.top_oam[i], &oam[i]);
            (hidden(a) && hidden(b)) || a[..3] == b[..3]
        });
        if tiles_ok && oam_ok {
            same += 1;
        } else {
            let first_oam = text_oam.clone().find(|&i| {
                let (a, b) = (&ours.top_oam[i], &oam[i]);
                !((hidden(a) && hidden(b)) || a[..3] == b[..3])
            });
            let first_tile = ours
                .top_text_tiles
                .iter()
                .zip(top_text_tiles(&obj))
                .position(|(a, b)| *a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?}, sprites {:?} \
                 (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{:#x}", t + top_text::FIRST_TILE * 128)),
                first_oam,
                first_oam.map(|i| ours.top_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    // Témoin : le dessin d'un tour plus tôt diffère sur les états pris juste après un pas.
    let late = states
        .iter()
        .filter(|(film, frame, state)| {
            let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
            let Some(now) = flushed(&shots, *film, *frame) else {
                return false;
            };
            flushed(&shots, *film, now.frame_end - 1)
                .is_some_and(|before| before.top_text_tiles != top_text_tiles(&obj))
        })
        .count();
    assert!(
        late > 0,
        "le témoin passe : le juge ne voit pas le minutage"
    );
    eprintln!(
        "{checked} états : textes du haut identiques sur {same} (témoin : {late} différents un tour plus tôt)"
    );
    assert_eq!(same, checked, "textes du haut différents du jeu");
}

#[test]
fn the_top_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let cell_oam = cells::CURSOR_OAM.0..128;
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let differs = |i: usize| {
            let (a, b) = (&ours.top_oam[i], &oam[i]);
            !((hidden(a) && hidden(b)) || a[..3] == b[..3])
        };
        let first_oam = cell_oam.clone().find(|&i| differs(i));
        let affine_ok = (0..4).all(|k| ours.top_oam[k][3] == oam[k][3]);
        let tiles_ok = ours.top_cell_tiles[..] == obj[..ours.top_cell_tiles.len()];
        let ext_ok = ours.top_obj_ext[..] == ext[..ours.top_obj_ext.len()];
        if first_oam.is_none() && affine_ok && tiles_ok && ext_ok {
            same += 1;
        } else {
            let first_ext = ours.top_obj_ext.iter().zip(&ext).position(|(a, b)| a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : sprites {:?} (nous {:04X?}, jeu {:04X?}), affine {affine_ok}, tuiles {tiles_ok}, palettes {first_ext:?}",
                ours.image,
                first_oam,
                first_oam.map(|i| ours.top_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    // Témoin : le dessin du tour fini à l'image N même diffère sur au moins un état.
    let early = states
        .iter()
        .filter(|(film, frame, state)| {
            let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
            flushed(&shots, *film, *frame).is_some_and(|s| {
                cell_oam.clone().any(|i| {
                    let (a, b) = (&s.top_oam[i], &oam[i]);
                    !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                })
            })
        })
        .count();
    assert!(
        early > 0,
        "le témoin passe : le juge ne voit pas le minutage"
    );
    eprintln!(
        "{checked} états : cellules du haut identiques sur {same} (témoin : {early} différents avec le tour fini à l'image même)"
    );
    assert_eq!(same, checked, "cellules du haut différentes du jeu");
}
