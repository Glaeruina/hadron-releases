//! Les deux écrans des démos de combat de l'écran-titre contre les captures de BizHawk
//! (EXP-068, partie f-d) : chaque démo rejouée par `hadron_assets::Demo` avec ses touches
//! enregistrées (`Replay`), chaque tour dessiné par la scène du combat (`SoftwareScene`), et
//! chaque capture comparée pixel par pixel à nos deux écrans.
//!
//! Image : le jeu a photographié chaque image de sa démo, et noté ses tours, **dans la même
//! course** (`demo_film.lua` avec `HADRON_SHOTS` : `traces/menus/demo1_shots/<image>.png`,
//! 256 × 384, et `traces/demo_btl01_shots.log`). Le dessin du tour parti à l'image F se montre
//! aux images F + 3 et F + 4, sa 2D **avec** sa 3D `[CRA][CONFIRMÉ EXP-068]` (dans le vrai
//! combat de `stage001`, EXP-051 voyait la 2D une image après : l'écart entre les deux dépend
//! du moment où l'échange des tampons 3D tombe, EXP-067). Une capture fausse mais identique à
//! notre image du tour d'avant ou d'après est comptée à part : un tour lent de la console
//! (retard dû au matériel, non imité).
//!
//! Sans ROM ni captures, le test l'annonce et s'arrête. `DEMO_FROM=<image>` (et
//! `DEMO_SCREEN=haut` ou `bas`) : paires (jeu | nous) des quatre premiers écarts à partir de
//! cette image, dans `CARGO_TARGET_TMPDIR` ; `DEMO_NEAR=1` : pour chaque écart, la distance à
//! l'image du tour voisin la plus proche.

use hadron_assets::{Demo, Replay};
use hadron_client::software::SoftwareScene;
use hadron_rom::Rom;

use crate::files::{repo_root, rom};

/// Les démos : leur rang dans la table, le dossier des photos, le carnet de la même course, et
/// le cliquet : au plus tant de captures différentes en haut, en bas (2026-11-26) : les images
/// qui suivent le tour de chargement de 12 images de l'ouverture (démo 1 : 1 424-1 425 ; démo 2 :
/// 8 034-8 035), plus claires d'un cran chez nous : la copie de la luminosité et l'échange 3D
/// décalés par la console figée, non imité. Les plages 2 324-2 349 et 3 418-3 453 de la démo 1, prises pour `KABE_HIT`,
/// étaient le décor qui s'efface : son rayon part de la copie de dessin.
const DEMOS: [(usize, &str, &str, usize, usize); 2] = [
    (
        0,
        "traces/menus/demo1_shots",
        "traces/demo_btl01_shots.log",
        2,
        0,
    ),
    (
        1,
        "traces/menus/demo2_shots",
        "traces/demo_btl02_shots.log",
        2,
        0,
    ),
];

/// La règle : le dessin d'un tour à partir de la photo F + 3, sa 2D avec sa 3D.
const OFFSET: i64 = 3;
/// Les deux écrans d'une image (haut, bas), en RGBA.
type Pair = (Vec<u8>, Vec<u8>);

/// Les écrans d'un tour : sa 3D avec la 2D du tour d'avant (le témoin), sa première image, sa
/// seconde (l'écran du bas avec le `BG0CNT` que le tour suivant a déjà écrit).
type Screens = [Pair; 3];

/// Les images en écart : (image, pixels différents).
type Misses = Vec<(i64, usize)>;

