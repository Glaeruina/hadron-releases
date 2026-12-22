//! 12.6, les films (F2) : les films de l'histoire relevés par téléportation, dessinés contre les
//! captures du jeu.
//!
//! Chaque tour du carnet du lecteur (`traces/teleport/<nom>/movie/movie.log`,
//! `teleport_movie.sh`) est rejoué avec le stylet des touches du pilote ; les captures du relevé
//! (`traces/teleport/<nom>/releve/<image>.png`) comptent les images comme le carnet. Même règle
//! que les films du jour 1 (`day1_movie_frames`) : chacun de nos dessins paraît tel quel dans le
//! jeu entre son tour + 3 et le tour suivant + 6 ; les images déchirées entre deux dessins
//! dépendent de la durée du décodage sur la console (non imitée, EXP-068 g5).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_client::movie_scene::MovieScene;

use crate::assets_common::movie_log::{read_at, read_touch, touch_at};
use crate::files::{repo_root, rom, trace};
use crate::fingerprint::{capture, fingerprint};

/// Les films relevés et le cliquet de leurs dessins absents du jeu : `ship_deck15` (n° 5,
/// `MOV004`), `movie7` (n° 3, `MOV002`, à boutons), `movie9` (n° 6, `MOV005`), `movie18` (n° 7,
/// `MOV006`).
///
/// Reste connu de `ship_deck15` : le dessin du tour de l'image 1 274, juste après un tour de 12
/// images (le chargement du début du film fige la console, défaut non imité) : il paraît à
/// l'image 1 280 avec 47 pixels sur 98 304 d'un cran de luminosité à côté.
const FILMS: [(&str, usize); 4] = [
    ("ship_deck15", 1),
    ("movie7", 0),
    ("movie9", 0),
    ("movie18", 0),
];

/// Les dessins du film `name` absents du jeu (l'image de leur tour), et le nombre de dessins ;
/// `None` sans ROM ni relevé.
fn misses(name: &str, with_overlay: bool) -> Option<(usize, Vec<i64>)> {
    let rom = rom()?;
    let keys = read_touch(&trace(format!("traces/teleport/{name}/play/play.keys"))?);
    let (_, movie, skippable, tours, _) =
        read_at(&format!("traces/teleport/{name}/movie/movie.log"))?;
    // Un carnet sans film (relevé en cours, ou qui n'a pas atteint le film) : absent.
    if movie == 0 {
        return None;
    }
    let film = hadron_assets::load_film(rom, movie).expect("film");
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let mut scene = MovieScene::new(&film, &tables, skippable).expect("film lisible");
    if with_overlay {
        scene = scene.with_overlay(&hadron_assets::load_movie_overlay(rom).expect("boutons"));
    }
    let mut prints: Vec<(i64, u64)> = Vec::new();
    for game in &tours {
        scene.tour(0, touch_at(&keys, game.image));
        let (top, bottom) = scene.images();
        prints.push((game.image, fingerprint(&top, &bottom)));
    }
    // Les empreintes des captures, lues à la demande.
    let mut seen: HashMap<i64, Option<u64>> = HashMap::new();
    let mut shot = |g: i64| {
        *seen.entry(g).or_insert_with(|| {
            let path = repo_root().join(format!("traces/teleport/{name}/releve/{g:05}.png"));
            capture(&path).map(|(t, b)| fingerprint(&t, &b))
        })
    };
    let changes: Vec<usize> = (0..prints.len())
        .filter(|&k| k == 0 || prints[k - 1].1 != prints[k].1)
        .collect();
    let mut missed = Vec::new();
    for (i, &k) in changes.iter().enumerate() {
        let (image, print) = prints[k];
        let end = changes.get(i + 1).map_or(image + 16, |&n| prints[n].0) + 6;
        if !(image + 3..=end).any(|g| shot(g) == Some(print)) {
            missed.push(image);
        }
    }
    Some((changes.len(), missed))
}

#[test]
#[ignore = "juge de 12.6 F2 (quelques secondes par film)"]
fn story_films_look_like_the_game() {
    let mut over = Vec::new();
    for (name, ratchet) in FILMS {
        let Some((drawings, missed)) = misses(name, true) else {
            eprintln!("{name} : relevé absent, ignoré");
            continue;
        };
        eprintln!("{name} : {drawings} dessins, absents du jeu {missed:?}");
        if missed.len() > ratchet {
            over.push(format!("{name} : {} (cliquet : {ratchet})", missed.len()));
        }
    }
    assert!(over.is_empty(), "dessins absents du jeu : {over:?}");
}

