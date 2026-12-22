//! *Customize* contre le jeu, tour par tour (EXP-067, Garage, G2 partie c) : les carnets de
//! `tools/bizhawk-lua/garage_film.lua` sur `garage_customize.keys` (sauvegarde du développeur,
//! puis tout débloqué) et `garage_customize_touch.keys` (le stylet).
//!
//! Chaque séance est rejouée par `hadron_sim::garage::Garage`, avec les pièces de la sauvegarde
//! (catalogues du programme, drapeaux des lignes `D` du carnet, déblocage compris) et l'état du
//! générateur de la première ligne `N`. Avant chaque tour : la scène (ligne `T`), la liste des
//! pièces quand elle est ouverte (`L`), la manette (`G`) ; pendant le tour : les sons (`S`, le
//! son 23 de la vitrine compris) et les tirages de *Random Select* (`X`) ; les luminosités dans
//! l'ordre (`B`) ; la séance finit au tour où le jeu sort.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::common::dumped_saved_game;
use crate::files::{rom, trace};
use crate::screen_sound::MusicLog;

const LOGS: [&str; 3] = [
    "traces/menus/garage/customize/garage.log",
    "traces/menus/garage/customize_unlock/garage.log",
    "traces/menus/garage/customize_touch/garage.log",
];

/// Un tour relevé.
#[derive(Default)]
pub struct GarageTour {
    pub image: i64,
    pub t: Vec<i64>,
    pub pad: Vec<u16>,
    pub touch: Vec<i64>,
    pub list: Vec<i64>,
    pub rand: u32,
    pub sounds: Vec<u8>,
    pub draws: Vec<u16>,
    /// L'établi de *Polish Robo* (ligne `U`, G5) : actif, mode, tache, drapeaux, chiffon,
    /// usure, les trois nombres, les 12 compteurs.
    pub polish: Vec<i64>,
    /// G6 : les zones de la scène qui ont changé à ce tour (ligne `DW` : la pose `pose`,
    /// l'équipement `eq`, la caméra `cam`, la maquette `model`, la fin du Robo `robo`, les os
    /// `j0` à `j19`), avec leurs octets.
    pub watch: Vec<(String, Vec<u8>)>,
}

/// Une séance : ses tours et les luminosités montrées (moteur A, à chaque image).
pub type Session = (Vec<GarageTour>, Vec<i32>);

/// Le carnet : le déblocage, les drapeaux de chaque genre, les séances.
#[derive(Default)]
pub struct Log {
    pub unlock: bool,
    pub flags: Vec<Vec<u8>>,
    pub sessions: Vec<Session>,
    /// L'image de création de chaque séance (ligne `V`).
    pub starts: Vec<i64>,
}

pub fn parse(text: &str) -> Log {
    let mut log = Log::default();
    let mut cur: Option<Session> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| -> i64 { f[i].parse().expect("nombre") };
        let hex = |v: &str| i64::from_str_radix(v, 16).expect("hexa");
        let tour = cur.as_mut().and_then(|s| s.0.last_mut());
        match (f[0], tour) {
            ("#", _) if f.get(1) == Some(&"départ") => log.unlock = f[4] == "1",
            ("D", _) => log
                .flags
                .push(f[2..].iter().map(|v| hex(v) as u8).collect()),
            ("V", _) => {
                log.starts.push(num(1));
                cur = Some((Vec::new(), Vec::new()));
            }
            ("T", _) => {
                let mut t = vec![hex(f[2]), hex(f[3])];
                t.extend((4..f.len()).map(num));
                cur.as_mut().expect("séance").0.push(GarageTour {
                    image: num(1),
                    t,
                    ..GarageTour::default()
                });
            }
            ("G", Some(t)) => {
                t.pad = f[1..]
                    .iter()
                    .map(|v| u16::from_str_radix(v, 16).expect("hexa"))
                    .collect();
            }
            ("P", Some(t)) => t.touch = (1..f.len()).map(num).collect(),
            ("L", Some(t)) => t.list = f[1..10].iter().map(|v| hex(v)).collect(),
            ("N", Some(t)) => t.rand = u32::from_str_radix(f[1], 16).expect("hexa"),
            ("S", Some(t)) => t.sounds.push(f[3].parse().expect("son")),
            ("X", Some(t)) => t.draws.push(f[2].parse().expect("tirage")),
            ("U", Some(t)) => {
                t.polish = (1..f.len())
                    .map(|i| if i == 4 { hex(f[i]) } else { num(i) })
                    .collect();
            }
            ("DW", Some(t)) => t.watch.push((
                f[2].to_owned(),
                (0..f[3].len())
                    .step_by(2)
                    .map(|k| u8::from_str_radix(&f[3][k..k + 2], 16).expect("hexa"))
                    .collect(),
            )),
            ("B", _) => {
                if let Some(s) = cur.as_mut() {
                    let v = i32::from(f[2].parse::<u16>().expect("registre"));
                    s.1.push(if v & 0x8000 != 0 {
                        -(v & 0x1F)
                    } else {
                        v & 0x1F
                    });
                }
            }
            ("E", _) => log.sessions.push(cur.take().expect("séance")),
            _ => {}
        }
    }
    log
}

