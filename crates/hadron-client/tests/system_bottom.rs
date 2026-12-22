//! L'écran du bas de System contre le jeu (EXP-067, System, partie d2) : la mémoire 2D du
//! moteur A aux états relevés par `system_film.lua` (`traces/menus/system/system_<N>/`), les
//! séances rejouées tour par tour (`system_replay`).
//!
//! d2a : les fonds : toute la mémoire des fonds (128 Kio), les palettes étendues des fonds
//! (banque G : emplacements 2 et 3) et `DISPCNT`, selon la ligne choisie.
//!
//! d2b : les textes (schéma des touches, phrase du stylet) : leurs tuiles et leurs sprites (32
//! et suivants).
//!
//! d2c : les cellules (titre *TYPE-x*, étiquettes des vignettes) : sprites 0 à 19, tuiles et
//! palettes standard des sprites.
//!
//! d2d : l'écran du bas rendu par notre moteur 2D contre les captures de BizHawk
//! (`traces/menus/system/<image>.png`, moitié basse), pixel par pixel, sur toutes les images des
//! séances.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::system_scene::{BottomMemory, bottom_image};

use crate::assets_common::{SYSTEM_TOURS_LOG, system_sessions};
use crate::files::{repo_root, rom, trace};
use crate::system_replay::{Replay, Shot, replay, states, visible};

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

/// `DISPCNT` du moteur A lu dans `etat.txt` (lignes `R;A;00;DISPCNT_L` et `R;A;02;DISPCNT_H`).
fn game_dispcnt(etat: &str) -> u32 {
    let half = |name: &str| -> u32 {
        etat.lines()
            .find(|l| l.starts_with("R;A;") && l.split(';').nth(3) == Some(name))
            .and_then(|l| u32::from_str_radix(l.split(';').nth(4)?, 16).ok())
            .unwrap_or(0)
    };
    half("DISPCNT_L") | half("DISPCNT_H") << 16
}

#[test]
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay { shots, bottom, .. } = replay(rom, &log);
    let (mut checked, mut same) = (0, 0);
    for (frame, state) in states() {
        checked += 1;
        let bg = std::fs::read(state.join("bg_a.bin")).expect("bg_a");
        let ext = std::fs::read(state.join("extpal_G.bin")).expect("extpal_G");
        let etat = std::fs::read_to_string(state.join("etat.txt")).expect("etat");
        // Le calage de la mémoire relevée : le dessin commencé au plus tard à N − 3.
        let ours = visible(&shots, frame, 3);
        let mut our_bg = bottom.bg.clone();
        our_bg[..0x2000].copy_from_slice(&ours.bottom_maps);
        let bg_bad = spans(&our_bg, &bg);
        let ext_ok = bottom.bg_ext == ext;
        let dispcnt_ok = ours.bottom_dispcnt == game_dispcnt(&etat);
        if bg_bad.is_empty() && ext_ok && dispcnt_ok {
            same += 1;
        } else {
            eprintln!(
                "image {frame} : fonds {bg_bad:x?}, palettes {ext_ok}, DISPCNT nous {:08X} jeu {:08X}",
                ours.bottom_dispcnt,
                game_dispcnt(&etat)
            );
        }
    }
    eprintln!("{checked} états : fonds du bas identiques sur {same}");
    assert!(checked > 0, "aucun état comparé");
    assert_eq!(same, checked, "fonds du bas différents du jeu");
}

/// Une case d'OAM du moteur A lue dans `oam.bin`.
fn game_entry(oam: &[u8], i: usize) -> [u16; 3] {
    let at = 8 * i;
    std::array::from_fn(|w| u16::from_le_bytes([oam[at + 2 * w], oam[at + 2 * w + 1]]))
}

/// Une case montrée : ni désactivée (bit 9 sans le bit 8), ni rangée sous l'écran (y = 192).
fn shown(e: [u16; 3]) -> bool {
    let disabled = e[0] & 0x0300 == 0x0200;
    !disabled && e[0] & 0xFF != 0xC0
}

#[test]
fn the_bottom_texts_are_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay { shots, .. } = replay(rom, &log);
    let (mut checked, mut same) = (0, 0);
    for (frame, state) in states() {
        checked += 1;
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let oam = std::fs::read(state.join("oam.bin")).expect("oam");
        let ours = visible(&shots, frame, 3);
        let tiles_ok = ours.bottom_text_tiles == obj[0x2D0 * 64..0x330 * 64];
        let mut bad = Vec::new();
        for i in 32..96 {
            let game = game_entry(&oam, i);
            let our = ours.bottom_oam[i];
            let our = [our[0], our[1], our[2]];
            if shown(game) != shown(our) || (shown(game) && game != our) {
                bad.push((i, our, game));
            }
        }
        if tiles_ok && bad.is_empty() {
            same += 1;
        } else {
            eprintln!("image {frame} : tuiles {tiles_ok}, sprites différents {bad:04X?}");
        }
    }
    eprintln!("{checked} états : textes du bas identiques sur {same}");
    assert!(checked > 0, "aucun état comparé");
    assert_eq!(same, checked, "textes du bas différents du jeu");
}

