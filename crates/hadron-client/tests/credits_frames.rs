//! Le générique de fin : ses deux écrans, image par image, contre les captures du jeu (12.6, G3,
//! EXP-073 ; relevé `traces/teleport/credits19/` : captures `releve/`, carnet des pas
//! `movie/credits.log`, touches `play/play.keys`).
//!
//! Le carnet donne l'image de chaque pas (certaines images en ont deux, d'autres aucun : le
//! chargement fige la console) ; chaque capture est comparée à notre dessin après les pas dont
//! l'image, plus le retard des captures, est passée.

use hadron_client::credits_scene::{CreditsArtSet, CreditsScene};
use hadron_sim::adventure::Pad;

use crate::arcade_frames::{capture, crop, describe};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom};

const DIR: &str = "traces/teleport/credits19";

/// Les images des pas, lues dans le carnet (lignes `E`).
fn steps() -> Option<Vec<i64>> {
    let log = std::fs::read_to_string(repo_root().join(format!("{DIR}/movie/credits.log"))).ok()?;
    Some(
        log.lines()
            .filter(|l| l.starts_with("E;"))
            .map(|l| l.split(';').nth(1).expect("image").parse().expect("image"))
            .collect(),
    )
}

/// Rejoue le générique, les captures en retard de `delay` images sur les pas ; rend les images
/// comparées et les différentes (image, pixels). `only` : ne dessiner que ces images.
fn judge(delay: i64, only: Option<std::ops::Range<i64>>) -> Option<(usize, Vec<(i64, usize)>)> {
    let rom = rom()?;
    let steps = steps()?;
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("{DIR}/play/play.keys"))).ok()?,
    );
    let set = CreditsArtSet::load(rom).expect("images");
    let mut scene = CreditsScene::new(&set, false);
    let (first, last) = (steps[0], *steps.last().expect("pas"));
    let mut next = 0;
    let (mut seen, mut bad, mut shown, mut known) = (0, Vec::new(), 0, 0);
    // Après le dernier pas, l'écran suivant (le noir) : hors du générique.
    for frame in first..=last + delay {
        while next < steps.len() && steps[next] + delay <= frame {
            // A pressé à l'image du pas + 1 (le juge de la logique, `credits::`).
            let image = steps[next];
            let (held, touch) = keys_at(&keys, image + 1);
            let (before, _) = keys_at(&keys, image);
            let pad = Pad {
                pressed: held & !before,
                ..Pad::default()
            };
            scene.tour(&set, &pad, touch);
            next += 1;
        }
        if only.as_ref().is_some_and(|r| !r.contains(&frame)) {
            continue;
        }
        let Some(c) = capture(&format!("{DIR}/releve"), frame) else {
            continue;
        };
        let (top, bottom) = scene.images();
        let ours = [top, bottom].concat();
        seen += 1;
        if c == ours {
            continue;
        }
        let differing = (0..256 * 384)
            .filter(|i| c[4 * i..4 * i + 3] != ours[4 * i..4 * i + 3])
            .count();
        if differing == 0 {
            continue;
        }
        // Reste connu : à la dernière image, la fenêtre coupée (état 4) laisse voir BG0, la 3D
        // du moteur A, qui montre un pixel blanc au centre de l'écran (cause [INCONNU]).
        if frame == last + delay && differing <= 1 {
            known += 1;
            continue;
        }
        if shown < 3 || std::env::var("HADRON_DUMP").is_ok() {
            shown += 1;
            eprintln!("  image {frame} : {}", describe(&c, &ours));
            crop("jeu", &c);
            crop("nous", &ours);
            let out = repo_root().join("target/tmp/credits");
            std::fs::create_dir_all(&out).expect("dossier");
            image::save_buffer(
                out.join(format!("{frame}.png")),
                &ours,
                256,
                384,
                image::ColorType::Rgba8,
            )
            .expect("image");
        }
        bad.push((frame, differing));
    }
    eprintln!(
        "générique, captures + {delay} : {} images différentes sur {seen} ({known} au reste connu) ; premières {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    Some((seen, bad))
}

/// Les captures en retard de deux images sur les pas (`HADRON_DELAY` pour en essayer un autre,
/// `HADRON_FROM` et `HADRON_TO` pour une part du générique).
#[test]
#[ignore = "juge du générique (captures)"]
fn the_credits_look_like_the_game() {
    let delay = std::env::var("HADRON_DELAY")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(2);
    let range = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<i64>().ok());
    let only = match (range("HADRON_FROM"), range("HADRON_TO")) {
        (Some(a), Some(b)) => Some(a..b),
        _ => None,
    };
    if let Some((_, bad)) = judge(delay, only) {
        assert!(bad.is_empty(), "{} images différentes", bad.len());
    } else {
        eprintln!("{DIR} absent : test ignoré.");
    }
}

/// Témoin : les captures en retard d'une seule image ne collent pas.
#[test]
#[ignore = "juge du générique (captures)"]
#[should_panic(expected = "images différentes")]
fn captures_one_frame_late_are_not_the_game() {
    match judge(1, Some(150..700)) {
        Some((_, bad)) => assert!(bad.is_empty(), "{} images différentes", bad.len()),
        None => panic!("images différentes (ROM ou relevé absents : témoin sans objet)"),
    }
}

/// Le générique joué dans la boucle du client comme le script le demande (`PlayMovie 6` : état
/// du jeu `0x13`, `start_credits`), avec les touches du relevé : chaque tour dessiné comme la
/// scène seule ; fini, la boucle reprend la carte.
#[test]
#[ignore = "juge de 12.6 G3 (quelques secondes)"]
fn the_credits_play_in_the_loop() {
    use hadron_client::adventure_flow::Step;
    let Some(mut flow) = crate::day1_flow::new_game_flow() else {
        return;
    };
    let (Some(rom), Some(steps)) = (rom(), steps()) else {
        eprintln!("{DIR} absent : test ignoré.");
        return;
    };
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("{DIR}/play/play.keys")))
            .expect("touches"),
    );
    let set = CreditsArtSet::load(rom).expect("images");
    let mut alone = CreditsScene::new(&set, false);
    flow = flow.with_credits(CreditsArtSet::load(rom).expect("images"));
    flow.step = flow.start_credits();
    assert_eq!(flow.step, Step::Credits);
    for (k, &image) in steps.iter().enumerate() {
        // La boucle lit la manette après le pas : les touches données à ce tour servent au
        // suivant (A pressé à l'image du pas + 1).
        let next = steps.get(k + 1).copied().unwrap_or(image + 1);
        let (held, touch) = keys_at(&keys, next + 1);
        let pad = flow.map.field.pad.clone();
        alone.tour(&set, &pad, flow.touching);
        flow.touching = touch;
        flow.tour(held, 1);
        assert!(flow.screens() == alone.images(), "pas {k} (image {image})");
    }
    assert_eq!(
        flow.step,
        Step::MapReturn,
        "la carte reprise après le générique"
    );
    eprintln!("générique : {} pas identiques dans la boucle", steps.len());
    flow.tour(0, 2);
    assert_eq!(flow.step, Step::Map, "la carte");
}
