//! La projection et la caméra au bit près, contre le relevé `tools/bizhawk-lua/matrix_probe.lua`
//! (EXP-038, palier 3 : film des jambes Standard, garage compris).
//!
//! Image : à chaque entrée dans le calcul de la projection (ligne `P`) et de la caméra (`L`),
//! le relevé a noté ce que le jeu donne ; à la sortie (`p`, `l`), ce qu'il obtient. Nous
//! refaisons le calcul avec les mêmes entrées.
//!
//! Sans relevé, le test l'annonce et s'arrête.

use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};

fn ints(fields: &[&str]) -> Vec<i32> {
    fields.iter().map(|v| v.parse().expect("nombre")).collect()
}

#[test]
fn projections_and_cameras_match_the_game() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../traces/probe/matrix_probe.log"
    );
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("traces/probe/matrix_probe.log absent : test ignoré.");
        return;
    };
    let (mut projections, mut cameras) = (0, 0);
    let mut pending_p: Option<[i32; 16]> = None;
    let mut pending_l: Option<[i32; 12]> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            // P;image;appelant;sin;cos;aspect;proche;lointain;w;envoi;sortie
            "P" => {
                let a = ints(&f[3..9]);
                let lens = Lens {
                    sin: Fx32::from_raw(a[0]),
                    cos: Fx32::from_raw(a[1]),
                    aspect: Fx32::from_raw(a[2]),
                    near: Fx32::from_raw(a[3]),
                    far: Fx32::from_raw(a[4]),
                };
                pending_p = Some(perspective_w(&lens, Fx32::from_raw(a[5])));
            }
            // p;image;sortie;16 mots
            "p" => {
                let ours = pending_p.take().expect("ligne P avant p");
                assert_eq!(ours.to_vec(), ints(&f[3..19]), "projection, image {}", f[1]);
                projections += 1;
            }
            // L;image;appelant;œil (3);haut (3);cible (3);envoi;sortie
            "L" => {
                let a = ints(&f[3..12]);
                let v = |i: usize| Vec3::from_raw([a[i], a[i + 1], a[i + 2]]);
                pending_l = Some(look_at(v(0), v(3), v(6)));
            }
            // l;image;sortie;12 mots
            "l" => {
                let ours = pending_l.take().expect("ligne L avant l");
                assert_eq!(ours.to_vec(), ints(&f[3..15]), "caméra, image {}", f[1]);
                cameras += 1;
            }
            _ => {}
        }
    }
    eprintln!("{projections} projections et {cameras} caméras identiques au jeu");
    assert!(projections > 600 && cameras > 600);
}
