//! L'écran FREE BATTLE du combat libre de la borne : ses deux écrans, image par image, contre
//! les captures du jeu (12.5, L3b, EXP-073).
//!
//! Relevés : le carnet léger `traces/teleport/<film>/min/free.log` (un tour d'écran par ligne
//! `EP`) et les captures du relevé lourd `traces/teleport/<film>/fight/` (une par image).
//!
//! Image : chaque passage dans l'écran est rejoué tour par tour avec la manette du jeu ; chaque
//! image d'un tour est comparée à la capture de la même image, listes de pièces et vitrine 3D
//! comprises (L3c).

use hadron_client::free_setup_scene::{FreeSetupArtSet, FreeSetupScene};
use hadron_sim::Rand;
use hadron_sim::free_setup::FreeSetup;

use crate::arcade_frames::{capture, crop, describe};
use crate::assets_common::director::dumped_film_save;
use crate::assets_common::kiosk_log::setup_visits;
use crate::files::{repo_root, rom, shared_rom, trace};

/// Ce que le juge d'un film rend : les images comparées, dont celles des listes de pièces, et
/// les différentes (image, pixels).
struct Verdict {
    compared: usize,
    lists: usize,
    /// Les images au reste connu (la première image éclairée d'un passage).
    known: usize,
    /// Les images d'une liste où la 3D du tour d'avant reste affichée (un onglet changé).
    late_3d: usize,
    bad: Vec<(i64, usize)>,
}

/// Les lignes où la première image éclairée d'un passage peut manquer de sprites : les 46
/// premières de chaque écran (au côté du CPU, le haut n'y a que son titre ; au côté MY ROBO,
/// aussi l'étiquette et la première rangée de l'étagère du CPU ; une ligne de plus sous un nom à
/// icône : `icons_kiosk`).
const LATE_OAM_ROWS: [std::ops::Range<usize>; 2] = [0..46, 192..239];

