//! `vertical` contre les sauts réels d'EXP-017 (relevés 4 et 5, arène de test, Ray Mk II avec
//! Standard Legs) : en rejouant les lectures de la manette, la hauteur et la vitesse verticale
//! doivent être celles du jeu au début de **chaque** pas.
//!
//! Journaux locaux (hors dépôt) : `traces/movement_probe_r4.log`, `_r5`, `_r8`, `_r9` (A appuyé
//! pendant la reprise à l'atterrissage).
//! On part de la ligne « au sol » et on s'arrête au premier airdash lancé en l'air (pas encore
//! écrit).

use std::path::PathBuf;

use hadron_fx::Fx32;
use hadron_sim::vertical::{JumpParams, Vertical, gravity, jump_impulse};
use hadron_sim::{Buttons, Pad};

fn s32(field: &str) -> i32 {
    u32::from_str_radix(field, 16).expect("hexadécimal") as i32
}

fn ray_mk2() -> JumpParams {
    let g = gravity(430, 0x100);
    JumpParams {
        impulse: jump_impulse(g, 4, Fx32::from_raw(0xE000)),
        height: Fx32::from_raw(0xE000),
        gravity: g,
        base_gravity: g,
        extra_pushes: 4,
        floor: Fx32::from_raw(410),
        reference_fall: Fx32::from_int(16),
        max_landing_lag: 8,
    }
}

/// Rejoue un journal ; rend le nombre de pas comparés.
fn replay(name: &str) -> Option<usize> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../traces")
        .join(name);
    let text = std::fs::read_to_string(path).ok()?;
    let params = ray_mk2();
    let mut vertical = Vertical::on_floor(&params);
    let mut pad = Pad::default();
    let mut started = false;
    let mut compared = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"au sol") => started = true,
            // L'airdash n'est pas écrit : on s'arrête s'il part en l'air. Appuyé au sol (pendant
            // une reprise, relevé 4), il doit être ignoré, et on continue.
            "Q" if f[2].starts_with("airdash") && vertical.airborne => break,
            "K" if started => {
                pad = pad.read(Buttons::from_bits(s32(f[2]) as u16));
            }
            "P" if started && f[3] != "-" => {
                let frame = f[1];
                let (y, vy) = (s32(f[5]), s32(f[8]));
                assert_eq!(vertical.y.raw(), y, "{name} : hauteur, image {frame}");
                assert_eq!(vertical.vy.raw(), vy, "{name} : vitesse, image {frame}");
                if let Some(lag) = f.get(33) {
                    let lag = i32::from(u16::from_str_radix(lag, 16).expect("hexadécimal") as i16);
                    let ours = i32::from(vertical.landing_lag);
                    assert_eq!(ours, lag, "{name} : reprise, image {frame}");
                }
                vertical.step(pad, &params);
                compared += 1;
            }
            _ => {}
        }
    }
    Some(compared)
}

#[test]
fn real_jumps_match_step_by_step() {
    let mut total = 0;
    for name in [
        "movement_probe_r4.log",
        "movement_probe_r5.log",
        "movement_probe_r8.log",
        "movement_probe_r9.log",
    ] {
        match replay(name) {
            Some(n) => {
                eprintln!("{name} : {n} pas identiques");
                total += n;
            }
            None => eprintln!("{name} absent : sauté"),
        }
    }
    eprintln!("{total} pas comparés");
}
