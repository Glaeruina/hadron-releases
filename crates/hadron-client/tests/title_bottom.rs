//! L'écran du bas de l'écran-titre contre le jeu (EXP-068, partie d2) : la mémoire 2D du
//! moteur B aux états relevés par `title_film.lua`, la scène rejouée tour par tour.
//!
//! d2a (rappel, jugé côté `hadron-assets`) : les fonds ; ici, rejoués par la scène.
//! d2b : les intitulés du sous-menu en lettres-sprites : les tuiles des lettres (`0x360` à
//! `0x39B`) et les cases d'OAM du système de texte (`0x14` à `0x4F`, entières si montrées, par
//! leur attribut 0 sinon), les palettes 10 et 11 des sprites.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::rom;
use crate::title_replay::bottom_at_states;

/// L'OAM du moteur B lue dans `oam.bin` (128 cases, trois attributs).
fn game_oam(oam: &[u8]) -> Vec<[u16; 3]> {
    (0..128)
        .map(|i| {
            let at = 0x400 + 8 * i;
            std::array::from_fn(|w| u16::from_le_bytes([oam[at + 2 * w], oam[at + 2 * w + 1]]))
        })
        .collect()
}

#[test]
fn the_bottom_backgrounds_and_labels_match_the_game() {
    let Some(rom) = rom() else { return };
    let states = bottom_at_states(rom);
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let mut differing = 0;
    for (state, ours) in &states {
        let bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"));
        let text = 0x360 * 128..0x39C * 128;
        let bg_ok = ours.bg == bg && ours.bg_ext == ext;
        let tiles_ok = ours.obj[text.clone()] == obj[text];
        let palettes_ok = ours.palette[0x340..0x380] == pal[0x740..0x780];
        let bad_oam: Vec<usize> = (0x14..0x50)
            .filter(|&i| {
                let mine = ours.oam.entries[i];
                if oam[i][0] == 0x00C0 {
                    mine[0] != oam[i][0]
                } else {
                    mine[..3] != oam[i][..]
                }
            })
            .collect();
        if !(bg_ok && tiles_ok && palettes_ok && bad_oam.is_empty()) {
            differing += 1;
            let first = bad_oam.first().copied();
            eprintln!(
                "{} : fonds {bg_ok}, tuiles {tiles_ok}, palettes {palettes_ok}, sprites {bad_oam:?} \
                 (nous {:04X?}, jeu {:04X?})",
                state.display(),
                first.map(|i| ours.oam.entries[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!(
        "{} états : fonds et intitulés du bas identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "écran du bas différent du jeu");
}

/// d2c1 : les cellules du bloc « appuie » (le cube, « Touch to Start!! ») : les tuiles des
/// sprites (cube et menu), les palettes étendues des sprites (clignotement et éclair compris),
/// les cases d'OAM 0 à `0x13` (entières si montrées, par leur attribut 0 sinon).
#[test]
fn the_press_cells_match_the_game() {
    let Some(rom) = rom() else { return };
    let states = bottom_at_states(rom);
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let mut differing = 0;
    for (state, ours) in &states {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"));
        let tiles = 0..0x3800 + 0xE400;
        let tiles_ok = ours.obj[tiles.clone()] == obj[tiles];
        let ext_at = ours
            .obj_ext
            .iter()
            .zip(&ext[..0x2000])
            .position(|(a, b)| a != b);
        let bad_oam: Vec<usize> = (0..0x14)
            .filter(|&i| {
                let mine = ours.oam.entries[i];
                if oam[i][0] == 0x00C0 {
                    mine[0] != oam[i][0]
                } else {
                    mine[..3] != oam[i][..]
                }
            })
            .collect();
        if !(tiles_ok && ext_at.is_none() && bad_oam.is_empty()) {
            differing += 1;
            let first = bad_oam.first().copied();
            eprintln!(
                "{} : tuiles {tiles_ok}, palettes {ext_at:x?}, sprites {bad_oam:?} (nous {:04X?}, jeu {:04X?})",
                state.display(),
                first.map(|i| ours.oam.entries[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!(
        "{} états : cellules du bloc « appuie » identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(
        differing, 0,
        "cellules du bloc « appuie » différentes du jeu"
    );
}

/// d2c2 : l'interface du menu (curseur, cases, surbrillances, boutons) : les cases d'OAM `0x50`
/// à `0x7F` (entières si montrées, par leur attribut 0 sinon) et les paramètres des groupes
/// affines employés (pulsation de la validation).
#[test]
fn the_menu_cells_match_the_game() {
    let Some(rom) = rom() else { return };
    let states = bottom_at_states(rom);
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let mut differing = 0;
    for (state, ours) in &states {
        let raw = std::fs::read(state.join("oam.bin")).expect("oam");
        let oam = game_oam(&raw);
        let word3 = |i: usize| u16::from_le_bytes([raw[0x400 + 8 * i + 6], raw[0x400 + 8 * i + 7]]);
        let bad_oam: Vec<usize> = (0x50..0x80)
            .filter(|&i| {
                let mine = ours.oam.entries[i];
                if oam[i][0] == 0x00C0 {
                    mine[0] != oam[i][0]
                } else {
                    mine[..3] != oam[i][..]
                }
            })
            .collect();
        // Les groupes que nos sprites mis à l'échelle emploient.
        let groups: std::collections::BTreeSet<usize> = (0x50..0x80)
            .filter(|&i| ours.oam.entries[i][0] & 0x0100 != 0)
            .map(|i| usize::from((ours.oam.entries[i][1] >> 9) & 0x1F))
            .collect();
        let bad_groups: Vec<usize> = groups
            .iter()
            .copied()
            .filter(|&g| (0..4).any(|k| ours.oam.entries[4 * g + k][3] != word3(4 * g + k)))
            .collect();
        if !(bad_oam.is_empty() && bad_groups.is_empty()) {
            differing += 1;
            let first = bad_oam.first().copied();
            eprintln!(
                "{} : sprites {bad_oam:?} (nous {:04X?}, jeu {:04X?}), groupes {bad_groups:?}",
                state.display(),
                first.map(|i| ours.oam.entries[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!(
        "{} états : interface du menu identique sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "interface du menu différente du jeu");
}

/// d2d : l'écran du bas rendu par notre moteur 2D contre les photos de BizHawk, pixel par
/// pixel, sur toutes les images des séances : la photo de l'image k montre la scène après le
/// dernier tour dont la fin d'image est passée au plus tard à k − 2, registres compris (portes,
/// mélanges, luminosité).
#[test]
#[ignore = "lent (≈ 19 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_bottom_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let art = crate::title_replay::Art::load(rom);
    let root = crate::files::repo_root();
    let (mut compared, mut same) = (0, 0);
    let mut bad = Vec::new();
    for (photos, tours) in crate::title_top::TITLE_FILMS {
        let Ok(text) = std::fs::read_to_string(root.join(tours).join("title.log")) else {
            eprintln!("{tours} absent : film ignoré.");
            continue;
        };
        for session in crate::title_replay::sessions(&text) {
            let last = session.tours.last().expect("un tour").frame_end;
            crate::title_replay::replay(&art, &session, |scene, end, next| {
                // Les photos que cette scène montre : de sa fin d'image + 2 à celle du tour
                // suivant + 2.
                let until = next.map_or(last + 2, |n| n + 2);
                let mut rendered = None;
                for frame in (end + 2).max(session.tours[0].image)..until {
                    let Ok(capture) =
                        image::open(root.join(photos).join(format!("{frame:05}.png")))
                    else {
                        continue;
                    };
                    let ours = rendered.get_or_insert_with(|| {
                        scene.bottom.image(i32::from(scene.screen.bright[1]))
                    });
                    compared += 1;
                    if ours[..] == capture.to_rgba8().into_raw()[256 * 192 * 4..] {
                        same += 1;
                    } else if bad.len() < 20 {
                        bad.push(format!("{photos} {frame}"));
                    }
                }
            });
        }
    }
    eprintln!("différentes (20 premières) : {bad:?}");
    eprintln!("{compared} photos : écran du bas identique sur {same}");
    assert_eq!(same, compared, "écran du bas différent des photos");
}
