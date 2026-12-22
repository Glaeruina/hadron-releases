//! L'écran du haut de la carte contre les photos du jeu (EXP-065, partie c3) : aux états 2D
//! relevés pendant la marche (`traces/map/film/map_<N>/`, hors menu), notre moteur 2D dessine
//! l'écran du haut avec **notre** carte (tuiles, `high`, `low`, palettes de BG1 et BG2,
//! `hadron_assets::load_map_picture`) et **nos** registres (`hadron_assets::map_top`), puis
//! l'écran entier est comparé à la capture (`shot.png`, image N + 1).
//!
//! Pris au relevé, en attendant leur partie : les sprites (OAM, mémoire et palettes des
//! sprites : partie c4), BG0 (le menu : partie d), BG3 (la mer, sous le sol) et le défilement.
//! Le défilement est vérifié à part : c'est la caméra d'un des tours du carnet partis juste
//! avant (rejouée au tour près par `hadron_sim::adventure`, `hadron-assets/tests/map_walk.rs`).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::{load_map_picture, map_top};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

use crate::files::{repo_root, rom};

const DIR: &str = "traces/map/film";
/// Image de l'émulateur au départ du film (`map_film.log`, `#;départ`).
const START: i64 = 1011;
/// Les relevés pris pendant la marche (images du film), hors menu.
const WALK: [i64; 11] = [20, 60, 140, 200, 520, 580, 1480, 1800, 1980, 2120, 2578];

/// Les caméras du carnet : (image du film où part le tour, x, y), la caméra étant celle que
/// laisse le tour précédent.
fn cameras(text: &str) -> Vec<(i64, i32, i32)> {
    let mut out = Vec::new();
    let mut image = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => image = f[1].parse().expect("image"),
            "C" => out.push((image, f[1].parse().expect("x"), f[2].parse().expect("y"))),
            _ => {}
        }
    }
    out
}

#[test]
fn the_top_screen_matches_the_game_while_walking() {
    let root = repo_root();
    let Some(rom) = rom() else { return };
    let Ok(film) = std::fs::read_to_string(root.join(DIR).join("map_film.log")) else {
        eprintln!("{DIR}/map_film.log absent : test ignoré.");
        return;
    };
    let cameras = cameras(&film);
    let picture = load_map_picture(rom, "all_map000").expect("image de all_map000");
    let mut checked = 0;
    for frame in WALK {
        let n = START + frame;
        let dir = root.join(DIR).join(format!("map_{n}"));
        let read = |name: &str| std::fs::read(dir.join(name)).ok();
        let (
            Some(regs),
            Some(pal),
            Some(oam),
            Some(game_bg),
            Some(obj),
            Some(game_ext),
            Some(obj_ext),
        ) = (
            read("regs_B.bin"),
            read("pal.bin"),
            read("oam.bin"),
            read("bg_b.bin"),
            read("obj_b.bin"),
            read("extpal_H.bin"),
            read("extpal_I.bin"),
        )
        else {
            eprintln!("{} incomplet : sauté.", dir.display());
            continue;
        };
        let game = Registers::from_bytes(Unit::B, &regs);

        // Le défilement du jeu = la caméra d'un tour parti au plus tard à l'image N (fin de N).
        let scroll = (i32::from(game.hofs[1]), i32::from(game.vofs[1]));
        let recent: Vec<(i32, i32)> = cameras
            .iter()
            .rev()
            .filter(|c| c.0 <= frame + 1)
            .take(3)
            .map(|c| (c.1 & 0x1FF, c.2 & 0x1FF))
            .collect();
        assert!(
            recent.contains(&scroll),
            "image {frame} : défilement {scroll:?} absent des caméras des derniers tours {recent:?}"
        );
        assert_eq!(
            (game.hofs[1], game.vofs[1]),
            (game.hofs[2], game.vofs[2]),
            "BG1 = BG2"
        );

        // Nos registres, avec ce défilement.
        let ours = Registers {
            dispcnt: map_top::DISPCNT & 0xC0B1_FFF7,
            bgcnt: [
                map_top::BG0_CONTROL,
                map_top::BG1_CONTROL,
                map_top::BG2_CONTROL,
                map_top::BG3_CONTROL,
            ],
            hofs: game.hofs,
            vofs: game.vofs,
            win_h: [map_top::WIN0H, 0],
            win_v: [map_top::WIN0V, 0],
            winin: map_top::WININ,
            winout: map_top::WINOUT,
            bldalpha: map_top::BLDALPHA,
            ..Registers::default()
        };
        // Ce que le relevé connaît des registres doit être à nous (fenêtres : écrites avant la
        // sauvegarde d'état, inconnues du relevé).
        let mut known = ours;
        known.win_h = game.win_h;
        known.win_v = game.win_v;
        assert_eq!(known, game, "image {frame} : registres du haut");

        // Notre carte dans la mémoire du jeu (BG0 et BG3 restent ceux du relevé).
        let mut bg = game_bg.clone();
        let mut ext = game_ext.clone();
        for at in [map_top::HIGH_AT, map_top::LOW_AT] {
            bg[at..at + 0x2000].fill(0xEE);
        }
        bg[map_top::TILES_AT..map_top::TILES_AT + 0x10000].fill(0xEE);
        ext[map_top::BG1_EXT_PALETTE_AT..map_top::BG2_EXT_PALETTE_AT + 0x2000].fill(0xEE);
        picture.place(&mut bg, &mut ext);

        let engine = Engine {
            unit: Unit::B,
            enabled: true,
            registers: ours,
            memory: Memory {
                palette: &pal[0x400..0x800],
                oam: &oam[0x400..0x800],
                bg_vram: &bg,
                obj_vram: &obj,
                bg_ext_palettes: &ext,
                obj_ext_palettes: &obj_ext[..0x2000],
            },
            layer3d: None,
        };
        let drawn = engine.draw().to_rgba8();
        let shot = image::open(dir.join("shot.png"))
            .expect("shot.png")
            .to_rgba8()
            .into_raw();
        let differ = (0..256 * 192)
            .filter(|&i| drawn[4 * i..4 * i + 3] != shot[4 * i..4 * i + 3])
            .count();
        assert_eq!(
            differ, 0,
            "image {frame} : {differ} pixels du haut diffèrent de la capture"
        );
        // Pendant la marche, BG0 (vide) et BG3 (la mer, sous un sol opaque) ne se voient pas :
        // le même écran sans eux.
        let mut hidden = engine;
        hidden.registers.dispcnt &= !(0x0100 | 0x0800);
        assert_eq!(
            hidden.draw().to_rgba8(),
            drawn,
            "image {frame} : BG0 ou BG3 visible"
        );
        checked += 1;
    }
    assert!(checked > 0, "aucun relevé comparé");
    eprintln!("{checked} écrans du haut identiques aux captures (carte, registres, fenêtre)");
}
