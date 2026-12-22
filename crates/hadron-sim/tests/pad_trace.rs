//! `Pad` contre les lectures réelles d'EXP-016 : pour deux lectures du combat qui se suivent,
//! nos « appuyées » et « relâchées » doivent être celles du jeu.
//!
//! Journaux locaux (hors dépôt) : `traces/input_probe_*.log`. Absents : test sauté.
//! Ligne utilisée : `K;image;appelant;mode;coupé;=;appuyées;relâchées;tenues` (hexadécimal).

use std::path::PathBuf;

use hadron_sim::{Buttons, Pad};

/// Appel qui lit la manette AVANT la boucle : son « avant » est une valeur inconnue (la
/// structure n'est pas encore remplie), on recommence donc la chaîne à cette lecture.
const FIRST_READ: &str = "020E61C8";

fn bits(field: &str) -> Buttons {
    Buttons::from_bits(u16::from_str_radix(&field[4..], 16).expect("mot hexadécimal"))
}

#[test]
fn every_read_matches_the_game() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("traces/ absent : test sauté (voir EXP-016)");
        return;
    };
    let mut checked = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("input_probe") || !name.ends_with(".log") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).expect("journal lisible");
        let mut pad: Option<Pad> = None;
        for line in text.lines() {
            let f: Vec<&str> = line.split(';').collect();
            if f[0] != "K" {
                continue;
            }
            let (pressed, released, held) = (bits(f[6]), bits(f[7]), bits(f[8]));
            if let Some(before) = pad
                && f[2] != FIRST_READ
            {
                let ours = before.read(held);
                assert_eq!(ours.pressed, pressed, "{name}, image {}", f[1]);
                assert_eq!(ours.released, released, "{name}, image {}", f[1]);
                checked += 1;
            }
            pad = Some(Pad {
                held,
                pressed,
                released,
                ..Pad::default()
            });
        }
    }
    eprintln!("{checked} lectures reproduites");
}
