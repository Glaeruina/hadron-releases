//! Le glissement contre le décor (`hadron_sim::slide::slide`, `UpdateRobo`
//! `0x020F8BBC`–`0x020F93BC`) contre les pas relevés dans le jeu, pour les deux Robos de
//! l'arène de test, sur le monde construit depuis la ROM :
//! - EXP-018, relevé 4 (`traces/slide_trace.log`) : murs de face, de biais, en l'air ;
//! - EXP-018, relevé 7 (`traces/push_trace.log`) : la bulle **repoussée**, notre Robo
//!   téléporté à moitié dans le décor.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_assets::load_collision_world;
use hadron_fx::{Fx32, Vec3};
use hadron_sim::slide::{Bubble, slide};

use crate::files::{repo_root, rom};

/// Ce qu'un relevé a montré : pas contre un mur, pas sans mur, pas où la bulle est repoussée.
struct Seen {
    walls: usize,
    free: usize,
    pushed: usize,
}

const GARAGE: &str = "stage/stage018_HIT.lz/stg.nsbmd";

/// Rejoue les lignes `P`, `U`, `Q` de `traces/<name>` ; `None` sans ROM ou sans relevé.
fn replay(name: &str, collision: &str) -> Option<Seen> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join("traces").join(name)) else {
        eprintln!("traces/{name} absent : test ignoré.");
        return None;
    };
    let world = load_collision_world(rom, collision).expect("monde");

    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let v3 = |f: &[&str], i: usize| Vec3::from_raw([n(f[i]), n(f[i + 1]), n(f[i + 2])]);
    // Par Robo (colonne S) : la position avant le pas et le drapeau, puis l'entrée du glissement.
    let mut before: HashMap<String, (Vec3, i32)> = HashMap::new();
    let mut input: HashMap<String, (Bubble, Vec3, Vec3, Vec3, bool)> = HashMap::new();
    let mut seen = Seen {
        walls: 0,
        free: 0,
        pushed: 0,
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // P;image;S;position (3);élan (3);drapeau;état
            "P" => {
                before.insert(f[2].to_string(), (v3(&f, 3), n(f[9])));
            }
            // U;image;S;rayon;centre de départ (3);centre d'arrivée (3);position (3);élan (3)
            "U" => {
                let (start, flag) = before.remove(f[2]).expect("P avant U");
                let lift = Fx32::from_raw(n(f[5]) - start.y.raw());
                let bubble = Bubble {
                    radius: Fx32::from_raw(n(f[3])),
                    lift,
                    lift_factor: 0,
                };
                input.insert(
                    f[2].to_string(),
                    (bubble, start, v3(&f, 10), v3(&f, 13), flag == 2),
                );
            }
            // Q;image;S;position (3);élan (3);normale du mur (3)
            "Q" => {
                let (bubble, start, after, mut velocity, airborne) =
                    input.remove(f[2]).expect("U avant Q");
                // Repoussée ? Le premier balayage du glissement rend une distance négative.
                let from = Vec3::new(start.x, start.y + bubble.lift, start.z);
                let to = Vec3::new(after.x, from.y, after.z);
                if world
                    .sweep_sphere(from, to, bubble.radius)
                    .is_some_and(|hit| hit.distance.raw() < 0)
                {
                    seen.pushed += 1;
                }
                let ours = slide(&world, start, after, &mut velocity, airborne, bubble);
                let at = format!(
                    "{name}, image {}, Robo {}, de {:?} à {:?}",
                    f[1],
                    f[2],
                    start.raw(),
                    after.raw()
                );
                assert_eq!(ours.position, v3(&f, 3), "{at} : position");
                assert_eq!(velocity, v3(&f, 6), "{at} : élan");
                assert_eq!(ours.wall, v3(&f, 9), "{at} : normale du mur");
                if ours.wall.is_nonzero() {
                    seen.walls += 1;
                } else {
                    seen.free += 1;
                }
            }
            _ => {}
        }
    }
    eprintln!(
        "{name} : pas identiques : {} contre un mur (dont {} repoussée), {} sans mur",
        seen.walls, seen.pushed, seen.free
    );
    Some(seen)
}

#[test]
fn every_recorded_step_slides_the_same_way() {
    let Some(seen) = replay("slide_trace.log", GARAGE) else {
        return;
    };
    assert!(seen.walls > 50 && seen.free > 300);
}

#[test]
fn every_pushed_bubble_comes_out_the_same_way() {
    let Some(seen) = replay("push_trace.log", GARAGE) else {
        return;
    };
    assert!(seen.pushed > 3, "{} pas repoussés seulement", seen.pushed);
}

/// Le film des jambes dans `stage033` (`stage033_slide.lua`) : le Robo glisse contre le
/// contour de l'arène autour de l'image 5345, là où la simulation divergeait d'un trait.
#[test]
fn the_stage033_wall_slides_the_same_way() {
    let Some(seen) = replay("slide033/slide.log", "stage/stage033_HIT.lz/stg.nsbmd") else {
        return;
    };
    assert!(seen.walls > 10);
}
