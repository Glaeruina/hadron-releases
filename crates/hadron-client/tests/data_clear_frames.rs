//! L'écran d'effacement des données : ses deux écrans, image par image, contre les captures du
//! jeu (`sh tools/bizhawk-lua/dataclear_releve.sh` → `traces/dataclear/<film>/shots/`, une
//! capture par image ; films `dataclear_no.keys`, `dataclear_yes.keys`).

use hadron_client::data_clear_scene::{DataClearArtSet, DataClearScene};

use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom};

/// Le film de l'allumage avec une puce abîmée (`FILMS=error_boot:3400
/// HADRON_RELEVE_DIR=traces/errorscreen HADRON_RELEVE_SAVE=<puce au CRC faux>
/// dataclear_releve.sh`) : l'écran d'erreur, puis l'effacement imposé.
const ERROR_BOOT: &str = "error_boot";

/// Le dossier du film `film`.
fn dir(film: &str) -> String {
    let parent = if film == ERROR_BOOT {
        "traces/errorscreen"
    } else {
        "traces/dataclear"
    };
    format!("{parent}/{film}")
}

/// La capture de l'image `frame` du film `film` (haut puis bas, RGBA), s'il y en a une.
fn capture(film: &str, frame: i64) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("{}/shots/{frame:05}.png", dir(film)));
    Some(image::open(path).ok()?.to_rgba8().into_raw())
}

/// Les images que la console reste figée au tour qui demande l'effacement (`BackupRequest`,
/// puis `SaveResetAllDefaults`) : un défaut de la console, que le client n'imite pas
/// `[CRA][hypothèse vérifiée : relevé dataclear_yes, le cube décalé de 3 images]`.
const ERASE_STALL: i64 = 3;

/// Rejoue le film `film` dans l'écran ouvert à l'image `start` du jeu : rend, pour chaque
/// tour, l'image du jeu qu'il joue (le gel de l'effacement compris) et nos deux écrans ;
/// jusqu'à la sortie ou `limit` tours.
fn replay(
    set: &DataClearArtSet,
    film: &str,
    start: i64,
    limit: usize,
) -> Vec<(i64, Vec<u8>, Vec<u8>)> {
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("tools/bizhawk-lua/{film}.keys")))
            .expect("touches"),
    );
    let mut scene = DataClearScene::new(set, film == ERROR_BOOT);
    let mut out = Vec::new();
    let mut stall = 0;
    for k in 0..limit as i64 {
        let mut frame = start + k + stall;
        let (held, _) = keys_at(&keys, frame);
        let (before, _) = keys_at(&keys, frame - 1);
        if scene.tour(set, held & !before, None) {
            break;
        }
        // Le tour figé : son dessin paraît après le gel.
        if scene.screen.erase_now {
            stall += ERASE_STALL;
            frame += ERASE_STALL;
        }
        let (top, bottom) = scene.images();
        out.push((frame, [top, bottom].concat(), scene.screen.sounds.clone()));
    }
    out
}

/// Le décalage entre nos tours et les captures : l'image d'ouverture `start` et l'écart `d`
/// (notre tour de l'image g vu à la capture g + d) qui égalent le plus de captures des 60
/// premiers tours.
fn align(set: &DataClearArtSet, film: &str) -> Option<(i64, i64, usize)> {
    let mut best: Option<(i64, i64, usize)> = None;
    let starts = if film == ERROR_BOOT {
        1295..1320
    } else {
        1650..1700
    };
    for start in starts {
        let run = replay(set, film, start, 60);
        for d in 0..3 {
            let same = run
                .iter()
                .filter(|(g, img, _)| capture(film, g + d).is_some_and(|c| &c == img))
                .count();
            if best.is_none_or(|b| same > b.2) {
                best = Some((start, d, same));
            }
        }
    }
    best
}

