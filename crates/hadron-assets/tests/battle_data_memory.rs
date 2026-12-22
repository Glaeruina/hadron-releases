//! La mémoire 2D de l'écran Battle Data contre le jeu (EXP-067, Battle Data, partie d1) : les
//! états relevés par `battle_data_film.lua` (`traces/menus/battle/battle_<N>/`,
//! `traces/menus/battle_unlock/…`).
//!
//! d1a : les fonds de l'écran du haut (moteur B) posés comme le jeu
//! (`load_battle_data_top`, `ItemsTopArt::place`) : toute la mémoire des fonds (128 Kio) et des
//! palettes étendues (32 Kio), aux états où l'écran est installé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::files::{repo_root, rom};
use crate::items_memory::spans;

/// Les états relevés où Battle Data est installé (après son fondu d'entrée, avant celui de
/// sortie) : les deux films, images 300 à 4 290 puis la réouverture, 4 560 à 4 790.
pub fn battle_states() -> Vec<std::path::PathBuf> {
    let base = 1011;
    let mut out = Vec::new();
    for film in ["battle", "battle_unlock"] {
        let dir = repo_root().join("traces/menus").join(film);
        for frame in (300..=4290).chain(4560..=4790) {
            let path = dir.join(format!("battle_{}", base + frame));
            if path.join("etat.txt").exists() {
                out.push(path);
            }
        }
    }
    out
}

#[test]
fn the_top_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = battle_states();
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let mut bg = vec![0u8; 0x20000];
    let mut ext = vec![0u8; 0x8000];
    hadron_assets::load_battle_data_top(rom)
        .expect("fonds du haut")
        .place(&mut bg, &mut ext);
    // Témoin : les fonds du haut d'Items, posés à la place, diffèrent à chaque état.
    let mut witness_bg = vec![0u8; 0x20000];
    let mut witness_ext = vec![0u8; 0x8000];
    hadron_assets::load_items_top(rom)
        .expect("fonds d'Items")
        .place(&mut witness_bg, &mut witness_ext);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.join("bg_b.bin")).expect("bg_b");
        let game_ext = std::fs::read(state.join("extpal_H.bin")).expect("extpal_H");
        assert!(
            witness_bg != game_bg && witness_ext != game_ext,
            "{} : le témoin passe",
            state.display()
        );
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&ext, &game_ext) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!("{} : écarts {bad:x?}", state.display());
        }
    }
    eprintln!(
        "{} états : fonds du haut identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fonds du haut différents du jeu");
}

/// Les lignes des six onglets lues dans le catalogue et la partie de `explo-map.State`
/// (`traces/save/sram.bin`, la puce relevée par EXP-066 : la mémoire du jeu au départ des films), contre les
/// captures : les premières lignes et leurs compteurs *Times Used*, les victoires, les nombres
/// de lignes du carnet (la sauvegarde du développeur, puis tout débloqué).
#[test]
fn the_part_lists_and_records_match_the_films() {
    let Some(rom) = rom() else { return };
    // La puce relevée par EXP-066 : identique à la mémoire du jeu sur ces blocs.
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.expect("bloc de partie");
    let e600 = save.records.expect("bloc E600");
    let story = hadron_assets::PlayRecord::read(&game, Some(&e600), 0);
    assert_eq!((story.wins(), story.losses()), (5, 0));
    for sheet in 1..3 {
        let r = hadron_assets::PlayRecord::read(&game, Some(&e600), sheet);
        assert_eq!((r.wins(), r.losses()), (0, 0));
    }
    let genres = hadron_sim::parts_viewer::TAB_GENRES;
    let rows = |genre: u32, unlock: bool| {
        let mut flags = hadron_assets::part_flags(&game, genre).to_vec();
        if unlock {
            // Le déblocage de `battle_data_film.lua` : `0x0F` sur chaque octet non nul.
            flags
                .iter_mut()
                .filter(|f| **f != 0)
                .for_each(|f| *f |= 0x0F);
        }
        hadron_assets::catalog_rows(rom, genre, &flags).expect("liste")
    };
    let counts = |unlock| genres.map(|g| rows(g, unlock).len());
    assert_eq!(counts(false), [1, 4, 4, 4, 2, 2]);
    assert_eq!(counts(true), [39, 45, 38, 41, 12, 46]);
    let first = |genre, unlock| -> Vec<(String, i32)> {
        rows(genre, unlock)
            .into_iter()
            .take(3)
            .map(|r| (r.name, story.times_used(genre, r.line)))
            .collect()
    };
    let named = |v: &[(&str, i32)]| -> Vec<(String, i32)> {
        v.iter().map(|&(n, c)| (n.to_owned(), c)).collect()
    };
    assert_eq!(first(5, false), named(&[("Ray Mk II", 5)]));
    assert_eq!(
        first(5, true),
        named(&[("Ray Mk II", 5), ("X-Ray", 0), ("Ray 01", 0)])
    );
    assert_eq!(
        first(8, true),
        named(&[("Shotgun", 0), ("Stun Gun", 0), ("Knuckle Gun", 0)])
    );
    assert_eq!(
        first(10, true),
        named(&[("Acrobat Pod", 0), ("Umbrella Pod", 0), ("Wave Pod", 0)])
    );
    assert_eq!(
        first(11, true),
        named(&[
            ("Quick Jump Legs", 0),
            ("Ground Legs", 0),
            ("Short Thrust Legs", 0)
        ])
    );
    assert_eq!(
        first(12, true),
        named(&[("Basic Arena", 3), ("Crevice Court", 1), ("L Formation", 0)])
    );
}

