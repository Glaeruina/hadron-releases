//! Le rejeu des séances de l'écran-titre (EXP-068, partie d), commun aux juges de l'écran du
//! bas : la scène (`TitleScene`, avec `hadron_sim::title`) rejouée tour par tour depuis les
//! carnets complets (`traces/menus/title_tours/`, `title_new_tours/` : manette, stylet, images
//! écoulées, tics), et ce qu'elle laisse aux images demandées.

use hadron_client::title_scene::{BottomMemory, TitleScene};
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::title::{Start, TitleScreen, Touch};

use crate::files::repo_root;
use crate::title_top::TITLE_FILMS;

/// Un tour du carnet.
pub struct Tour {
    pub image: i64,
    /// L'image de la fin d'image qui suit le tour (ligne `R`) : là où son dessin part.
    pub frame_end: i64,
    /// La ligne `T` après l'image (colonnes 2 et suivantes ; le tic en colonne 10 à part).
    pub t: Vec<i64>,
    pub tick: u64,
    pub white: bool,
    pub pad: Vec<u16>,
    pub ticks: [Option<u64>; 2],
}

/// Une séance : son mode d'entrée et ses tours.
pub struct Session {
    pub mode: i32,
    pub tours: Vec<Tour>,
    /// La fin d'image d'avant le premier tour.
    pub start_end: i64,
}

pub fn sessions(text: &str) -> Vec<Session> {
    let mut out: Vec<Session> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| f[i].parse::<i64>().expect("nombre");
        match f[0] {
            "V" => out.push(Session {
                mode: f[3].parse().expect("mode"),
                tours: Vec::new(),
                start_end: i64::MIN,
            }),
            "R" => {
                let Some(session) = out.last_mut() else {
                    continue;
                };
                match session.tours.last_mut() {
                    Some(tour) if tour.frame_end == i64::MAX => tour.frame_end = num(1),
                    None => session.start_end = num(1),
                    _ => {}
                }
            }
            "T" => {
                let tour = Tour {
                    image: num(1),
                    frame_end: i64::MAX,
                    t: (2..f.len())
                        .map(|i| if i == 10 { 0 } else { num(i) })
                        .collect(),
                    tick: u64::from_str_radix(f[10], 16).expect("tic"),
                    white: false,
                    pad: Vec::new(),
                    ticks: [None; 2],
                };
                out.last_mut().expect("séance").tours.push(tour);
            }
            _ => {
                let Some(tour) = out.last_mut().and_then(|s| s.tours.last_mut()) else {
                    continue;
                };
                match f[0] {
                    // Le premier `F` est le fondu du haut : son sens « blanc » (colonne 4).
                    "F" if tour.pad.is_empty() => tour.white |= num(4) != 0,
                    "G" => {
                        tour.pad = f[1..]
                            .iter()
                            .map(|w| u16::from_str_radix(w, 16).expect("manette"))
                            .collect();
                    }
                    "K" => {
                        tour.ticks[num(2) as usize] =
                            Some(u64::from_str_radix(f[3], 16).expect("tic"));
                    }
                    _ => {}
                }
            }
        }
    }
    // Le dernier tour d'une séance n'a pas de fin d'image après lui (la boucle s'arrête) : la
    // sienne serait à l'image suivante, comme celle des tours ordinaires.
    for tour in out.iter_mut().flat_map(|s| s.tours.iter_mut()) {
        if tour.frame_end == i64::MAX {
            tour.frame_end = tour.image + 1;
        }
    }
    out
}

/// Les images de l'écran-titre, chargées une fois.
pub struct Art {
    pub top: hadron_assets::TitleTopArt,
    pub bottom: hadron_assets::TitleBottomArt,
    pub obj: hadron_assets::TitleObjArt,
    pub texts: hadron_assets::TitleTexts,
}

