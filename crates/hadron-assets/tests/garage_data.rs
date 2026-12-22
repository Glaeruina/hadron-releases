//! *Load / Save Garage Data* contre le jeu, tour par tour (EXP-067, Garage, G4 partie c) : les
//! carnets de `tools/bizhawk-lua/garage_film.lua` sur `garage_data.keys` (la sauvegarde du
//! développeur) et `garage_data_locked.keys` (des pièces non possédées écrites dans Garage 1 et
//! 2, `HADRON_LOCKED=1`).
//!
//! Chaque séance est rejouée par `hadron_sim::garage::Garage`, les tiroirs pris dans le carnet
//! lui-même (lignes `O` du premier tour : les fiches 1 à 8 telles qu'en mémoire). Avant chaque
//! tour : la scène (`T`), la liste quand elle est ouverte (`L`), la manette (`G`) ; pendant le
//! tour : les sons (`S`) ; les luminosités dans l'ordre (`B`). À la fin : les tiroirs et leurs
//! noms comme les dernières lignes `O`, et le Robo porté comme le montrent les captures.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_formats::PartFamily;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::common::dumped_saved_game;
use crate::files::{rom, trace};
use crate::garage_customize::{changes, log_parts, parse, scene_line};
use crate::screen_sound::MusicLog;

/// Les carnets, et le Robo porté à la fin de chaque film (les captures de la colonne
/// *Customize* ; le premier film recharge à la fin le tiroir où il avait rangé le Robo de
/// départ).
const LOGS: [(&str, [&str; 5]); 2] = [
    (
        "traces/menus/garage/data/garage.log",
        ["SP_07", "gun008", "bomb005", "pod026", "leg002"],
    ),
    (
        "traces/menus/garage/data_locked/garage.log",
        ["SP_07", "gun008", "bomb001", "pod001", "leg001"],
    ),
];

/// Les lignes `O` : la première et la dernière de chaque fiche (0 à 8) et des noms (9).
fn loadout_lines(text: &str) -> ([Vec<u8>; 10], [Vec<u8>; 10]) {
    let mut first: [Vec<u8>; 10] = Default::default();
    let mut last: [Vec<u8>; 10] = Default::default();
    for line in text.lines().filter(|l| l.starts_with("O;")) {
        let f: Vec<&str> = line.split(';').collect();
        let n: usize = f[2].parse().expect("fiche");
        let bytes: Vec<u8> = (0..f[3].len())
            .step_by(2)
            .map(|k| u8::from_str_radix(&f[3][k..k + 2], 16).expect("hexa"))
            .collect();
        if first[n].is_empty() {
            first[n] = bytes.clone();
        }
        last[n] = bytes;
    }
    (first, last)
}

/// Le texte terminé par un `00`.
fn text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect()
}

/// Les lignes du catalogue des cinq pièces d'une fiche d'équipement (noms en `+4`, 8 octets).
fn record_lines(rom: &hadron_rom::Rom, record: &[u8]) -> [usize; 5] {
    std::array::from_fn(|k| {
        let name = text(&record[4 + 8 * k..12 + 8 * k]);
        hadron_assets::part_index(rom, PartFamily::ALL[k], &name).expect("pièce du catalogue")
    })
}

/// Les noms de fichier des pièces de lignes `lines`.
fn files(parts: &hadron_sim::garage::Parts, lines: [usize; 5]) -> [String; 5] {
    std::array::from_fn(|k| parts.catalogs[k].lines[lines[k]].file.clone())
}

