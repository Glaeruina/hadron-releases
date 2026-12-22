//! Le monde des collisions construit depuis la ROM (`load_collision_world`) contre celui que
//! le jeu range en mémoire (EXP-018, relevé 2 : `traces/world_trace.log`, lignes `E` et `T`,
//! vidées au premier balayage dans l'arène du garage). Mot pour mot.
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::load_collision_world;

use crate::files::{rom, trace};

#[test]
fn world_matches_the_game_memory_word_for_word() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/world_trace.log") else {
        return;
    };
    let world = load_collision_world(rom, "stage/stage018_HIT.lz/stg.nsbmd").expect("monde");

    let fields = |line: &str| -> Vec<i32> {
        line.split(';')
            .skip(1)
            .map(|v| v.parse::<i64>().expect("nombre") as i32)
            .collect()
    };
    // Entrées actives du jeu (nombre de triangles non nul), dans l'ordre.
    let entries: Vec<Vec<i32>> = text
        .lines()
        .filter(|l| l.starts_with("E;"))
        .map(fields)
        .filter(|e| e[2] != 0)
        .collect();
    let triangles: Vec<Vec<i32>> = text
        .lines()
        .filter(|l| l.starts_with("T;"))
        .map(fields)
        .collect();
    assert_eq!(world.objects.len(), entries.len(), "nombre d'objets");

    let mut checked = 0;
    for (object, entry) in world.objects.iter().zip(&entries) {
        // Colonnes : entrée, objet, nombre, liste, min (3), max (3).
        let at = format!("entrée {} ({})", entry[0], object.name);
        assert_eq!(object.bone as i32, entry[1], "{at} : objet");
        assert_eq!(object.triangles.len() as i32, entry[2], "{at} : nombre");
        assert_eq!(object.min.raw().to_vec(), entry[4..7], "{at} : boîte min");
        assert_eq!(object.max.raw().to_vec(), entry[7..10], "{at} : boîte max");
        let game = triangles.iter().filter(|t| t[0] == entry[0]);
        for (k, (ours, game)) in object.triangles.iter().zip(game).enumerate() {
            let mut words = ours.normal.raw().to_vec();
            for v in ours.vertices {
                words.extend(v.raw());
            }
            assert_eq!(words, game[2..14], "{at}, triangle {k}");
            checked += 1;
        }
    }
    eprintln!(
        "{} objets, {checked} triangles identiques",
        world.objects.len()
    );
    assert_eq!(checked, triangles.len());
}
