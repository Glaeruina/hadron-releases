//! La mémoire 2D du menu du Garage contre le jeu (EXP-067, Garage, G1 partie d) : les états
//! relevés par `garage_film.lua` (`traces/menus/garage/menu/garage_<N>/`, `menu_unlock/…`).
//!
//! Les fonds de l'écran du haut (moteur B) posés comme le jeu pour la colonne du moment
//! (`load_garage_top`, `GarageTopArt::place`) sur une mémoire vide : toute la mémoire des fonds
//! (128 Kio) et des palettes étendues (32 Kio), aux états où le Garage est installé (colonne
//! du dernier tour commencé deux images avant au moins).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::garage::MAP_COLUMNS;

use crate::files::{repo_root, rom};
use crate::items_memory::spans;

/// Un état relevé : son dossier et la colonne du Garage à cette image (`None` hors du Garage).
pub struct GarageState {
    pub dir: std::path::PathBuf,
    pub frame: i64,
    pub column: Option<usize>,
}

/// Les états relevés des deux films, avec la colonne lue dans le carnet : celle du dernier tour
/// commencé au moins deux images avant (la copie vers la mémoire vidéo se fait au VBlank qui
/// suit le tour).
pub fn garage_states() -> Vec<GarageState> {
    let base = 1011;
    let mut out = Vec::new();
    for film in ["menu", "menu_unlock"] {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(log) = std::fs::read_to_string(dir.join("garage.log")) else {
            continue;
        };
        // (image, colonne) à chaque tour, et les bornes de chaque séance.
        let mut tours: Vec<(i64, Option<usize>)> = Vec::new();
        for line in log.lines() {
            let f: Vec<&str> = line.split(';').collect();
            match f[0] {
                "T" => tours.push((f[1].parse().unwrap(), Some(f[8].parse().unwrap()))),
                "E" => tours.push((f[1].parse::<i64>().unwrap() + 1, None)),
                _ => {}
            }
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(n) = name
                .strip_prefix("garage_")
                .and_then(|n| n.parse::<i64>().ok())
            else {
                continue;
            };
            let frame = n - base;
            let column = tours
                .iter()
                .rev()
                .find(|(at, _)| *at <= frame - 2)
                .and_then(|&(_, c)| c);
            out.push(GarageState {
                dir: entry.path(),
                frame,
                column,
            });
        }
    }
    out.sort_by_key(|s| s.dir.clone());
    out
}

#[test]
fn the_top_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states: Vec<_> = garage_states()
        .into_iter()
        .filter(|s| s.column.is_some() && s.frame >= 300)
        .collect();
    if states.is_empty() {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_garage_top(rom).expect("fonds du haut");
    let mut differing = 0;
    for state in &states {
        let kind = MAP_COLUMNS[state.column.unwrap()].kind;
        let game_bg = std::fs::read(state.dir.join("bg_b.bin")).expect("bg_b");
        let game_ext = std::fs::read(state.dir.join("extpal_H.bin")).expect("extpal_H");
        // Le Garage laisse tout le reste à zéro : nos fonds posés sur une mémoire vide.
        let (mut bg, mut ext) = (vec![0u8; 0x20000], vec![0u8; 0x8000]);
        art.place(kind, false, &mut bg, &mut ext);
        // Témoin : le panneau et la palette d'une autre colonne changent la mémoire.
        let (mut wbg, mut wext) = (game_bg.clone(), game_ext.clone());
        art.place(if kind == 0 { 2 } else { 0 }, false, &mut wbg, &mut wext);
        assert_ne!(wbg, game_bg, "{} : le témoin passe", state.dir.display());
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&ext, &game_ext) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!(
                "{} (image {}, colonne {:?}) : écarts {bad:x?}",
                state.dir.display(),
                state.frame,
                state.column
            );
        }
    }
    eprintln!(
        "{} états : fonds du haut identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "fonds du haut différents du jeu");
}

