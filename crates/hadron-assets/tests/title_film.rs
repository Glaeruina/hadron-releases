//! L'écran-titre contre le jeu, tour par tour (EXP-068, partie c) : les carnets de
//! `tools/bizhawk-lua/title_film.lua` (`traces/menus/title_tours/title.log`, touches de
//! `title.keys`, avec une partie ; `traces/menus/title_new_tours/title.log`, `title_new.keys`,
//! sans partie ; `title_touch` et `title_new_touch`, les répétitions et le stylet), depuis
//! l'allumage.
//!
//! Chaque séance de l'écran (ligne `V` à ligne `E`, ou la fin du relevé) est rejouée par
//! `hadron_sim::title::TitleScreen` avec la manette que le jeu a lue (`G`), le stylet et les
//! images écoulées (`T`) et les tics lus par l'attente (`K`) : après chaque tour, la scène
//! (`T`), les deux fondus du bloc « appuie » (`F`), la manette entière (compteurs de répétition
//! compris) et les sons (`S`, `C`) doivent être ceux du jeu, et la séance doit finir au tour où
//! le jeu sort.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::fade::ScreenFade;
use hadron_sim::title::{Start, TitleScreen, Touch};

use crate::files::trace;

/// Un tour du carnet.
#[derive(Default)]
struct Tour {
    image: i64,
    /// La ligne `T` après l'image : les colonnes 2 à 25 (le tic en colonne 10, en hexa).
    t: Vec<i64>,
    tick: u64,
    fades: Vec<Vec<i64>>,
    pad: Vec<u16>,
    sounds: Vec<u8>,
    cue: Option<(u8, u8, u8)>,
    /// Les tics lus par l'attente : remise à zéro, comparaison.
    ticks: [Option<u64>; 2],
}

/// Une séance : le mode d'entrée (ligne `V`), ses tours, et si elle a fini (ligne `E`).
struct Session {
    mode: i32,
    tours: Vec<Tour>,
    ended: bool,
}

