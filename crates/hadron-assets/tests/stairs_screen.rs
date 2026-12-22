//! L'écran de l'escalier de la survie : les images posées comme le jeu (états 2D relevés,
//! `traces/teleport/surv_win/min/stairs_<image>/` : `HADRON_LIGHT=surv_screens.lua
//! HADRON_SCENE=stairs HADRON_PROBE=… HADRON_WATCH=… sh tools/bizhawk-lua/arcade_screens.sh
//! surv_win 21 24 98=1`).

use hadron_assets::stairs_screen::{StairsArt, load_stairs_art, vram as v};

use crate::files::{repo_root, rom};

/// L'image de l'émulateur au départ du film (ligne `F` de `teleport.log`).
const FILM_START: usize = 58113;

/// La mémoire relevée à l'image `frame` du film : fonds et sprites des deux moteurs, palettes
/// standard, palettes étendues (sprites A, fonds B, sprites B).
struct State {
    bg: [Vec<u8>; 2],
    obj: [Vec<u8>; 2],
    palette: Vec<u8>,
    obj_ext: [Vec<u8>; 2],
    bg_ext_b: Vec<u8>,
}

fn state(frame: usize) -> Option<State> {
    let dir = repo_root().join(format!(
        "traces/teleport/surv_win/min/stairs_{}",
        FILM_START + frame
    ));
    let read = |f: &str| std::fs::read(dir.join(f)).ok();
    Some(State {
        bg: [read("bg_a.bin")?, read("bg_b.bin")?],
        obj: [read("obj_a.bin")?, read("obj_b.bin")?],
        palette: read("pal.bin")?,
        obj_ext: [read("extpal_G.bin")?, read("extpal_I.bin")?],
        bg_ext_b: read("extpal_H.bin")?,
    })
}

fn same(name: &str, what: &str, ours: &[u8], game: &[u8], at: usize, n: usize) {
    let differ = (at..at + n).filter(|&i| ours[i] != game[i]).count();
    assert_eq!(differ, 0, "{name} : {what} ({n} octets en {at:#X})");
}

/// Compare ce que `StairsArt` pose à la mémoire relevée, zone par zone.
fn check(art: &StairsArt, name: &str, game: &State) {
    let fresh = || {
        (
            vec![0u8; 0x20000],
            vec![0u8; 0x20000],
            vec![0u8; 0x400],
            vec![0u8; 0x2000],
        )
    };
    // Le moteur A.
    let (mut bg, mut obj, mut palette, mut obj_ext) = fresh();
    art.place_top(&mut bg, &mut obj, &mut palette, &mut obj_ext);
    for (what, at, n) in [
        ("haut, tuiles du mur", 0, art.top_tiles.len()),
        ("haut, carte du mur", v::TOP_MAP, art.top_map.len()),
    ] {
        same(name, what, &bg, &game.bg[0], at, n);
    }
    for (what, at, n) in [
        ("haut, tuiles des sprites", 0, art.obj.tiles.len()),
        (
            "haut, tuiles du compteur",
            v::COUNT_TILES,
            art.count.tiles.len(),
        ),
        ("haut, tuiles du lot", v::PRIZE_TILES, art.prize.tiles.len()),
    ] {
        same(name, what, &obj, &game.obj[0], at, n);
    }
    same(
        name,
        "haut, couleurs des fonds",
        &palette,
        &game.palette,
        0,
        0x200,
    );
    // Les palettes des deux afficheurs (rangs 6 et 7 des sprites).
    same(
        name,
        "haut, couleurs des afficheurs",
        &palette,
        &game.palette,
        0x200 + 32 * 6,
        64,
    );
    same(
        name,
        "haut, couleurs étendues des sprites",
        &obj_ext,
        &game.obj_ext[0],
        0,
        0x200,
    );
    // Le moteur B.
    let (mut bg, mut obj, mut palette, mut obj_ext) = fresh();
    let mut bg_ext = vec![0u8; 0x8000];
    art.place_bottom(&mut bg, &mut obj, &mut palette, &mut bg_ext, &mut obj_ext);
    for (what, at, n) in [
        ("bas, tuiles du mur", 0, art.wall_tiles.len()),
        ("bas, carte du mur", v::WALL_MAP, art.wall_map.len()),
        ("bas, tuiles de la boîte", v::BOX_TILES, art.box_tiles.len()),
        ("bas, carte de la boîte", v::BOX_MAP, art.box_map.len()),
    ] {
        same(name, what, &bg, &game.bg[1], at, n);
    }
    same(
        name,
        "bas, tuiles des sprites",
        &obj,
        &game.obj[1],
        0,
        art.obj.tiles.len(),
    );
    same(
        name,
        "bas, couleurs des fonds",
        &palette,
        &game.palette[0x400..],
        0,
        0x200,
    );
    same(
        name,
        "bas, couleurs étendues des fonds",
        &bg_ext,
        &game.bg_ext_b,
        0,
        0x8000,
    );
    same(
        name,
        "bas, couleurs étendues des sprites",
        &obj_ext,
        &game.obj_ext[1],
        0,
        0x200,
    );
}

