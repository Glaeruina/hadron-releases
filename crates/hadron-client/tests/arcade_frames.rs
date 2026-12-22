//! Les écrans de l'arcade : leurs deux écrans, image par image, contre les captures du jeu
//! (12.5, A3, EXP-073 ; relevés légers `sh tools/bizhawk-lua/arcade_screens.sh <film>` →
//! `traces/teleport/<film>/min/`, et le relevé complet `arcade_back/releve/`).

use std::collections::BTreeMap;

use hadron_client::arcade_scene::{
    ArcadeArtSet, ArcadeEndPanelScene, ArcadeResultsScene, ArcadeSelectScene,
};
use hadron_sim::adventure::Pad;
use hadron_sim::arcade::{FightScore, Session};

use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom};

/// La capture de l'image `frame` du dossier `dir` (haut puis bas, RGBA), s'il y en a une.
pub(crate) fn capture(dir: &str, frame: i64) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("{dir}/{frame:05}.png"));
    Some(image::open(path).ok()?.to_rgba8().into_raw())
}

/// Les touches du pilote du film (`play.keys`).
pub(crate) fn film_keys(film: &str) -> BTreeMap<i64, (u16, bool)> {
    read_keys(
        &std::fs::read_to_string(
            repo_root().join(format!("traces/teleport/{film}/play/play.keys")),
        )
        .expect("touches"),
    )
}

/// Les tours d'un écran rejoué : l'image du jeu que chacun joue, nos deux écrans.
pub(crate) type Run = Vec<(i64, Vec<u8>)>;

/// Rejoue le choix du parcours du film `film`, ouvert à l'image `start`, jusqu'à sa fermeture ;
/// rend aussi si le parcours est choisi.
fn replay_select(set: &ArcadeArtSet, film: &str, start: i64) -> (Run, bool) {
    // La partie téléportée au jour 10 : un parcours ouvert, aucun record, aucun trophée.
    replay_select_with(set, film, start, (1, [0; 10], [0; 10]))
}

/// Comme [`replay_select`], la partie donnée : les parcours ouverts, leurs records, leurs
/// trophées acquis.
fn replay_select_with(
    set: &ArcadeArtSet,
    film: &str,
    start: i64,
    (count, best, flags): (usize, [i32; 10], [u8; 10]),
) -> (Run, bool) {
    let keys = film_keys(film);
    let mut scene = ArcadeSelectScene::new(set, count, best, flags);
    let mut pad = Pad::default();
    // `ReadPad` à la fin de l'ouverture.
    pad.read(keys_at(&keys, start - 1).0, 1);
    let mut out = Vec::new();
    for k in 0..600 {
        let frame = start + k;
        pad.read(keys_at(&keys, frame).0, 1);
        // Le premier tour compte les images du chargement de l'écran.
        let frames = if k == 0 {
            hadron_sim::arcade_screen::LOAD_FRAMES
        } else {
            1
        };
        let last = scene.tour(set, &mut pad, frames);
        let (top, bottom) = scene.images();
        out.push((frame, [top, bottom].concat()));
        if last {
            return (out, scene.screen.select.confirmed);
        }
    }
    panic!("{film} : le choix du parcours ne se ferme pas");
}

/// Rejoue la page *Score* de `arcade_score` (après le premier combat : `score` points, 51 950
/// dans le jeu, les cinq pièces du Robo), ouverte à l'image `start`, jusqu'à sa fermeture.
fn replay_score_page(set: &ArcadeArtSet, start: i64, score: i32) -> Run {
    let keys = film_keys("arcade_score");
    let mut session = Session::new(0);
    let loadout = ["SP_07", "gun001", "bomb001", "pod001", "leg001"].map(String::from);
    session.record_fight(true, score, &loadout);
    let mut scene = ArcadeResultsScene::score_page(set, &session, 0);
    let mut pad = Pad::default();
    pad.read(keys_at(&keys, start - 1).0, 1);
    let mut out = Vec::new();
    for k in 0..2000 {
        let frame = start + k;
        pad.read(keys_at(&keys, frame).0, 1);
        let last = scene.tour(rom().expect("ROM"), set, &pad).expect("tour");
        let (top, bottom) = scene.images();
        out.push((frame, [top, bottom].concat()));
        if last {
            return out;
        }
    }
    panic!("la page Score ne se ferme pas");
}

