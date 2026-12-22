//! La bulle contre un triangle (`hadron_sim::collision::Triangle::sweep_sphere`,
//! `0x0203443C`) contre les appels relevés dans le jeu (EXP-018, relevé 3 :
//! `traces/contact_trace.log`, lignes `C` à l'entrée et `c` à la sortie). Chaque ligne porte
//! son triangle : la ROM n'est pas nécessaire. Sans relevé, le test l'annonce et s'arrête.

use std::path::PathBuf;

use hadron_fx::{Fx32, Vec3};
use hadron_sim::collision::Triangle;

#[test]
fn every_recorded_contact_gives_the_same_answer() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(text) = std::fs::read_to_string(root.join("traces/contact_trace.log")) else {
        eprintln!("traces/contact_trace.log absent : test ignoré.");
        return;
    };

    let n = |s: &str| s.parse::<i64>().expect("nombre") as i32;
    let v3 = |f: &[&str], i: usize| Vec3::from_raw([n(f[i]), n(f[i + 1]), n(f[i + 2])]);
    let mut pending = None;
    let (mut contacts, mut misses) = (0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // C;image;départ (3);arrivée (3);rayon;v0 (3);v1 (3);v2 (3);normale (3)
            "C" => {
                let triangle = Triangle {
                    normal: v3(&f, 18),
                    vertices: [v3(&f, 9), v3(&f, 12), v3(&f, 15)],
                };
                let call = (v3(&f, 2), v3(&f, 5), Fx32::from_raw(n(f[8])), triangle);
                pending = Some((f[1].to_string(), call));
            }
            // c;image;réponse;centre (3);distance
            "c" => {
                let (frame, (from, to, radius, triangle)) = pending.take().expect("C avant c");
                let ours = triangle.sweep_sphere(from, to, radius);
                let at = format!(
                    "image {frame}, de {:?} à {:?}, triangle {:?}",
                    from.raw(),
                    to.raw(),
                    triangle.vertices.map(Vec3::raw)
                );
                if n(f[2]) != 4 {
                    assert_eq!(ours, None, "{at} : le jeu ne touche rien");
                    misses += 1;
                    continue;
                }
                let contact = ours.unwrap_or_else(|| panic!("{at} : le jeu touche, pas nous"));
                assert_eq!(contact.center, v3(&f, 3), "{at} : centre");
                assert_eq!(contact.distance.raw(), n(f[6]), "{at} : distance");
                contacts += 1;
            }
            _ => {}
        }
    }
    eprintln!("appels identiques : {contacts} contacts, {misses} sans contact");
    assert!(contacts > 100 && misses > 1000);
}