#[test]
fn load_and_save_garage_data_follow_the_game() {
    let Some(rom) = rom() else { return };
    let Some(saved) = dumped_saved_game(rom) else {
        return;
    };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    for (log_path, worn) in LOGS {
        let Some(text) = trace(log_path) else { return };
        let log = parse(&text);
        let mut parts = log_parts(rom, game, &saved.loadout, &log, log_path);
        let (first, last) = loadout_lines(&text);
        for k in 0..8 {
            parts.drawers[k] = record_lines(rom, &first[k + 1]);
            parts.drawer_names[k] = first[9][25 * k..25 * k + 25]
                .iter()
                .copied()
                .take_while(|&b| b != 0)
                .collect();
        }
        let mut compared = 0;
        assert_eq!(log.sessions.len(), 1, "{log_path} : une séance");
        let (tours, bright) = &log.sessions[0];
        let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
        let mut pad = Pad::default();
        let mut shown = vec![garage.fade.brightness()];
        let mut music = MusicLog::new(log.starts[0]);
        for (k, tour) in tours.iter().enumerate() {
            let at = format!("{log_path}, tour {k} (image {})", tour.image);
            assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
            if garage.in_list && garage.rename.is_none() {
                assert_eq!(garage.list.words()[..], tour.list[..], "{at} : liste");
            }
            let frames = tour.t[10] as u16;
            let before = if k == 0 {
                frames
            } else {
                tours[k - 1].t[10] as u16
            };
            pad.read(tour.pad[3], before);
            assert_eq!(
                [pad.pressed, pad.released, pad.held],
                tour.pad[1..4],
                "{at} : touches"
            );
            assert_eq!(pad.counters[..], tour.pad[4..16], "{at} : compteurs");
            let p = &tour.touch;
            let touch = Touch {
                was_down: p[2] == 1,
                down: p[6] == 1,
                x: p[4] as i32,
                y: p[5] as i32,
            };
            let ours = garage.tour(&mut pad, touch, i32::from(frames));
            assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
            assert_eq!(ours.done, k == tours.len() - 1, "{at} : sortie");
            music.add(
                k,
                tour.image,
                tours.get(k + 1).map(|t| t.image),
                &ours.music,
            );
            shown.push(garage.fade.brightness());
            compared += 1;
        }
        // Le relevé du son a rejoué le premier film (la sauvegarde du développeur).
        if log_path == LOGS[0].0 {
            music.check("garage_data", log_path);
        }
        let game_b = changes(bright.iter().copied());
        let ours_b = changes(shown);
        assert_eq!(
            game_b[..],
            ours_b[..game_b.len()],
            "{log_path} : luminosités"
        );
        // Les tiroirs et leurs noms rangés en mémoire, comme les dernières lignes `O`.
        for k in 0..8 {
            assert_eq!(
                garage.parts.drawers[k],
                record_lines(rom, &last[k + 1]),
                "{log_path} : tiroir {}",
                k + 1
            );
            let name: Vec<u8> = last[9][25 * k..25 * k + 25]
                .iter()
                .copied()
                .take_while(|&b| b != 0)
                .collect();
            assert_eq!(
                garage.parts.drawer_names[k],
                name,
                "{log_path} : nom du tiroir {}",
                k + 1
            );
        }
        assert_eq!(
            files(&garage.parts, garage.parts.equipped),
            worn.map(String::from),
            "{log_path} : le Robo porté à la fin"
        );
        eprintln!(
            "{log_path} : {compared} tours identiques au jeu (scène, liste, manette, sons), tiroirs et noms identiques"
        );
        // Le premier film joué aussi depuis la carte (`map_film.lua`, `data_map/`) : la partie en
        // mémoire au départ, et à la fin, revenu sur la carte. Les neuf fiches et les noms que
        // `store_garage` écrit sont ceux du jeu.
        if log_path.contains("/data/")
            && let (Some(mut block), Some(end)) = (
                std::fs::read(
                    crate::files::repo_root().join("traces/menus/garage/data_map/save_game.bin"),
                )
                .ok(),
                std::fs::read(
                    crate::files::repo_root()
                        .join("traces/menus/garage/data_map/save_game_end.bin"),
                )
                .ok(),
            )
        {
            let start = block.clone();
            hadron_assets::store_garage(&mut block, &garage.parts);
            let span = |b: &[u8]| {
                (
                    b[0xB28..0xB28 + 9 * 0x3D0].to_vec(),
                    b[0x2D78..0x2D78 + 200].to_vec(),
                )
            };
            assert_eq!(
                span(&block),
                span(&end),
                "{log_path} : fiches et noms écrits"
            );
            // Témoin : le bloc de départ diffère de celui de la fin. (Le film ne distingue pas la
            // fiche entière recopiée des seuls noms de pièces : le tiroir rangé avait déjà la
            // pose du Robo porté.)
            let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x != y).count();
            let untouched =
                differ(&span(&start).0, &span(&end).0) + differ(&span(&start).1, &span(&end).1);
            assert!(untouched > 0, "{log_path} : le film ne change rien");
            eprintln!(
                "{log_path} : fiches 0 à 8 et noms des tiroirs écrits comme le jeu ; témoin : {untouched} octets différents sans écriture"
            );
        }
    }
}

/// Les films de G4 et leurs états 2D.
const FILMS: [&str; 2] = ["data", "data_locked"];

/// L'image de départ d'un carnet (ligne `#;départ`).
fn base_of(text: &str) -> i64 {
    text.lines()
        .next()
        .unwrap()
        .split(';')
        .nth(2)
        .unwrap()
        .parse()
        .unwrap()
}

