//! *Polish Robo* contre le jeu, tour par tour (EXP-067, Garage, G5 partie c) : les carnets de
//! `tools/bizhawk-lua/garage_film.lua` sur `garage_polish.keys` (la sauvegarde du développeur),
//! `garage_polish_cloths.keys` (un *Super* usé à 340 et deux *Dirty*, `HADRON_CLOTHS=1`) et
//! `garage_polish_list.keys` (l'établi ouvert depuis les listes de *Customize*).
//!
//! Chaque séance est rejouée par `hadron_sim::garage::Garage`. Avant chaque tour : la scène
//! (`T`), le générateur (`N`), la manette (`G`), et l'établi (`U` : mode, tache, drapeaux,
//! chiffon, usure, nombres des chiffons, les 12 compteurs) ; pendant le tour : les sons (`S`),
//! les tirages (`X`). Le rayon (quelle tache est sous le stylet) a besoin des modèles posés : il
//! est jugé côté client ; ici, le chercheur rend la tache où le film est allé.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::polish::{NONE, Picker};
use hadron_sim::garage::{Garage, Touch};

use crate::common::dumped_saved_game;
use crate::files::{rom, trace};
use crate::garage_customize::{GarageTour, changes, log_parts, parse, scene_line};
use crate::screen_sound::MusicLog;

/// Les carnets, et s'ils ont reçu les chiffons (`HADRON_CLOTHS=1`).
const LOGS: [(&str, bool); 3] = [
    ("traces/menus/garage/polish/garage.log", false),
    ("traces/menus/garage/polish_cloths/garage.log", true),
    ("traces/menus/garage/polish_list/garage.log", false),
];

/// Le chercheur du film : la tache du gros plan du tour suivant, si le film y est allé.
struct FilmPicker(Option<u16>);

impl Picker for FilmPicker {
    fn pick(&mut self, _: &hadron_sim::garage::polish::Polish, _: i32, _: i32) -> Option<u16> {
        self.0
    }
}

/// L'établi dans l'ordre de la ligne `U` (sans « actif ») : mode, tache, drapeaux, chiffon,
/// usure, nombres des chiffons, les 12 compteurs.
fn polish_line(g: &Garage) -> Option<Vec<i64>> {
    let p = g.polish.as_ref()?;
    let mut v = vec![
        i64::from(p.view_mode),
        i64::from(p.spot),
        i64::from(p.flags),
        p.cloth as i64,
        i64::from(p.wear),
    ];
    v.extend(p.counts.iter().map(|&c| i64::from(c)));
    v.extend(p.segments.values.iter().map(|&c| i64::from(c)));
    Some(v)
}

/// La ligne `U` du film, comparable à [`polish_line`] (les drapeaux réduits à ceux que la
/// logique tient : 4, 8, 0x10, 0x20).
fn film_line(t: &GarageTour) -> Option<Vec<i64>> {
    if t.polish.is_empty() {
        return None;
    }
    let mut v = t.polish[1..].to_vec();
    v[2] &= 0x3C;
    Some(v)
}

#[test]
fn polish_robo_follows_the_game() {
    let Some(rom) = rom() else { return };
    let Some(saved) = dumped_saved_game(rom) else {
        return;
    };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    for (log_path, cloths) in LOGS {
        let Some(text) = trace(log_path) else { return };
        let log = parse(&text);
        let mut parts = log_parts(rom, game, &saved.loadout, &log, log_path);
        if cloths {
            parts.cloths = [parts.cloths[0], 1, 2];
            parts.wear = 340;
        }
        assert_eq!(log.sessions.len(), 1, "{log_path} : une séance");
        let (tours, bright) = &log.sessions[0];
        let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
        let mut pad = Pad::default();
        let mut shown = vec![garage.fade.brightness()];
        let mut compared = 0;
        let mut judged = 0;
        let mut music = MusicLog::new(log.starts[0]);
        for (k, tour) in tours.iter().enumerate() {
            let at = format!("{log_path}, tour {k} (image {})", tour.image);
            assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
            assert_eq!(garage.rand.state(), tour.rand, "{at} : générateur");
            let ours = polish_line(&garage).map(|mut v| {
                v[2] &= 0x3C;
                v
            });
            assert_eq!(ours, film_line(tour), "{at} : établi");
            judged += usize::from(ours.is_some());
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
            let p = &tour.touch;
            let touch = Touch {
                was_down: p[2] == 1,
                down: p[6] == 1,
                x: p[4] as i32,
                y: p[5] as i32,
            };
            let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
            // La tache où le film est allé : le gros plan au tour suivant, depuis la vue
            // d'ensemble.
            let next = tours.get(k + 1).and_then(film_line);
            let now = film_line(tour);
            let target = match (now, next) {
                (Some(a), Some(b)) if a[0] == 1 && b[0] == 2 => Some(b[1] as u16),
                _ => Some(NONE),
            };
            let ours = garage.tour_picking(
                &mut pad,
                touch,
                delta,
                i32::from(frames),
                &mut FilmPicker(target),
            );
            assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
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
        if log_path == LOGS[0].0 {
            music.check("garage_polish", log_path);
        }
        let game_b = changes(bright.iter().copied());
        let ours_b = changes(shown);
        assert_eq!(
            ours_b[..game_b.len().min(ours_b.len())],
            game_b[..game_b.len().min(ours_b.len())],
            "{log_path} : luminosités"
        );
        // La partie : les lignes `M` du film appliquées au bloc de départ, contre nos écritures
        // (`store_polish`) sur le même bloc.
        let mut start = game.to_bytes();
        if cloths {
            for (item, count) in [(5usize, 1u8), (6, 2)] {
                start[0xA5 + item] = 0x0F;
                start[0xA5 + 0x1E + item] = count;
            }
            start[0x2E84..0x2E88].copy_from_slice(&340i32.to_le_bytes());
        }
        let mut expected = start.clone();
        for line in text.lines().filter(|l| l.starts_with("M;")) {
            let f: Vec<&str> = line.split(';').collect();
            let at = usize::from_str_radix(f[2], 16).expect("décalage");
            for k in 0..f[3].len() / 2 {
                expected[at + k] = u8::from_str_radix(&f[3][2 * k..2 * k + 2], 16).expect("hexa");
            }
        }
        let rules = hadron_assets::save_dirt_rules(rom).expect("règles de la saleté");
        let lines = hadron_assets::cloth_lines(rom);
        let mut ours_block = start.clone();
        for w in &garage.polish_writes {
            hadron_assets::store_polish(&mut ours_block, &rules, w, lines);
        }
        let wrong: Vec<String> = (0..expected.len())
            .filter(|&k| expected[k] != ours_block[k])
            .map(|k| {
                format!(
                    "{k:#X} : {:02X} au lieu de {:02X}",
                    ours_block[k], expected[k]
                )
            })
            .collect();
        assert!(wrong.is_empty(), "{log_path} : la partie, {wrong:?}");
        let written = (0..expected.len())
            .filter(|&k| expected[k] != start[k])
            .count();
        assert!(
            judged > 100,
            "{log_path} : l'établi jugé à {judged} tours seulement"
        );
        eprintln!(
            "{log_path} : {compared} tours identiques au jeu, dont {judged} de l'établi ; {} sorties, {written} octets de la partie identiques",
            garage.polish_writes.len()
        );
    }
}