#[test]
fn the_stairs_screen_is_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = load_stairs_art(rom).expect("images");
    // Le menu du premier palier, le compteur en plein changement, la question de l'abandon.
    let mut seen = 0;
    for frame in [606, 2060, 5198] {
        let Some(game) = state(frame) else { continue };
        seen += 1;
        check(&art, &format!("image {frame}"), &game);
    }
    if seen == 0 {
        eprintln!("relevé traces/teleport/surv_win/min/stairs_* absent : test ignoré.");
    }
}

/// Le panneau du bas d'un combat de survie posé comme le jeu (état 2D relevé à l'image 1 250
/// de `surv_lost` : `HADRON_SUB=hud HADRON_PROBE=1000,1250 HADRON_WATCH=690-1260`).
#[test]
fn the_survive_hud_is_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("traces/teleport/surv_lost/hud/stairs_59363");
    let read = |f: &str| std::fs::read(dir.join(f)).ok();
    let (Some(game_bg), Some(game_obj), Some(game_pal), Some(game_ext)) = (
        read("bg_b.bin"),
        read("obj_b.bin"),
        read("pal.bin"),
        read("extpal_H.bin"),
    ) else {
        eprintln!("relevé traces/teleport/surv_lost/hud absent : test ignoré.");
        return;
    };
    let art = hadron_assets::stairs_screen::load_survive_hud_art(rom).expect("images");
    use hadron_assets::stairs_screen::hud_vram as h;
    let (mut bg, mut obj, mut palette, mut bg_ext) = (
        vec![0u8; 0x20000],
        vec![0u8; 0x20000],
        vec![0u8; 0x400],
        vec![0u8; 0x8000],
    );
    art.place(&mut bg, &mut obj, &mut palette, &mut bg_ext);
    let name = "panneau de la survie";
    same(
        name,
        "tuiles du fond",
        &bg,
        &game_bg,
        h::BG_TILES,
        art.bg_tiles.len(),
    );
    same(name, "carte du fond", &bg, &game_bg, 0, art.bg_map.len());
    same(
        name,
        "couleurs étendues du fond",
        &bg_ext,
        &game_ext,
        0,
        0x200,
    );
    same(
        name,
        "tuiles de la mention",
        &obj,
        &game_obj,
        0,
        art.mark.tiles.len(),
    );
    same(
        name,
        "tuiles de la jauge",
        &obj,
        &game_obj,
        h::SOUL_TILES,
        art.soul.tiles.len(),
    );
    same(
        name,
        "tuiles du compteur",
        &obj,
        &game_obj,
        v::HUD_COUNT_TILES,
        art.count.tiles.len(),
    );
    same(
        name,
        "tuiles du lot",
        &obj,
        &game_obj,
        v::HUD_PRIZE_TILES,
        art.prize.tiles.len(),
    );
    // Les couleurs des sprites : la mention (rang 0), les deux afficheurs (6 et 7) ; la jauge
    // (rangs 1 à 4) hors de ses couleurs 15 des rangs 1 et 2, qui pulsent à jauge pleine.
    let sprites = &game_pal[0x600..];
    same(
        name,
        "couleurs de la mention",
        &palette[0x200..],
        sprites,
        0,
        32,
    );
    same(
        name,
        "couleurs des afficheurs",
        &palette[0x200..],
        sprites,
        32 * 6,
        64,
    );
    let differ: Vec<usize> = (32..32 * 5)
        .filter(|&i| palette[0x200 + i] != sprites[i])
        .map(|i| i / 2)
        .filter(|c| ![31, 47].contains(c))
        .collect();
    assert!(
        differ.is_empty(),
        "{name} : couleurs de la jauge {differ:?}"
    );
}