/// L'écran de la liste des tiroirs (moteur B) contre les états 2D relevés pendant une liste de
/// genre 6 ou 7 : la mémoire du menu (colonne *Load/Save*), les fonds de la liste
/// (`GarageCusBgCreate`), la barre de 2 onglets, chacun en palette 0.
#[test]
fn the_drawer_list_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let top = hadron_assets::load_garage_top(rom).expect("fonds du menu");
    let cus = hadron_assets::load_garage_cus(rom).expect("fonds de la liste");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        let tours = crate::garage_cus_memory::tours(&text);
        let mut keyboard = Vec::new();
        replay(rom, &text, |image, g, _| {
            if g.rename.is_some() {
                keyboard.push(image);
            }
        });
        for (n, dir) in crate::garage_cus_memory::probes(film, base_of(&text)) {
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(matches!(t.1, 8..=12 | 16)) || t.2[0] < 6 || keyboard.contains(&t.0) {
                continue;
            }
            let mut bg = vec![0u8; 0x20000];
            let mut ext = vec![0u8; 0x8000];
            top.place(hadron_sim::garage::kinds::DATA, false, &mut bg, &mut ext);
            cus.place(&mut bg, &mut ext);
            cus.tab_bar(2, t.2[6] as i32, &[0, 0], &mut bg);
            let mut game_bg = std::fs::read(dir.join("bg_b.bin")).expect("bg_b");
            let mut game_ext = std::fs::read(dir.join("extpal_H.bin")).expect("extpal_H");
            // La carte de BG1 (`0xC800`) et sa palette étendue (n° 1) gardent ce qu'y a écrit le
            // clavier ; BG1 n'est pas affiché pendant la liste (`DISPCNT` `0xC0211515`) : non
            // jugées.
            game_bg[0xC800..0xD000].fill(0);
            game_ext[0x2000..0x4000].fill(0);
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            assert_eq!(first(&bg, &game_bg), None, "{film} {n} : fonds");
            assert_eq!(
                first(&ext, &game_ext),
                None,
                "{film} {n} : palettes étendues"
            );
            compared += 1;
        }
    }
    eprintln!("{compared} états de la liste des tiroirs : fonds du moteur B identiques");
    assert!(compared >= 4, "assez d'états jugés");
}

/// Rejoue le carnet `text` d'un film de G4 sans juger, et rend, après chaque tour, son image et
/// le Garage (pour le dessin).
pub fn replay(
    rom: &hadron_rom::Rom,
    text: &str,
    mut each: impl FnMut(i64, &Garage, &hadron_sim::garage::Tour),
) -> Option<()> {
    let saved = dumped_saved_game(rom)?;
    let save = crate::common::dumped_save()?;
    let game = save.game.as_ref()?;
    let log = parse(text);
    let mut parts = log_parts(rom, game, &saved.loadout, &log, "G4");
    let (first, _) = loadout_lines(text);
    for k in 0..8 {
        parts.drawers[k] = record_lines(rom, &first[k + 1]);
        parts.drawer_names[k] = first[9][25 * k..25 * k + 25]
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .collect();
    }
    let (tours, _) = &log.sessions[0];
    let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts, tours[0].rand);
    let mut pad = Pad::default();
    for (k, tour) in tours.iter().enumerate() {
        let frames = tour.t[10] as u16;
        let before = if k == 0 {
            frames
        } else {
            tours[k - 1].t[10] as u16
        };
        pad.read(tour.pad[3], before);
        let p = &tour.touch;
        let touch = Touch {
            was_down: p[2] == 1,
            down: p[6] == 1,
            x: p[4] as i32,
            y: p[5] as i32,
        };
        let ours = garage.tour(&mut pad, touch, i32::from(frames));
        each(tour.image, &garage, &ours);
    }
    Some(())
}

/// Les tuiles et les palettes des sprites de la liste des tiroirs (`GarageCusObjLoad`, comme
/// *Customize*).
#[test]
fn the_drawer_list_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_cus_obj(rom).expect("sprites de la liste");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        let tours = crate::garage_cus_memory::tours(&text);
        let mut keyboard = Vec::new();
        replay(rom, &text, |image, g, _| {
            if g.rename.is_some() {
                keyboard.push(image);
            }
        });
        for (n, dir) in crate::garage_cus_memory::probes(film, base_of(&text)) {
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(matches!(t.1, 8..=12 | 16)) || t.2[0] < 6 || keyboard.contains(&t.0) {
                continue;
            }
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let (obj, pal, ext) = (read("obj_b.bin"), read("pal.bin"), read("extpal_I.bin"));
            let mut ours_obj = obj.clone();
            let mut ours_pal = pal[0x600..0x800].to_vec();
            let mut ours_ext = ext.clone();
            art.place(&mut ours_obj, &mut ours_pal, &mut ours_ext);
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            assert_eq!(first(&ours_obj, &obj), None, "{film} {n} : tuiles");
            assert_eq!(
                first(&ours_pal, &pal[0x600..0x800]),
                None,
                "{film} {n} : palette"
            );
            assert_eq!(first(&ours_ext, &ext), None, "{film} {n} : palette étendue");
            compared += 1;
        }
    }
    eprintln!(
        "{compared} états de la liste des tiroirs : tuiles et palettes des sprites identiques"
    );
    assert!(compared >= 4);
}

