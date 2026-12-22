//! `direction` contre le jeu (EXP-017, relevé 13, `tools/bizhawk-lua/direction_trace.lua`) :
//! chaque passage par `WishDirectionFromPad` (lignes `W`) et chaque virage (lignes `T`), pour
//! les deux Robos de l'arène de test, doit donner exactement les valeurs du jeu.
//!
//! Journal local (hors dépôt) : `traces/direction_trace.log` ; sans lui, le test s'arrête.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::Buttons;
use hadron_sim::direction::{TurnParams, ground_speed, pad_number, turn, wish_direction};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

fn vec3(f: &[&str]) -> Vec3 {
    Vec3::from_raw([n(f[0]), n(f[1]), n(f[2])])
}

#[test]
fn pad_and_turn_match_the_game() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/direction_trace.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("traces/direction_trace.log absent : test ignoré.");
        return;
    };
    let mut counts = BTreeMap::<&str, usize>::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // W;image;S;croix;angle caméra;décalage;=;numéro;sortie(3)
            "W" => {
                let held = Buttons::from_bits(n(f[3]) as u16);
                assert_eq!(pad_number(held), n(f[7]) as usize, "numéro, image {}", f[1]);
                match wish_direction(held, Angle::from_raw(n(f[4]) as u16)) {
                    Some(wish) => {
                        assert_eq!(wish, vec3(&f[8..11]), "voulue, image {}", f[1]);
                        *counts.entry("direction voulue").or_default() += 1;
                    }
                    None => *counts.entry("croix lâchée").or_default() += 1,
                }
            }
            // T;image;S;voulue(3);direction(3);vitesse;seuil;max;facteur;=;direction(3);vitesse;drapeau
            "T" => {
                let params = TurnParams {
                    sharp_threshold: n(f[10]) as u16,
                    max_turn: n(f[11]) as i16,
                    sharp_blend: Fx32::from_raw(n(f[12])),
                };
                let mut direction = vec3(&f[6..9]);
                let mut speed = Fx32::from_raw(n(f[9]));
                let flag = turn(&mut direction, &mut speed, vec3(&f[3..6]), &params);
                let line = (direction, speed.raw(), i32::from(flag));
                let game = (vec3(&f[14..17]), n(f[17]), n(f[18]));
                assert_eq!(line, game, "virage, Robo {}, image {}", f[2], f[1]);
                *counts.entry("virages").or_default() += 1;
            }
            // G;image;S;drapeau;voulue(3);vitesse;vitesse max;accélération;=;vitesse (relevé 14)
            "G" => {
                let speed = Fx32::from_raw(n(f[7]));
                let ours = if n(f[3]) == 0 {
                    speed // après un virage spécial, la vitesse n'est pas touchée
                } else {
                    let (max, accel) = (Fx32::from_raw(n(f[8])), Fx32::from_raw(n(f[9])));
                    ground_speed(speed, vec3(&f[4..7]), max, accel)
                };
                assert_eq!(
                    ours.raw(),
                    n(f[11]),
                    "vitesse, Robo {}, image {}",
                    f[2],
                    f[1]
                );
                *counts.entry("vitesses au sol").or_default() += 1;
            }
            _ => {}
        }
    }
    for (what, count) in &counts {
        eprintln!("{what:18} {count:5} identiques au jeu");
    }
    assert!(counts.values().sum::<usize>() > 1000, "trop peu de lignes");
}
