//! Le choix de l'arène du combat libre de la borne : ses deux écrans, image par image, contre
//! les captures du jeu (12.5, L3a, EXP-073).
//!
//! Relevés : le carnet léger `traces/teleport/<film>/min/free.log` (un tour d'écran par ligne
//! `AP` : la manette lue, les images du tour d'avant) et les captures du relevé lourd
//! `traces/teleport/<film>/fight/` (une par image).
//!
//! Image : chaque passage dans l'écran est rejoué tour par tour avec la manette du jeu ; un tour
//! dure d'habitude deux images, et chacune est comparée à la capture de la même image.

use hadron_client::arena_select_scene::{ArenaSelectArtSet, ArenaSelectScene};
use hadron_sim::Rand;

use crate::arcade_frames::{Run, capture, crop, describe};
use crate::assets_common::director::dumped_film_save;
use crate::assets_common::kiosk_log::{ArenaVisit, arena_visits};
use crate::files::{repo_root, rom, trace};

/// Rejoue un passage : ses images (image du film, haut puis bas), la première image du tour de
/// chacune, et le résultat de l'écran.
fn replay(
    rom: &hadron_rom::Rom,
    game: &hadron_formats::GameBlock,
    visit: &ArenaVisit,
) -> (Run, Vec<i64>, i32) {
    let screen = hadron_assets::load_arena_select(rom, game);
    let set = ArenaSelectArtSet::load(rom, &screen).expect("images");
    let mut scene = ArenaSelectScene::new(&set, screen);
    let mut rand = Rand::from_seed(visit.seed.expect("générateur"));
    let (mut out, mut firsts) = (Vec::new(), Vec::new());
    let mut result = 0;
    // La première image de chaque tour. Le carnet date un tour à l'entrée de son pas, et cette
    // date flotte d'une image pendant les chargements ; la durée vraie du tour d'avant, elle, est
    // sûre (`FramesSinceLastTick`) : on remonte donc depuis le dernier tour.
    let mut starts: Vec<i64> = visit.tours.iter().map(|t| t.image).collect();
    for k in (0..starts.len().saturating_sub(1)).rev() {
        starts[k] = starts[k + 1] - i64::from(visit.tours[k + 1].frames);
    }
    for (k, t) in visit.tours.iter().enumerate() {
        let mut pad = t.pad.clone();
        scene.screen.touch = t.touch();
        if let Some(r) = scene.tour(&set, &mut pad, t.frames, &mut rand) {
            result = r;
        }
        // Le tour dure jusqu'au suivant (deux images au dernier).
        let end = starts.get(k + 1).map_or(starts[k] + 2, |n| *n);
        for g in starts[k]..end {
            let (top, bottom) = scene.images(g == starts[k]);
            out.push((g, [top, bottom].concat()));
            firsts.push(starts[k]);
        }
    }
    (out, firsts, result)
}