/// L'écran du haut pendant une liste de tiroirs (moteur A) : la mémoire du menu (sprites, fond
/// du diorama, couleurs de la police), puis la boîte (`garage/box`) à la place du panneau des
/// pièces.
#[test]
fn the_drawer_list_top_screen_memory_is_like_the_game() {
    let Some(rom) = rom() else { return };
    let menu_obj = hadron_assets::load_garage_obj(rom).expect("sprites du menu");
    let back = hadron_assets::load_garage_bottom(rom, "DIO00_2").expect("fond du diorama");
    let boxed = hadron_assets::load_garage_box(rom).expect("boîte");
    let font = hadron_formats::read_palette(
        &hadron_assets::plain_file(rom, "msg/font.lz/font.NCLR").expect("police"),
    )
    .expect("police")
    .colors;
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        let tours = crate::garage_cus_memory::tours(&text);
        let mut keyboard = Vec::new();
        replay(rom, &text, |image, g, _| {
            if g.rename.is_some() {
                keyboard.push(image);
            }
        });
        for (n, dir) in crate::garage_cus_memory::probes(film, base_of(&text)) {
            let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !(matches!(t.1, 8..=12 | 16)) || t.2[0] < 6 || keyboard.contains(&t.0) {
                continue;
            }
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
            boxed.place(&mut bg, &mut pal, &mut obj, &mut ext);
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            let (gbg, gpal, gobj, gext) = (
                read("bg_a.bin"),
                read("pal.bin"),
                read("obj_a.bin"),
                read("extpal_G.bin"),
            );
            assert_eq!(first(&bg, &gbg), None, "{film} {n} : fonds");
            assert_eq!(first(&pal, &gpal[..0x400]), None, "{film} {n} : palettes");
            // Les tuiles du texte de l'aperçu (dès `0x1B000`) s'écrivent à chaque ligne : jugées
            // avec les textes.
            assert_eq!(
                first(&obj[..0x1B000], &gobj[..0x1B000]),
                None,
                "{film} {n} : sprites"
            );
            assert_eq!(first(&ext, &gext), None, "{film} {n} : palettes étendues");
            compared += 1;
        }
    }
    eprintln!("{compared} états de la liste des tiroirs : mémoire du moteur A identique");
    assert!(compared >= 4);
}

/// Les fonds de l'écran de saisie du nom (moteur B) contre les états relevés pendant le
/// clavier : la mémoire de la liste, puis les fonds du clavier (`garage/rename/bg.lz`) et sa
/// barre d'onglets.
#[test]
fn the_keyboard_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let top = hadron_assets::load_garage_top(rom).expect("fonds du menu");
    let cus = hadron_assets::load_garage_cus(rom).expect("fonds de la liste");
    let rename = hadron_assets::load_garage_rename(rom).expect("fonds du clavier");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        // L'onglet du clavier après chaque tour où il est ouvert.
        let mut tabs: Vec<(i64, i32, i32)> = Vec::new();
        replay(rom, &text, |image, g, _| {
            if let Some(r) = &g.rename {
                tabs.push((image, r.tab, g.list.tab));
            }
        });
        for (n, dir) in crate::garage_cus_memory::probes(film, base_of(&text)) {
            let Some(&(_, tab, page)) = tabs.iter().rev().find(|t| t.0 <= n - 2) else {
                continue;
            };
            if !tabs.iter().any(|t| t.0 <= n - 2 && n - 2 - t.0 < 4) {
                continue;
            }
            let mut bg = vec![0u8; 0x20000];
            let mut ext = vec![0u8; 0x8000];
            top.place(hadron_sim::garage::kinds::DATA, false, &mut bg, &mut ext);
            cus.place(&mut bg, &mut ext);
            cus.tab_bar(2, page, &[0, 0], &mut bg);
            rename.place(tab, &mut bg, &mut ext);
            let game_bg = std::fs::read(dir.join("bg_b.bin")).expect("bg_b");
            let game_ext = std::fs::read(dir.join("extpal_H.bin")).expect("extpal_H");
            let diff: Vec<usize> = (0..bg.len()).filter(|&i| bg[i] != game_bg[i]).collect();
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            if !diff.is_empty() {
                eprintln!(
                    "{film} {n} : {} octets, de {:#x} à {:#x}",
                    diff.len(),
                    diff[0],
                    diff[diff.len() - 1]
                );
            }
            assert_eq!(diff.first(), None, "{film} {n} : fonds (onglet {tab})");
            assert_eq!(
                first(&ext, &game_ext),
                None,
                "{film} {n} : palettes étendues"
            );
            compared += 1;
        }
    }
    eprintln!("{compared} états du clavier : fonds du moteur B identiques");
    assert!(compared >= 8);
}

