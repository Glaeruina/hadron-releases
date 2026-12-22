//! L'écran de l'escalier de la survie : ses deux écrans, image par image, contre les captures
//! du jeu (12.5, S3, EXP-073 ; relevés légers `HADRON_LIGHT=surv_screens.lua
//! HADRON_SURVIVE_SHOTS=1 sh tools/bizhawk-lua/arcade_screens.sh <film> 21 24 98=1` →
//! `traces/teleport/<film>/min/` : les captures de l'écran seul, et son carnet `survive.log`).

use hadron_client::stairs_scene::{StairsArtSet, StairsScene};
use hadron_sim::adventure::Pad;

use crate::arcade_frames::{Run, capture, crop, describe, film_keys};
use crate::assets_common::items_view::keys_at;
use crate::files::{repo_root, rom};

/// Les paliers d'un film, lus dans son carnet (lignes `U;image;V;victoires`, la première de
/// chaque écran) : l'image de l'ouverture et les victoires.
fn landings(film: &str) -> Vec<(i64, i32)> {
    let Ok(text) = std::fs::read_to_string(
        repo_root().join(format!("traces/teleport/{film}/min/survive.log")),
    ) else {
        return Vec::new();
    };
    let mut out: Vec<(i64, i32)> = Vec::new();
    for line in text.lines().filter(|l| l.starts_with("U;")) {
        let f: Vec<&str> = line.split(';').collect();
        let (image, wins) = (
            f[1].parse().expect("image"),
            f[3].parse().expect("victoires"),
        );
        if out.last().is_none_or(|&(last, _)| image > last + 20) {
            out.push((image, wins));
        }
    }
    out
}

/// Les lignes du titre « Dungeon Arena » sur l'écran du haut.
const TITLE_ROWS: std::ops::Range<usize> = 16..52;

/// Rejoue un palier du film `film` de `wins` victoires, son premier tour à l'image `start`,
/// jusqu'à son résultat ; rend ses images et le résultat.
fn replay(
    set: &StairsArtSet,
    rewards: &[i32; 11],
    film: &str,
    start: i64,
    (wins, after): (i32, i32),
) -> (Run, i32) {
    let keys = film_keys(film);
    // La luminosité laissée par l'écran d'avant : −16 au premier palier, `after` (−17 dans le
    // jeu) après une scène de fin.
    let mut scene = StairsScene::new(set, wins, rewards, if wins == 0 { -16 } else { after });
    let mut pad = Pad::default();
    pad.read(keys_at(&keys, start - 1).0, 1);
    let mut out = Vec::new();
    for k in 0..2000 {
        let frame = start + k;
        pad.read(keys_at(&keys, frame).0, 1);
        let result = scene.tour(set, &mut pad, 1);
        let (top, bottom) = scene.images();
        out.push((frame, [top, bottom].concat()));
        if let Some(r) = result {
            return (out, r);
        }
    }
    panic!("{film} : le palier ne se ferme pas");
}

