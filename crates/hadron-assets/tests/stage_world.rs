//! Le monde des collisions de chaque arène relevée (EXP-036, relevé 1 :
//! `traces/stage_world_<arène>.log`, lignes `E` et `T`, vidées au premier balayage) contre
//! celui que construit `load_collision_world` depuis le fichier que nomme la fiche. Mot pour
//! mot, comme `collision_world.rs` pour le garage (EXP-018).
//!
//! On compare tout ce qui peut différer : objet, nombre de triangles, boîte, et pour chaque
//! triangle sa normale et ses trois sommets. Les arènes penchées vérifient la formule des
//! normales hors des axes. Sans ROM ou sans relevé, l'arène est sautée (et le test le dit).

use hadron_assets::{load_collision_world, load_stage};

use crate::files::{repo_root, rom};

/// Les champs d'une ligne du relevé, après la lettre.
fn fields(line: &str) -> Vec<i32> {
    line.split(';')
        .skip(1)
        .map(|v| v.parse::<i64>().expect("nombre") as i32)
        .collect()
}

#[test]
fn every_recorded_world_matches_the_game_word_for_word() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };

    let mut arenas = 0;
    for name in hadron_assets::stage_names(rom) {
        let path = root.join(format!("traces/stage_world_{name}.log"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let layout = load_stage(rom, &name).expect("fiche");
        let world = load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");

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
        assert_eq!(
            world.objects.len(),
            entries.len(),
            "{name} : nombre d'objets"
        );

        let mut checked = 0;
        for (object, entry) in world.objects.iter().zip(&entries) {
            // Colonnes : entrée, objet, nombre, liste, min (3), max (3).
            let at = format!("{name}, entrée {} ({})", entry[0], object.name);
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
        assert_eq!(checked, triangles.len(), "{name} : tous les triangles");
        eprintln!(
            "{name} : {} objets, {checked} triangles identiques",
            entries.len()
        );
        arenas += 1;
    }
    eprintln!("{arenas} arènes comparées");
}
