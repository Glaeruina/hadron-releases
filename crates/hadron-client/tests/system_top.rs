//! L'écran du haut de System contre le jeu (EXP-067, System, partie d1) : la mémoire 2D du
//! moteur B aux états relevés par `system_film.lua` (`traces/menus/system/system_<N>/`), les
//! séances rejouées tour par tour depuis le carnet (`traces/menus/system_tours/`).
//!
//! d1b : les textes (étiquettes des lignes, aide écrite lettre par lettre) : leurs tuiles et
//! leurs sprites (5 à 18).
//! d1c : les cellules : le curseur (sprite 75), les cellules (80 et suivants), les tuiles des
//! cellules et la palette étendue des sprites (couleur qui pulse comprise).
//! d1d : l'écran du haut rendu par notre moteur 2D contre les captures de BizHawk
//! (`traces/menus/system/<image>.png`), pixel par pixel, sur toutes les images des séances.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::system_scene::{TopMemory, text, top_image};

use crate::assets_common::{SYSTEM_TOURS_LOG, system_sessions};
use crate::files::{repo_root, rom, trace};

use crate::system_replay::{Replay, Shot, game_oam, replay, states, text_tiles, visible};

#[test]
fn the_top_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let texts = hadron_assets::load_system_texts(rom).expect("textes");
    let Replay { shots, .. } = replay(rom, &log);
    let (mut checked, mut same, mut before_first_redraw) = (0, 0, 0);
    for (frame, state) in states() {
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"));
        // La mémoire relevée à la fin de l'image N : celle du dernier tour dont le dessin a
        // commencé au plus tard à N − 3 (ses copies vers la mémoire vidéo ne passent qu'après
        // l'attente de `FrameEnd(2)`) `[CRA][CONFIRMÉ EXP-067]`.
        let ours = visible(&shots, frame, 3);
        if !ours.redrawn {
            before_first_redraw += 1;
            continue;
        }
        checked += 1;
        let tiles_ok = ours.text_tiles == text_tiles(&obj);
        let oam_ok = ours.oam[5..19] == oam[5..19];
        if tiles_ok && oam_ok {
            same += 1;
        } else {
            // Le nombre de lettres de l'aide qui reproduit le jeu, s'il y en a un.
            let (help, typed) = ours.help;
            let game_typed: Vec<usize> = (0..80)
                .filter(|&n| {
                    let mut mem = vec![0u8; 0x20000];
                    let canvas = hadron_client::text::Canvas {
                        width: text::HELP_SIZE.0,
                        height: text::HELP_SIZE.1,
                        slates: &text::HELP_SLATES,
                        ink: 8,
                        unit: 128,
                    };
                    canvas.print_typed(
                        &mut mem,
                        &texts.font,
                        &texts.helps[help],
                        hadron_client::text::Pitch::Proportional,
                        n,
                    );
                    mem[0x233 * 128..0x24F * 128] == obj[0x233 * 128..0x24F * 128]
                })
                .collect();
            eprintln!(
                "image {frame} (notre tour de l'image {}) : tuiles {}, sprites {} ; aide {help}, \
                 lettres : nous {typed}, jeu {game_typed:?}",
                ours.image,
                if tiles_ok { "ok" } else { "DIFFÉRENTES" },
                if oam_ok { "ok" } else { "DIFFÉRENTS" }
            );
        }
    }
    eprintln!(
        "{checked} états : textes du haut identiques sur {same} ({before_first_redraw} avant la première réécriture, laissés aux captures)"
    );
    assert!(checked > 0, "aucun état comparé");
    assert_eq!(same, checked, "textes du haut différents du jeu");
}

#[test]
fn the_top_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay {
        shots, cell_tiles, ..
    } = replay(rom, &log);
    let (mut checked, mut same) = (0, 0);
    for (frame, state) in states() {
        checked += 1;
        let obj = std::fs::read(state.join("obj_b.bin")).expect("obj_b");
        let ext = std::fs::read(state.join("extpal_I.bin")).expect("extpal_I");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"));
        let tiles_ok = cell_tiles == obj[..0x8000];
        // Le même calage que le texte : le dessin commencé au plus tard à N − 3.
        let ours = visible(&shots, frame, 3);
        let cursor_ok = ours.oam[75] == oam[75];
        let cells_ok = ours.oam[80..128] == oam[80..128];
        let palette_ok = ours.obj_palette == ext[..0x200];
        let ok = cursor_ok && cells_ok && palette_ok;
        if tiles_ok && ok {
            same += 1;
        } else {
            eprintln!(
                "image {frame} : tuiles {tiles_ok}, curseur {cursor_ok}, cellules {cells_ok}, palette {palette_ok}"
            );
        }
    }
    eprintln!("{checked} états : cellules du haut identiques sur {same}");
    assert!(checked > 0, "aucun état comparé");
    assert_eq!(same, checked, "cellules du haut différentes du jeu");
}

/// Notre mémoire du haut au tour `shot`, refaite sur `template` (fonds et tuiles des cellules
/// ne changent pas).
fn memory_of(template: &TopMemory, shot: &Shot) -> TopMemory {
    let mut top = template.clone();
    top.obj[0x221 * 128..0x24F * 128].copy_from_slice(&shot.text_tiles);
    top.oam.entries = shot.oam_full;
    top.obj_ext[..0x200].copy_from_slice(&shot.obj_palette);
    top
}

/// Le retard de la capture sur la fin d'image du tour qu'elle montre.
const LAG: i64 = 2;

#[test]
fn the_top_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay {
        shots,
        top: template,
        ..
    } = replay(rom, &log);
    let dir = repo_root().join("traces/menus/system");
    // Les images où l'écran System est montré : du premier dessin de chaque séance à sa fin.
    let sessions = system_sessions(&log);
    let mut frames = Vec::new();
    for (tours, end) in &sessions {
        frames.extend(tours[0].image + 1..=*end);
    }
    let (mut compared, mut same, mut bad) = (0, 0, Vec::new());
    for &frame in &frames {
        let Ok(capture) = image::open(dir.join(format!("{frame:05}.png"))) else {
            continue;
        };
        let capture = capture.to_rgba8().into_raw();
        let top = &capture[..256 * 192 * 4];
        compared += 1;
        // La capture de l'image N montre le dernier tour dont la fin d'image (`FrameEnd`, où
        // passent les écritures en file et les registres) est au plus tard à N − LAG. La
        // luminosité : celle que ce tour a écrite dans le registre. Avant le premier tour : la
        // mise en place, noire (−16).
        let k = shots.iter().rposition(|s| s.frame_end <= frame - LAG);
        let memory = k.map_or_else(|| template.clone(), |k| memory_of(&template, &shots[k]));
        let brightness = k.map_or(-16, |k| shots[k].register);
        let ours = top_image(&memory, brightness);
        if ours == top {
            same += 1;
        } else {
            let differ = ours
                .chunks(4)
                .zip(top.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            bad.push((frame, brightness, differ));
        }
    }
    eprintln!("{compared} captures de l'écran du haut ; identiques : {same}");
    eprintln!("écarts (image, notre luminosité, pixels) : {bad:?}");
    assert!(compared > 0, "aucune capture comparée");
    assert_eq!(same, compared, "écrans du haut différents des captures");
}