/// Une démo rejouée : pour chaque tour, son image de départ et ses deux écrans.
fn play(rom: &Rom, rank: usize, log: &str) -> Vec<(i64, Screens)> {
    let images: Vec<i64> = log
        .lines()
        .filter(|l| l.starts_with("T;attente;"))
        .map(|l| l.split(';').nth(2).unwrap().parse().unwrap())
        .collect();
    let demo = Demo::load(rom, rank).expect("démo");
    let replay = Replay::load(rom, &demo.line.replay).expect("touches");
    let mut training = demo.start(rom).expect("combat");
    let mut scene = SoftwareScene::load(rom, &demo.venue, &demo.ours).expect("scène");
    if !demo.line.no_icon {
        scene.show_to_start(hadron_assets::load_to_start(rom).expect("icône"));
    }
    let mut out = Vec::new();
    // Notre caméra (la première des lignes `C`) contre celle du jeu à la fin de chaque tour
    // (dernière ligne `E` du tour : œil `+0x14`, cible `+0x20`).
    let lines: Vec<Vec<&str>> = log.lines().map(|l| l.split(';').collect()).collect();
    let cam = lines.iter().find(|f| f[0] == "C").map(|f| f[4]).unwrap();
    let mut per_tour: Vec<Option<Vec<i32>>> = Vec::new();
    for f in &lines {
        if f[0] == "T" && f[1] == "attente" {
            per_tour.push(None);
        } else if f[0] == "E"
            && f[3] == cam
            && let Some(last) = per_tour.last_mut()
        {
            *last = Some(
                f[4..]
                    .iter()
                    .take(12)
                    .map(|v| v.parse::<i64>().unwrap() as i32)
                    .collect(),
            );
        }
    }
    let mut cam_seen = 0;
    for (k, &image) in images.iter().enumerate() {
        // L'icône avance des images écoulées depuis le tour d'avant (`FramesSinceLastTick`) :
        // celles du carnet, tours lents compris (non imités par le client) ; les deux tours
        // d'ouverture (1 et 12 images dans les deux carnets) sont dans la constante de départ.
        // Une paire « 1 puis 3 » du carnet est la gigue de sa mesure : le jeu a compté 2 et 2
        // (hypothèse vérifiée : toutes les bascules de l'icône des deux démos justes ainsi).
        if k >= 3 {
            let delta = |j: usize| Some(images.get(j)? - images.get(j.checked_sub(1)?)?);
            let mut frames = (image - images[k - 1]) as i32;
            if (frames == 1 && delta(k + 1) == Some(3)) || (frames == 3 && delta(k - 1) == Some(1))
            {
                frames = 2;
            }
            scene.set_tour_frames(frames);
        }
        let before = training.clone();
        training.tick();
        if let Some(Some(w)) = per_tour.get(k) {
            cam_seen += 1;
            let game = (&w[5..8], &w[8..11]);
            let (e, t) = (training.camera.eye.raw(), training.camera.target.raw());
            assert_eq!(
                (e.as_slice(), t.as_slice()),
                game,
                "démo {rank}, tour {k} (image {image}) : caméra (œil, cible)"
            );
        }
        // La seconde image du tour d'avant : le tour qu'on vient de jouer a déjà écrit son
        // registre (`SoftwareScene::bottom_before_next`).
        if let Some((_, last)) = out.last_mut() {
            let [_, _, second]: &mut Screens = last;
            if let Some(bottom) = scene.bottom_before_next(&training) {
                second.1 = bottom;
            }
        }
        let [late, same] = scene.two_screens(&before, &training, None);
        out.push((image, [late, same.clone(), same]));
        let (held, touched) = replay.turn_input(k);
        training.read_input(held, touched);
    }
    eprintln!("démo {rank} : caméra identique au jeu sur {cam_seen} tours");
    out
}

/// Les pixels différents de deux images RGBA.
fn misses(ours: &[u8], game: &[u8]) -> usize {
    ours.chunks(4)
        .zip(game.chunks(4))
        .filter(|(a, b)| a != b)
        .count()
}

/// La déchirure du bas : le tour suivant écrit `BG0CNT` pendant que l'écran est balayé ; au-dessus
/// d'une ligne, l'image sans son écriture (`old`), à partir d'elle, l'image avec (`new`)
/// (EXP-045) : le moment de l'écriture dans l'image dépend de la console, non imité.
fn torn(old: &[u8], new: &[u8], game: &[u8]) -> bool {
    let row =
        |image: &[u8], y: usize| image[y * 1024..(y + 1) * 1024] == game[y * 1024..(y + 1) * 1024];
    let above = (0..192).take_while(|&y| row(old, y)).count();
    (above..192).all(|y| row(new, y))
}

