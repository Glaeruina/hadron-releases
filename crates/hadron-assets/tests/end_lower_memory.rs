//! L'écran du bas de la scène de fin rangé comme le jeu le range (`load_end_lower`), contre les
//! copies de la mémoire du moteur B du relevé 8 (`tools/bizhawk-lua/end_panel.lua`, EXP-041,
//! pas C3b-1) : fonds (cadre de la victoire et de « TRY AGAIN? »), palettes, palette étendue
//! des sprites, tuiles des sprites.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::{END_LOWER_SPRITES, load_end_lower, plain_file};

use crate::files::rom;

const DIR: &str = "traces/end_panel/";

fn first_difference(ours: &[u8], game: &[u8]) -> Option<usize> {
    ours.iter().zip(game).position(|(a, b)| a != b)
}

#[test]
fn the_end_lower_memory_matches_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let read = |f: &str| std::fs::read(format!("{root}{DIR}{f}"));
    let (Some(rom), Ok(bg), Ok(retry), Ok(obj), Ok(pal), Ok(ext)) = (
        rom(), // Le cadre vient d'arriver (victoire parfaite, défaite).
        read("parfaite_4918_bg.bin"),
        read("defaite_5033_bg.bin"),
        read("parfaite_4926_obj.bin"),
        read("parfaite_4456_pal.bin"),
        read("parfaite_4460_extI.bin"),
    ) else {
        return;
    };
    let lower = load_end_lower(rom).expect("écran du bas");

    assert_eq!(
        first_difference(&lower.bg_vram, &bg),
        None,
        "fonds, victoire"
    );
    assert_eq!(
        first_difference(&lower.retry_bg_vram, &retry),
        None,
        "fonds, défaite"
    );

    // Les tuiles des sprites : celles d'`obj_s` (au-delà, le jeu garde des restes du combat et
    // y écrit ses textes : pas C3b-2).
    let tiles = plain_file(rom, &format!("{END_LOWER_SPRITES}/obj_s.NCGR")).expect("NCGR");
    let used = hadron_formats::read_tiles(&tiles)
        .expect("tuiles")
        .data
        .len();
    assert_eq!(
        first_difference(&lower.obj_vram[..used], &obj[..used]),
        None,
        "sprites"
    );

    let words =
        |colors: &[u16]| -> Vec<u8> { colors.iter().flat_map(|c| c.to_le_bytes()).collect() };
    assert_eq!(words(&lower.palette), pal[..0x200], "palette des fonds");
    // La palette n° 1 des sprites (celle des textes) ; les autres ne servent pas.
    assert_eq!(
        words(&lower.obj_palette[16..32]),
        pal[0x220..0x240],
        "palette des textes"
    );
    assert_eq!(
        lower.obj_ext_palettes[..],
        ext[..0x2000],
        "palette étendue des sprites"
    );
}
