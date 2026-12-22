//! La boutique de pièces : où le jeu pose ses images (états 2D relevés,
//! `traces/shop/boutique-pieces-probe/`, `HADRON_TOOL=probe sh tools/bizhawk-lua/shop_releve.sh`).

use crate::files::{repo_root, rom};

/// Les places de `needle` dans `hay` : cherchées par son premier morceau de 64 octets non nul.
fn find(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    let Some(at) = (0..needle.len().saturating_sub(64))
        .step_by(16)
        .find(|&i| needle[i..i + 64].iter().any(|&b| b != 0))
    else {
        return vec![];
    };
    let probe = &needle[at..at + 64];
    (at..hay.len().saturating_sub(64))
        .filter(|&i| &hay[i..i + 64] == probe)
        .map(|i| i - at)
        .take(4)
        .collect()
}

/// Le moteur B aux rayons (image 701) et dans une liste (1 201) : le fond rose en `0x4000` (sa
/// carte en 0), le cadre en `0x14000` (sa carte en `0x800`), les sprites en 0 ; la palette des
/// fonds en `0x400` de la mémoire des palettes, celle des sprites en `0x600`.
#[test]
fn the_parts_shop_images_go_where_the_game_puts_them() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_parts_shop_art(rom).expect("images");
    for (frame, list) in [(701, false), (1201, true)] {
        let dir = repo_root().join(format!(
            "traces/shop/boutique-pieces-probe/shots/map_{frame}"
        ));
        let Ok(bg) = std::fs::read(dir.join("bg_b.bin")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let obj = std::fs::read(dir.join("obj_b.bin")).expect("obj_b");
        let pal = std::fs::read(dir.join("pal.bin")).expect("pal");
        let (frame_tiles, frame_map, cells) = if list {
            (&art.list_tiles, &art.list_map, &art.list)
        } else {
            (&art.shelves_tiles, &art.shelves_map, &art.shelves)
        };
        assert_eq!(
            find(&bg, &art.back_tiles),
            [0x4000],
            "{frame} : tuiles du fond"
        );
        assert_eq!(find(&bg, &art.back_map), [0], "{frame} : carte du fond");
        assert_eq!(
            find(&bg, frame_tiles),
            [0x14000],
            "{frame} : tuiles du cadre"
        );
        assert_eq!(find(&bg, frame_map), [0x800], "{frame} : carte du cadre");
        assert_eq!(find(&obj, &cells.tiles), [0], "{frame} : sprites");
        assert!(
            find(&pal, &art.back_palette).contains(&0x400),
            "{frame} : palette du fond"
        );
    }
}

/// La boutique de dioramas (image 801, la grille ; `traces/shop/boutique-dioramas-probe/`) : en
/// haut (moteur B) le fond vert en `0x4000` (sa carte en 0), le cadre des étagères en `0x14000`
/// (sa carte en `0x1800`), les sprites en 0 ; la palette des fonds en `0x400`, celle des
/// sprites en `0x600`.
#[test]
fn the_diorama_shop_images_go_where_the_game_puts_them() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_item_shop_art(rom).expect("images");
    let dir = repo_root().join("traces/shop/boutique-dioramas-probe/shots/map_801");
    let Ok(bg) = std::fs::read(dir.join("bg_b.bin")) else {
        eprintln!("{} absent : test ignoré.", dir.display());
        return;
    };
    let obj = std::fs::read(dir.join("obj_b.bin")).expect("obj_b");
    let pal = std::fs::read(dir.join("pal.bin")).expect("pal");
    assert_eq!(find(&bg, &art.back_tiles), [0x4000], "tuiles du fond");
    assert_eq!(find(&bg, &art.back_map), [0], "carte du fond");
    assert!(
        find(&bg, &art.frame_tiles).contains(&0x14000),
        "tuiles du cadre"
    );
    assert_eq!(find(&bg, &art.frame_map), [0x1800], "carte du cadre");
    assert_eq!(find(&obj, &art.cells.tiles), [0], "sprites");
    assert!(
        find(&pal, &art.back_palette).contains(&0x400),
        "palette du fond"
    );
    assert!(
        find(&pal, &art.obj_palette).contains(&0x600),
        "palette des sprites"
    );
}

/// La boutique de dioramas, en bas (moteur A, image 801) : `bg0_down` en tuiles 0 (sa carte en
/// `0xE800`, sa palette en 0), les tuiles du panneau en `0xC000` et la carte de la boîte de texte
/// en `0xE000` (comme Items), la variante 1 de `bg_m_ex` (`0x300` à `0x400`) en `0x100`.
#[test]
fn the_diorama_shop_lower_images_go_where_the_game_puts_them() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_item_shop_art(rom).expect("images");
    let items = hadron_assets::load_items_bottom(rom).expect("items");
    let dir = repo_root().join("traces/shop/boutique-dioramas-probe/shots/map_801");
    let Ok(bg) = std::fs::read(dir.join("bg_a.bin")) else {
        eprintln!("{} absent : test ignoré.", dir.display());
        return;
    };
    let pal = std::fs::read(dir.join("pal.bin")).expect("pal");
    assert!(find(&bg, &art.lower_tiles).contains(&0), "tuiles du fond");
    assert_eq!(find(&bg, &art.lower_map), [0xE800], "carte du fond");
    assert!(
        find(&pal, &art.lower_palette).contains(&0),
        "palette du fond"
    );
    assert!(
        find(&bg, &items.panel_tiles).contains(&0xC000),
        "tuiles du panneau"
    );
    assert_eq!(find(&bg, &items.box_map), [0xE000], "carte de la boîte");
    assert_eq!(
        &pal[0x100..0x200],
        &items.panel_palette[0x300..0x400],
        "palette du panneau"
    );
}