/// Les images que la console reste figée au tour qui remet un trophée (`ArcadeTrophyReload` : le
/// modèle `item/ITM0n.lz` lu sur la carte) : un défaut de la console, que le client n'imite pas
/// `[CRA][CONFIRMÉ EXP-073 : carnet de arcade_score, tours aux images 12 241 puis 12 245]`.
const TROPHY_STALL: i64 = 4;

/// Rejoue le classement de `arcade_score` (cinq victoires, les scores relevés par la sonde),
/// ouvert à l'image `start`, jusqu'à sa fermeture.
fn replay_ranking(set: &ArcadeArtSet, start: i64) -> Run {
    let keys = film_keys("arcade_score");
    let mut session = Session::new(0);
    let loadout = ["SP_07", "gun001", "bomb001", "pod001", "leg001"].map(String::from);
    for score in [51_950, 37_790, 51_820, 38_090, 34_900] {
        session.record_fight(true, score, &loadout);
    }
    let mut scene = ArcadeResultsScene::ranking(set, &session, 0);
    let mut pad = Pad::default();
    pad.read(keys_at(&keys, start - 1).0, 1);
    let mut out = Vec::new();
    let mut stall = 0;
    for k in 0..2000 {
        let mut frame = start + k + stall;
        pad.read(keys_at(&keys, frame).0, 1);
        let last = scene.tour(rom().expect("ROM"), set, &pad).expect("tour");
        // Le tour qui remet un trophée charge son modèle : la console y reste figée, et son
        // dessin paraît après le gel.
        if scene.screen.new_model.is_some() {
            stall += TROPHY_STALL;
            frame += TROPHY_STALL;
        }
        let (top, bottom) = scene.images();
        out.push((frame, [top, bottom].concat()));
        if last {
            return out;
        }
    }
    panic!("le classement ne se ferme pas");
}