impl Art {
    pub fn load(rom: &Rom) -> Self {
        Self {
            top: hadron_assets::load_title_top(rom).expect("fond du haut"),
            bottom: hadron_assets::load_title_bottom(rom).expect("fonds du bas"),
            obj: hadron_assets::load_title_obj(rom).expect("sprites du bas"),
            texts: hadron_assets::load_title_texts(rom).expect("textes"),
        }
    }
}

/// Rejoue une séance ; `seen(scène, fin d'image du tour fait, fin d'image du tour suivant)` à
/// l'entrée (la fin d'image d'avant le premier tour) puis après chaque tour (la suivante :
/// `None` après le dernier).
pub fn replay(art: &Art, session: &Session, mut seen: impl FnMut(&TitleScene, i64, Option<i64>)) {
    let tours = &session.tours;
    let first = &tours[0];
    let screen = TitleScreen::new(Start {
        mode: session.mode,
        record: [0, 0, 3],
        has_save: first.t[5] != 0,
        bright: [first.t[9] as i8, first.t[10] as i8],
        white: first.white,
        ticks: first.tick,
    });
    let mut scene = TitleScene::new(screen, &art.top, &art.bottom, &art.obj, &art.texts);
    let mut pad = Pad {
        pen: None,
        pressed: first.pad[1],
        released: first.pad[2],
        held: first.pad[3],
        counters: std::array::from_fn(|k| first.pad[4 + k]),
    };
    // La scène d'entrée, avant tout tour.
    seen(&scene, session.start_end, Some(first.frame_end));
    for (k, tour) in tours.iter().enumerate() {
        let touch = Touch {
            x: tour.t[20] as i32,
            y: tour.t[21] as i32,
            down: tour.t[22] == 1,
            was_down: tour.t[23] == 1,
        };
        let now = tour.ticks[1].or(tour.ticks[0]).unwrap_or(0);
        scene.tour(
            &mut pad,
            touch,
            tour.t[13] as i32,
            [tour.ticks[0].unwrap_or(now), now],
        );
        let next = tours.get(k + 1);
        seen(&scene, tour.frame_end, next.map(|t| t.frame_end));
        if let Some(next) = next {
            pad.read(next.pad[3], next.t[13] as u16);
        }
    }
}

/// La mémoire du bas aux états relevés de chaque film photographié : celle du dernier tour dont
/// la fin d'image est passée au plus tard à l'image du relevé − 1 (ses copies mises en file
/// sont parties).
pub fn bottom_at_states(rom: &Rom) -> Vec<(std::path::PathBuf, BottomMemory)> {
    let art = Art::load(rom);
    let mut out = Vec::new();
    for (photos, tours) in TITLE_FILMS {
        let Ok(text) = std::fs::read_to_string(repo_root().join(tours).join("title.log")) else {
            eprintln!("{tours} absent : film ignoré.");
            continue;
        };
        let mut targets: Vec<(i64, std::path::PathBuf)> = crate::assets_common::title_states()
            .into_iter()
            .filter(|p| p.parent().is_some_and(|d| d.ends_with(photos)))
            .map(|p| {
                let n: i64 = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("title_"))
                    .and_then(|s| s.parse().ok())
                    .expect("n°");
                (n - crate::assets_common::TITLE_BASE, p)
            })
            .collect();
        targets.sort();
        for session in sessions(&text) {
            let (first, last) = (
                session.tours[0].image,
                session.tours.last().expect("un tour").frame_end,
            );
            let mine: Vec<&(i64, std::path::PathBuf)> = targets
                .iter()
                .filter(|(f, _)| *f >= first && *f <= last + 2)
                .collect();
            replay(&art, &session, |scene, end, next| {
                for (frame, path) in mine.iter().map(|t| (&t.0, &t.1)) {
                    let shown = frame - 1;
                    if end <= shown && next.is_none_or(|n| n > shown) {
                        out.push((path.clone(), scene.bottom.clone()));
                    }
                }
            });
        }
    }
    out
}