/// Les tuiles et la palette des sprites du clavier (`garage/rename/obj.lz`), aux états relevés
/// pendant le clavier.
#[test]
fn the_keyboard_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_garage_rename_obj(rom).expect("sprites du clavier");
    let mut compared = 0;
    for film in FILMS {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        let mut open = Vec::new();
        replay(rom, &text, |image, g, _| {
            if g.rename.is_some() {
                open.push(image);
            }
        });
        for (n, dir) in crate::garage_cus_memory::probes(film, base_of(&text)) {
            if !open.iter().any(|&t| t <= n - 2 && n - 2 - t < 4) {
                continue;
            }
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let (obj, ext) = (read("obj_b.bin"), read("extpal_I.bin"));
            let mut ours_obj = obj.clone();
            let mut ours_ext = ext.clone();
            art.place(&mut ours_obj, &mut ours_ext);
            let first = |a: &[u8], b: &[u8]| a.iter().zip(b).position(|(x, y)| x != y);
            assert_eq!(first(&ours_obj, &obj), None, "{film} {n} : tuiles");
            assert_eq!(first(&ours_ext, &ext), None, "{film} {n} : palette étendue");
            compared += 1;
        }
    }
    eprintln!("{compared} états du clavier : tuiles et palette des sprites identiques");
    assert!(compared >= 8);
}

/// La file de tâches et l'état du Robo contre le jeu, tour par tour (EXP-067, G4 d5) : le
/// relevé de la vitrine (`garage_cus_view.lua` sur les mêmes films : lignes `Q`, la file au
/// début du dessin, et `S`, l'état des pièces, les bits, la pose, les animations), les
/// rechargements complets de l'aperçu des tiroirs compris.
#[test]
fn the_drawer_previews_load_like_the_game() {
    let Some(rom) = rom() else { return };
    for (film, view) in [("data", "data_view"), ("data_locked", "data_locked_view")] {
        let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
            return;
        };
        let Some(seen) = trace(format!("traces/menus/garage/{view}/garage_cus_view.log")) else {
            return;
        };
        let robo: Vec<Vec<&str>> = seen
            .lines()
            .filter(|l| l.starts_with("S;"))
            .map(|l| l.split(';').skip(2).collect())
            .collect();
        let queues: Vec<Vec<&str>> = seen
            .lines()
            .filter(|l| l.starts_with("Q;"))
            .map(|l| l.split(';').skip(10).collect())
            .collect();
        let mut tour_no = 0;
        let mut error: Option<String> = None;
        replay(rom, &text, |image, g, _| {
            let v = &g.view;
            let mut state: Vec<String> = v.states.iter().map(i32::to_string).collect();
            state.push(format!("{:X}", v.bits));
            state.push(v.pose.to_string());
            state.extend(v.anim_on.iter().map(|&b| i32::from(b).to_string()));
            let mut queue = vec![v.queue.len().to_string()];
            queue.extend(v.queue.iter().take(8).map(|j| format!("{:X}", j.address())));
            if error.is_none()
                && let Some(theirs) = queues.get(tour_no)
                && theirs[..queue.len().min(theirs.len())] != queue[..]
            {
                error = Some(format!(
                    "{view}, tour {tour_no} (image {image}) : file {theirs:?} ; nous {queue:?}"
                ));
            }
            if error.is_none()
                && let Some(theirs) = robo.get(tour_no)
                && theirs[..12] != state[..]
            {
                error = Some(format!(
                    "{view}, tour {tour_no} (image {image}) : Robo {theirs:?} ; nous {state:?}"
                ));
            }
            tour_no += 1;
        });
        if let Some(e) = error {
            panic!("{e}");
        }
        eprintln!("{view} : {tour_no} tours identiques au jeu (file, Robo)");
    }
}