fn judge(film: &str) {
    let Some(rom) = rom() else { return };
    if capture(film, 1).is_none() {
        eprintln!("traces/dataclear/{film} absent : test ignoré.");
        return;
    }
    let set = DataClearArtSet::load(rom).expect("images");
    let (start, d, same) = align(&set, film).expect("décalage");
    eprintln!("{film} : ouverture à l'image {start}, captures + {d} ({same} sur 60)");
    let run = replay(&set, film, start, 4000);
    let mut bad = Vec::new();
    for (g, img, _) in &run {
        if let Some(c) = capture(film, g + d)
            && &c != img
        {
            if bad.len() < 3 {
                let px: Vec<usize> = (0..256 * 384)
                    .filter(|&i| c[4 * i..4 * i + 3] != img[4 * i..4 * i + 3])
                    .collect();
                let (xs, ys): (Vec<usize>, Vec<usize>) =
                    px.iter().map(|&i| (i % 256, i / 256)).unzip();
                eprintln!(
                    "  image {g} : {} pixels, x {:?}..{:?}, y {:?}..{:?}",
                    px.len(),
                    xs.iter().min(),
                    xs.iter().max(),
                    ys.iter().min(),
                    ys.iter().max()
                );
                let dir = repo_root().join("target/tmp/data_clear");
                std::fs::create_dir_all(&dir).expect("dossier");
                image::save_buffer(
                    dir.join(format!("{film}_{g}.png")),
                    img,
                    256,
                    384,
                    image::ColorType::Rgba8,
                )
                .expect("image");
            }
            bad.push(*g);
        }
    }
    eprintln!(
        "{film} : {} tours, {} images différentes ; premières {:?}",
        run.len(),
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    // décision : au démarrage, le gel de la console pendant l'effacement décale d'une image le
    // compteur qui efface le texte, dans le fondu de sortie ; non imité.
    let allowed: &[i64] = if film == ERROR_BOOT { &[1843] } else { &[] };
    assert_eq!(bad, allowed, "{film} : images différentes du jeu");
    // Les sons communs de l'écran (lignes `sC` du relevé, depuis l'ouverture), à leur image : le
    // son d'un tour part pendant l'image qu'il joue.
    let log =
        std::fs::read_to_string(repo_root().join(format!("{}/sound.log", dir(film)))).expect("son");
    let game: Vec<(i64, u8)> = log
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "sC").then(|| (f[2].parse().ok(), f[3].parse().ok()))
        })
        .filter_map(|(g, n)| Some((g?, n?)))
        // (Ensuite : l'écran-titre.)
        .filter(|&(g, _)| g >= start && run.last().is_some_and(|l| g <= l.0))
        .collect();
    let ours: Vec<(i64, u8)> = run
        .iter()
        .flat_map(|(g, _, sounds)| sounds.iter().map(move |&n| (*g, n)))
        .collect();
    assert_eq!(ours, game, "{film} : les sons communs et leurs images");
    eprintln!(
        "{film} : {} sons identiques au jeu, à leur image",
        game.len()
    );
}

#[test]
#[ignore = "juge de l'écran d'effacement (captures)"]
fn the_no_film_matches_the_captures() {
    judge("dataclear_no");
}

#[test]
#[ignore = "juge de l'écran d'effacement (captures)"]
fn the_yes_film_matches_the_captures() {
    judge("dataclear_yes");
}

#[test]
#[ignore = "juge de l'effacement imposé (captures)"]
fn the_forced_erase_matches_the_captures() {
    judge(ERROR_BOOT);
}