fn sessions(text: &str) -> Vec<Session> {
    let mut out: Vec<Session> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| f[i].parse::<i64>().expect("nombre");
        match f[0] {
            "V" => out.push(Session {
                mode: f[3].parse().expect("mode"),
                tours: Vec::new(),
                ended: false,
            }),
            "E" => out.last_mut().expect("séance").ended = true,
            "T" => {
                let t = (2..f.len())
                    .map(|i| if i == 10 { 0 } else { num(i) })
                    .collect();
                let tour = Tour {
                    image: num(1),
                    t,
                    tick: u64::from_str_radix(f[10], 16).expect("tic"),
                    ..Tour::default()
                };
                out.last_mut().expect("séance").tours.push(tour);
            }
            _ => {
                let Some(tour) = out.last_mut().and_then(|s| s.tours.last_mut()) else {
                    continue;
                };
                match f[0] {
                    "F" => tour.fades.push((1..8).map(num).collect()),
                    "G" => {
                        tour.pad = f[1..]
                            .iter()
                            .map(|w| u16::from_str_radix(w, 16).expect("manette"))
                            .collect();
                    }
                    "S" => tour.sounds.push(num(3) as u8),
                    "C" => tour.cue = Some((num(2) as u8, num(3) as u8, num(4) as u8)),
                    "K" => {
                        tour.ticks[num(2) as usize] =
                            Some(u64::from_str_radix(f[3], 16).expect("tic"));
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// La scène dans l'ordre de la ligne `T` (colonnes 2 à 21, le tic à part).
fn screen_line(s: &TitleScreen) -> Vec<i64> {
    let b = |x: bool| i64::from(x);
    vec![
        i64::from(s.choice),
        i64::from(s.sub_choice),
        i64::from(s.last_choice),
        s.state as i64,
        0,
        b(s.has_save),
        b(s.exiting),
        b(s.timed_out),
        0,
        i64::from(s.bright[0]),
        i64::from(s.bright[1]),
        b(s.input_enabled),
        i64::from(s.busy),
        0,
        b(s.back_requested),
        b(s.delayed.active),
        i64::from(s.delayed.wait),
        i64::from(s.press.counter),
        b(s.press.blend),
        b(s.press.flash),
    ]
}

/// La ligne `T` du jeu, sans les colonnes que la scène ne porte pas (tic, images écoulées).
fn game_line(t: &[i64]) -> Vec<i64> {
    let mut v = t[..20].to_vec();
    v[8] = 0;
    v[13] = 0;
    v
}

fn fade_line(f: &ScreenFade) -> Vec<i64> {
    [
        i64::from(f.screen),
        i64::from(f.active),
        i64::from(f.out),
        i64::from(f.white),
        i64::from(f.step),
        i64::from(f.level),
        i64::from(f.delay),
    ]
    .to_vec()
}

fn pad_of(g: &[u16]) -> Pad {
    Pad {
        pen: None,
        pressed: g[1],
        released: g[2],
        held: g[3],
        counters: std::array::from_fn(|k| g[4 + k]),
    }
}

fn pad_line(p: &Pad) -> Vec<u16> {
    let mut v = vec![p.pressed, p.released, p.held];
    v.extend(p.counters);
    v
}

/// Rejoue toutes les séances d'un carnet ; rend le nombre de tours comparés.
fn replay(path: &str, expect_sessions: usize) -> Option<usize> {
    let text = trace(path)?;
    let sessions = sessions(&text);
    assert_eq!(sessions.len(), expect_sessions, "{path} : séances");
    let mut compared = 0;
    // La fiche de sortie (`0x027E3A18`) passe d'une séance à la suivante : les choix rangés à
    // la validation sont repris quand le titre se rouvre sur le menu ou le sous-menu.
    let mut record = [0, 0, 3];
    for (n, session) in sessions.iter().enumerate() {
        let tours = &session.tours;
        let first = &tours[0];
        let mut screen = TitleScreen::new(Start {
            mode: session.mode,
            record,
            has_save: first.t[5] != 0,
            bright: [first.t[9] as i8, first.t[10] as i8],
            white: first.fades[0][3] != 0,
            ticks: first.tick,
        });
        let at0 = format!("{path}, séance {n}, départ (image {})", first.image);
        assert_eq!(screen_line(&screen), game_line(&first.t), "{at0} : scène");
        assert_eq!(screen.last_input_tick, first.tick, "{at0} : tic");
        for s in 0..2 {
            assert_eq!(
                fade_line(&screen.press.fades[s]),
                first.fades[s],
                "{at0} : fondu {s}"
            );
        }
        let mut pad = pad_of(&first.pad);
        for k in 0..tours.len() {
            let tour = &tours[k];
            let touch = Touch {
                x: tour.t[20] as i32,
                y: tour.t[21] as i32,
                down: tour.t[22] == 1,
                was_down: tour.t[23] == 1,
            };
            let frames = tour.t[13] as i32;
            let now = tour.ticks[1].or(tour.ticks[0]).unwrap_or(0);
            let ticks = [tour.ticks[0].unwrap_or(now), now];
            let ours = screen.tour(&mut pad, touch, frames, ticks);
            let at = format!("{path}, séance {n}, tour {k} (image {})", tour.image);
            assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
            assert_eq!(ours.cue, tour.cue, "{at} : son de l'appui");
            let last = k + 1 == tours.len();
            assert_eq!(ours.done, last && session.ended, "{at} : fin");
            if last {
                break;
            }
            // Après le tour : la ligne du tour suivant, prise à son entrée.
            let next = &tours[k + 1];
            assert_eq!(screen_line(&screen), game_line(&next.t), "{at} : scène");
            assert_eq!(
                screen.last_input_tick, next.tick,
                "{at} : tic de la dernière touche"
            );
            for s in 0..2 {
                assert_eq!(
                    fade_line(&screen.press.fades[s]),
                    next.fades[s],
                    "{at} : fondu {s}"
                );
            }
            // La manette lue à la fin du tour : les touches tenues que le jeu a lues.
            pad.read(next.pad[3], next.t[13] as u16);
            assert_eq!(pad_line(&pad), next.pad[1..], "{at} : manette");
            compared += 1;
        }
        record = screen.record;
    }
    Some(compared)
}

#[test]
fn the_title_screen_follows_the_game() {
    let mut total = 0;
    for (path, count) in [
        ("traces/menus/title_tours/title.log", 3),
        ("traces/menus/title_new_tours/title.log", 1),
        // Partie c : répétition, stylet sur les cases et les boutons (`title_touch.keys`,
        // `title_new_touch.keys`).
        ("traces/menus/title_touch/title.log", 1),
        ("traces/menus/title_new_touch/title.log", 1),
        // Partie e1 : les passages (Battle Data, System, l'aventure), le titre rouvert en
        // modes 2 et 3 (`title_passages.keys`).
        ("traces/menus/title_passages/title.log", 4),
    ] {
        if let Some(n) = replay(path, count) {
            eprintln!("{path} : {n} tours identiques au jeu");
            total += n;
        }
    }
    eprintln!("{total} tours de l'écran-titre identiques au jeu");
}