/// Le juge d'un film : pour chaque palier, cherche l'image du premier tour et le retard des
/// captures qui égalent le plus d'images, puis les compare toutes. Rend les paliers jugés et
/// les images différentes (image, pixels), ou rien si le relevé manque.
fn judge(film: &str, results: &[i32], after: i32) -> Option<(usize, Vec<(i64, usize)>)> {
    let rom = rom()?;
    let dir = format!("traces/teleport/{film}/min");
    let landings = landings(film);
    if landings.is_empty() || capture(&dir, landings[0].0 + 10).is_none() {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    }
    let set = StairsArtSet::load(rom).expect("images");
    let rewards = hadron_assets::SurviveTables::load(rom)
        .expect("tables")
        .rewards;
    let only: Option<usize> = std::env::var("HADRON_LANDING")
        .ok()
        .and_then(|n| n.parse().ok());
    let mut bad = Vec::new();
    let mut known = 0;
    for (n, &(around, wins)) in landings.iter().enumerate() {
        if only.is_some_and(|o| o != n) {
            continue;
        }
        let same = |run: &Run, d: i64| {
            run.iter()
                .filter(|(g, img)| capture(&dir, g + d).is_some_and(|c| &c == img))
                .count()
        };
        let mut best: Option<(i64, i64, usize)> = None;
        for start in around - 2..around + 6 {
            let (run, _) = replay(&set, &rewards, film, start, (wins, after));
            for d in 0..3 {
                let count = same(&run, d);
                if best.is_none_or(|b| count > b.2) {
                    best = Some((start, d, count));
                }
            }
        }
        let (start, d, count) = best.expect("décalage");
        let (run, result) = replay(&set, &rewards, film, start, (wins, after));
        let seen = run
            .iter()
            .filter(|(g, _)| capture(&dir, g + d).is_some())
            .count();
        eprintln!(
            "{film} palier {n} ({wins} victoires) : premier tour à l'image {start}, captures + {d} : {count} images sur {seen} ({} tours), résultat {result}",
            run.len()
        );
        assert_eq!(
            Some(&result),
            results.get(n),
            "{film} palier {n} : le résultat"
        );
        let mut shown = 0;
        for (g, img) in &run {
            let Some(c) = capture(&dir, g + d) else {
                continue;
            };
            if &c == img {
                continue;
            }
            if shown < 3 || std::env::var("HADRON_DUMP").is_ok() {
                shown += 1;
                eprintln!("  image {g} : {}", describe(&c, img));
                crop("jeu", &c);
                crop("nous", img);
                let out = repo_root().join("target/tmp/stairs");
                std::fs::create_dir_all(&out).expect("dossier");
                image::save_buffer(
                    out.join(format!("{film}_{g}.png")),
                    img,
                    256,
                    384,
                    image::ColorType::Rgba8,
                )
                .expect("image");
            }
            let differing: Vec<usize> = (0..256 * 384)
                .filter(|i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
                .collect();
            // Reste connu : à la deuxième image de chaque palier, le jeu ne montre que la moitié
            // du titre (ses trois OBJ de devant manquent, le temps d'une image, au chargement
            // de l'écran ; cause [INCONNU]).
            if *g == start + 1 && differing.iter().all(|i| TITLE_ROWS.contains(&(i / 256))) {
                known += 1;
                continue;
            }
            bad.push((*g, differing.len()));
        }
    }
    eprintln!(
        "{film} : {} paliers, {known} images au titre à moitié montré (reste connu), {} autres images différentes ; premières {:?}",
        landings.len(),
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    Some((landings.len(), bad))
}

/// L'abandon au premier palier (`surv_quit`) : le menu, B, la question, A.
#[test]
#[ignore = "juge de l'écran de l'escalier (captures)"]
fn the_retreat_at_the_first_landing_matches_the_captures() {
    if let Some((_, bad)) = judge("surv_quit", &[2], -17) {
        assert!(bad.is_empty(), "surv_quit : {bad:?}");
    }
}

/// Trois victoires puis l'abandon (`surv_win`) : le compteur qui passe de 0 à 3.
#[test]
#[ignore = "juge de l'écran de l'escalier (captures)"]
fn the_landings_of_three_wins_match_the_captures() {
    if let Some((_, bad)) = judge("surv_win", &[1, 1, 1, 2], -17) {
        assert!(bad.is_empty(), "surv_win : {bad:?}");
    }
}

/// Témoin : un fondu d'entrée parti de −16 après une scène de fin (le jeu part de −17) : les
/// premières images de ces paliers s'écartent des captures.
#[test]
#[ignore = "juge de l'écran de l'escalier (captures)"]
#[should_panic(expected = "le fondu d'entrée")]
fn an_entry_fade_from_minus_sixteen_is_not_the_game() {
    match judge("surv_win", &[1, 1, 1, 2], -16) {
        Some((_, bad)) => assert!(bad.is_empty(), "le fondu d'entrée : {bad:?}"),
        None => panic!("le fondu d'entrée (ROM ou relevé absents : témoin sans objet)"),
    }
}

/// Onze victoires puis l'abandon (`surv_ten`) : le compteur à deux chiffres, le lot qui passe
/// de 0,00 $ à 10,00 $ au dixième palier, la question avec une récompense.
#[test]
#[ignore = "juge de l'écran de l'escalier (captures)"]
fn the_landings_of_eleven_wins_match_the_captures() {
    let mut results = [1; 12];
    results[11] = 2;
    if let Some((_, bad)) = judge("surv_ten", &results, -17) {
        assert!(bad.is_empty(), "surv_ten : {bad:?}");
    }
}
