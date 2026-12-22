//! La mémoire 2D de l'écran-titre contre le jeu (EXP-068, partie d) : les états relevés par
//! `title_film.lua` (`traces/menus/title/title_<N>/`, `traces/menus/title_new/…`).
//!
//! d1a : le fond de l'écran du haut (moteur A) posé comme le jeu (`TitleTopArt::place`) : toute
//! la mémoire des fonds du moteur A (128 Kio) et ses 256 couleurs standard, aux états où
//! l'écran-titre est installé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::common::title_states;
use crate::files::rom;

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

#[test]
fn the_top_background_is_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = title_states();
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_title_top(rom).expect("fond du haut");
    let mut bg = vec![0u8; 0x20000];
    let mut palette = vec![0u8; 0x200];
    art.place(&mut bg, &mut palette);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_a.bin")).expect("bg_a");
        // Les palettes standard : les 256 couleurs des fonds du moteur A en tête.
        let game_pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&palette, &game_pal[..0x200]) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!("{} : écarts {bad:x?}", state.display());
        }
    }
    eprintln!(
        "{} états : fond du haut identique sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fond du haut différent du jeu");
}

/// Le fond de BG3 attendu à l'état relevé `state` : le sous-menu si la scène y était au dernier
/// tour fini avant l'image du relevé (lignes `T` du carnet : image, état, partie).
fn expected_menu(state: &std::path::Path) -> hadron_assets::MenuBackground {
    let n: i64 = state
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("title_"))
        .and_then(|s| s.parse().ok())
        .expect("n°");
    let frame = n - crate::common::TITLE_BASE;
    let log =
        std::fs::read_to_string(state.parent().expect("film").join("title.log")).expect("carnet");
    let mut last = None;
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] == "T" && f[1].parse::<i64>().expect("image") <= frame - LAG {
            last = Some((f[5].parse::<i32>().expect("état"), f[7] != "0"));
        }
    }
    let (state, has_save) = last.expect("un tour avant le relevé");
    if state == 3 {
        hadron_assets::MenuBackground::Options
    } else {
        hadron_assets::MenuBackground::Menu { has_save }
    }
}

/// Le décalage entre l'image du relevé et le dernier tour dont il montre les copies.
const LAG: i64 = 1;

#[test]
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = title_states();
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_title_bottom(rom).expect("fonds du bas");
    let mut differing = 0;
    for state in &states {
        let mut bg = vec![0u8; 0x20000];
        let mut ext = vec![0u8; 0x8000];
        art.place_doors(&mut bg, &mut ext);
        art.place_menu(&mut bg, expected_menu(state));
        let game_bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let game_ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&ext, &game_ext) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!(
                "{} ({:?}) : écarts {bad:x?}",
                state.display(),
                expected_menu(state)
            );
        }
    }
    eprintln!(
        "{} états : fonds du bas identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fonds du bas différents du jeu");
}

#[test]
#[ignore = "exploration"]
fn where_the_bottom_sprites_land() {
    let Some(rom) = rom() else { return };
    let dir = crate::files::repo_root().join("traces/menus/title");
    let read = |path: &str| hadron_assets::plain_file(rom, path).expect("fichier");
    let tiles = |p: &str| hadron_formats::read_tiles(&read(p)).expect("ncgr").data;
    let pal = |p: &str| -> Vec<u8> {
        hadron_formats::read_palette(&read(p))
            .expect("nclr")
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect()
    };
    let files: Vec<(&str, Vec<u8>, usize)> = vec![
        (
            "obj_door.NCGR",
            tiles("title/title.lz/obj_door.NCGR"),
            0x400,
        ),
        (
            "obj_s.NCGR",
            tiles("title/title/obj_s.lz/obj_s.NCGR"),
            0x400,
        ),
        ("obj_plt.NCLR", pal("title/title.lz/obj_plt.NCLR"), 0x200),
        ("obj.NCLR", pal("title/title/obj_s.lz/obj.NCLR"), 0x200),
    ];
    for n in [801, 1001, 2491] {
        let obj = std::fs::read(dir.join(format!("title_{n}/obj_b.bin"))).expect("obj_b");
        let pals = std::fs::read(dir.join(format!("title_{n}/pal.bin"))).expect("pal");
        let ext = std::fs::read(dir.join(format!("title_{n}/extpal_I.bin"))).expect("ext");
        eprintln!("== état {n}");
        for (name, data, step) in &files {
            let best = |mem: &[u8]| -> String {
                let mut out = Vec::new();
                for at in (0..mem.len()).step_by(*step) {
                    let n = data.len().min(mem.len() - at);
                    let nz = data[..n].iter().filter(|&&b| b != 0).count().max(1);
                    let same = mem[at..at + n]
                        .iter()
                        .zip(&data[..n])
                        .filter(|(a, b)| a == b && **b != 0)
                        .count();
                    if same * 10 > nz * 9 {
                        out.push(format!("{at:#x} ({same}/{nz} non nuls, longueur {n:#x})"));
                    }
                }
                out.join(", ")
            };
            eprintln!(
                "{name} : sprites [{}] std B [{}] étendues [{}]",
                best(&obj),
                best(&pals[0x400..]),
                best(&ext)
            );
        }
    }
}
