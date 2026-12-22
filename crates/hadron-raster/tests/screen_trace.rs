//! La place à l'écran et la profondeur de chaque sommet, au bit près, contre la table des
//! sommets de melonDS (EXP-038, palier 3 ; relevés `vertex_probe.lua` et `vertices_film.lua`).
//!
//! Image : pour chaque sommet, le relevé donne sa position après la matrice de découpe (ce
//! qui entre) et sa place à l'écran, sa place fine, sa profondeur et son w normalisé (ce qui
//! sort). On refait le calcul et on compare. Les sommets créés par la découpe (« coupés ») ont
//! été calculés par la découpe elle-même : leur place est comparée aussi, leur entrée étant
//! leur propre position après découpe.
//!
//! Sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_raster::screen::{Viewport, depths, place};

/// Un sommet relevé : position après la matrice de découpe, place, place fine, profondeur,
/// w normalisé.
struct Seen {
    clip: [i32; 4],
    at: [u32; 2],
    fine: [u32; 2],
    z: u32,
    w: u32,
}

fn numbers<T: std::str::FromStr>(field: &str) -> Vec<T>
where
    T::Err: std::fmt::Debug,
{
    field
        .split(',')
        .map(|v| v.parse().expect("nombre"))
        .collect()
}

#[test]
fn vertices_land_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let traces: Vec<String> = [
        "traces/vertex_probe.log",
        "traces/shots/leg_leg001_vertices.log",
    ]
    .iter()
    .filter_map(|p| std::fs::read_to_string(format!("{root}{p}")).ok())
    .collect();
    if traces.is_empty() {
        eprintln!("aucun relevé de sommets : test ignoré.");
        return;
    }
    let viewport = Viewport::full();
    let (mut vertices, mut polygons) = (0, 0);
    for text in &traces {
        // Le tampon W de chaque relevé (`FlushAttributes`, ligne F, champ 8) et les sommets
        // de chaque polygone, dans l'ordre.
        let mut w_buffer: BTreeMap<String, bool> = BTreeMap::new();
        let mut polys: BTreeMap<(String, i64), Vec<Seen>> = BTreeMap::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split(';').collect();
            match f[0] {
                "F" if f.len() > 8 => {
                    let flush: u32 = f[8].parse().expect("FlushAttributes");
                    w_buffer.insert(f[1].to_string(), flush & 2 != 0);
                }
                "W" if f.len() > 16 => {
                    let clip: Vec<i32> = numbers(f[15]);
                    let fine: Vec<u32> = numbers(f[16]);
                    let seen = Seen {
                        clip: [clip[0], clip[1], clip[2], clip[3]],
                        at: [f[5].parse().expect("x"), f[6].parse().expect("y")],
                        fine: [fine[0], fine[1]],
                        z: f[7].parse().expect("Z"),
                        w: f[8].parse().expect("W"),
                    };
                    let rank = f[2].parse().expect("rang");
                    polys
                        .entry((f[1].to_string(), rank))
                        .or_default()
                        .push(seen);
                }
                _ => {}
            }
        }
        for ((frame, rank), seen) in &polys {
            let wb = *w_buffer.get(frame).expect("ligne F");
            let clips: Vec<[i32; 4]> = seen.iter().map(|s| s.clip).collect();
            let ours = depths(&clips, wb);
            for (k, s) in seen.iter().enumerate() {
                let p = place(s.clip, &viewport);
                let tag = format!("image {frame}, polygone {rank}, sommet {k}");
                assert_eq!([p.x, p.y], s.at, "{tag} : place");
                assert_eq!(p.fine, s.fine, "{tag} : place fine");
                assert_eq!((ours[k].z, ours[k].w), (s.z, s.w), "{tag} : profondeur");
                vertices += 1;
            }
            polygons += 1;
        }
    }
    eprintln!("{polygons} polygones, {vertices} sommets : place et profondeur identiques au jeu");
    assert!(vertices > 1000);
}
