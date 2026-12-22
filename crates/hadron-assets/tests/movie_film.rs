//! Le lecteur de films et les logos contre le jeu (EXP-068, partie g4), d'après le carnet de
//! `tools/bizhawk-lua/movie_film.lua` (`traces/movies/g1/movie.log`, depuis l'allumage, sans
//! aucune touche) :
//! - chaque film (lignes `M` à `Q`) : un tour par fin d'image du jeu (`F`) ; à chaque tour, ce
//!   qu'a rendu `MoviePlayerStep` (`T`, `t`), s'il a décodé (`D`), les sons (`C`), et les
//!   luminosités qu'il a écrites, visibles à l'image d'après (`B`) ; à la fin, ce qu'a rendu
//!   `MoviePlayerRun` ;
//! - les logos (`L` à `l`) : un tour par image ; la suite des luminosités, jusqu'au noir.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_sim::movie::{Logos, MovieCue, MoviePlayer};

use crate::files::trace;

/// `MASTER_BRIGHT` → notre niveau : vers le blanc positif, vers le noir négatif.
fn level(register: u32) -> i8 {
    let factor = (register & 31) as i8;
    match register >> 14 {
        1 => factor,
        2 => -factor,
        _ => 0,
    }
}

/// Le carnet, rangé par image.
struct Log {
    lines: Vec<Vec<String>>,
    /// Luminosités (haut, bas) à la fin de chaque image.
    bright: HashMap<i64, [i8; 2]>,
}

fn log() -> Option<Log> {
    let text = trace("traces/movies/g1/movie.log")?;
    let lines: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.split(';').map(str::to_string).collect())
        .collect();
    let bright = lines
        .iter()
        .filter(|f| f[0] == "B")
        .map(|f| {
            let n = |k: usize| f[k].parse::<u32>().unwrap();
            (f[1].parse().unwrap(), [level(n(2)), level(n(3))])
        })
        .collect();
    Some(Log { lines, bright })
}

/// Un tour d'un film, vu par le jeu.
#[derive(Debug, Default, PartialEq)]
struct GameTour {
    step: Option<i32>,
    advance: bool,
    cues: Vec<u8>,
    /// Les luminosités écrites par ce tour (visibles à l'image qui suit sa fin).
    bright: [i8; 2],
}

/// Les films du carnet : (n° de film, sautable, tours, rendu final).
fn films(log: &Log) -> Vec<(u32, u32, Vec<GameTour>, i32)> {
    let mut films = Vec::new();
    let mut current: Option<(u32, u32, Vec<GameTour>)> = None;
    let mut tour = GameTour::default();
    for f in &log.lines {
        let num = |k: usize| f[k].parse::<i64>().unwrap();
        match (f[0].as_str(), current.as_mut()) {
            ("M", _) => {
                current = Some((num(2) as u32, num(3) as u32, Vec::new()));
                tour = GameTour::default();
            }
            ("t", Some(_)) => tour.step = Some(num(2) as i32),
            ("D", Some(_)) if f[2] == "U" => tour.advance = true,
            ("C", Some(_)) => tour.cues.push(num(4) as u8),
            ("F", Some((_, _, tours))) => {
                tour.bright = log.bright[&(num(1) + 1)];
                tours.push(std::mem::take(&mut tour));
            }
            ("Q", Some(_)) => {
                let (movie, skippable, tours) = current.take().unwrap();
                films.push((movie, skippable, tours, num(2) as i32));
            }
            _ => {}
        }
    }
    films
}

#[test]
fn every_film_plays_like_the_game() {
    let Some(log) = log() else {
        return;
    };
    let films = films(&log);
    assert_eq!(films.len(), 6, "cinq ouvertures et le film n° 3");
    for (k, (movie, skippable, tours, result)) in films.into_iter().enumerate() {
        // Le nombre d'images du film du haut (MOV007 : 28, MOV002 : 212).
        let frames = if movie == 9 { 28 } else { 212 };
        let mut player = MoviePlayer::new(movie, skippable, frames);
        for (i, game) in tours.iter().enumerate() {
            let ours = player.tour(0, None);
            let ours = GameTour {
                step: ours.step,
                advance: ours.advance,
                cues: ours
                    .cues
                    .iter()
                    .filter_map(|c| match c {
                        MovieCue::Play(n) | MovieCue::PlayAll(n) => Some(*n),
                        MovieCue::Stop(_) => None,
                    })
                    .collect(),
                bright: player.brightness(),
            };
            assert_eq!(&ours, game, "passage {k} (film {movie}), tour {i}");
        }
        // Le dernier tour, commencé dans la même image que la dernière fin d'image : il ferme.
        assert_eq!(
            player.tour(0, None).done,
            Some(result),
            "passage {k} : la fin"
        );
    }
}

#[test]
fn the_logos_fade_like_the_game() {
    let Some(log) = log() else {
        return;
    };
    let frame = |kind: &str| {
        log.lines
            .iter()
            .find(|f| f[0] == kind)
            .map(|f| f[1].parse::<i64>().unwrap())
            .unwrap()
    };
    let (start, end) = (frame("L"), frame("l"));
    // Nos luminosités, tour par tour (un tour = une image).
    let mut logos = Logos::new();
    let mut ours = Vec::new();
    while !logos.tour() {
        ours.push(logos.brightness());
    }
    // Celles du jeu, image par image ; notre premier tour tombe sur la première image qui
    // quitte le blanc (avant : le chargement de l'archive, non imité).
    let first = (start..end)
        .find(|f| log.bright[f] != [16, 16])
        .expect("un premier cran");
    let theirs: Vec<[i8; 2]> = (first..=end).map(|f| log.bright[&f]).collect();
    // Le dernier tour (le niveau déjà au noir : la fin) ne se verrait qu'après le retour.
    assert_eq!(ours.len(), theirs.len() + 1, "nombre d'images des logos");
    if let Some(i) = (0..theirs.len()).find(|&i| ours[i] != theirs[i]) {
        panic!(
            "image {} : nous {:?}, jeu {:?}",
            first + i as i64,
            ours[i],
            theirs[i]
        );
    }
}
