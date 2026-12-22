//! Les deux écrans de la fin du combat (`hadron_client::ending::Ending`), contre le relevé 7
//! (`tools/bizhawk-lua/end_bottom.lua`) : chaque image de verdict + 70 à verdict + 130, puis une
//! sur dix jusqu'à verdict + 700 (Phase 9, EXP-041, palier C, pas C2).
//!
//! Image : on rejoue la fin en suivant les pas relevés (lignes `K`), et chaque capture est
//! comparée à nos deux écrans : en haut, la scène et le grand mot ; en bas, le logo qui
//! défile, sous la même luminosité. L'écran du bas n'est comparé que jusqu'à l'arrivée du
//! panneau (`DISPCNT` B passe à `0x80211512`, BG2 s'allume : palier C, pas C3).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::Ending;
use hadron_sim::bout::Verdict;

use crate::files::rom;

const LOG: &str = "traces/end_bottom/end_bottom.log";
const FILM: &str = "traces/end_bottom/end_bottom_film.log";

/// Les scènes : nom, verdict, case de la pose tirée par le jeu, saleté, nos PV au verdict
/// (même sauvegarde et même déroulé que les relevés 5 et 6).
const SCENES: [(&str, Verdict, usize, DirtLevels, i32); 2] = [
    ("parfaite", Verdict::Win, 1, DirtLevels::CLEAN, 1000),
    (
        "defaite",
        Verdict::Loss,
        3,
        DirtLevels {
            gun: 2,
            ..DirtLevels::CLEAN
        },
        0,
    ),
];

/// Les écrans qui diffèrent pour une raison comprise (images depuis le verdict) : les
/// premières images de la scène, sous le blanc, où le jeu montre ses pas 1 et 2 une image plus
/// tôt et finit de charger ses textures (voir `end_timeline.rs`).
const KNOWN: [(&str, &[u32]); 2] = [
    ("parfaite", &[78, 79, 80, 81, 82]),
    ("defaite", &[73, 74, 75, 76, 77]),
];

fn section<'a>(log: &'a str, name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("#;scène;") {
            inside = rest.split(';').next() == Some(name);
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    out
}

/// Le nombre de pixels qui diffèrent en 6 bits par canal.
fn differing(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 192)
        .filter(|&i| (0..3).any(|c| game[4 * i + c] >> 2 != ours[4 * i + c] >> 2))
        .count()
}

#[test]
fn both_end_screens_follow_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let (Some(rom), Ok(log), Ok(film)) = (
        rom(),
        std::fs::read_to_string(format!("{root}{LOG}")),
        std::fs::read_to_string(format!("{root}{FILM}")),
    ) else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    for (name, verdict, slot, dirt, our_hp) in SCENES {
        let mut ending = Ending::load(rom, &venue, &Loadout::default(), &dirt).expect("fin");
        let lines = section(&log, name);
        let verdict_at: u32 = section(&film, name)
            .iter()
            .find_map(|l| l.strip_prefix("W;"))
            .and_then(|l| l.split(';').next())
            .and_then(|v| v.parse().ok())
            .expect("verdict");
        // Les images des pas (le guet note l'image d'avant celle du pas).
        let steps: BTreeSet<u32> = lines
            .iter()
            .filter_map(|l| l.strip_prefix("K;"))
            .filter_map(|l| l.split(';').next()?.parse::<u32>().ok())
            .map(|n| n + 1)
            .collect();
        // L'arrivée du panneau : la première image où le `DISPCNT` B de la scène (bit 31)
        // rallume BG2, après l'avoir montrée avec BG0 seul (sous le blanc du chargement, le jeu
        // allume un instant tous les fonds : `0x80211F12`).
        let mut scene_seen = false;
        let panel_at = lines
            .iter()
            .filter_map(|l| l.strip_prefix("R;"))
            .find_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                let dispcnt = u32::from_str_radix(f.get(2)?, 16).ok()?;
                if dispcnt & 0x8000_0F00 == 0x8000_0100 {
                    scene_seen = true;
                }
                (scene_seen && dispcnt & 0x0400 != 0).then(|| f[0].parse::<u32>().ok())?
            })
            .expect("arrivée du panneau");
        let shots: BTreeMap<u32, String> = lines
            .iter()
            .filter_map(|l| l.strip_prefix("S;"))
            .filter_map(|l| {
                let (n, file) = l.split_once(';')?;
                Some((n.parse().ok()?, file.to_owned()))
            })
            .collect();
        let known = KNOWN
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(&[][..], |(_, k)| k);

        assert!(ending.start_with_pose(verdict, slot, our_hp));
        let (mut top_same, mut bottom_same, mut tops, mut bottoms) = (0, 0, 0, 0);
        let mut problems = Vec::new();
        let last = shots.keys().max().copied().unwrap_or(verdict_at);
        // Après avoir joué jusqu'à l'image F − 1, `screens()` montre l'image F.
        for frame in verdict_at + 1..=last {
            if let Some(file) = shots.get(&frame)
                && let Ok(capture) = image::open(file)
            {
                let capture = capture.to_rgba8().into_raw();
                let (top, bottom) = ending.screens();
                let played = frame - verdict_at;
                let top_diff = differing(&capture[..256 * 192 * 4], &top);
                tops += 1;
                if top_diff == 0 {
                    top_same += 1;
                } else if !known.contains(&played) {
                    problems.push(format!(
                        "haut, image {frame} (+{played}) : {top_diff} pixels"
                    ));
                }
                if frame < panel_at {
                    let bottom_diff = differing(&capture[256 * 192 * 4..], &bottom);
                    bottoms += 1;
                    if bottom_diff == 0 {
                        bottom_same += 1;
                    } else if !known.contains(&played) {
                        problems.push(format!(
                            "bas, image {frame} (+{played}) : {bottom_diff} pixels"
                        ));
                    }
                }
            }
            ending.advance_with(steps.contains(&frame));
        }
        eprintln!(
            "{name} : haut {top_same} / {tops} identiques, bas {bottom_same} / {bottoms} \
             identiques (panneau à l'image {panel_at})"
        );
        for p in problems.iter().take(12) {
            eprintln!("  {p}");
        }
        assert!(
            problems.is_empty(),
            "{name} : {} écrans différents",
            problems.len()
        );
    }
}
