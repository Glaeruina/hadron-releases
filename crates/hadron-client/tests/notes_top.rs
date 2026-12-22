//! L'écran du haut de Notes contre le jeu (EXP-067, Notes, partie d1) : la mémoire 2D du moteur A
//! aux états relevés par `notes_film.lua`, les séances rejouées tour par tour depuis les carnets.
//!
//! d1b : les textes (titres des onglets, lignes de la liste) : les tuiles des cases de texte et
//! les sprites du texte (cases d'OAM 0 à 59).
//! d1c : les cellules : le curseur de la liste (cases 60 à 67), les cellules (68 à 127), le
//! groupe affine 0 (la barre de défilement), les tuiles des cellules et les palettes étendues
//! des sprites (la couleur qui pulse comprise).
//! d1d : l'écran du haut rendu par notre moteur 2D contre les captures de BizHawk
//! (`traces/menus/notes*/<image>.png`), pixel par pixel, sur toutes les images des séances ; et la
//! luminosité des fondus bloquants contre le registre relevé (lignes `B`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::rom;
use crate::notes_replay::{flushed, game_oam, replay, states, top_text_tiles};

// La mémoire relevée à la fin de l'image N montre l'OAM du dernier tour dont la fin d'image
// (`FrameEnd`) est passée au plus tard à N, et ce qu'il a mis en file (`QueueVramCopy` : la
// couleur qui pulse) au plus tard à N − 1 `[CRA][CONFIRMÉ EXP-067]`.

#[test]
fn the_top_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.top_text_tiles == top_text_tiles(&obj);
        let oam_ok = (0..60).all(|i| ours.top_oam[i][..3] == oam[i][..3]);
        if tiles_ok && oam_ok {
            same += 1;
        } else {
            let first_oam = (0..60).find(|&i| ours.top_oam[i][..3] != oam[i][..3]);
            let first_tile = ours
                .top_text_tiles
                .iter()
                .zip(top_text_tiles(&obj))
                .position(|(a, b)| *a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {:?}, sprites {:?} \
                 (nous {:04X?}, jeu {:04X?})",
                ours.image,
                first_tile.map(|t| format!("{:#x}", t + 0x18280)),
                first_oam,
                first_oam.map(|i| ours.top_oam[i]),
                first_oam.map(|i| oam[i]),
            );
        }
    }
    eprintln!("{checked} états : textes du haut identiques sur {same}");
    assert_eq!(same, checked, "textes du haut différents du jeu");
}

#[test]
fn the_top_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = states();
    if states.is_empty() {
        eprintln!("traces/menus/notes absent : test ignoré.");
        return;
    }
    let shots = replay(rom);
    let (mut checked, mut same) = (0, 0);
    for (film, frame, state) in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let ext = std::fs::read(state.join("extpal_F.bin")).expect("extpal_F");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"), false);
        let Some(ours) = flushed(&shots, *film, *frame) else {
            continue;
        };
        checked += 1;
        let tiles_ok = ours.top_cell_tiles == obj[..0x18000];
        // La couleur qui pulse : la scène la pose au tour suivant celui qui la calcule.
        let pulse = ours;
        let ext_ok = pulse.top_obj_ext == ext[..0x2000];
        // Une case cachée (attribut 0 = `0x00C0`) garde dans ses attributs 1 et 2 les restes d'un
        // tour antérieur, que les états relevés, espacés, ne situent pas : jugée par son seul
        // attribut 0 (les captures de d1d jugent l'image de chaque tour).
        let bad_oam: Vec<usize> = (60..128)
            .filter(|&i| {
                if oam[i][0] == 0x00C0 {
                    ours.top_oam[i][0] != oam[i][0]
                } else {
                    ours.top_oam[i][..3] != oam[i][..3]
                }
            })
            .collect();
        let affine_ok = (0..4).all(|i| ours.top_oam[i][3] == oam[i][3]);
        if tiles_ok && ext_ok && bad_oam.is_empty() && affine_ok {
            same += 1;
        } else {
            let first = bad_oam.first().copied();
            let ext_at = pulse.top_obj_ext.iter().zip(&ext).position(|(a, b)| a != b);
            eprintln!(
                "film {film}, image {frame} (notre tour de l'image {}) : tuiles {tiles_ok}, \
                 palettes {ext_at:?}, affine {affine_ok} ({:04X?} / {:04X?}), sprites {bad_oam:?} \
                 (nous {:04X?}, jeu {:04X?})",
                ours.image,
                (0..4).map(|i| ours.top_oam[i][3]).collect::<Vec<_>>(),
                (0..4).map(|i| oam[i][3]).collect::<Vec<_>>(),
                first.map(|i| ours.top_oam[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!("{checked} états : cellules du haut identiques sur {same}");
    assert_eq!(same, checked, "cellules du haut différentes du jeu");
}

#[test]
#[ignore = "lent (≈ 33 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_top_screen_matches_the_captures() {
    crate::notes_replay::judge_captures(crate::notes_replay::Screen::Top);
}
