//! La poussée entre les deux Robos contre le jeu (EXP-021, relevé 1,
//! `tools/bizhawk-lua/push_probe.lua`) : chaque appel de `PushRobos` (`0x020F3F78`) relevé,
//! entrées (ligne `Q` : positions, centres, rayons, sous-états) et positions à la sortie
//! (ligne `q`), rejoué par [`push_apart`].
//!
//! Sans `traces/push_probe.log`, le test l'annonce et se termine.

use std::path::PathBuf;

use hadron_fx::{Fx32, Vec3};
use hadron_sim::push::{Body, push_apart};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

fn vec3(f: &[&str]) -> Vec3 {
    Vec3::from_raw([n(f[0]), n(f[1]), n(f[2])])
}

/// Un Robo d'une ligne `Q`, à partir de son premier champ : position (3), centre (3), rayon,
/// `S + 4`, `S + 9`, `S + 0x32C`.
fn body(f: &[&str]) -> Body {
    assert_eq!(
        n(f[9]),
        0,
        "S + 0x32C non nul : cas « contact » jamais écrit"
    );
    Body {
        position: vec3(&f[0..3]),
        center: vec3(&f[3..6]),
        radius: Fx32::from_raw(n(f[6])),
        holds_other: n(f[7]) == 8,
    }
}

#[test]
fn push_matches_the_game() {
    // Relevé 1 : traversée à la marche ; les 27 écritures de la poussée vues par les guets =
    // 9 pas × 3 mots.
    if let Some((calls, pushes)) = replay("push_probe") {
        assert_eq!((calls, pushes), (51, 9));
    }
    // Relevé 2 (`push_film.lua`) : traversée aller et retour.
    if let Some((calls, pushes)) = replay("push_film") {
        assert_eq!((calls, pushes), (80, 15));
    }
}

/// Rejoue chaque appel d'un relevé ; rend (appels, poussées), `None` s'il est absent.
fn replay(name: &str) -> Option<(usize, usize)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../traces/{name}.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : relevé ignoré.", path.display());
        return None;
    };
    let mut pending: Option<(u32, Body, Body)> = None;
    let (mut calls, mut pushes) = (0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "Q" => pending = Some((n(f[1]) as u32, body(&f[6..16]), body(&f[16..26]))),
            "q" => {
                let (frame, mut a, mut b) = pending.take().expect("une entrée avant la sortie");
                let before = (a.position, b.position);
                push_apart(&mut a, &mut b);
                assert_eq!(a.position, vec3(&f[2..5]), "nous, image {frame}");
                assert_eq!(b.position, vec3(&f[5..8]), "l'adversaire, image {frame}");
                calls += 1;
                if (a.position, b.position) != before {
                    pushes += 1;
                }
            }
            _ => {}
        }
    }
    eprintln!("{name} : {calls} appels identiques, dont {pushes} poussées");
    Some((calls, pushes))
}
