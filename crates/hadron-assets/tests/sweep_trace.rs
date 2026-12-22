//! Le balayage de la bulle (`hadron_sim::collision::CollisionWorld::sweep_sphere`,
//! `0x0202EF00`) contre les appels relevés dans le jeu, sur le monde construit depuis la ROM :
//! - EXP-018, relevé 2 (`traces/world_trace.log`, lignes `S` à l'entrée et `s` à la sortie) ;
//! - EXP-018, relevé 7 (`traces/push_trace.log`, lignes `V` et `v`, mêmes colonnes) : la
//!   bulle repoussée.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::load_collision_world;
use hadron_fx::{Fx32, Vec3};

use crate::files::{repo_root, rom};

/// Ce qu'un relevé a montré : contacts arrêtés en chemin, contacts repoussés, sans contact.
struct Seen {
    stopped: usize,
    pushed: usize,
    misses: usize,
}

/// Rejoue les balayages de `traces/<name>` (lignes `input` puis `output`).
fn replay(name: &str, input: &str, output: &str) -> Option<Seen> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join("traces").join(name)) else {
        eprintln!("traces/{name} absent : test ignoré.");
        return None;
    };
    let world = load_collision_world(rom, "stage/stage018_HIT.lz/stg.nsbmd").expect("monde");

    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let v3 = |f: &[&str], i: usize| Vec3::from_raw([n(f[i]), n(f[i + 1]), n(f[i + 2])]);
    let mut pending = None;
    let mut seen = Seen {
        stopped: 0,
        pushed: 0,
        misses: 0,
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        // Entrée : image;départ (3);arrivée (3);rayon;r14
        if f[0] == input {
            pending = Some((f[1].to_string(), v3(&f, 2), v3(&f, 5), n(f[8])));
        } else if f[0] == output {
            let (frame, from, to, radius) = pending.take().expect("entrée avant sortie");
            let ours = world.sweep_sphere(from, to, Fx32::from_raw(radius));
            let at = format!(
                "{name}, image {frame}, de {:?} à {:?}",
                from.raw(),
                to.raw()
            );
            // Colonnes : réponse, 20 mots en + 0x87FC, puis 11 mots en + 0x8894.
            if n(f[2]) != 2 {
                assert_eq!(ours, None, "{at} : le jeu ne touche rien");
                seen.misses += 1;
                continue;
            }
            let hit = ours.unwrap_or_else(|| panic!("{at} : le jeu touche, pas nous"));
            let block = 3 + 20;
            // + 0x8894 (sommes des points) : des restes de pile, non comparés.
            assert_eq!(hit.normal, v3(&f, block + 3), "{at} : normale");
            assert_eq!(hit.center, v3(&f, block + 6), "{at} : centre");
            assert_eq!(hit.distance.raw(), n(f[block + 9]), "{at} : distance");
            assert_eq!(hit.object as i32, n(f[3 + 9]), "{at} : objet");
            // Repoussée : la profondeur (positive, bornée par le rayon) part du départ, le
            // long de la somme des normales ; on la reconnaît à un centre à « départ + d·n ».
            if hit.center == Vec3::mul_add(hit.distance.wrapping_abs(), hit.normal, from)
                && hit.distance.raw() != 0
            {
                seen.pushed += 1;
            } else {
                seen.stopped += 1;
            }
        }
    }
    eprintln!(
        "{name} : balayages identiques : {} arrêtés, {} repoussés (au plus), {} sans contact",
        seen.stopped, seen.pushed, seen.misses
    );
    Some(seen)
}

#[test]
fn every_recorded_sweep_gives_the_same_answer() {
    let Some(seen) = replay("world_trace.log", "S", "s") else {
        return;
    };
    assert!(seen.stopped + seen.pushed > 100 && seen.misses > 300);
}

#[test]
fn every_recorded_push_gives_the_same_answer() {
    let Some(seen) = replay("push_trace.log", "V", "v") else {
        return;
    };
    assert!(
        seen.pushed > 3,
        "{} balayages repoussés seulement",
        seen.pushed
    );
}