/// L'écran d'erreur du démarrage (genre 1) contre les captures : toutes ses images, de sa
/// première apparition à A.
#[test]
#[ignore = "juge de l'écran d'erreur (captures)"]
fn the_error_screen_matches_the_captures() {
    use hadron_client::error_scene::{ErrorArt, ErrorKind, ErrorScene};
    let Some(rom) = rom() else { return };
    if capture(ERROR_BOOT, 1).is_none() {
        eprintln!("traces/errorscreen/{ERROR_BOOT} absent : test ignoré.");
        return;
    }
    let art = ErrorArt::load(rom).expect("images");
    let mut scene = ErrorScene::new(&art, ErrorKind::Corrupted);
    let mut ours = Vec::new();
    for _ in 0..840 {
        assert!(!scene.tour(0), "sans A, l'écran reste");
        let (top, bottom) = scene.images();
        ours.push([top, bottom].concat());
    }
    let same = |start: i64| {
        let alike = |g: i64| {
            let mine = usize::try_from(g - start).ok().and_then(|k| ours.get(k));
            capture(ERROR_BOOT, g).as_ref() == mine
        };
        (531..1298).filter(|&g| !alike(g)).collect::<Vec<_>>()
    };
    let (start, bad) = (460..480)
        .map(|s| (s, same(s)))
        .min_by_key(|(_, bad)| bad.len())
        .expect("décalage");
    eprintln!(
        "ouverture à {start} : {} images différentes, {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    assert!(bad.is_empty(), "images différentes du jeu");
    assert!(scene.tour(1), "A ferme l'écran");
}

/// Le démarrage avec une sauvegarde abîmée, dans la boucle de `--game` : les logos, l'écran
/// d'erreur, l'effacement imposé (une fois), puis le film d'ouverture.
#[test]
fn the_loop_shows_the_error_then_erases() {
    use hadron_client::adventure_flow::Step;
    let Some(flow) = crate::day1_flow::new_game_flow() else {
        return;
    };
    let rom = rom().expect("ROM");
    let mut flow = flow
        .with_data_clear(DataClearArtSet::load(rom).expect("images"))
        .with_errors(hadron_client::error_scene::ErrorArt::load(rom).expect("images"));
    flow.broken_save = true;
    let (mut steps, mut erased) = (vec![flow.step], 0);
    for k in 0..6000 {
        // A, une image sur vingt.
        flow.tour(u16::from(k % 20 == 0), flow.frames_per_tour());
        erased += usize::from(flow.erased);
        if steps.last() != Some(&flow.step) {
            steps.push(flow.step);
        }
        if flow.step == Step::Movie {
            break;
        }
    }
    assert_eq!(
        steps,
        [
            Step::Logos,
            Step::Error,
            Step::DataClearStart,
            Step::DataClear,
            Step::Movie
        ]
    );
    assert_eq!(erased, 1, "la puce effacée");
    assert!(!flow.broken_save);
}

/// L'écran dans la boucle de `--game` (code 8 du titre) : le film « oui » rejoué par la boucle
/// (chaque tour lit à sa fin les touches de l'image suivante), ses images contre les captures ;
/// l'effacement demandé une fois (la sauvegarde à vider), la partie remise à neuf (état 0), puis
/// le titre rouvert (mode 3).
#[test]
#[ignore = "juge de l'écran d'effacement dans la boucle (captures)"]
fn the_loop_erases_and_reopens_the_title() {
    use hadron_client::adventure_flow::Step;
    let film = "dataclear_yes";
    if capture(film, 1).is_none() {
        eprintln!("traces/dataclear/{film} absent : test ignoré.");
        return;
    }
    let Some(flow) = crate::day1_flow::new_game_flow() else {
        return;
    };
    let set = DataClearArtSet::load(rom().expect("ROM")).expect("images");
    let mut flow = flow.with_data_clear(set).already_started();
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("tools/bizhawk-lua/{film}.keys")))
            .expect("touches"),
    );
    let (start, d) = (1676, 2);
    flow.step = Step::DataClearStart;
    flow.map.field.pad.read(keys_at(&keys, start).0, 1);
    let (mut stall, mut erased, mut bad, mut n) = (0, 0, Vec::new(), 0);
    for k in 0..2000 {
        let mut g = start + k + stall;
        flow.tour(keys_at(&keys, g + 1).0, 1);
        if flow.erased {
            erased += 1;
            stall += ERASE_STALL;
            g += ERASE_STALL;
        }
        if flow.step != Step::DataClear {
            break;
        }
        let (top, bottom) = flow.screens();
        if capture(film, g + d).is_some_and(|c| c != [top, bottom].concat()) {
            bad.push(g);
        }
        n += 1;
    }
    eprintln!(
        "boucle : {n} tours, {} images différentes ; premières {:?}",
        bad.len(),
        &bad[..bad.len().min(10)]
    );
    assert!(bad.is_empty(), "les images de l'écran dans la boucle");
    assert_eq!(erased, 1, "un effacement");
    assert_eq!(flow.step, Step::TitleStart(3), "le titre rouvert");
    let (block, _) = flow.game.as_ref().expect("partie");
    assert_eq!(block[0x14..0x18], [0; 4], "une partie neuve (état 0)");
}
