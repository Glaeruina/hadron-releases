//! L'écran de la liste de *Customize* (moteur B) contre les états 2D relevés par
//! `garage_film.lua` (EXP-067, Garage, G2 partie d) : `traces/menus/garage/customize*/garage_<N>/`.
//!
//! À chaque état relevé pendant une liste, la mémoire des fonds du moteur B (128 Kio) et ses
//! palettes étendues : celles du menu (G1, colonne *Customize*), puis les fonds de la liste
//! (`GarageCusBgCreate`) et la barre des onglets de la liste du carnet (`GarageTabBarRedraw`).

use crate::files::{repo_root, rom};

const FILMS: [&str; 3] = ["customize", "customize_unlock", "customize_touch"];

/// Les tours du carnet : image, état, et les mots de la liste (`L`).
pub fn tours(text: &str) -> Vec<(i64, i64, Vec<i64>)> {
    let mut out: Vec<(i64, i64, Vec<i64>)> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push((f[1].parse().unwrap(), f[6].parse().unwrap(), Vec::new())),
            "L" => {
                if let Some(t) = out.last_mut() {
                    t.2 = f[1..10]
                        .iter()
                        .map(|v| i64::from_str_radix(v, 16).unwrap())
                        .collect();
                }
            }
            _ => {}
        }
    }
    out
}

/// Les états 2D relevés d'un film : (image du film, dossier).
pub fn probes(film: &str, base: i64) -> Vec<(i64, std::path::PathBuf)> {
    let dir = repo_root().join("traces/menus/garage").join(film);
    let mut out: Vec<(i64, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let n: i64 = name.strip_prefix("garage_")?.parse().ok()?;
            Some((n - base, e.path()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn the_list_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let saved = crate::common::dumped_saved_game(rom).expect("partie");
    let game = save.game.as_ref().expect("partie");
    let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces");
    let classes = hadron_assets::part_order_classes(rom);
    let top = hadron_assets::load_garage_top(rom).expect("fonds du menu");
    let cus = hadron_assets::load_garage_cus(rom).expect("fonds de la liste");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = crate::files::trace(format!("traces/menus/garage/{film}/garage.log"))
        else {
            return;
        };
        let base: i64 = text
            .lines()
            .next()
            .unwrap()
            .split(';')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        let tours = tours(&text);
        for (n, dir) in probes(film, base) {
            // Le tour dont la fin d'image précède le relevé de deux images (la recopie au
            // retour de balayage).
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(8..=12).contains(&t.1) {
                continue;
            }
            let (slot, count, tab) = (t.2[0] as usize, t.2[5] as i32, t.2[6] as i32);
            // La palette de chaque onglet : la classe de son groupe (`PartListTabPalettesBuild`).
            let mut groups: Vec<u32> = parts.catalogs[slot]
                .lines
                .iter()
                .filter(|l| l.flags & 1 != 0 && (1..=20).contains(&l.group))
                .map(|l| l.group)
                .collect();
            groups.sort_unstable();
            groups.dedup();
            let palettes: Vec<u16> = groups.iter().map(|&g| classes[slot][g as usize]).collect();
            assert_eq!(palettes.len() as i32, count, "{film} {n} : onglets");
            let mut bg = vec![0u8; 0x20000];
            let mut ext = vec![0u8; 0x8000];
            top.place(0, false, &mut bg, &mut ext);
            cus.place(&mut bg, &mut ext);
            cus.tab_bar(count, tab, &palettes, &mut bg);
            let game_bg = std::fs::read(dir.join("bg_b.bin")).expect("bg_b");
            let game_ext = std::fs::read(dir.join("extpal_H.bin")).expect("extpal_H");
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            assert_eq!(
                first(&bg, &game_bg),
                None,
                "{film} {n} : fonds (onglet {tab})"
            );
            assert_eq!(
                first(&ext, &game_ext),
                None,
                "{film} {n} : palettes étendues"
            );
            compared += 1;
        }
    }
    eprintln!("{compared} états de la liste : fonds du moteur B identiques");
    assert!(compared > 40, "assez d'états jugés");
}

/// Les tuiles et les palettes des sprites de la liste (`GarageCusObjLoad`), à chaque état
/// relevé pendant une liste.
#[test]
fn the_list_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_cus_obj(rom).expect("sprites de la liste");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = crate::files::trace(format!("traces/menus/garage/{film}/garage.log"))
        else {
            return;
        };
        let base: i64 = text
            .lines()
            .next()
            .unwrap()
            .split(';')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        let tours = tours(&text);
        for (n, dir) in probes(film, base) {
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(8..=12).contains(&t.1) {
                continue;
            }
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let (obj, pal, ext) = (read("obj_b.bin"), read("pal.bin"), read("extpal_I.bin"));
            let mut ours_obj = obj.clone();
            let mut ours_pal = pal[0x600..0x800].to_vec();
            let mut ours_ext = ext.clone();
            art.place(&mut ours_obj, &mut ours_pal, &mut ours_ext);
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            assert_eq!(
                first(&ours_obj, &obj),
                None,
                "{film} {n} : tuiles des sprites"
            );
            assert_eq!(
                first(&ours_pal, &pal[0x600..0x800]),
                None,
                "{film} {n} : palette"
            );
            assert_eq!(first(&ours_ext, &ext), None, "{film} {n} : palette étendue");
            compared += 1;
        }
    }
    eprintln!("{compared} états : tuiles et palettes des sprites de la liste identiques");
    assert!(compared > 40);
}

