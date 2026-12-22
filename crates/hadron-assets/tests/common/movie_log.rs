//! Le carnet des films du jour 1 (`tools/bizhawk-lua/movie_film.lua`, mode léger) et le
//! stylet du film des touches (12.4, EXP-073 c3), lus par le juge de la logique des films
//! (`day1_movies`) et par celui de leur dessin (tests du client).

use std::collections::BTreeMap;

use crate::files::trace;

/// Le stylet du film des touches (`image;touches`, à partir de cette image) : `Touch@x@y` posé
/// en (x, y) ; `Touch` au centre de l'écran du bas.
pub fn read_touch(text: &str) -> BTreeMap<i64, Option<(i32, i32)>> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (image, keys) = l.split_once(';')?;
            let touch = keys.split(',').find_map(|k| {
                if k == "Touch" {
                    return Some((128, 96));
                }
                let mut p = k.strip_prefix("Touch@")?.split('@');
                Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
            });
            Some((image.parse().ok()?, touch))
        })
        .collect()
}

pub fn touch_at(map: &BTreeMap<i64, Option<(i32, i32)>>, image: i64) -> Option<(i32, i32)> {
    map.range(..=image).next_back().and_then(|(_, &t)| t)
}

/// Un tour du jeu : à l'entrée, le n° d'image et l'avance ; le rendu ; les sons.
#[derive(Debug, Default, PartialEq)]
pub struct GameTour {
    pub image: i64,
    pub frame_index: u32,
    pub advancing: bool,
    pub step: i32,
    pub cues: Vec<u8>,
}

/// Le carnet d'un film : le départ (image du film entier au tour 0 du carnet), le n° de film,
/// sautable, les tours, le rendu final.
pub fn read(dir: &str) -> Option<(i64, u32, u32, Vec<GameTour>, i32)> {
    read_at(&format!("traces/story/day1/movies/{dir}/out/movie.log"))
}

/// [`read`] d'un carnet à un autre chemin (12.6 : `traces/teleport/<nom>/movie/movie.log`).
pub fn read_at(path: &str) -> Option<(i64, u32, u32, Vec<GameTour>, i32)> {
    let text = trace(path)?;
    let (mut start, mut movie, mut skippable, mut result) = (0, 0, 0, 0);
    let mut tours: Vec<GameTour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |k: usize| f[k].parse::<i64>().expect("nombre");
        match f[0] {
            "#" => start = num(2),
            "M" => {
                movie = num(2) as u32;
                skippable = num(3) as u32;
            }
            "T" => {
                let word = |k: usize| u32::from_str_radix(f[2 + k], 16).expect("mot");
                tours.push(GameTour {
                    image: num(1),
                    frame_index: word(7),
                    advancing: word(6) != 0,
                    ..GameTour::default()
                });
            }
            "t" => tours.last_mut().expect("tour").step = num(2) as i32,
            "C" => {
                if let Some(t) = tours.last_mut() {
                    t.cues.push(num(4) as u8);
                }
            }
            "Q" => result = num(2) as i32,
            _ => {}
        }
    }
    Some((start, movie, skippable, tours, result))
}
