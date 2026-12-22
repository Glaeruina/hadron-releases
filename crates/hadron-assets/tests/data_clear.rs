//! L'écran d'effacement des données : les images posées comme le jeu (états 2D relevés,
//! `traces/dataclear/probe/`, `HADRON_SAVE=rom/cra-usa.sav sh tools/bizhawk-lua/story_releve.sh
//! tools/bizhawk-lua/dataclear_yes.keys 3100 none traces/dataclear/probe "" 1720,1900,…`).

use crate::files::{repo_root, rom};

/// Les fonds, les tuiles des sprites et les palettes des deux écrans, posés par
/// `DataClearArt::place`, contre la mémoire du jeu à l'image 1 901 (la première question) :
/// chaque zone posée identique, octet pour octet.
#[test]
fn the_screens_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("traces/dataclear/probe/c0/out/map_1901");
    let read = |f: &str| std::fs::read(dir.join(f)).ok();
    let (Some(bg_a), Some(bg_b), Some(obj_a), Some(obj_b), Some(pal)) = (
        read("bg_a.bin"),
        read("bg_b.bin"),
        read("obj_a.bin"),
        read("obj_b.bin"),
        read("pal.bin"),
    ) else {
        eprintln!("relevé traces/dataclear/probe absent : test ignoré.");
        return;
    };
    let art = hadron_assets::load_data_clear(rom).expect("images");
    for (name, screen, bg_game, obj_game, pal_game) in [
        ("haut", &art.top, &bg_a, &obj_a, &pal[..0x400]),
        ("bas", &art.bottom, &bg_b, &obj_b, &pal[0x400..]),
    ] {
        let (mut bg, mut obj, mut palette) =
            (vec![0u8; 0x20000], vec![0u8; 0x20000], vec![0u8; 0x400]);
        art.place(screen, &mut bg, &mut obj, &mut palette);
        use hadron_assets::data_clear_vram as v;
        let zones = [
            ("tuiles du décor", v::DECOR_TILES, art.decor_tiles.len()),
            ("carte du décor", v::DECOR_MAP, screen.decor_map.len()),
            ("tuiles du cadre", v::FRAME_TILES, art.frame_tiles.len()),
            ("carte du cadre", v::FRAME_MAP, screen.frame_map.len()),
        ];
        for (what, at, n) in zones {
            // Les tuiles du cadre dépassent la mémoire des fonds : seule la partie qui tient.
            let n = n.min(bg.len() - at);
            let differ = (at..at + n).filter(|&i| bg[i] != bg_game[i]).count();
            assert_eq!(differ, 0, "{name} : {what} ({n} octets en {at:#X})");
        }
        let n = screen.obj_tiles.len();
        let differ = (0..n).filter(|&i| obj[i] != obj_game[i]).count();
        assert_eq!(differ, 0, "{name} : tuiles des sprites ({n} octets)");
        // Les palettes 13 et 14 des sprites : les couleurs de la police (le système de texte,
        // palette 0xD), posées par la scène.
        let differ: Vec<usize> = (0..0x400)
            .filter(|&i| !(0x3A0..0x3E0).contains(&i) && palette[i] != pal_game[i])
            .map(|i| i / 2)
            .collect();
        assert!(
            differ.is_empty(),
            "{name} : couleurs différentes {differ:?}"
        );
    }
}
