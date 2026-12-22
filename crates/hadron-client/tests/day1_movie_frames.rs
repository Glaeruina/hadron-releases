//! 12.4, jour 1, partie d4 (EXP-073) : les deux films du jour 1 dessinés contre les captures du
//! jeu.
//!
//! Le film se déchire souvent à l'écran (le décodage chevauche l'affichage, EXP-068 g5) : on
//! ne compare pas toutes les images, mais des captures où l'image est entière, surtout pendant
//! les attentes du déploiement (le film arrêté sur son bouton). Chaque tour du carnet du
//! lecteur (`traces/story/day1/movies/f0/`, `f2/`) est rejoué avec le stylet du film des
//! touches ; la capture `map_N` d'un relevé est l'image N du film.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::movie_scene::MovieScene;

use crate::assets_common::movie_log::{read, read_touch, touch_at};
use crate::files::{repo_root, rom, trace};
use crate::fingerprint::Screens;

/// Les pixels d'un écran (`offset` : 0 le haut, 192 le bas) différents de la capture.
fn differing(ours: &[u8], capture: &image::RgbaImage, offset: u32) -> usize {
    (0..192)
        .flat_map(|y| (0..256).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let theirs = capture.get_pixel(x, y + offset).0;
            let i = 4 * (y * 256 + x) as usize;
            ours[i..i + 3] != theirs[..3]
        })
        .count()
}

/// Le film du carnet `dir` rejoué : (image du jeu de chaque tour, nos deux écrans après lui).
pub(crate) fn replay(dir: &str) -> Option<Vec<(i64, Screens)>> {
    replay_with(dir, true)
}

/// [`replay`], avec ou sans l'incrustation des boutons.
fn replay_with(dir: &str, with_overlay: bool) -> Option<Vec<(i64, Screens)>> {
    let rom = rom()?;
    let keys = read_touch(&trace("traces/story/day1.keys")?);
    let (start, movie, skippable, tours, _) = read(dir)?;
    let film = hadron_assets::load_film(rom, movie).expect("film");
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let overlay = hadron_assets::load_movie_overlay(rom).expect("incrustation");
    let mut scene = MovieScene::new(&film, &tables, skippable).expect("film lisible");
    if with_overlay {
        scene = scene.with_overlay(&overlay);
    }
    let mut out = Vec::new();
    for game in &tours {
        let image = start + game.image;
        scene.tour(0, touch_at(&keys, image));
        out.push((image, scene.images()));
    }
    Some(out)
}

/// Les attentes du déploiement (le film arrêté sur son bouton, sans déchirure) : sept captures
/// identiques à nos deux écrans au pixel près, le dessin d'un tour vu dès son image + 5.
#[test]
#[ignore = "juge de d4 (≈ 2 s)"]
fn deployment_waits_look_like_the_game() {
    let Some(drawn) = replay("f0") else { return };
    let mut wrong = Vec::new();
    for (dir, frame) in [
        ("movie2d_a", 20900),
        ("movie2d_a", 20951),
        ("movie2d_a", 20991),
        ("movie2d_b", 22101),
        ("movie2d_b", 22201),
        ("movie2d_b", 22421),
        ("movie2d_b", 22481),
    ] {
        let path = repo_root().join(format!("traces/story/day1/{dir}/out/map_{frame}/shot.png"));
        let Ok(shot) = image::open(&path).map(|i| i.to_rgba8()) else {
            eprintln!("{} absent : test ignoré.", path.display());
            return;
        };
        let (_, (top, bottom)) = drawn
            .iter()
            .rev()
            .find(|(image, _)| image + VISIBLE_DELAY <= frame)
            .expect("un tour avant la capture");
        let (t, b) = (differing(top, &shot, 0), differing(bottom, &shot, 192));
        if t + b > 0 {
            wrong.push(format!("image {frame} : {t} pixels en haut, {b} en bas"));
        }
    }
    assert!(
        wrong.is_empty(),
        "
{}",
        wrong.join(
            "
"
        )
    );
}

/// Le dessin d'un tour se voit à partir de son image + 5 (les sept captures des attentes du
/// déploiement, identiques au pixel près pour ce seul décalage).
const VISIBLE_DELAY: i64 = 5;