/// Le juge d'un film : pour chaque passage, cherche le retard des captures qui égale le plus
/// d'images, puis les compare toutes. Rien si la ROM ou le relevé manquent.
fn judge(film: &str) -> Option<Verdict> {
    let rom = rom()?;
    let text = trace(format!("traces/teleport/{film}/min/free.log"))?;
    let dir = format!("traces/teleport/{film}/fight");
    let Some(save) = dumped_film_save(&dir) else {
        eprintln!("{dir} : la photo de la partie manque, test ignoré.");
        return None;
    };
    let game = save.game.as_ref().expect("partie");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie lue");
    let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces");
    let mut set = FreeSetupArtSet::load(&shared_rom()?, &save).expect("images");
    let only: Option<usize> = std::env::var("HADRON_VISIT")
        .ok()
        .and_then(|n| n.parse().ok());
    let pair = std::env::var("HADRON_PAIR")
        .ok()
        .and_then(|n| n.parse::<i64>().ok());
    let mut verdict = Verdict {
        compared: 0,
        lists: 0,
        known: 0,
        late_3d: 0,
        bad: Vec::new(),
    };
    // Au premier passage, le CPU porte notre Robo ; ensuite, ce que le passage d'avant a rendu.
    let (mut mine, mut cpu, mut kept) = (parts.equipped, parts.equipped, None);
    for (n, visit) in setup_visits(&text).iter().enumerate() {
        let screen = FreeSetup::new(parts.clone(), mine, cpu, kept);
        let mut scene = FreeSetupScene::new(&set, screen);
        let mut rand = Rand::from_seed(visit.seed.expect("générateur"));
        // La première image de chaque tour, refaite depuis les durées (`FramesSinceLastTick`).
        let mut starts: Vec<i64> = visit.tours.iter().map(|t| t.image).collect();
        for k in (0..starts.len().saturating_sub(1)).rev() {
            starts[k] = starts[k + 1] - i64::from(visit.tours[k + 1].frames);
        }
        // Un tour mesuré à 3 images suivi d'un tour à 1 (le tic compté en retard pendant un
        // chargement) : l'affichage, lui, a gardé son rythme de 2 images.
        for k in 1..starts.len().saturating_sub(1) {
            if visit.tours[k].frames == 3 && visit.tours[k + 1].frames == 1 {
                starts[k] -= 1;
            }
        }
        let mut run: Vec<(i64, Vec<u8>)> = Vec::new();
        let mut firsts: Vec<i64> = Vec::new();
        for (k, t) in visit.tours.iter().enumerate() {
            let mut pad = t.pad.clone();
            scene.screen.touch = t.touch();
            scene
                .tour(&mut set, &mut pad, t.frames, &mut rand)
                .expect("tour");
            let end = starts.get(k + 1).map_or(starts[k] + 2, |n| *n);
            for g in starts[k]..end {
                let (top, bottom) = scene.images(g == starts[k]);
                run.push((g, [top, bottom].concat()));
                firsts.push(starts[k]);
                verdict.lists += usize::from(!scene.main_shown());
            }
        }
        let s = &scene.screen;
        (cpu, mine, kept) = (s.loadouts[0], s.loadouts[1], Some(s.settings));
        if only.is_some_and(|o| o != n) {
            continue;
        }
        let same = |d: i64| {
            run.iter()
                .filter(|(g, img)| capture(&dir, g + d).is_some_and(|c| &c == img))
                .count()
        };
        let d = (0..4).max_by_key(|&d| (same(d), -d)).expect("retard");
        let compared = run
            .iter()
            .filter(|(g, _)| capture(&dir, g + d).is_some())
            .count();
        eprintln!(
            "{film} passage {n} : captures + {d} : {} images sur {compared} ({} tours)",
            same(d),
            visit.tours.len()
        );
        verdict.compared += compared;
        let mut shown = 0;
        for (g, img) in &run {
            let Some(c) = capture(&dir, g + d) else {
                continue;
            };
            if &c == img {
                continue;
            }
            // Reste connu : à la première image éclairée d'un passage (le premier tour, après
            // le chargement, ne dure qu'une image), la console écrit l'OAM pendant que l'image
            // se dessine : les sprites des premières lignes de chaque écran manquent. Un retard
            // dû au matériel, pas imité (choix du développeur).
            let rows = |i: &usize| LATE_OAM_ROWS.iter().any(|r| r.contains(&(i / 256)));
            if starts.get(1) == Some(g)
                && (0..256 * 384)
                    .filter(|i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
                    .all(|i| rows(&i))
            {
                verdict.known += 1;
                continue;
            }
            // Reste connu : dans une liste, un onglet changé charge la pièce de sa ligne ; l'ARM9
            // occupé envoie sa 3D en retard et celle du tour d'avant reste une image de plus. Un
            // retard dû au matériel, pas imité : le bas est juste, le haut est celui de la
            // première image de notre tour.
            let top = 4 * 256 * 192;
            let first = firsts[run.iter().position(|(h, _)| h == g).expect("image")];
            let ours = run
                .iter()
                .find(|(h, _)| *h == first)
                .map(|(_, o)| &o[..top]);
            if c[top..] == img[top..] && first < *g && ours == Some(&c[..top]) {
                verdict.late_3d += 1;
                continue;
            }
            if shown < 3 || pair == Some(*g) {
                shown += 1;
                eprintln!("  image {g} : {}", describe(&c, img));
                crop("jeu", &c);
                crop("nous", img);
                let out = repo_root().join("target/tmp/free_setup");
                std::fs::create_dir_all(&out).expect("dossier");
                for (who, pixels) in [("nous", img), ("jeu", &c)] {
                    image::save_buffer(
                        out.join(format!("{film}_{g}_{who}.png")),
                        pixels,
                        256,
                        384,
                        image::ColorType::Rgba8,
                    )
                    .expect("image");
                }
            }
            let differing = (0..256 * 384)
                .filter(|i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
                .count();
            verdict.bad.push((*g, differing));
        }
    }
    eprintln!(
        "{film} : {} images comparées, dont {} de listes de pièces, {} à l'OAM en retard et {} à la 3D répétée (restes connus), {} autres différentes ; premières {:?}",
        verdict.compared,
        verdict.lists,
        verdict.known,
        verdict.late_3d,
        verdict.bad.len(),
        &verdict.bad[..verdict.bad.len().min(24)]
    );
    Some(verdict)
}

/// Un film : aucune image différente, `known` passages à la première image en retard et
/// `late_3d` images de liste à la 3D répétée.
fn check(film: &str, known: usize, late_3d: usize) {
    if let Some(v) = judge(film) {
        assert!(
            v.bad.is_empty(),
            "{film} : {} images différentes",
            v.bad.len()
        );
        assert_eq!(
            v.known, known,
            "{film} : les premières images à l'OAM en retard"
        );
        assert_eq!(
            v.late_3d, late_3d,
            "{film} : les images de liste à la 3D répétée"
        );
    }
}

/// L'écran ouvert, START (`free_fight`).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_free_battle_screen_started_matches_the_captures() {
    check("free_fight", 1, 0);
}

/// Les trois réglages, CPU OFF, MY ROBO, les listes, le tirage, EXIT (`free_custom`).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_free_battle_screen_set_up_matches_the_captures() {
    check("free_custom", 3, 2);
}

/// Le stylet : les rangées des réglages, CPU OFF et CPU ON, R, START, EXIT (`free_stylus`).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_stylus_on_the_free_battle_screen_matches_the_captures() {
    check("free_stylus", 2, 0);
}

/// Les listes au stylet (lignes, barre d'onglets, flèches, *Back*, *Confirm*, refus sur « ??? »),
/// la liste des corps de MY ROBO, un second passage ouvert au côté MY ROBO (`free_lists`).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_lists_with_the_stylus_match_the_captures() {
    check("free_lists", 2, 5);
}

/// L'écran ouvert puis quitté par B (`free_touch`, `free_many`).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_free_battle_screen_left_matches_the_captures() {
    check("free_touch", 1, 0);
    check("free_many", 1, 0);
}

/// Des pièces « Illegal » sur les deux étagères : les icônes des noms (`icons_kiosk`, M6-c0, lot g).
#[test]
#[ignore = "juge de l'écran FREE BATTLE (captures)"]
fn the_icons_of_the_names_match_the_captures() {
    let Some(v) = judge("icons_kiosk") else {
        return;
    };
    // Reste connu : l'image 1 936, un onglet changé dans la liste des corps pendant un tour
    // irrégulier de la console (3 images puis 1 : un chargement) ; notre liste paraît une image
    // trop tôt. Le minutage de la console, non imité.
    let bad: Vec<i64> = v.bad.iter().map(|b| b.0).collect();
    assert_eq!(bad, [1936], "icons_kiosk : images différentes");
    assert_eq!((v.known, v.late_3d), (2, 3), "icons_kiosk : restes connus");
}
