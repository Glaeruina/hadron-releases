//! La mémoire de l'écran du bas du combat, chargée depuis la ROM comme le jeu la range
//! (EXP-040, palier C) : comparée octet par octet à la mémoire 2D relevée
//! (`tools/bizhawk-lua/probe2d.lua`, moteur B), dans les 15 relevés.
//!
//! Image : le jeu recopie l'archive `battle/2d_down.lz` dans la mémoire du moteur du bas : les
//! tuiles des fonds, six cartes, les palettes étendues, les tuiles des sprites et leurs
//! palettes. On fait pareil et on compare à ce que la console avait en mémoire.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::load_lower_screen;

use crate::files::rom;

#[test]
fn lower_screen_is_stored_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    let lower = load_lower_screen(rom).expect("écran du bas");
    let Ok(entries) = std::fs::read_dir(format!("{root}traces/probe2d")) else {
        eprintln!("relevés absents : test ignoré.");
        return;
    };
    let mut seen = 0;
    for entry in entries.filter_map(Result::ok) {
        let dir = entry.path();
        let read = |name: &str| std::fs::read(dir.join(name)).ok();
        let (Some(bg), Some(ext), Some(obj), Some(pal)) = (
            read("bg_b.bin"),
            read("extpal_H.bin"),
            read("obj_b.bin"),
            read("pal.bin"),
        ) else {
            continue;
        };
        let name = dir.display();
        // Les fonds : toute la mémoire (ce que le jeu n'écrit pas est à 0 chez lui aussi).
        let differ = bg
            .iter()
            .zip(&lower.bg_vram)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(differ, 0, "{name} : mémoire des fonds");
        assert_eq!(ext, lower.bg_ext_palettes, "{name} : palettes étendues");
        let tiles = &lower.sprites.tiles;
        assert_eq!(
            &obj[..tiles.len()],
            &tiles[..],
            "{name} : tuiles des sprites"
        );
        // Palettes des sprites du bas (`pal.bin` : fonds A, sprites A, fonds B, sprites B) :
        // 0 à 11 et 15 viennent de `plt.NCLR` ; 12 à 14 d'ailleurs `[INCONNU]`.
        let game: Vec<u16> = pal[0x600..0x800]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        for p in (0..12).chain([15]) {
            let range = 16 * p..16 * p + 16;
            assert_eq!(
                game[range.clone()],
                lower.sprites.palette[range],
                "{name} : palette de sprites {p}"
            );
        }
        seen += 1;
    }
    eprintln!("{seen} relevés : mémoire du bas identique au jeu");
}