/// Diagnostic : `HADRON_FILM=<nom>;<image d'un tour>` : nos dessins des tours de cette image à
/// + 16, chacun comparé aux captures de son image − 4 à + 16 (pixels différents, haut + bas).
#[test]
#[ignore = "diagnostic de 12.6 F2"]
fn story_film_diagnostic() {
    let Some((name, at)) = std::env::var("HADRON_FILM").ok().and_then(|v| {
        let (n, i) = v.split_once(';')?;
        Some((n.to_owned(), i.parse::<i64>().ok()?))
    }) else {
        return;
    };
    let Some(rom) = rom() else { return };
    let keys =
        read_touch(&trace(format!("traces/teleport/{name}/play/play.keys")).expect("touches"));
    let (_, movie, skippable, tours, _) =
        read_at(&format!("traces/teleport/{name}/movie/movie.log")).expect("carnet");
    let film = hadron_assets::load_film(rom, movie).expect("film");
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let mut scene = MovieScene::new(&film, &tables, skippable)
        .expect("film lisible")
        .with_overlay(&hadron_assets::load_movie_overlay(rom).expect("boutons"));
    for game in &tours {
        scene.tour(0, touch_at(&keys, game.image));
        if !(at..=at + 16).contains(&game.image) {
            continue;
        }
        let (top, bottom) = scene.images();
        let near: Vec<String> = (game.image - 4..=game.image + 16)
            .filter_map(|g| {
                let path = repo_root().join(format!("traces/teleport/{name}/releve/{g:05}.png"));
                let (t, b) = capture(&path)?;
                let d = |a: &[u8], c: &[u8]| {
                    a.chunks(4)
                        .zip(c.chunks(4))
                        .filter(|(x, y)| x[..3] != y[..3])
                        .count()
                };
                Some(format!("{g}:{}+{}", d(&top, &t), d(&bottom, &b)))
            })
            .collect();
        eprintln!("tour {} : {}", game.image, near.join(" "));
    }
}

/// Diagnostic : `HADRON_SHOT=<nom>;<image>` : la capture de cette image comparée à chacun de nos
/// dessins du film (les cinq plus proches : image du tour, pixels différents haut + bas).
#[test]
#[ignore = "diagnostic de 12.6 F2"]
fn story_film_shot_diagnostic() {
    let Some((name, at)) = std::env::var("HADRON_SHOT").ok().and_then(|v| {
        let (n, i) = v.split_once(';')?;
        Some((n.to_owned(), i.parse::<i64>().ok()?))
    }) else {
        return;
    };
    let Some(rom) = rom() else { return };
    let keys =
        read_touch(&trace(format!("traces/teleport/{name}/play/play.keys")).expect("touches"));
    let (_, movie, skippable, tours, _) =
        read_at(&format!("traces/teleport/{name}/movie/movie.log")).expect("carnet");
    let film = hadron_assets::load_film(rom, movie).expect("film");
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let mut scene = MovieScene::new(&film, &tables, skippable)
        .expect("film lisible")
        .with_overlay(&hadron_assets::load_movie_overlay(rom).expect("boutons"));
    let path = repo_root().join(format!("traces/teleport/{name}/releve/{at:05}.png"));
    let (t, b) = capture(&path).expect("capture");
    let d = |a: &[u8], c: &[u8]| {
        a.chunks(4)
            .zip(c.chunks(4))
            .filter(|(x, y)| x[..3] != y[..3])
            .count()
    };
    let mut near: Vec<(usize, i64, usize, usize)> = tours
        .iter()
        .map(|game| {
            scene.tour(0, touch_at(&keys, game.image));
            let (top, bottom) = scene.images();
            // `HADRON_SAVE=<image d'un tour>` : notre dessin de ce tour, en PNG (out/).
            if std::env::var("HADRON_SAVE").is_ok_and(|v| v == game.image.to_string()) {
                let mut px = top.clone();
                px.extend_from_slice(&bottom);
                image::RgbaImage::from_raw(256, 384, px)
                    .expect("image")
                    .save(repo_root().join(format!("out/nous_{}.png", game.image)))
                    .expect("écriture");
            }
            let (x, y) = (d(&top, &t), d(&bottom, &b));
            (x + y, game.image, x, y)
        })
        .collect();
    near.sort();
    eprintln!("capture {at} : {:?}", &near[..5]);
}

/// Les films joués dans la boucle du client comme un script les demande
/// (`start_story_movie(0xD + n)`), avec le stylet du relevé : chaque tour dessiné comme la scène
/// du film seule ; fini, la boucle reprend la carte.
#[test]
#[ignore = "juge de 12.6 F2 (quelques secondes)"]
fn story_films_play_in_the_loop() {
    use hadron_client::adventure_flow::{Step, StoryMovies};
    let Some(mut flow) = crate::day1_flow::new_game_flow() else {
        return;
    };
    let Some(rom) = rom() else { return };
    flow = flow.with_story_movies(StoryMovies::load(rom).expect("films"));
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let overlay = hadron_assets::load_movie_overlay(rom).expect("boutons");
    for (name, _) in FILMS {
        let (Some(keys), Some((_, movie, skippable, tours, _))) = (
            trace(format!("traces/teleport/{name}/play/play.keys")),
            read_at(&format!("traces/teleport/{name}/movie/movie.log")),
        ) else {
            eprintln!("{name} : relevé absent, ignoré");
            continue;
        };
        let keys = read_touch(&keys);
        let n = hadron_sim::movie::STORY_FILMS
            .iter()
            .position(|&f| f == movie)
            .expect("un film de l'histoire");
        let film = hadron_assets::load_film(rom, movie).expect("film");
        let mut alone = MovieScene::new(&film, &tables, skippable)
            .expect("film lisible")
            .with_overlay(&overlay);
        flow.step = flow.start_story_movie(0xD + n as i32);
        assert_eq!(
            flow.step,
            Step::Movie,
            "{name} : le film de l'état {:#X}",
            0xD + n
        );
        for (k, game) in tours.iter().enumerate() {
            let touch = touch_at(&keys, game.image);
            alone.tour(0, touch);
            flow.touching = touch.is_some();
            if let Some(at) = touch {
                flow.touch_at = at;
            }
            flow.tour(0, 4);
            assert!(flow.screens() == alone.images(), "{name}, tour {k}");
        }
        let mut extra = 0;
        while flow.step == Step::Movie && extra < 64 {
            flow.tour(0, 4);
            extra += 1;
        }
        assert_eq!(
            flow.step,
            Step::MapReturn,
            "{name} : la carte reprise après le film"
        );
        eprintln!("{name} : {} tours identiques dans la boucle", tours.len());
        flow.tour(0, 2);
        assert_eq!(flow.step, Step::Map, "{name} : la carte");
    }
}

