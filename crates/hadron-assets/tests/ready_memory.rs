//! La mémoire 2D de l'écran d'avant-combat contre le jeu (EXP-070, 11.4) : les fonds du bas
//! (moteur B) posés comme le jeu (`ReadyBgArt`), aux états 2D relevés pendant le menu du film de
//! la défaite (`traces/npc/lose/garage_<N>/`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::ready_screen::{ReadyBgArt, at, load_ready_bg, load_ready_obj, maps, obj};

use crate::files::{repo_root, rom};

/// Les états relevés pendant le menu de l'écran (images du film), carte de BG2 et de BG3.
const MENU_STATES: [i64; 7] = [1480, 1560, 2100, 2700, 3020, 3100, 5200];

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

fn ours(art: &ReadyBgArt) -> (Vec<u8>, Vec<u8>) {
    let mut bg = vec![0u8; 0x20000];
    let mut palette = vec![0u8; 0x200];
    art.place_tiles(&mut bg, &mut palette);
    art.place_map(&mut bg, maps::BG2_TOP_B, false);
    art.place_map(&mut bg, maps::BG3_TOP_B, true);
    (bg, palette)
}

#[test]
fn the_ready_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = load_ready_bg(rom).expect("fonds de l'écran");
    let (bg, palette) = ours(&art);
    let mut seen = 0;
    for frame in MENU_STATES {
        let dir = repo_root().join(format!("traces/npc/lose/garage_{}", 1011 + frame));
        let (Ok(game_bg), Ok(game_pal)) = (
            std::fs::read(dir.join("bg_b.bin")),
            std::fs::read(dir.join("pal.bin")),
        ) else {
            eprintln!("{} absent : état sauté", dir.display());
            continue;
        };
        // Les régions posées par l'écran : tuiles et cartes de BG2 et BG3, la palette des fonds
        // du moteur B (pal.bin : 0x400 à 0x600).
        for (name, range) in [
            (
                "tuiles de BG0",
                at::BG0_TILES..at::BG0_TILES + art.bg0_tiles.len(),
            ),
            ("carte de BG0", at::BG0_MAP..at::BG0_MAP + art.bg0_map.len()),
            (
                "tuiles de BG2",
                at::BG2_TILES..at::BG2_TILES + art.bg2_tiles.len(),
            ),
            (
                "tuiles de BG3",
                at::BG3_TILES..at::BG3_TILES + art.bg3_tiles.len(),
            ),
            ("carte de BG2", at::BG2_MAP..at::BG2_MAP + 0x400),
            ("carte de BG3", at::BG3_MAP..at::BG3_MAP + 0x400),
        ] {
            let bad = spans(&bg[range.clone()], &game_bg[range.clone()]);
            assert!(
                bad.is_empty(),
                "image {frame} : {name} différentes en {:X?}",
                bad.iter()
                    .map(|(a, b)| (a + range.start, b + range.start))
                    .collect::<Vec<_>>()
            );
        }
        let bad = spans(&palette, &game_pal[0x400..0x600]);
        assert!(
            bad.is_empty(),
            "image {frame} : palette des fonds du bas différente en {bad:X?}"
        );
        seen += 1;
    }
    assert!(seen > 0, "aucun état relevé");
    eprintln!("{seen} états identiques (tuiles, cartes, palette des fonds du bas)");
}

#[test]
fn the_ready_sprites_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = load_ready_obj(rom).expect("sprites de l'écran");
    let mut obj_mem = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x2000];
    let mut palette = vec![0u8; 0x200];
    art.place(&mut obj_mem, &mut ext, &mut palette);
    let mut seen = 0;
    for frame in MENU_STATES {
        let dir = repo_root().join(format!("traces/npc/lose/garage_{}", 1011 + frame));
        let (Ok(game_obj), Ok(game_ext), Ok(game_pal)) = (
            std::fs::read(dir.join("obj_b.bin")),
            std::fs::read(dir.join("extpal_I.bin")),
            std::fs::read(dir.join("pal.bin")),
        ) else {
            eprintln!("{} absent : état sauté", dir.display());
            continue;
        };
        for (name, a, b) in [
            (
                "tuiles 256",
                &obj_mem[..art.bank_256.tiles.len()],
                &game_obj[..art.bank_256.tiles.len()],
            ),
            (
                "tuiles 16",
                &obj_mem[obj::TILES_16_AT..obj::TILES_16_AT + art.bank_16.tiles.len()],
                &game_obj[obj::TILES_16_AT..obj::TILES_16_AT + art.bank_16.tiles.len()],
            ),
            (
                "palette étendue",
                &ext[..obj::EXT_BYTES],
                &game_ext[..obj::EXT_BYTES],
            ),
            (
                "palette 16",
                &palette[..obj::PALETTE_16_BYTES],
                &game_pal[0x600..0x600 + obj::PALETTE_16_BYTES],
            ),
        ] {
            let bad = spans(a, b);
            assert!(
                bad.is_empty(),
                "image {frame} : {name} différentes en {bad:X?}"
            );
        }
        seen += 1;
    }
    assert!(seen > 0, "aucun état relevé");
    eprintln!("{seen} états identiques (tuiles et palettes des sprites du bas)");
}