/// Enregistre les paires (jeu | nous) des deux écrans d'une image.
fn save_pairs(dir: &str, frame: i64, screens: [(&[u8], &[u8]); 2]) {
    let dir_out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let name = dir.rsplit('/').next().unwrap();
    for (label, (ours, game)) in ["haut", "bas"].into_iter().zip(screens) {
        let mut pair = vec![0u8; 512 * 192 * 4];
        for y in 0..192 {
            let row = y * 256 * 4;
            pair[y * 2048..y * 2048 + 1024].copy_from_slice(&game[row..row + 1024]);
            if let Some(line) = ours.get(row..row + 1024) {
                pair[y * 2048 + 1024..y * 2048 + 2048].copy_from_slice(line);
            }
        }
        let _ = hadron_client::shots::save_png(
            &dir_out.join(format!("{name}_{frame}_{label}.png")),
            &pair,
            512,
        );
    }
}

/// Les images en écart, en plages « première-dernière (pixels au plus) », dix au plus.
fn spans(bad: &[(i64, usize)]) -> String {
    let mut out: Vec<(i64, i64, usize)> = Vec::new();
    for &(frame, n) in bad {
        match out.last_mut() {
            Some((_, last, most)) if frame - *last <= 2 => {
                *last = frame;
                *most = (*most).max(n);
            }
            _ => out.push((frame, frame, n)),
        }
    }
    let shown: Vec<String> = out
        .iter()
        .take(10)
        .map(|(a, b, n)| format!("{a}-{b} ({n})"))
        .collect();
    format!(
        "[{}{}]",
        shown.join(", "),
        if out.len() > 10 { ", …" } else { "" }
    )
}

/// Les captures d'une démo de la même course jugées avec une règle exacte : le dessin du tour
/// parti à l'image F se montre à partir de la photo F + `offset` ; à sa première image, avec la
/// 2D du tour d'avant si `late`. Rend (comparées, écarts du haut, écarts du bas).
fn judge_exact(
    dir: &str,
    drawn: &[(i64, Screens)],
    offset: i64,
    late: bool,
) -> (usize, Misses, Misses) {
    let root = repo_root().join(dir);
    let (first, last) = (drawn[0].0 + offset, drawn.last().unwrap().0 + offset + 1);
    let (mut compared, mut top_bad, mut bottom_bad, mut saved) = (0, Vec::new(), Vec::new(), 0);
    let mut timing = (0, 0);
    for frame in first..=last {
        let Ok(capture) = image::open(root.join(format!("{frame:05}.png"))) else {
            continue;
        };
        let capture = capture.to_rgba8().into_raw();
        let (top, bottom) = capture.split_at(256 * 192 * 4);
        let k = drawn
            .iter()
            .rposition(|(f, _)| f + offset <= frame)
            .expect("un tour");
        let (f, screens) = &drawn[k];
        let (ours_top, ours_bottom) = &screens[match (frame == f + offset, late) {
            (true, true) => 0,
            (true, false) => 1,
            (false, _) => 2,
        }];
        compared += 1;
        let (t, b) = (misses(ours_top, top), misses(ours_bottom, bottom));
        // Un écart identique à une image du tour d'avant ou d'après, ou à la 3D du tour avec la
        // 2D du tour d'avant (la copie 2D en retard quand le tour déborde : aux tours lents du
        // carnet, 0 pixel d'écart) : du minutage de la console, non imité, pas du dessin. Le
        // témoin (`late`) n'a pas droit au second cas, qui est sa propre règle.
        let neighbours = || {
            [k.wrapping_sub(1), k + 1]
                .into_iter()
                .filter_map(|j| drawn.get(j))
                .flat_map(|(_, s)| s.iter())
                .chain((!late).then(|| &screens[0]))
        };
        if t > 0 {
            if neighbours().any(|p| p.0[..] == *top) {
                timing.0 += 1;
            } else {
                top_bad.push((frame, t));
                if std::env::var("DEMO_NEAR").is_ok() {
                    let near = neighbours().map(|p| misses(&p.0, top)).min();
                    eprintln!("PRES {frame} : nous {t}, meilleur tour voisin {near:?}");
                }
            }
        }
        if b > 0 {
            if neighbours().any(|p| p.1[..] == *bottom)
                || (!late && torn(&screens[1].1, &screens[2].1, bottom))
            {
                timing.1 += 1;
            } else {
                bottom_bad.push((frame, b));
                if std::env::var("DEMO_NEAR").is_ok() {
                    let six: Vec<Vec<usize>> =
                        [k.wrapping_sub(2), k.wrapping_sub(1), k, k + 1, k + 2]
                            .into_iter()
                            .map(|j| {
                                drawn.get(j).map_or(vec![], |(_, s)| {
                                    s.iter().map(|p| misses(&p.1, bottom)).collect()
                                })
                            })
                            .collect();
                    eprintln!("BAS {frame} : nous {b} ; k-2..k+2 {six:?}");
                }
            }
        }
        let from: i64 = std::env::var("DEMO_FROM")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(i64::MAX);
        let wanted = match std::env::var("DEMO_SCREEN").as_deref() {
            Ok("bas") => b > 0,
            Ok("haut") => t > 0,
            _ => t > 0 || b > 0,
        };
        let wanted = wanted
            && (top_bad.last().is_some_and(|l| l.0 == frame)
                || bottom_bad.last().is_some_and(|l| l.0 == frame));
        let all = std::env::var("DEMO_ALL").is_ok();
        let wanted = wanted || all;
        if !late && frame >= from && wanted && saved < if all { 10 } else { 4 } {
            saved += 1;
            save_pairs(dir, frame, [(ours_top, top), (ours_bottom, bottom)]);
        }
    }
    eprintln!(
        "{dir}, 2D en retard {late} : tours lents (image d'un tour voisin) : haut {}, bas {}",
        timing.0, timing.1
    );
    (compared, top_bad, bottom_bad)
}