/// L'écran du haut pendant une liste (moteur A) : la mémoire du menu (G1 : le fond du diorama,
/// les sprites du menu, les couleurs de la police), puis le panneau d'informations
/// (`HubSceneOpenScreen` : la plaque de la catégorie du genre, la boîte de texte, ses sprites).
#[test]
fn the_list_top_screen_memory_is_like_the_game() {
    let Some(rom) = rom() else { return };
    let menu_obj = hadron_assets::load_garage_obj(rom).expect("sprites du menu");
    let back = hadron_assets::load_garage_bottom(rom, "DIO00_2").expect("fond du diorama");
    let panel = hadron_assets::load_battle_data_bottom(rom).expect("panneau");
    let info = hadron_assets::load_info_obj(rom).expect("sprites du panneau");
    let font = hadron_formats::read_palette(
        &hadron_assets::plain_file(rom, "msg/font.lz/font.NCLR").expect("police"),
    )
    .expect("police")
    .colors;
    // `GarageInfoBg2ShowForCategory` : corps 0, gun, bombe, pod 1, jambes 2.
    const CATEGORY: [usize; 5] = [0, 1, 1, 1, 2];
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = crate::files::trace(format!("traces/menus/garage/{film}/garage.log"))
        else {
            return;
        };
        let base: i64 = text
            .lines()
            .next()
            .unwrap()
            .split(';')
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        let tours = tours(&text);
        for (n, dir) in probes(film, base) {
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(8..=12).contains(&t.1) {
                continue;
            }
            let slot = t.2[0] as usize;
            let (mut bg, mut pal) = (vec![0u8; 0x10000], vec![0u8; 0x400]);
            let (mut obj, mut ext) = (vec![0u8; 0x20000], vec![0u8; 0x4000]);
            let (mut obj_b, mut ext_b) = (vec![0u8; 0x20000], vec![0u8; 0x4000]);
            {
                let (bgp, objp) = pal.split_at_mut(0x200);
                menu_obj.place(&mut obj, &mut obj_b, &mut ext, &mut ext_b, objp);
                back.place(&mut bg, bgp);
            }
            for (k, c) in font.iter().take(32).enumerate() {
                pal[0x200 + 0x1C0 + 2 * k..0x200 + 0x1C2 + 2 * k].copy_from_slice(&c.to_le_bytes());
            }
            panel.place_panel(&mut bg, &mut pal, CATEGORY[slot], 0);
            info.place(&mut obj, &mut pal, &mut ext);
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            let (gbg, gpal, gobj, gext) = (
                read("bg_a.bin"),
                read("pal.bin"),
                read("obj_a.bin"),
                read("extpal_G.bin"),
            );
            assert_eq!(first(&bg, &gbg), None, "{film} {n} : fonds (genre {slot})");
            assert_eq!(first(&pal, &gpal[..0x400]), None, "{film} {n} : palettes");
            // Les tuiles du texte du panneau (dès la tuile `0x368`, `0x1B400`) s'écrivent à
            // chaque tour : jugées avec les textes.
            assert_eq!(
                first(&obj[..0x1B400], &gobj[..0x1B400]),
                None,
                "{film} {n} : sprites"
            );
            assert_eq!(first(&ext, &gext), None, "{film} {n} : palettes étendues");
            compared += 1;
        }
    }
    eprintln!("{compared} états : mémoire du moteur A identique");
    assert!(compared > 40);
}
