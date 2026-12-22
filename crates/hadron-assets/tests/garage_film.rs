//! Le menu du Garage contre le jeu, tour par tour (EXP-067, Garage, G1 partie c) : le carnet de
//! `tools/bizhawk-lua/garage_film.lua` (`traces/menus/garage/menu/garage.log` et
//! `menu_unlock/`, touches de `garage_menu.keys`, depuis `explo-map.State`).
//!
//! Chaque séance (de l'entrée `V` à la sortie `E`) est rejouée par `hadron_sim::garage::Garage`
//! avec les touches tenues que le jeu a lues (lignes `G`), le stylet (`P`) et les images
//! écoulées (`FramesSinceLastTick`, fin de ligne `T`). Avant chaque tour, la scène doit être
//! celle de la ligne `T` ; la manette lue, celle de `G` (compteurs de répétition compris) ; les
//! sons du tour, ceux des lignes `S` qui le suivent ; les luminosités, dans l'ordre, celles des
//! registres (`B`) ; la séance finit au tour où le jeu sort.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::trace;
use crate::screen_sound::MusicLog;

const LOGS: [&str; 2] = [
    "traces/menus/garage/menu/garage.log",
    "traces/menus/garage/menu_unlock/garage.log",
];

/// Un tour relevé.
#[derive(Default)]
pub(crate) struct GarageTour {
    pub(crate) image: i64,
    pub(crate) t: Vec<i64>,
    pub(crate) pad: Vec<u16>,
    pub(crate) touch: Vec<i64>,
    pub(crate) sounds: Vec<u8>,
}

/// Une séance : ses tours et les luminosités montrées (registre du moteur A, à chaque image).
#[derive(Default)]
pub(crate) struct Session {
    /// L'image de la création du Garage (ligne `V`).
    pub(crate) start: i64,
    pub(crate) tours: Vec<GarageTour>,
    pub(crate) brightness: Vec<i32>,
}

pub(crate) fn sessions(text: &str) -> Vec<Session> {
    let mut out = Vec::new();
    let mut cur: Option<Session> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| -> i64 { f[i].parse().expect("nombre") };
        match f[0] {
            "V" => {
                cur = Some(Session {
                    start: num(1),
                    ..Session::default()
                })
            }
            "T" => {
                let s = cur.as_mut().expect("séance");
                // Drapeaux et code de sortie en hexadécimal.
                let mut t = vec![
                    i64::from_str_radix(f[2], 16).expect("hexa"),
                    i64::from_str_radix(f[3], 16).expect("hexa"),
                ];
                t.extend((4..f.len()).map(num));
                s.tours.push(GarageTour {
                    image: num(1),
                    t,
                    ..GarageTour::default()
                });
            }
            "G" => {
                let tour = cur.as_mut().and_then(|s| s.tours.last_mut()).expect("tour");
                tour.pad = f[1..]
                    .iter()
                    .map(|v| u16::from_str_radix(v, 16).expect("hexa"))
                    .collect();
            }
            "P" => {
                let tour = cur.as_mut().and_then(|s| s.tours.last_mut()).expect("tour");
                tour.touch = (1..f.len()).map(num).collect();
            }
            "S" => {
                if let Some(tour) = cur.as_mut().and_then(|s| s.tours.last_mut()) {
                    tour.sounds.push(f[3].parse().expect("son"));
                }
            }
            "B" => {
                if let Some(s) = cur.as_mut() {
                    // MASTER_BRIGHT : bit 15 assombrit, 5 bits de niveau.
                    let v = i32::from(f[2].parse::<u16>().expect("registre"));
                    s.brightness.push(if v & 0x8000 != 0 {
                        -(v & 0x1F)
                    } else {
                        v & 0x1F
                    });
                }
            }
            "E" => out.push(cur.take().expect("séance")),
            _ => {}
        }
    }
    out
}

/// La scène dans l'ordre de la ligne `T` (sans l'image ni `FramesSinceLastTick`).
pub(crate) fn scene_line(g: &Garage) -> Vec<i64> {
    vec![
        i64::from(g.flags),
        i64::from(g.exit_code),
        i64::from(g.ready),
        i64::from(g.busy),
        i64::from(g.state),
        i64::from(g.submenu),
        i64::from(g.column),
        i64::from(g.entry),
        i64::from(g.prev_column),
        g.columns.len() as i64,
    ]
}

/// Les valeurs successives, sans les répétitions.
fn changes(values: impl IntoIterator<Item = i32>) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for v in values {
        if out.last() != Some(&v) {
            out.push(v);
        }
    }
    out
}

#[test]
fn the_garage_menu_follows_the_game() {
    for log in LOGS {
        let Some(text) = trace(log) else { return };
        let sessions = sessions(&text);
        assert_eq!(sessions.len(), 2, "{log} : deux séances (Exit, puis B)");
        let mut compared = 0;
        for (n, s) in sessions.iter().enumerate() {
            // La carte s'est éteinte au noir avant le Garage.
            let mut garage = Garage::from_map(-16, [0; 5]);
            let mut pad = Pad::default();
            let mut shown = vec![garage.fade.brightness()];
            let mut music = MusicLog::new(s.start);
            for (k, tour) in s.tours.iter().enumerate() {
                let at = format!("{log}, séance {n}, tour {k} (image {})", tour.image);
                assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
                // La manette ajoute aux compteurs les images du tour d'avant (lues comme dans le
                // juge de System) ; l'horloge des glissements, celles de ce tour.
                let frames = tour.t[10] as u16;
                let before = if k == 0 {
                    frames
                } else {
                    s.tours[k - 1].t[10] as u16
                };
                pad.read(tour.pad[3], before);
                assert_eq!(
                    [pad.pressed, pad.released, pad.held],
                    tour.pad[1..4],
                    "{at} : touches"
                );
                // Les compteurs avant les répétitions du tour (le jeu les relève en entrant).
                assert_eq!(pad.counters[..], tour.pad[4..16], "{at} : compteurs");
                let p = &tour.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                let ours = garage.tour(&mut pad, touch, i32::from(frames));
                assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
                music.add(
                    k,
                    tour.image,
                    s.tours.get(k + 1).map(|t| t.image),
                    &ours.music,
                );
                assert_eq!(
                    ours.request, None,
                    "{at} : aucune entrée lancée dans ce film"
                );
                assert_eq!(ours.done, k == s.tours.len() - 1, "{at} : sortie");
                shown.push(garage.fade.brightness());
                compared += 1;
            }
            // Les luminosités montrées : toutes celles calculées, sauf la dernière de la sortie
            // (le Garage est démonté avant qu'elle soit montrée).
            let game = changes(s.brightness.iter().copied());
            let ours = changes(shown);
            assert_eq!(
                game[..],
                ours[..game.len()],
                "{log}, séance {n} : luminosités"
            );
            assert_eq!(
                ours.len(),
                game.len() + 1,
                "{log}, séance {n} : une seule de plus"
            );
            // Le relevé du son a rejoué le film de la sauvegarde du développeur.
            if log == LOGS[0] {
                music.check("garage_menu", &format!("{log}, séance {n}"));
            }
        }
        eprintln!("{log} : {compared} tours identiques au jeu (scène, manette, sons, luminosité)");
    }
}
