//! La sortie de la scène de fin contre le jeu (EXP-041, palier D) : après A, le fondu au noir
//! des deux écrans. Relevé 8 (`tools/bizhawk-lua/end_panel.lua`) : les pas de la scène (lignes
//! `K`), les touches (`I`), et la valeur `scène + 0x2134` à la fin de chaque image (`Z`) ; le
//! relevé 11 (`end_exit.lua`) a montré qu'elle donne `MASTER_BRIGHT` = `0x8000 | −valeur` sur
//! les deux écrans.
//!
//! Image : on rejoue la fin comme `end_panel.rs` et `end_retry.rs` (mêmes pas, mêmes touches),
//! jusqu'au noir complet après le premier A, et notre valeur de sortie doit être celle du jeu à
//! chaque image (relevée à la fin de l'image où le pas s'exécute, une avant celle où l'écran
//! le montre) : rien avant le choix, puis 0, −1, … −17, un cran par pas.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::Ending;
use hadron_sim::bout::Verdict;
use hadron_sim::ending::Results;

use crate::files::{rom, trace};

/// Les relevés : le relevé 8 et le relevé 12 de l'égalité (`end_egalite_panel.lua`, même
/// script).
const LOGS: [(&str, &str); 2] = [
    (
        "traces/end_panel/end_panel.log",
        "traces/end_panel/end_panel_film.log",
    ),
    (
        "traces/end_egalite_panel/end_panel.log",
        "traces/end_egalite_panel/end_egalite_panel_film.log",
    ),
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

/// Une scène : relevé (rang dans [`LOGS`]), nom, verdict, case de la pose, nos PV, saleté du
/// pistolet, ce que le panneau de victoire affiche.
type Scene = (
    usize,
    &'static str,
    Verdict,
    usize,
    i32,
    u8,
    Option<Results>,
);

const fn won(perfect: bool, cash: u32, exp: u32) -> Option<Results> {
    Some(Results {
        hp_rank: 0,
        time_rank: 0,
        combo: 0,
        perfect,
        illegal: false,
        cash,
        exp,
    })
}

const SCENES: [Scene; 4] = [
    (0, "parfaite", Verdict::Win, 1, 1000, 0, won(true, 650, 21)),
    (0, "touchee", Verdict::Win, 1, 999, 0, won(false, 450, 11)),
    (0, "defaite", Verdict::Loss, 3, 0, 2, None),
    (1, "egalite", Verdict::Draw, 2, 0, 0, None),
];

#[test]
fn the_exit_fades_to_black_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    for (k, name, verdict, slot, our_hp, gun_dirt, results) in SCENES {
        let (Ok(log), Ok(film)) = (
            std::fs::read_to_string(format!("{root}{}", LOGS[k].0)),
            std::fs::read_to_string(format!("{root}{}", LOGS[k].1)),
        ) else {
            eprintln!("{name} : relevé absent, scène sautée.");
            continue;
        };
        let dirt = DirtLevels {
            gun: gun_dirt,
            ..DirtLevels::CLEAN
        };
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
        let mut keys: BTreeMap<u32, String> = BTreeMap::new();
        let mut exit: BTreeMap<u32, i32> = BTreeMap::new();
        for l in &lines {
            let f: Vec<&str> = l.split(';').collect();
            match f[0] {
                "I" => {
                    keys.insert(
                        f[1].parse().unwrap(),
                        f.get(3).copied().unwrap_or("").to_owned(),
                    );
                }
                "Z" => {
                    let hex = f[3];
                    let at = 2 * 0x134;
                    let b: Vec<u8> = (0..4)
                        .map(|k| u8::from_str_radix(&hex[at + 2 * k..at + 2 * k + 2], 16).unwrap())
                        .collect();
                    exit.insert(
                        f[1].parse().unwrap(),
                        i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    );
                }
                _ => {}
            }
        }
        let held = |frame: u32| -> String {
            keys.range(..=frame)
                .next_back()
                .map(|(_, k)| k.clone())
                .unwrap_or_default()
        };
        let first_a = keys
            .iter()
            .find(|(_, k)| k.split('+').any(|k| k == "A"))
            .map(|(&n, _)| n)
            .expect("A");

        assert!(ending.start_with_pose(verdict, slot, our_hp));
        if let Some(results) = results {
            ending.open_panel(results);
        }
        let mut previous = String::new();
        let (mut compared, mut dark) = (0, 0);
        for frame in verdict_at + 1..first_a + 60 {
            let step = steps.contains(&frame);
            if step {
                // Le pas lit les touches notées à l'image d'avant, « nouvellement appuyées ».
                let now = held(frame - 1);
                let fresh = |k: &str| {
                    now.split('+').any(|x| x == k) && !previous.split('+').any(|x| x == k)
                };
                ending.press(fresh("Left") || fresh("Right"), fresh("A"));
                previous = now;
            }
            ending.advance_with(step);
            if frame + 20 < first_a {
                continue;
            }
            // La valeur relevée à la fin de l'image où le pas s'exécute (guet `K`) : notre pas
            // de l'image f (celle où l'écran le montre) est celui de la fin de f − 1.
            let theirs = exit.range(..frame).next_back().map_or(0, |(_, &v)| v);
            // Après le noir complet, le jeu quitte la scène (la défaite repasse la valeur à 0
            // pour le menu qui suit : Phase 11) : on s'arrête là.
            if dark > 0 && theirs >= 0 {
                break;
            }
            let ours = ending.finale().and_then(|f| f.exit);
            // Avant le choix, le jeu tient la valeur à 0 (le retour du blanc fini).
            assert_eq!(ours.unwrap_or(0), theirs, "{name}, image {frame} : sortie");
            compared += 1;
            if theirs < 0 {
                dark += 1;
                let finale = ending.finale().expect("fin");
                assert_eq!(
                    finale.master_bright(),
                    0x8000 | (-theirs) as u16,
                    "{name}, image {frame} : MASTER_BRIGHT"
                );
            }
        }
        eprintln!(
            "{name} : A à l'image {first_a}, sortie identique sur {compared} images ({dark} vers le noir)"
        );
        assert!(dark > 30, "{name} : la sortie n'a pas eu lieu");
    }
}

/// « No » (relevé 12, `end_exit_no.lua` : droite tenue deux images, puis A) : le fondu du jeu est
/// celui de « Yes » (relevé 8), compté depuis A : −1 à A + 4, puis un cran tous les deux
/// images jusqu'à −17 à A + 36. Notre fin ne regarde que « choix validé » : même fondu.
#[test]
fn no_fades_out_like_yes() {
    let (Some(log), Some(film)) = (
        trace("traces/end_exit/end_exit_no.log"),
        trace("traces/end_exit/end_exit_no_film.log"),
    ) else {
        return;
    };
    let a: u32 = film
        .lines()
        .find_map(|l| l.strip_prefix("A;"))
        .and_then(|v| v.parse().ok())
        .expect("A");
    let mut fade = BTreeMap::new();
    for l in log.lines() {
        let f: Vec<&str> = l.split(';').collect();
        if f[0] == "Z" {
            let hex = f[2];
            let at = 2 * 0x34;
            let b: Vec<u8> = (0..4)
                .map(|k| u8::from_str_radix(&hex[at + 2 * k..at + 2 * k + 2], 16).unwrap())
                .collect();
            fade.insert(
                f[1].parse::<u32>().unwrap(),
                i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            );
        }
    }
    for k in 1..=17u32 {
        let frame = a + 2 + 2 * k;
        assert_eq!(
            fade.get(&frame),
            Some(&-(k as i32)),
            "« No » : image A + {}",
            2 + 2 * k
        );
    }
}