/// Les tuiles et palettes des sprites du menu (`load_garage_obj`, `GarageObjArt::place`),
/// posées sur la mémoire du jeu : tout octet qu'elles changent est un écart.
#[test]
fn the_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states: Vec<_> = garage_states()
        .into_iter()
        .filter(|s| s.column.is_some() && s.frame >= 300)
        .collect();
    if states.is_empty() {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_garage_obj(rom).expect("sprites du menu");
    let dirt = hadron_assets::load_dirt_robo(rom).expect("silhouette");
    let mut differing = 0;
    for state in &states {
        let read = |name: &str| std::fs::read(state.dir.join(name)).expect("relevé");
        let game = [
            read("obj_a.bin"),
            read("obj_b.bin"),
            read("extpal_G.bin"),
            read("extpal_I.bin"),
            read("pal.bin")[0x200..0x400].to_vec(),
            read("pal.bin")[0x600..0x800].to_vec(),
        ];
        let mut ours = game.clone();
        let [a, b, ea, eb, pa, pb] = &mut ours;
        art.place(a, b, ea, eb, pa);
        // La silhouette de la saleté (`DirtScreenInit`) : tuiles en `0xC000` du moteur B,
        // palettes 1 à 5 de ses sprites.
        dirt.place(b, pb);
        let mut bad = Vec::new();
        for (k, (o, g)) in ours.iter().zip(&game).enumerate() {
            for (x, y) in spans(o, g) {
                bad.push((k, x, y));
            }
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!(
                "{} (image {}) : écarts {bad:x?}",
                state.dir.display(),
                state.frame
            );
        }
    }
    eprintln!(
        "{} états : tuiles et palettes des sprites identiques sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "sprites du menu différents du jeu");
}

/// Le fond du bas (BG1 du moteur A : le fond du diorama porté, `DIO00_2` → `BG_DIO00_1`) et la
/// palette des fonds du bas, posés sur une mémoire vide : toute la mémoire des fonds du moteur A
/// (64 Kio) et sa palette des fonds (`0x200` octets).
#[test]
fn the_bottom_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let states: Vec<_> = garage_states()
        .into_iter()
        .filter(|s| s.column.is_some() && s.frame >= 300)
        .collect();
    if states.is_empty() {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_garage_bottom(rom, "DIO00_2").expect("fond du bas");
    let (mut bg, mut palette) = (vec![0u8; 0x10000], vec![0u8; 0x200]);
    art.place(&mut bg, &mut palette);
    let mut differing = 0;
    for state in &states {
        let game_bg = std::fs::read(state.dir.join("bg_a.bin")).expect("bg_a");
        let game_pal = std::fs::read(state.dir.join("pal.bin")).expect("pal")[..0x200].to_vec();
        let mut bad = spans(&bg, &game_bg);
        for (a, b) in spans(&palette, &game_pal) {
            bad.push((0x100000 + a, 0x100000 + b));
        }
        if !bad.is_empty() {
            differing += 1;
            eprintln!(
                "{} (image {}) : écarts {bad:x?}",
                state.dir.display(),
                state.frame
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

/// Les descriptions des pièces tiennent dans leur boîte (trois lignes) et n'ont aucune attente
/// (codes W et P) : l'avance automatique du texte (`TextCtx + 0x6C`, `+0x70`) n'a rien à faire
/// dans les listes du Garage.
#[test]
fn part_descriptions_never_wait() {
    let Some(rom) = crate::files::rom() else {
        return;
    };
    let texts = hadron_assets::load_garage_list_texts(rom).expect("textes");
    let mut seen = 0;
    for text in texts.descriptions.iter().flatten() {
        assert!(
            !text.contains("\u{8}W") && !text.contains("\u{8}P"),
            "{text:?}"
        );
        assert!(text.lines().count() <= 3, "{text:?}");
        seen += 1;
    }
    assert_eq!(seen, 58 + 63 + 53 + 56 + 27);
}