/// Une démo rejouée et jugée avec la règle exacte ; avec `witness`, jugée aussi la 2D en retard
/// sur le même rejeu (le témoin). `None` sans carnet.
fn run(
    rom: &Rom,
    rank: usize,
    dir: &str,
    log: &str,
    witness: bool,
) -> Option<((usize, Misses, Misses), Option<Misses>)> {
    let Ok(text) = std::fs::read_to_string(repo_root().join(log)) else {
        eprintln!("{log} absent : démo ignorée.");
        return None;
    };
    let drawn = play(rom, rank, &text);
    let late = witness.then(|| judge_exact(dir, &drawn, OFFSET, true).1);
    Some((judge_exact(dir, &drawn, OFFSET, false), late))
}

#[test]
#[ignore = "lent (≈ 93 s dans la batterie complète, le juge et son témoin) : --include-ignored à la clôture d'une étape"]
fn both_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    for (k, (rank, dir, log, top_most, bottom_most)) in DEMOS.into_iter().enumerate() {
        // Le témoin du minutage, sur la démo 1 et son rejeu : la 2D d'un tour une image après
        // sa 3D (règle d'EXP-051) fait échouer des centaines de captures du haut.
        let Some(((compared, top_bad, bottom_bad), late)) = run(rom, rank, dir, log, k == 0) else {
            continue;
        };
        if let Some(late_top_bad) = late {
            eprintln!(
                "témoin, 2D en retard : {} captures du haut différentes",
                late_top_bad.len()
            );
            assert!(
                late_top_bad.len() > top_most + 500,
                "le retard de la 2D ne se voit pas"
            );
        }
        eprintln!(
            "{dir} : {compared} captures ; haut différent : {} {} ; bas différent : {} {}",
            top_bad.len(),
            spans(&top_bad),
            bottom_bad.len(),
            spans(&bottom_bad),
        );
        assert!(compared > 2000, "{dir} : captures absentes");
        assert!(
            top_bad.len() <= top_most,
            "{dir} : haut, cliquet {top_most}"
        );
        assert!(
            bottom_bad.len() <= bottom_most,
            "{dir} : bas, cliquet {bottom_most}"
        );
    }
}