/// Les pièces du Garage du carnet `log` : celles de la sauvegarde, ses drapeaux égaux à ceux
/// du carnet, puis le déblocage du film.
pub fn log_parts(
    rom: &hadron_rom::Rom,
    game: &hadron_formats::GameBlock,
    loadout: &hadron_assets::Loadout,
    log: &Log,
    log_path: &str,
) -> hadron_sim::garage::Parts {
    let mut parts = hadron_assets::garage_parts(rom, game, loadout).expect("pièces du Garage");
    for (slot, flags) in log.flags.iter().take(5).enumerate() {
        for (line, &f) in parts.catalogs[slot].lines.iter_mut().zip(flags) {
            assert!(
                line.flags == f || log_path.contains("special_jm"),
                "{log_path} : drapeaux de la sauvegarde"
            );
            line.flags = f;
            if log.unlock && f != 0 {
                line.flags = f | 0x0F;
            }
        }
    }
    parts
}

/// La scène dans l'ordre de la ligne `T` (sans l'image ni `FramesSinceLastTick`).
pub fn scene_line(g: &Garage) -> Vec<i64> {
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
pub fn changes(values: impl IntoIterator<Item = i32>) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for v in values {
        if out.last() != Some(&v) {
            out.push(v);
        }
    }
    out
}

#[test]
fn customize_follows_the_game() {
    let Some(rom) = rom() else { return };
    let Some(saved) = dumped_saved_game(rom) else {
        return;
    };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    for log_path in LOGS {
        let Some(text) = trace(log_path) else { return };
        let log = parse(&text);
        let parts = log_parts(rom, game, &saved.loadout, &log, log_path);
        let mut compared = 0;
        for (n, (tours, bright)) in log.sessions.iter().enumerate() {
            let mut music = MusicLog::new(log.starts[n]);
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut shown = vec![garage.fade.brightness()];
            for (k, tour) in tours.iter().enumerate() {
                let at = format!("{log_path}, séance {n}, tour {k} (image {})", tour.image);
                assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
                if garage.in_list {
                    assert_eq!(garage.list.words()[..], tour.list[..], "{at} : liste");
                }
                assert_eq!(garage.rand.state(), tour.rand, "{at} : générateur");
                let frames = tour.t[10] as u16;
                let before = if k == 0 {
                    frames
                } else {
                    tours[k - 1].t[10] as u16
                };
                pad.read(tour.pad[3], before);
                assert_eq!(
                    [pad.pressed, pad.released, pad.held],
                    tour.pad[1..4],
                    "{at} : touches"
                );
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
                assert_eq!(ours.draws, tour.draws, "{at} : tirages");
                assert_eq!(ours.done, k == tours.len() - 1, "{at} : sortie");
                music.add(
                    k,
                    tour.image,
                    tours.get(k + 1).map(|t| t.image),
                    &ours.music,
                );
                shown.push(garage.fade.brightness());
                compared += 1;
            }
            // Le relevé du son a rejoué le premier film (la sauvegarde du développeur).
            if log_path == LOGS[0] {
                music.check("garage_customize", &format!("{log_path}, séance {n}"));
            }
            let game = changes(bright.iter().copied());
            let ours = changes(shown);
            assert_eq!(
                game[..],
                ours[..game.len()],
                "{log_path}, séance {n} : luminosités"
            );
        }
        eprintln!(
            "{log_path} : {compared} tours identiques au jeu (scène, liste, manette, sons, tirages)"
        );
    }
}