#[test]
fn the_bottom_cells_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay { shots, bottom, .. } = replay(rom, &log);
    let tiles_len = hadron_assets::load_system_obj_down(rom)
        .expect("sprites")
        .tiles
        .len();
    let (mut checked, mut same) = (0, 0);
    for (frame, state) in states() {
        checked += 1;
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let oam = std::fs::read(state.join("oam.bin")).expect("oam");
        let pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let ours = visible(&shots, frame, 3);
        let tiles_ok = bottom.obj[..tiles_len] == obj[..tiles_len];
        // Les palettes des cellules (0 à 6) et du texte (13).
        let palettes_ok = bottom.palette[0x200..0x2E0] == pal[0x200..0x2E0]
            && bottom.palette[0x3A0..0x3C0] == pal[0x3A0..0x3C0];
        let mut bad = Vec::new();
        for i in 0..20 {
            let game = game_entry(&oam, i);
            let our = ours.bottom_oam[i];
            let our = [our[0], our[1], our[2]];
            if shown(game) != shown(our) || (shown(game) && game != our) {
                bad.push((i, our, game));
            }
        }
        if tiles_ok && palettes_ok && bad.is_empty() {
            same += 1;
        } else {
            eprintln!(
                "image {frame} : tuiles {tiles_ok}, palettes {palettes_ok}, sprites {bad:04X?}"
            );
        }
    }
    eprintln!("{checked} états : cellules du bas identiques sur {same}");
    assert!(checked > 0, "aucun état comparé");
    assert_eq!(same, checked, "cellules du bas différentes du jeu");
}

/// Notre mémoire du bas au tour `shot`, refaite sur `template` (palettes, palettes étendues et
/// tuiles des cellules ne changent pas).
fn memory_of(template: &BottomMemory, shot: &Shot) -> BottomMemory {
    let mut bottom = template.clone();
    bottom.bg[..0x2000].copy_from_slice(&shot.bottom_maps);
    bottom.dispcnt = shot.bottom_dispcnt;
    bottom.obj[0x2D0 * 64..0x330 * 64].copy_from_slice(&shot.bottom_text_tiles);
    bottom.oam.entries = shot.bottom_oam;
    bottom
}

/// Le retard de la capture sur la fin d'image du tour qu'elle montre (celui de l'écran du haut).
const LAG: i64 = 2;

#[test]
fn the_bottom_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(SYSTEM_TOURS_LOG) else {
        return;
    };
    let Replay {
        shots,
        bottom: template,
        ..
    } = replay(rom, &log);
    let dir = repo_root().join("traces/menus/system");
    let mut frames = Vec::new();
    for (tours, end) in &system_sessions(&log) {
        frames.extend(tours[0].image + 1..=*end);
    }
    let (mut compared, mut same, mut bad) = (0, 0, Vec::new());
    let mut distinct = std::collections::HashSet::new();
    for &frame in &frames {
        let Ok(capture) = image::open(dir.join(format!("{frame:05}.png"))) else {
            continue;
        };
        let capture = capture.to_rgba8().into_raw();
        let game = &capture[256 * 192 * 4..];
        compared += 1;
        // Comme en haut : le dernier tour dont la fin d'image est au plus tard à N − LAG ;
        // avant le premier, la mise en place, noire.
        let k = shots.iter().rposition(|s| s.frame_end <= frame - LAG);
        let memory = k.map_or_else(|| template.clone(), |k| memory_of(&template, &shots[k]));
        let brightness = k.map_or(-16, |k| shots[k].bottom_register);
        let ours = bottom_image(&memory, brightness);
        distinct.insert(game.to_vec());
        if ours == game {
            same += 1;
        } else {
            let differ = ours
                .chunks(4)
                .zip(game.chunks(4))
                .filter(|(a, b)| a != b)
                .count();
            bad.push((frame, brightness, differ));
        }
    }
    // Le juge ne vaut que si les captures varient (lignes, valeurs, fondus).
    eprintln!(
        "{compared} captures de l'écran du bas ({} différentes) ; identiques : {same}",
        distinct.len()
    );
    assert!(distinct.len() > 20, "captures du bas trop semblables");
    eprintln!(
        "écarts (image, notre luminosité, pixels) : {:?}",
        &bad[..bad.len().min(40)]
    );
    assert!(compared > 0, "aucune capture comparée");
    assert_eq!(same, compared, "écrans du bas différents des captures");
}
