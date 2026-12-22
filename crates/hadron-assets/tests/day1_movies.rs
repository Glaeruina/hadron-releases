//! 12.4, jour 1, partie c3 (EXP-073) : les deux films du jour 1 contre le jeu, tour par tour.
//!
//! Le carnet de `tools/bizhawk-lua/movie_film.lua` (mode léger, `HADRON_MOVIE_LIGHT=1`), joué
//! depuis un état du relevé du jour 1 avec le film des touches (`traces/story/day1.keys`) :
//! `traces/story/day1/movies/f2/` (le film n° 4, état 0xF) et `f0/` (le film n° 1, le
//! déploiement du Robo, état 0xD, à boutons tactiles). À chaque tour (`T` à l'entrée de
//! `MoviePlayerStep`, `t` à son retour) : le n° d'image et l'avance (`+0x1C`, `+0x18`), ce qu'a
//! rendu le pas, les sons (`C`) ; à la fin, ce qu'a rendu `MoviePlayerRun` (`Q`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::VxFilm;
use hadron_sim::movie::{MovieCue, MoviePlayer};

use crate::common::movie_log::{GameTour, read, read_at, read_touch, touch_at};
use crate::files::{rom, trace};

/// Rejoue un film du jour 1 : les tours identiques, ou le premier écart.
fn replay(dir: &str, offset: i64) -> Option<Result<usize, String>> {
    let keys = read_touch(&trace("traces/story/day1.keys")?);
    let (start, movie, skippable, tours, result) = read(dir)?;
    replay_tours(&keys, start + offset, (movie, skippable, &tours, result))
}

/// Rejoue un film d'une scène téléportée (12.6) : le carnet de `teleport_movie.sh`, le stylet
/// des touches du pilote (images comptées comme celles du carnet).
fn replay_teleported(name: &str, offset: i64) -> Option<Result<usize, String>> {
    let keys = read_touch(&trace(format!("traces/teleport/{name}/play/play.keys"))?);
    let (_, movie, skippable, tours, result) =
        read_at(&format!("traces/teleport/{name}/movie/movie.log"))?;
    // Un carnet sans film (relevé en cours, ou qui n'a pas atteint le film) : absent.
    if movie == 0 {
        return None;
    }
    replay_tours(&keys, offset, (movie, skippable, &tours, result))
}

/// Les tours du jeu `tours` du film `movie` rejoués par notre lecteur, le stylet lu à l'image
/// du tour + `shift`.
fn replay_tours(
    keys: &std::collections::BTreeMap<i64, Option<(i32, i32)>>,
    shift: i64,
    (movie, skippable, tours, result): (u32, u32, &[GameTour], i32),
) -> Option<Result<usize, String>> {
    let rom = rom()?;
    let files = hadron_assets::load_film(rom, movie).expect("film");
    let frames = VxFilm::parse(&files.top).expect("VX").frames().len() as u32;
    let mut player = MoviePlayer::new(movie, skippable, frames);
    for (k, game) in tours.iter().enumerate() {
        // Le stylet relevé au début du tour (le relevé de la fin du tour d'avant).
        let touch = touch_at(keys, game.image + shift);
        if (player.frame_index(), player.advancing()) != (game.frame_index, game.advancing) {
            return Some(Err(format!(
                "tour {k} (image {}) : entrée nous ({}, {}), jeu ({}, {})",
                game.image,
                player.frame_index(),
                player.advancing(),
                game.frame_index,
                game.advancing
            )));
        }
        let ours = player.tour(0, touch);
        let cues: Vec<u8> = ours
            .cues
            .iter()
            .filter_map(|c| match c {
                MovieCue::Play(n) | MovieCue::PlayAll(n) => Some(*n),
                MovieCue::Stop(_) => None,
            })
            .collect();
        if ours.step != Some(game.step) || cues != game.cues {
            return Some(Err(format!(
                "tour {k} (image {}) : rendu nous {:?} jeu {}, sons nous {cues:?} jeu {:?}",
                game.image, ours.step, game.step, game.cues
            )));
        }
    }
    // Le fondu de sortie, jusqu'à la fermeture.
    let mut done = None;
    for _ in 0..64 {
        done = player.tour(0, None).done;
        if done.is_some() {
            break;
        }
    }
    if done != Some(result) {
        return Some(Err(format!("la fin : nous {done:?}, jeu {result}")));
    }
    Some(Ok(tours.len()))
}

#[test]
fn day_one_movies_play_like_the_game() {
    for dir in ["f2", "f0"] {
        let Some(r) = replay(dir, 0) else {
            eprintln!("relevés des films du jour 1 absents : test ignoré.");
            return;
        };
        match r {
            Ok(n) => eprintln!("{dir} : {n} tours identiques"),
            Err(e) => panic!("{dir} : {e}"),
        }
    }
}

/// Témoin : le stylet lu 6 images plus tard, les gestes du déploiement tombent mal.
#[test]
fn a_late_stylus_breaks_the_robo_deployment() {
    let Some(r) = replay("f0", 6) else {
        return;
    };
    assert!(
        r.is_err(),
        "témoin : le déploiement passe avec un stylet décalé"
    );
}

/// Les films de l'histoire relevés par téléportation (12.6, F) : `ship_deck15` (n° 5, `MOV004`),
/// `movie7` (n° 3, `MOV002`, à boutons), `movie9` (n° 6, `MOV005`), `movie18` (n° 7, `MOV006`).
const TELEPORTED: [&str; 4] = ["ship_deck15", "movie7", "movie9", "movie18"];

#[test]
fn story_movies_play_like_the_game() {
    for name in TELEPORTED {
        match replay_teleported(name, 0) {
            None => eprintln!("{name} : relevé absent, ignoré"),
            Some(Ok(n)) => eprintln!("{name} : {n} tours identiques"),
            Some(Err(e)) => panic!("{name} : {e}"),
        }
    }
}