/// Ce qui diffère entre la capture `c` et notre image `img` : les bandes de lignes différentes
/// (première ligne, dernière, x min, x max, pixels) et le premier pixel (place, jeu, nous).
pub(crate) fn describe(c: &[u8], img: &[u8]) -> String {
    let mut bands: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
    for y in 0..384 {
        let xs: Vec<usize> = (0..256)
            .filter(|x| {
                let i = 4 * (y * 256 + x);
                c[i..i + 3] != img[i..i + 3]
            })
            .collect();
        let (Some(&lo), Some(&hi)) = (xs.first(), xs.last()) else {
            continue;
        };
        match bands.last_mut() {
            Some(b) if b.1 + 1 == y => *b = (b.0, y, b.2.min(lo), b.3.max(hi), b.4 + xs.len()),
            _ => bands.push((y, y, lo, hi, xs.len())),
        }
    }
    let first = (0..256 * 384)
        .find(|i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
        .map(|i| {
            (
                (i % 256, i / 256),
                &c[4 * i..4 * i + 3],
                &img[4 * i..4 * i + 3],
            )
        });
    format!("{bands:?} ; premier {first:?}")
}

/// `HADRON_CROP="x,y,largeur,hauteur"` : la zone agrandie, un signe par pixel (la somme des
/// trois couleurs, de 0 à 9), pour lire un écart au pixel.
pub(crate) fn crop(name: &str, image: &[u8]) {
    let Ok(crop) = std::env::var("HADRON_CROP") else {
        return;
    };
    let v: Vec<usize> = crop.split(',').filter_map(|n| n.parse().ok()).collect();
    eprintln!("  {name}");
    for y in v[1]..v[1] + v[3] {
        let row: String = (v[0]..v[0] + v[2])
            .map(|x| {
                let i = 4 * (y * 256 + x);
                let sum: u32 = image[i..i + 3].iter().map(|&b| u32::from(b)).sum();
                char::from_digit(sum * 10 / 766, 10).unwrap_or('?')
            })
            .collect();
        eprintln!("  {row}");
    }
}

/// Le juge d'un écran : `name` son nom, `dir` les captures du film, `around` l'image de son
/// ouverture dans le carnet (ligne `U`), `replay` l'écran rejoué depuis l'image de son premier
/// tour. Cherche l'image du premier tour et le retard des captures qui égalent le plus d'images,
/// puis les compare toutes ; rend les images différentes (image, pixels différents), ou rien si
/// le relevé manque.
fn judge(
    name: &str,
    dir: &str,
    around: i64,
    replay: impl Fn(&ArcadeArtSet, i64) -> Run,
) -> Option<Vec<(i64, usize)>> {
    let rom = rom()?;
    if capture(dir, around + 30).is_none() {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    }
    let set = ArcadeArtSet::load(rom).expect("images");
    // Chaque capture lue une seule fois : la recherche compare 24 rejeux, chacun à 3 décalages,
    // aux mêmes quelques centaines de captures (≈ 1 ms pour lire un PNG).
    let shots = std::cell::RefCell::new(std::collections::HashMap::new());
    let same = |run: &Run, d: i64| {
        let mut shots = shots.borrow_mut();
        run.iter()
            .filter(|(g, img)| {
                shots
                    .entry(g + d)
                    .or_insert_with(|| capture(dir, g + d))
                    .as_ref()
                    .is_some_and(|c| c == img)
            })
            .count()
    };
    let mut best: Option<(i64, i64, usize)> = None;
    for start in around..around + 24 {
        let run = replay(&set, start);
        for d in 0..3 {
            let n = same(&run, d);
            if best.is_none_or(|b| n > b.2) {
                best = Some((start, d, n));
            }
        }
    }
    let (start, d, n) = best.expect("décalage");
    let run = replay(&set, start);
    eprintln!(
        "{name} : premier tour à l'image {start}, captures + {d} : {n} images sur {}",
        run.len()
    );
    let mut bad = Vec::new();
    for (g, img) in &run {
        let Some(c) = capture(dir, g + d) else {
            continue;
        };
        if &c == img {
            continue;
        }
        if bad.len() < 3 || std::env::var("HADRON_DUMP").is_ok() {
            eprintln!("  image {g} : {}", describe(&c, img));
            crop("jeu", &c);
            crop("nous", img);
            let out = repo_root().join("target/tmp/arcade");
            std::fs::create_dir_all(&out).expect("dossier");
            image::save_buffer(
                out.join(format!("{name}_{g}.png")),
                img,
                256,
                384,
                image::ColorType::Rgba8,
            )
            .expect("image");
        }
        let pixels = (0..256 * 384)
            .filter(|i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
            .count();
        bad.push((*g, pixels));
    }
    eprintln!(
        "{name} : {} tours, {} images différentes ; premières {:?}",
        run.len(),
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    Some(bad)
}

/// Le juge strict : aucune image différente ; rend faux si le relevé manque.
fn identical(
    name: &str,
    dir: &str,
    around: i64,
    replay: impl Fn(&ArcadeArtSet, i64) -> Run,
) -> bool {
    let Some(bad) = judge(name, dir, around, replay) else {
        return false;
    };
    assert!(bad.is_empty(), "{name} : images différentes du jeu");
    true
}

/// Le choix du parcours quitté par B (`arcade_back`) : la liste, la sortie.
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_course_select_left_by_b_matches_the_captures() {
    let film = "arcade_back";
    let dir = "traces/teleport/arcade_back/releve";
    if identical("select_back", dir, 328, |set, start| {
        replay_select(set, film, start).0
    }) {
        let set = ArcadeArtSet::load(rom().expect("ROM")).expect("images");
        assert!(!replay_select(&set, film, 342).1, "aucun parcours choisi");
    }
}

/// Le choix du parcours confirmé (`arcade_score` : A, la question, A sur *Yes*).
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_course_select_confirmed_matches_the_captures() {
    let film = "arcade_score";
    let dir = "traces/teleport/arcade_score/min";
    if identical("select_yes", dir, 328, |set, start| {
        replay_select(set, film, start).0
    }) {
        let set = ArcadeArtSet::load(rom().expect("ROM")).expect("images");
        assert!(replay_select(&set, film, 342).1, "le parcours choisi");
    }
}

/// Une liste de dix parcours (`arcade_list` : la partie retouchée par `HADRON_POKE`, les dix
/// parcours ouverts, trois records, des trophées) : le défilement, la répétition des touches, le
/// retour en haut, la question refusée, la sortie par B.
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_course_list_matches_the_captures() {
    let film = "arcade_list";
    let dir = "traces/teleport/arcade_list/min";
    let mut best = [0; 10];
    (best[0], best[1], best[5]) = (192_150, 123_456, 9_999_999);
    let mut flags = [0; 10];
    (flags[0], flags[1], flags[2]) = (0x0E, 0x08, 0x0C);
    let Some(bad) = judge("select_list", dir, 328, |set, start| {
        replay_select_with(set, film, start, (10, best, flags)).0
    }) else {
        return;
    };
    assert!(bad.is_empty(), "la liste de dix parcours : {bad:?}");
}

/// La page *Score* de l'écran d'avant-combat (`arcade_score`, après le premier combat) ; témoin :
/// un score faux d'un point donne des images différentes.
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_score_page_matches_the_captures() {
    let dir = "traces/teleport/arcade_score/min";
    if !identical("score_page", dir, 2632, |set, start| {
        replay_score_page(set, start, 51_950)
    }) {
        return;
    }
    let set = ArcadeArtSet::load(rom().expect("ROM")).expect("images");
    let wrong = replay_score_page(&set, 2645, 51_951)
        .iter()
        .filter(|(g, img)| capture(dir, g + 2).is_some_and(|c| &c != img))
        .count();
    eprintln!("témoin (51 951 points) : {wrong} images différentes");
    assert!(wrong > 300, "le témoin : un score faux se voit");
}

/// Le classement de fin de parcours (`arcade_score`) : les scores qui montent, les trois
/// trophées en 3D. Reste borné : 9 images où un seul pixel du trophée diffère (3 par trophée, à
/// certains angles de sa rotation ; cause `[INCONNU]`, le rastériseur sur une arête).
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_ranking_matches_the_captures() {
    let dir = "traces/teleport/arcade_score/min";
    let Some(bad) = judge("ranking", dir, 12209, replay_ranking) else {
        return;
    };
    assert!(bad.len() <= 9, "cliquet : 9 images différentes au plus");
    assert!(
        bad.iter().all(|&(_, pixels)| pixels == 1),
        "cliquet : un seul pixel par image différente : {bad:?}"
    );
}

/// Les images, depuis la création du panneau, après lesquelles l'écran du bas est sorti du blanc
/// du verdict.
const SETTLED: i64 = 70;
/// Le retard des captures sur le tour qu'elles montrent.
const PANEL_DELAY: i64 = 2;

/// Le panneau de fin d'un combat rejoué seul (l'écran du bas) contre la moitié basse des
/// captures `captures`, son premier tour à l'image `start` : un tour toutes les deux images,
/// lancé par la scène de fin au tour de l'image `begin` (`ArcadeEndPanelStart`, relevé :
/// `V + 0x74`), jusqu'à `until`.
///
/// La boucle de la scène de fin dérive : un de ses tours ne dure qu'une image toutes les 160 à
/// 190 images (voir `Finale::frame_with`). Le juge suit donc nos images dans l'ordre et, quand
/// une capture montre déjà le tour suivant (ou encore le précédent), se recale d'une image.
/// Rend les captures qu'aucun de ces trois tours n'explique, et les images des recalages.
fn follow_panel(
    set: &ArcadeArtSet,
    captures: &BTreeMap<i64, Vec<u8>>,
    (start, begin, until): (i64, i64, i64),
    won: bool,
    score: FightScore,
) -> (Vec<i64>, Vec<i64>) {
    let mut scene = ArcadeEndPanelScene::new(set, won, score, 0, None);
    let mut images: Vec<Vec<u8>> = Vec::new();
    // Le tour `k` simulé, s'il ne l'est pas : lancé si l'image `logic` du jeu a atteint `begin`.
    let mut ensure = |images: &mut Vec<Vec<u8>>, k: usize, logic: i64| {
        while images.len() <= k {
            if logic >= begin {
                scene.panel.start();
            }
            scene.tour(set, false, 2);
            images.push(scene.image());
        }
    };
    let first = start + PANEL_DELAY;
    let (mut drift, mut bad, mut shifts) = (0i64, Vec::new(), Vec::new());
    for c in first..until {
        let Some(capture) = captures.get(&c) else {
            continue;
        };
        let k = ((c - first + drift) / 2) as usize;
        ensure(&mut images, k, c - PANEL_DELAY);
        if c < start + SETTLED || capture == &images[k] {
            continue;
        }
        ensure(&mut images, k + 1, c - PANEL_DELAY + 2);
        let even = (c - first + drift) % 2 == 0;
        if capture == &images[k + 1] {
            drift += if even { 2 } else { 1 };
            shifts.push(c);
        } else if k > 0 && capture == &images[k - 1] {
            drift -= if even { 1 } else { 2 };
            shifts.push(c);
        } else {
            bad.push(c);
        }
    }
    (bad, shifts)
}

/// Le juge du panneau : la moitié basse des captures (le haut est la scène de fin du combat).
/// Cherche l'image du premier tour, puis rend les captures inexpliquées et les recalages.
fn judge_panel(
    name: &str,
    dir: &str,
    (around, begin, until): (i64, i64, i64),
    won: bool,
    score: FightScore,
) -> Option<(Vec<i64>, Vec<i64>)> {
    let rom = rom()?;
    if capture(dir, around + 30).is_none() {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    }
    let set = ArcadeArtSet::load(rom).expect("images");
    // Les moitiés basses des captures, lues une fois.
    let captures: BTreeMap<i64, Vec<u8>> = (around..until + 8)
        .filter_map(|g| Some((g, capture(dir, g)?[4 * 256 * 192..].to_vec())))
        .collect();
    // La boucle de la scène de fin commence après le chargement : son premier tour est cherché
    // loin après la création du panneau.
    let (start, (bad, shifts)) = (around..around + SETTLED)
        .map(|start| {
            let found = follow_panel(&set, &captures, (start, begin, until), won, score);
            (start, found)
        })
        .min_by_key(|(_, (bad, shifts))| (bad.len(), shifts.len()))
        .expect("décalage");
    eprintln!(
        "{name} : premier tour à l'image {start} : {} captures, {} inexpliquées {:?}, recalages {shifts:?}",
        captures.range(start + SETTLED..until).count(),
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    Some((bad, shifts))
}

/// Le panneau d'un combat gagné (`arcade_score`, premier combat : 100 % des PV, 119,5 s) : le
/// cadre qui s'ouvre, les cinq lignes comptées. Trois recalages au plus (la dérive de la boucle).
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_won_end_panel_matches_the_captures() {
    let score = FightScore {
        hp: 1000,
        hp_points: 40_000,
        tenths: 1195,
        time_points: 11_950,
        combo: 0,
        combo_points: 0,
        illegal: 0,
        rate: 100,
        score: 51_950,
    };
    let dir = "traces/teleport/arcade_score/min";
    let Some((bad, shifts)) = judge_panel("panel_won", dir, (1743, 2223, 2370), true, score) else {
        return;
    };
    assert!(bad.is_empty(), "le panneau gagné : captures inexpliquées");
    assert!(shifts.len() <= 4, "la dérive : {shifts:?}");
    // Témoin : un point de moins au temps se voit.
    let wrong = FightScore {
        time_points: 11_949,
        ..score
    };
    let (bad, _) = judge_panel("témoin", dir, (1743, 2223, 2370), true, wrong).expect("relevé");
    assert!(!bad.is_empty(), "le témoin : un score faux se voit");
}

/// « GAME OVER » après une défaite (`arcade_lost`) : sa glissade, puis l'attente.
#[test]
#[ignore = "juge des écrans de l'arcade (captures)"]
fn the_game_over_panel_matches_the_captures() {
    let dir = "traces/teleport/arcade_lost/min";
    let lost = FightScore::default();
    let Some((bad, shifts)) = judge_panel("panel_lost", dir, (1716, 1877, 2340), false, lost)
    else {
        return;
    };
    assert!(bad.is_empty(), "GAME OVER : captures inexpliquées");
    assert!(shifts.len() <= 4, "la dérive : {shifts:?}");
}
