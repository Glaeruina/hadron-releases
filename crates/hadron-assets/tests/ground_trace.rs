//! Le suivi du sol (`hadron_sim::ground::follow_ground`, `UpdateRobo`
//! `0x020F93C0`–`0x020F96E0`) contre les pas relevés dans le jeu (EXP-018, relevé 5 :
//! `traces/ground_trace.log`), pour les deux Robos de l'arène de test, sur le monde construit
//! depuis la ROM. Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_assets::load_collision_world;
use hadron_fx::{Fx32, Vec3};
use hadron_sim::ground::{Footing, GroundParams, Outcome, follow_ground};

use crate::files::{rom, trace};

#[test]
fn every_recorded_step_finds_the_same_ground() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/ground_trace.log") else {
        return;
    };
    let world = load_collision_world(rom, "stage/stage018_HIT.lz/stg.nsbmd").expect("monde");

    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let fx = |s: &str| Fx32::from_raw(n(s));
    let v3 = |f: &[&str], i: usize| Vec3::from_raw([n(f[i]), n(f[i + 1]), n(f[i + 2])]);
    // Par Robo : le sol et la poussée laissés par le pas précédent (ils ne changent pas
    // entre deux suivis du sol), puis l'entrée en cours.
    let mut last: HashMap<String, (Vec3, Vec3)> = HashMap::new();
    let mut pending: HashMap<String, (Footing, bool, Outcome)> = HashMap::new();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // G;image;S;position (3);élan (3);drapeau;état;haut du fil;marge;gravité;référence
            "G" => {
                let known = last.get(f[2]).copied();
                let (ground, push) = known.unwrap_or((Vec3::ZERO, Vec3::ZERO));
                let mut state = Footing {
                    position: v3(&f, 3),
                    velocity: v3(&f, 6),
                    airborne: n(f[9]) == 2,
                    ground,
                    push,
                    touched: None,
                };
                let params = GroundParams {
                    step_down: fx(f[12]),
                    gravity: fx(f[13]),
                    reference_fall: fx(f[14]),
                };
                let state6or7 = matches!(n(f[10]), 6 | 7);
                let outcome = follow_ground(&world, &mut state, fx(f[11]), state6or7, &params);
                pending.insert(f[2].to_string(), (state, known.is_some(), outcome));
            }
            // g;image;S;position (3);élan (3);drapeau;sol (3);intensité;airdashes;poussée (3);…
            "g" => {
                let (ours, known, outcome) = pending.remove(f[2]).expect("G avant g");
                let at = format!("image {}, Robo {} ({outcome:?})", f[1], f[2]);
                assert_eq!(ours.position, v3(&f, 3), "{at} : position");
                assert_eq!(ours.velocity, v3(&f, 6), "{at} : élan");
                assert_eq!(ours.airborne, n(f[9]) == 2, "{at} : en l'air");
                if known {
                    assert_eq!(ours.ground, v3(&f, 10), "{at} : sol");
                    assert_eq!(ours.push, v3(&f, 15), "{at} : poussée");
                }
                if let Outcome::Landed { intensity } = outcome {
                    assert_eq!(intensity.raw(), n(f[13]), "{at} : intensité de la chute");
                }
                last.insert(f[2].to_string(), (v3(&f, 10), v3(&f, 15)));
                let kind = match outcome {
                    Outcome::NoGround => "rien dessous",
                    Outcome::TooLow => "sol trop bas",
                    Outcome::Blocked => "bloqué (montée)",
                    Outcome::Standing => "au sol",
                    Outcome::Landed { .. } => "atterrissage",
                };
                *counts.entry(kind).or_default() += 1;
            }
            _ => {}
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort();
    eprintln!("pas identiques : {counts:?}");
    assert!(counts.iter().map(|c| c.1).sum::<usize>() > 200);
}