/// La catégorie de la plaque (BG2) de chaque onglet (`GarageInfoBg2ShowForCategory` : 0 corps,
/// 1 gun, 2 jambes) et la variante de la palette du panneau `[CRA][CONFIRMÉ EXP-067]`.
pub const PANEL_CATEGORY: [usize; 6] = [0, 1, 1, 1, 2, 2];
pub const PANEL_VARIANT: usize = 0;

/// d2a : les fonds de l'écran du bas (moteur A), toute la mémoire des fonds (64 Kio) et la
/// palette standard des fonds, aux états où l'écran est installé : rejoués sur une mémoire qui
/// persiste (la carte du fond de la maquette, plus petite, laisse en place la suite de celle
/// d'une arène), d'après les onglets et les arènes montrées du carnet.
#[test]
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = battle_states();
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    if states.is_empty() {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    let game = save.game.expect("bloc de partie");
    let art = hadron_assets::load_battle_data_bottom(rom).expect("fonds du bas");
    // Témoin : le bas d'Items (son fond `item_back`, la variante 2) diffère à chaque état.
    let mut witness = vec![0u8; 0x10000];
    let mut witness_pal = vec![0u8; 0x400];
    hadron_assets::load_items_bottom(rom)
        .expect("fonds d'Items")
        .place(&mut witness, &mut witness_pal);
    let (mut checked, mut differing) = (0, 0);
    for film in ["battle", "battle_unlock"] {
        let dir = repo_root().join("traces/menus").join(film);
        let Ok(log) = std::fs::read_to_string(dir.join("battle.log")) else {
            continue;
        };
        let unlock = log
            .lines()
            .next()
            .is_some_and(|l| l.split(';').nth(4) == Some("1"));
        let arenas = {
            let mut flags = hadron_assets::part_flags(&game, 12).to_vec();
            if unlock {
                flags
                    .iter_mut()
                    .filter(|f| **f != 0)
                    .for_each(|f| *f |= 0x0F);
            }
            hadron_assets::catalog_rows(rom, 12, &flags).expect("arènes")
        };
        let mut bg = vec![0u8; 0x10000];
        let mut pal = vec![0u8; 0x400];
        let mut shown: Option<(usize, i64)> = None;
        // Les tours du carnet (image, onglet, entrée, premier de sa séance), puis les états
        // dans l'ordre. Chaque séance repart d'une mémoire neuve (la carte de l'aventure,
        // reconstruite entre deux séances, la laisse à zéro).
        let mut fresh = false;
        let tours: Vec<(i64, usize, i64, bool)> = log
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                match f[0] {
                    "V" => {
                        fresh = true;
                        None
                    }
                    "T" => Some((
                        f[1].parse().unwrap(),
                        f[12].parse().unwrap(),
                        f[3].parse().unwrap(),
                        std::mem::take(&mut fresh),
                    )),
                    _ => None,
                }
            })
            .collect();
        let mut next = 0;
        for state in states.iter().filter(|s| s.parent() == Some(dir.as_path())) {
            let image: i64 = state
                .file_name()
                .and_then(|n| n.to_str()?.strip_prefix("battle_")?.parse().ok())
                .expect("image");
            while next < tours.len() && tours[next].0 + 1011 < image {
                let (_, tab, entry, first) = tours[next];
                if first {
                    bg.fill(0);
                    pal.fill(0);
                    shown = None;
                }
                let now = (tab, if tab == 5 { entry } else { 0 });
                if shown != Some(now) {
                    if tab == 5 {
                        let stage = &arenas[entry as usize].file;
                        let back = hadron_assets::load_stage_background(rom, stage)
                            .expect("fond de l'arène");
                        let colors: Vec<u8> =
                            back.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
                        hadron_assets::place_back(
                            &mut bg,
                            &mut pal,
                            &back.tiles,
                            &back.map,
                            &colors,
                        );
                    } else if shown.is_none_or(|(t, _)| t == 5) {
                        art.place_back(&mut bg, &mut pal);
                    }
                    art.place_panel(&mut bg, &mut pal, PANEL_CATEGORY[tab], PANEL_VARIANT);
                    shown = Some(now);
                }
                next += 1;
            }
            checked += 1;
            let game_bg = std::fs::read(state.join("bg_a.bin")).expect("bg_a");
            let game_pal = std::fs::read(state.join("pal.bin")).expect("pal");
            assert!(
                witness != game_bg && witness_pal[..0x200] != game_pal[..0x200],
                "{} : le témoin passe",
                state.display()
            );
            let mut bad = spans(&bg, &game_bg);
            for (a, b) in spans(&pal[..0x200], &game_pal[..0x200]) {
                bad.push((0x100000 + a, 0x100000 + b));
            }
            if !bad.is_empty() {
                differing += 1;
                eprintln!("{} (onglet {:?}) : écarts {bad:x?}", state.display(), shown);
            }
        }
    }
    eprintln!(
        "{checked} états : fonds du bas identiques sur {}",
        checked - differing
    );
    assert_eq!(differing, 0, "fonds du bas différents du jeu");
}
