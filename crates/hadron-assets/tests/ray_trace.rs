//! Le lancer de segment (`hadron_sim::collision::CollisionWorld::cast_ray`, `0x0202F650`)
//! contre les appels relevés dans le jeu (EXP-018, relevé 2 : `traces/world_trace.log`,
//! lignes `R` à l'entrée et `r` à la sortie), sur le monde construit depuis la ROM.
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::load_collision_world;
use hadron_fx::Vec3;

use crate::files::{rom, trace};

#[test]
fn every_recorded_ray_gives_the_same_answer() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/world_trace.log") else {
        return;
    };
    let world = load_collision_world(rom, "stage/stage018_HIT.lz/stg.nsbmd").expect("monde");

    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let v3 = |f: &[&str], i: usize| Vec3::from_raw([n(f[i]), n(f[i + 1]), n(f[i + 2])]);
    let mut pending = None;
    let (mut hits, mut misses) = (0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "R" => pending = Some((f[1].to_string(), v3(&f, 2), v3(&f, 5))),
            "r" => {
                let (frame, from, to) = pending.take().expect("R avant r");
                let ours = world.cast_ray(from, to);
                let at = format!("image {frame}, de {:?} à {:?}", from.raw(), to.raw());
                // Colonnes : réponse, 20 mots en + 0x87FC, puis 11 mots en + 0x8894.
                if n(f[2]) != 2 {
                    assert_eq!(ours, None, "{at} : le jeu ne touche rien");
                    misses += 1;
                    continue;
                }
                let hit = ours.unwrap_or_else(|| panic!("{at} : le jeu touche, pas nous"));
                let block = 3 + 20;
                assert_eq!(hit.normal, v3(&f, block + 3), "{at} : normale");
                assert_eq!(hit.point, v3(&f, block + 6), "{at} : point");
                assert_eq!(hit.distance.raw(), n(f[block + 9]), "{at} : distance");
                // + 0x820 : le numéro d'entrée touchée (10ᵉ mot du premier bloc).
                assert_eq!(hit.object as i32, n(f[3 + 9]), "{at} : objet");
                hits += 1;
            }
            _ => {}
        }
    }
    eprintln!("lancers identiques : {hits} impacts, {misses} sans impact");
    assert!(hits > 1000 && misses > 1000);
}