/// Le juge d'un film : pour chaque passage, cherche le retard des captures qui égale le plus
/// d'images, puis les compare toutes. Rend les images au reste connu (la 3D répétée) et les
/// différentes (image, pixels), ou rien si la ROM ou le relevé manquent.
fn judge(film: &str) -> Option<(usize, Vec<(i64, usize)>)> {
    let rom = rom()?;
    let text = trace(format!("traces/teleport/{film}/min/free.log"))?;
    let dir = format!("traces/teleport/{film}/fight");
    let Some(save) = dumped_film_save(&dir) else {
        eprintln!("{dir} : la photo de la partie manque, test ignoré.");
        return None;
    };
    let game = save.game.as_ref().expect("partie");
    let only: Option<usize> = std::env::var("HADRON_VISIT")
        .ok()
        .and_then(|n| n.parse().ok());
    let (mut seen, mut known, mut bad) = (0, 0, Vec::new());
    for (n, visit) in arena_visits(&text).iter().enumerate() {
        if only.is_some_and(|o| o != n) {
            continue;
        }
        let (run, firsts, result) = replay(rom, game, visit);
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
            "{film} passage {n} : captures + {d} : {} images sur {compared} ({} tours), résultat {result}",
            same(d),
            visit.tours.len()
        );
        seen += compared;
        let mut shown = 0;
        for (g, img) in &run {
            let Some(c) = capture(&dir, g + d) else {
                continue;
            };
            if &c == img {
                continue;
            }
            let dump = std::env::var("HADRON_DUMP").is_ok();
            let pair = std::env::var("HADRON_PAIR")
                .ok()
                .and_then(|n| n.parse::<i64>().ok());
            if shown < 3 || dump || pair == Some(*g) {
                shown += 1;
                eprintln!("  image {g} : {}", describe(&c, img));
                crop("jeu", &c);
                crop("nous", img);
                let out = repo_root().join("target/tmp/arena_select");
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
            // Reste connu : un tour qui charge des vignettes (`ArenaSelectPageFill` : le
            // présentoir rouvert après « non » à la question, une page tournée) occupe l'ARM9
            // plus d'une image ; sa 3D part en retard, et l'image 3D d'avant reste affichée
            // jusqu'à la fin du tour (qui dure alors jusqu'à 4 images). Un retard dû au
            // matériel, pas imité (choix du développeur) : le bas est juste, le haut est celui
            // de la première image de notre tour.
            let top = 4 * 256 * 192;
            let first = firsts[run.iter().position(|(h, _)| h == g).expect("image")];
            let ours = run
                .iter()
                .find(|(h, _)| *h == first)
                .map(|(_, o)| &o[..top]);
            if c[top..] == img[top..] && first < *g && ours == Some(&c[..top]) {
                known += 1;
                continue;
            }
            bad.push((*g, differing));
        }
    }
    eprintln!(
        "{film} : {seen} images comparées, {known} à la 3D répétée (reste connu), {} autres différentes ; premières {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    Some((known, bad))
}

/// La question de sortie, non puis oui, le cadre promené sur les trois cases (`free_quit`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_arena_choice_left_matches_the_captures() {
    if let Some((known, bad)) = judge("free_quit") {
        assert!(
            bad.is_empty(),
            "free_quit : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 1, "free_quit : les images à la 3D répétée");
    }
}

/// *Basic Arena* choisie à la main, l'annonce (`free_fight`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_arena_chosen_by_hand_matches_the_captures() {
    if let Some((known, bad)) = judge("free_fight") {
        assert!(
            bad.is_empty(),
            "free_fight : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 0, "free_fight : les images à la 3D répétée");
    }
}

/// Le stylet : les vignettes, *Back* et *Confirm*, la case retouchée qui vaut A (`free_touch`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_stylus_on_the_arena_choice_matches_the_captures() {
    if let Some((known, bad)) = judge("free_touch") {
        assert!(
            bad.is_empty(),
            "free_touch : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 1, "free_touch : les images à la 3D répétée");
    }
}

/// Plus de deux rangées (douze arènes débloquées dans la partie du relevé) : le défilement,
/// les flèches à la croix et au stylet, l'ascenseur, la dernière page incomplète (`free_many`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_scrolled_arena_choice_matches_the_captures() {
    if let Some((known, bad)) = judge("free_many") {
        assert!(
            bad.is_empty(),
            "free_many : {} images différentes",
            bad.len()
        );
        // (Quatorze pages tournées : jusqu'à trois images de 3D répétée chacune.)
        assert_eq!(known, 41, "free_many : les images à la 3D répétée");
    }
}

/// Les deux passages du film du stylet de l'écran FREE BATTLE (`free_stylus`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_arena_choice_of_the_stylus_film_matches_the_captures() {
    if let Some((known, bad)) = judge("free_stylus") {
        assert!(
            bad.is_empty(),
            "free_stylus : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 0, "free_stylus : les images à la 3D répétée");
    }
}

/// Les deux passages du film des listes (`free_lists`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_arena_choice_of_the_lists_film_matches_the_captures() {
    if let Some((known, bad)) = judge("free_lists") {
        assert!(
            bad.is_empty(),
            "free_lists : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 0, "free_lists : les images à la 3D répétée");
    }
}

/// *Random Select* et l'arène tirée, puis les retours depuis le combat (`free_custom`).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_drawn_arena_matches_the_captures() {
    if let Some((known, bad)) = judge("free_custom") {
        assert!(
            bad.is_empty(),
            "free_custom : {} images différentes",
            bad.len()
        );
        assert_eq!(known, 0, "free_custom : les images à la 3D répétée");
    }
}

/// Les arènes « Illegal » : la tête de mort à côté du nom (`icons_kiosk`, M6-c0, lot g).
#[test]
#[ignore = "juge du choix de l'arène (captures)"]
fn the_illegal_arenas_match_the_captures() {
    if let Some((_, bad)) = judge("icons_kiosk") {
        assert!(
            bad.is_empty(),
            "icons_kiosk : {} images différentes",
            bad.len()
        );
    }
}