/// Un film de l'histoire au large (13.6) : ses deux écrans restent ceux de la DS, la fenêtre les colle
/// sur toute sa hauteur (`film_here`) ; pas avec son interrupteur ou l'écran large éteint. Le film
/// d'ouverture, lui, garde son image élargie.
#[test]
fn a_story_film_stands_in_one_piece() {
    use hadron_client::adventure_flow::StoryMovies;
    use hadron_client::enhancements::WidePart;
    let Some(flow) = crate::demo_flow::flow() else {
        return;
    };
    let Some(rom) = rom() else { return };
    let mut flow = flow.with_story_movies(StoryMovies::load(rom).expect("films"));
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.logos = None;
    let film = |number| {
        let film = hadron_assets::load_film(rom, number).expect("film");
        let tables = hadron_assets::load_vx_tables(rom).expect("tables");
        MovieScene::new(&film, &tables, 1).expect("film lisible")
    };
    flow.movie = Some(Box::new(film(hadron_sim::movie::OPENING_FILM)));
    assert!(!flow.film_here(), "le film d'ouverture");
    for number in hadron_sim::movie::STORY_FILMS {
        flow.movie = Some(Box::new(film(number)));
        assert_eq!(flow.part(), Some(WidePart::Films));
        assert!(flow.film_here() && flow.garage_hud().is_none());
        assert_eq!(flow.screens_hd(false).0.0.len(), 256 * 192 * 4);
    }
    flow.enhancements.ds_screens = [WidePart::Films].into();
    assert!(!flow.film_here(), "son interrupteur éteint");
    flow.enhancements.ds_screens.clear();
    flow.enhancements.widescreen = false;
    assert!(!flow.film_here(), "l'écran large éteint");
}

/// Fabrique les sauvegardes d'essai des films (`out/essai-<nom>.sav`, jamais versionnées) : une
/// copie de la sauvegarde du développeur (`rom/cra-usa.sav`, intouchée) dont le bloc de partie est
/// celui de la photo de départ du relevé (le jour et les variables de la scène du film), la carte
/// rangée à la place de la photo : `--game --no-title --save out/essai-<nom>.sav` y reprend.
#[test]
#[ignore = "fabrique les sauvegardes d'essai des films pour le développeur"]
fn make_the_film_trial_saves() {
    use crate::assets_common::director::{dumped_film_save, resume_map};
    let Some(rom) = rom() else { return };
    // `notes_movies` : la liste *Movies* de Notes débloquée (les films rejoués à la demande).
    for (name, shots) in [
        ("movie7", "releve"),
        ("movie9", "releve"),
        ("movie18", "releve"),
        ("credits19", "releve"),
        ("tobe21_no", "releve"),
        ("notes_movies", "fight"),
        // Halburn, dans `neo_2f` (son dessin européen : `europe_halburn`).
        ("rival_president_no", "releve"),
    ] {
        let dir = format!("traces/teleport/{name}/{shots}");
        let Some(save) = dumped_film_save(&dir) else {
            eprintln!("{dir} absent : rien de fabriqué.");
            continue;
        };
        let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
        let (map, _) = resume_map(rom, &dir, &saved.player.0).expect("carte de la photo");
        let mut block = std::fs::read(repo_root().join(&dir).join("game.bin")).expect("partie");
        // Comme *Save* sur la carte : l'état du directeur à 0 ; une partie en cours.
        hadron_assets::store_map_state(&mut block, &map.field, 0);
        block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
        let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
        hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
            .expect("bloc de partie");
        let out = repo_root().join(format!("out/essai-{name}.sav"));
        std::fs::write(&out, &chip).expect("écriture");
        let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
        let game = read.game.expect("bloc de partie relu").to_bytes();
        if name == "notes_movies" {
            let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
            assert!(hadron_assets::notes_progress(rom, &read).itm27, "Movies");
        }
        eprintln!(
            "{} : fabriquée, carte rangée {:?}",
            out.display(),
            hadron_assets::stored_map(&game)
        );
    }
}