#[test]
#[ignore = "diagnostic de d4"]
fn films_fingerprints_diagnostic() {
    let Some(game) = crate::fingerprint::game_fingerprints(crate::fingerprint::DAY1_FRAMES) else {
        return;
    };
    for dir in ["f2", "f0"] {
        let Some(drawn) = replay(dir) else { return };
        let prints: Vec<(i64, u64)> = drawn
            .iter()
            .map(|(image, (top, bottom))| (*image, crate::fingerprint::fingerprint(top, bottom)))
            .collect();
        let (mut same, mut total, mut bad) = (0, 0, Vec::new());
        for (k, w) in prints.windows(2).enumerate() {
            // Le film qui avance se déchire après la première image de chaque tour (le
            // décodage de l'image suivante dans la mémoire affichée) : seule celle-là compte ;
            // arrêté, toutes comptent.
            let still = k > 0 && prints[k - 1].1 == w[0].1;
            let span = if still { w[1].0 - w[0].0 } else { 1 };
            for g in w[0].0 + VISIBLE_DELAY..w[0].0 + VISIBLE_DELAY + span {
                total += 1;
                if game.get(g as usize) == Some(&w[0].1) {
                    same += 1;
                } else if bad.len() < 20 {
                    bad.push(g);
                }
            }
        }
        eprintln!("{dir} : {same} / {total} ; premiers écarts {bad:?}");
    }
}

#[test]
#[ignore = "diagnostic de d4"]
fn film_screens_diagnostic() {
    let dir = std::env::var("HADRON_MOVIE").unwrap_or("f2".into());
    let shots = std::env::var("HADRON_SHOTS").unwrap_or("shots_m4".into());
    let frames: Vec<i64> = std::env::var("HADRON_FRAMES")
        .map(|v| v.split(',').filter_map(|f| f.parse().ok()).collect())
        .unwrap_or((9980..=9989).collect());
    let Some(drawn) = replay(&dir) else { return };
    for frame in frames {
        let path = repo_root().join(format!("traces/story/day1/{shots}/{frame:05}.png"));
        let Ok(shot) = image::open(&path).map(|i| i.to_rgba8()) else {
            continue;
        };
        let near: Vec<String> = drawn
            .iter()
            .filter(|(image, _)| (frame - 12..=frame).contains(image))
            .map(|(image, (top, bottom))| {
                format!(
                    "{image}: {}+{}",
                    differing(top, &shot, 0),
                    differing(bottom, &shot, 192)
                )
            })
            .collect();
        eprintln!("image {frame} : {}", near.join(" ; "));
    }
}

/// Le juge des deux films : chacun de nos dessins (les tours qui changent l'image) paraît tel
/// quel dans le jeu entre son tour + 3 et le tour suivant + 6. Le moment exact et les images
/// déchirées entre deux dessins dépendent de la durée du décodage sur la console (non imitée,
/// EXP-068 g5) ; les dessins, eux, doivent être exacts.
fn films_misses(with_overlay: bool) -> Option<Vec<(&'static str, i64)>> {
    let game = crate::fingerprint::game_fingerprints(crate::fingerprint::DAY1_FRAMES)?;
    let mut misses = Vec::new();
    for dir in ["f2", "f0"] {
        let drawn = replay_with(dir, with_overlay)?;
        let prints: Vec<(i64, u64)> = drawn
            .iter()
            .map(|(image, (top, bottom))| (*image, crate::fingerprint::fingerprint(top, bottom)))
            .collect();
        let changes: Vec<usize> = (0..prints.len())
            .filter(|&k| k == 0 || prints[k - 1].1 != prints[k].1)
            .collect();
        for (i, &k) in changes.iter().enumerate() {
            let (image, print) = prints[k];
            let end = changes.get(i + 1).map_or(image + 16, |&n| prints[n].0) + 6;
            let shown = (image + 3..=end).any(|g| game.get(g as usize) == Some(&print));
            if !shown {
                misses.push((dir, image));
            }
        }
        eprintln!("{dir} : {} dessins", changes.len());
    }
    Some(misses)
}

#[test]
#[ignore = "juge de d4 (≈ 2 s)"]
fn day1_films_look_like_the_game() {
    let Some(misses) = films_misses(true) else {
        return;
    };
    assert!(misses.is_empty(), "dessins absents du jeu : {misses:?}");
}

/// Témoin : sans les boutons, les dessins des attentes du déploiement manquent au jeu.
#[test]
#[ignore = "juge de d4 (≈ 2 s)"]
fn films_without_buttons_miss_drawings() {
    let Some(misses) = films_misses(false) else {
        return;
    };
    assert!(
        misses.iter().any(|&(dir, _)| dir == "f0"),
        "témoin : le déploiement passe sans ses boutons"
    );
}
