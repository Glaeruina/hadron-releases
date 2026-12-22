//! Les polygones relevés dans melonDS (`vertex_probe.lua`, lignes Y et W), rangés par notre
//! [`Polygon::new`] et triés par notre [`sort_for_drawing`] : drapeaux (translucide, ombres,
//! tampon W) et ordre de la liste dessinée identiques au jeu ? Puis chaque image relevée est
//! dessinée, pour mesurer la durée sur de vraies scènes de CRA (≈ 590 polygones).
//!
//! La mémoire des textures n'est pas relevée : elle est vide ici, et l'image n'est pas encore
//! comparée aux captures (prochain relevé).
//!
//! Sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;
use std::time::Instant;

use hadron_raster::polygon::{Attributes, Polygon, Vertex, final_color};
use hadron_raster::render::{Renderer, Scene, sort_for_drawing};
use hadron_raster::texture::{PALETTE_SIZE, TEXTURE_SIZE, TextureMemory};

fn numbers(field: &str) -> Vec<i32> {
    field
        .split(',')
        .map(|v| v.parse().expect("nombre"))
        .collect()
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("hexadécimal")
}

/// Une ligne Y : le polygone tel que melonDS l'a rangé.
struct SeenPolygon {
    drawn: usize,
    submitted: usize,
    attributes: Attributes,
    count: usize,
    flags: [bool; 3],
}

#[derive(Default)]
struct SeenFrame {
    drawn_count: usize,
    flush: u32,
    disp_cnt: u32,
    polygons: Vec<SeenPolygon>,
    /// Les coins de chaque polygone (par rang dessiné) : (n° du sommet, coin, w nul).
    vertices: BTreeMap<usize, Vec<(usize, Vertex, bool)>>,
}

#[test]
fn probe_polygons_sort_and_draw_like_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Ok(text) = std::fs::read_to_string(format!("{root}traces/vertex_probe.log")) else {
        eprintln!("aucun relevé de sommets : test ignoré.");
        return;
    };
    let mut frames: BTreeMap<String, SeenFrame> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "F" if f.len() > 10 => {
                let frame = frames.entry(f[1].to_string()).or_default();
                frame.drawn_count = f[5].parse().expect("polygones dessinés");
                frame.flush = f[8].parse().expect("FlushAttributes");
                frame.disp_cnt = hex(f[10]);
            }
            "Y" if f.len() > 14 => {
                let bit = |i: usize| f[i] == "1";
                let p = SeenPolygon {
                    drawn: f[2].parse().expect("rang dessiné"),
                    submitted: f[3].parse().expect("rang d'envoi"),
                    attributes: Attributes {
                        attr: hex(f[5]),
                        tex_param: hex(f[6]),
                        tex_palette: hex(f[7]),
                        facing_view: bit(10),
                        w_buffer: bit(12),
                    },
                    count: f[8].parse().expect("nombre de sommets"),
                    flags: [bit(9), bit(13), bit(14)],
                };
                frames.entry(f[1].to_string()).or_default().polygons.push(p);
            }
            "W" if f.len() > 15 => {
                let color5 = numbers(f[9]);
                let color = numbers(f[11]);
                let clip = numbers(f[15]);
                let v = Vertex {
                    x: f[5].parse().expect("x"),
                    y: f[6].parse().expect("y"),
                    color: [color[0], color[1], color[2]],
                    tex: [f[12].parse().expect("s"), f[13].parse().expect("t")],
                    z: f[7].parse().expect("Z"),
                    w: f[8].parse().expect("W"),
                };
                assert_eq!(
                    color5.iter().map(|&c| final_color(c)).collect::<Vec<_>>(),
                    color,
                    "FinalColor, image {}",
                    f[1]
                );
                frames
                    .entry(f[1].to_string())
                    .or_default()
                    .vertices
                    .entry(f[2].parse().expect("rang"))
                    .or_default()
                    .push((f[3].parse().expect("n° du sommet"), v, clip[3] == 0));
            }
            _ => {}
        }
    }

    let texture = vec![0; TEXTURE_SIZE];
    let palette = vec![0; PALETTE_SIZE];
    let memory = TextureMemory::new(&texture, &palette).expect("tailles");
    let mut renderer = Renderer::new();
    let (mut checked, mut sorted_frames) = (0, 0);
    for (name, frame) in &frames {
        if frame.polygons.is_empty() {
            continue;
        }
        // Les polygones dans l'ordre d'envoi, rangés par nous.
        let mut seen: Vec<&SeenPolygon> = frame.polygons.iter().collect();
        seen.sort_by_key(|p| p.submitted);
        let ours: Vec<Polygon> = seen
            .iter()
            .map(|p| {
                let mut corners = frame.vertices.get(&p.drawn).cloned().unwrap_or_default();
                corners.sort_by_key(|c| c.0);
                assert_eq!(corners.len(), p.count, "image {name}, polygone {}", p.drawn);
                let zero_w = corners.iter().any(|c| c.2);
                Polygon::new(
                    p.attributes,
                    corners.into_iter().map(|c| c.1).collect(),
                    zero_w,
                )
            })
            .collect();
        for (p, q) in seen.iter().zip(&ours) {
            assert_eq!(
                [q.translucent, q.shadow_mask, q.shadow],
                p.flags,
                "image {name}, polygone {} : translucide, masque, ombre",
                p.drawn
            );
            checked += 1;
        }

        // L'ordre de la liste dessinée.
        let order = sort_for_drawing(&ours, frame.flush & 1 != 0);
        if seen.len() == frame.drawn_count {
            let drawn: Vec<usize> = order.iter().map(|&i| seen[i].drawn).collect();
            assert_eq!(
                drawn,
                (0..drawn.len()).collect::<Vec<_>>(),
                "image {name} : tri"
            );
            sorted_frames += 1;
        }

        // Le dessin, chronométré.
        let list: Vec<Polygon> = order.iter().map(|&i| ours[i].clone()).collect();
        let mut scene = Scene::new(&list, memory);
        scene.disp3dcnt = frame.disp_cnt;
        let start = Instant::now();
        let out = renderer.render(&scene);
        let spent = start.elapsed();
        let drawn = out.image.pixels.iter().filter(|&&p| p >> 24 != 0).count();
        eprintln!(
            "image {name} : {} polygones, DISP3DCNT {:04X}, {drawn} pixels dessinés, {:.2} ms",
            list.len(),
            frame.disp_cnt,
            spent.as_secs_f64() * 1000.0
        );
    }
    eprintln!("{checked} polygones rangés comme le jeu ; tri identique sur {sorted_frames} images");
    assert!(checked > 1000);
    assert!(sorted_frames > 0);
}
