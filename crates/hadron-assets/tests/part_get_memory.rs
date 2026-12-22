//! La mémoire 2D de l'annonce d'une pièce obtenue contre le jeu (EXP-071, 12.2 d3) : BG1 de
//! l'écran du bas rechargé en variante « objet » (`CommanderPanelLoad(…, 0, 1)`), à l'état 2D
//! relevé pendant que le Super Cloth est montré (`traces/npc/reward/garage_4171/` : capture
//! 3160).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::panel_bottom::{ITEMBACK_MAP_AT, ITEMBACK_TILES_AT};

use crate::files::{repo_root, rom};

#[test]
fn the_itemback_layer_is_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let dir = repo_root().join("traces/npc/reward/garage_4171");
    let (Ok(game_bg), Ok(game_pal)) = (
        std::fs::read(dir.join("bg_a.bin")),
        std::fs::read(dir.join("pal.bin")),
    ) else {
        eprintln!("{} absent : test sauté", dir.display());
        return;
    };
    let art = hadron_assets::load_commander_panel(rom).expect("panneau");
    let mut bg = vec![0u8; 0x10000];
    let mut palette = vec![0u8; 0x400];
    art.place_itemback(&mut bg, &mut palette);
    let tiles = ITEMBACK_TILES_AT..ITEMBACK_TILES_AT + art.itemback_tiles.len();
    let map = ITEMBACK_MAP_AT..ITEMBACK_MAP_AT + art.itemback_map.len();
    let colors = 0..2 * art.itemback_palette.len();
    eprintln!("tuiles {tiles:X?}, carte {map:X?}, couleurs {colors:X?}");
    assert_eq!(bg[tiles.clone()], game_bg[tiles], "tuiles de BG1");
    assert_eq!(bg[map.clone()], game_bg[map], "carte de BG1");
    assert_eq!(palette[colors.clone()], game_pal[colors], "couleurs de BG1");
    // Témoin : la carte de la fiche du joueur (`scr3`) n'est pas celle-là.
    assert_ne!(
        art.bg1_map[..],
        game_bg[ITEMBACK_MAP_AT..ITEMBACK_MAP_AT + art.bg1_map.len()]
    );
}
