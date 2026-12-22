//! L'écran du haut de Battle Data contre le jeu (EXP-067, Battle Data, partie d1) : la mémoire 2D
//! du moteur B aux états relevés par `battle_data_film.lua`, les séances rejouées tour par tour.
//!
//! d1b : la fiche de joueur et les lignes de la liste : les sprites du texte (cases d'OAM 0 à
//! 89) et les tuiles qu'ils lisent.
//! d1c : les cellules : le curseur de la liste (cases 90 à 95), les cellules (96 à 127, onglets
//! compris), le groupe affine 0 (la barre de défilement), les tuiles des cellules et les palettes
//! étendues des sprites (la couleur qui pulse comprise).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::items_scene::{cells, top_text};

use crate::battle_data_replay::{flushed, replay, states};
use crate::files::rom;
use crate::items_replay::game_oam;

/// Les octets des tuiles que lisent les sprites `range` de l'OAM (16 couleurs, tuiles 1D par
/// unités de 128 octets) : les unités de bourrage des cases (« + 1 ») gardent des restes du tas
/// du jeu (`0x0226E00C`…), jamais montrés.
pub fn read_bytes(
    oam: &[[u16; 4]; 128],
    range: std::ops::Range<usize>,
) -> Vec<std::ops::Range<usize>> {
    const SIZES: [[(usize, usize); 4]; 3] = [
        [(1, 1), (2, 2), (4, 4), (8, 8)],
        [(2, 1), (4, 1), (4, 2), (8, 4)],
        [(1, 2), (1, 4), (2, 4), (4, 8)],
    ];
    range
        .filter(|&i| !hidden(&oam[i]))
        .map(|i| {
            let e = oam[i];
            let shape = usize::from(e[0] >> 14).min(2);
            let (w, h) = SIZES[shape][usize::from(e[1] >> 14)];
            let start = usize::from(e[2] & 0x3FF) * 128;
            start..start + w * h * 32
        })
        .collect()
}

/// Une case d'OAM rangée hors de l'écran.
pub fn hidden(entry: &[u16]) -> bool {
    entry[0] & 0xFF == 192 || entry[0] & 0x300 == 0x200
}

#[test]
fn the_top_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let text_oam = top_text::FIRST_OAM..top_text::FIRST_OAM + top_text::OAM_COUNT;
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        // Le dessin du dernier tour dont la fin d'image est passée au plus tard à N − 1 (Items).
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let differs = |i: usize| {
            let (a, b) = (&ours.top_oam[i], &oam[i]);
            !((hidden(a) && hidden(b)) || a[..3] == b[..3])
        };
        let first_oam = text_oam.clone().find(|&i| differs(i));
        let base = top_text::ICON_TILE * 128;
        let first_tile = read_bytes(&ours.top_oam, text_oam.clone())
            .into_iter()
            .flat_map(|r| r.clone())
            .find(|&at| ours.top_text_tiles[at - base] != obj[at])
            .map(|at| at - base);
        if first_oam.is_none() && first_tile.is_none() {
            same += 1;
        } else {
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?}, sprites {:?} \
                 (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{:#x}", t + top_text::ICON_TILE * 128)),
                first_oam,
                first_oam.map(|i| ours.top_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    // Témoin : le dessin de l'état d'avant (un autre onglet, une autre fiche, une autre ligne)
    // diffère du jeu sur des états. Le minutage, lui, est jugé par les captures (partie d1d) :
    // les états sont pris longtemps après chaque changement.
    let stale = states
        .windows(2)
        .filter(|w| {
            let ((film, before, _), (film_now, _, state)) = (&w[0], &w[1]);
            let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
            let base = top_text::ICON_TILE * 128;
            film == film_now
                && flushed(&shots, *film, *before - 1).is_some_and(|old| {
                    read_bytes(&old.top_oam, text_oam.clone())
                        .into_iter()
                        .flat_map(|r| r.clone())
                        .any(|at| old.top_text_tiles[at - base] != obj[at])
                })
        })
        .count();
    assert!(
        stale > 0,
        "le témoin passe : le juge ne voit pas les textes"
    );
    eprintln!(
        "{checked} états : textes du haut identiques sur {same} (témoin : {stale} différents avec l'état d'avant)"
    );
    assert_eq!(same, checked, "textes du haut différents du jeu");
}

#[test]
fn the_top_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let cell_oam = cells::CURSOR_OAM.0..128;
    let differs = |ours: &[[u16; 4]; 128], game: &[[u16; 4]; 128], i: usize| {
        let (a, b) = (&ours[i], &game[i]);
        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
    };
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
        let Some(ours) = flushed(&shots, *film, *frame - 1) else {
            continue;
        };
        checked += 1;
        let first_oam = cell_oam.clone().find(|&i| differs(&ours.top_oam, &oam, i));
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
    // Témoin : le dessin du tour fini à l'image N même diffère sur au moins un état (les
    // animations des cellules changent de page à chaque tour ou presque).
    let early = states
        .iter()
        .filter(|(film, frame, state)| {
            let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), true);
            flushed(&shots, *film, *frame)
                .is_some_and(|s| cell_oam.clone().any(|i| differs(&s.top_oam, &oam, i)))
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
