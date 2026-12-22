//! 12.4, jour 1, d3 (EXP-073) : les fichiers de l'annonce du combat (`scenario/dive.lz`)
//! retrouvés dans la mémoire vidéo du haut relevée pendant l'annonce (état 2D de l'image
//! 33 599, `traces/story/day1/map2d_o/`) ; puis posés par `DiveArt::place` (l'image 2 du fond
//! 3, celle du relevé), comparés à cette mémoire.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::rom;

const STATE: &str = "traces/story/day1/map2d_o/out/map_33600";

/// Les places de `needle` entier dans `hay` (alignées sur 4 octets).
fn find(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    (0..hay.len().saturating_sub(needle.len()) + 1)
        .step_by(4)
        .filter(|&a| hay[a..a + needle.len()] == *needle)
        .collect()
}

#[test]
#[ignore = "diagnostic de d3"]
fn dive_memory_places() {
    let Some(rom) = rom() else { return };
    let root = crate::files::repo_root().join(STATE);
    let read = |f: &str| std::fs::read(root.join(f)).ok();
    let (Some(bg), Some(ext), Some(obj), Some(pal), Some(objext)) = (
        read("bg_b.bin"),
        read("extpal_H.bin"),
        read("obj_b.bin"),
        read("pal.bin"),
        read("extpal_I.bin"),
    ) else {
        eprintln!("{STATE} absent : test ignoré.");
        return;
    };
    let art = hadron_assets::load_dive(rom).expect("dive");
    let show = |name: &str, hay: &[u8], what: &[u8]| {
        eprintln!(
            "{name} ({} octets) : {:?}",
            what.len(),
            find(hay, what)
                .iter()
                .map(|a| format!("{a:#X}"))
                .collect::<Vec<_>>()
        );
    };
    show("bg0 tuiles / bg", &bg, &art.bg0_tiles);
    show("bg0 carte / bg", &bg, &art.bg0_map);
    show("bg1 tuiles / bg", &bg, &art.bg1_tiles);
    show("bg1 carte / bg", &bg, &art.bg1_map);
    for (k, f) in art.bg3_frames.iter().enumerate() {
        show(&format!("bg3 image {k} / bg"), &bg, f);
    }
    show("bg3 carte / bg", &bg, &art.bg3_map);
    show("palette des fonds / ext", &ext, &art.bg_palette);
    show("palette des fonds / std", &pal, &art.bg_palette);
    show("palette des sprites / std", &pal, &art.obj_palette[..0x60]);
    show(
        "palette des sprites / ext obj",
        &objext,
        &art.obj_palette[..0x60],
    );
    show("tuiles des sprites / obj", &obj, &art.obj_tiles);
    for (k, f) in art.sequences[0].frames.iter().enumerate() {
        eprintln!("page {k} : {:?} durée {}", f.element, f.duration);
    }
    eprintln!(
        "palette des fonds : {} octets, sprites : {} octets ; {} cellules, {} séquences",
        art.bg_palette.len(),
        art.obj_palette.len(),
        art.cells.cells.len(),
        art.sequences.len()
    );
}

#[test]
fn dive_memory_placed() {
    let Some(rom) = rom() else { return };
    let root = crate::files::repo_root().join(STATE);
    let read = |f: &str| std::fs::read(root.join(f)).ok();
    let (Some(bg), Some(ext), Some(obj), Some(pal)) = (
        read("bg_b.bin"),
        read("extpal_H.bin"),
        read("obj_b.bin"),
        read("pal.bin"),
    ) else {
        eprintln!("{STATE} absent : test ignoré.");
        return;
    };
    use hadron_assets::dive_top::*;
    let art = hadron_assets::load_dive(rom).expect("dive");
    let (mut b, mut e, mut o, mut p) = (
        vec![0u8; 0x20000],
        vec![0u8; 0x8000],
        vec![0u8; 0x20000],
        vec![0u8; 0x200],
    );
    art.place(&mut b, &mut e, &mut o, &mut p);
    art.place_bg3_frame(2, &mut b);
    let same = |what: &str, ours: &[u8], game: &[u8], at: usize, len: usize| {
        assert_eq!(ours[at..at + len], game[at..at + len], "{what}");
    };
    same("fond 0, tuiles", &b, &bg, BG0_TILES_AT, art.bg0_tiles.len());
    same("fond 0, carte", &b, &bg, BG0_MAP_AT, art.bg0_map.len());
    same("fond 1, tuiles", &b, &bg, BG1_TILES_AT, art.bg1_tiles.len());
    same("fond 1, carte", &b, &bg, BG1_MAP_AT, art.bg1_map.len());
    same(
        "fond 3, tuiles",
        &b,
        &bg,
        BG3_TILES_AT,
        art.bg3_frames[2].len(),
    );
    same("fond 3, carte", &b, &bg, BG3_MAP_AT, art.bg3_map.len());
    for at in BG_EXT_SLOTS {
        same("palette étendue", &e, &ext, at, 0x200);
    }
    same(
        "tuiles des sprites",
        &o,
        &obj,
        OBJ_TILES_AT,
        art.obj_tiles.len(),
    );
    assert_eq!(
        p[..OBJ_PALETTE_BYTES],
        pal[0x600..0x600 + OBJ_PALETTE_BYTES],
        "palette des sprites"
    );
}
