//! La durée du dessin d'une image : 600 polygones de taille moyenne (quadrilatères d'environ
//! 16 × 16 pixels, en perspective, texturés en 256 couleurs, réglages de CRA : texture,
//! mélange alpha, anticrénelage). Budget : ≈ 33 ms (30 images/s, ADR-0012).
//!
//! Ignoré par défaut ; à lancer en mode optimisé :
//! `cargo test -p hadron-raster --release --test tests bench:: -- --ignored --nocapture`

use std::time::Instant;

use hadron_raster::polygon::{Attributes, Polygon, Vertex};
use hadron_raster::render::{Renderer, Scene, sort_for_drawing};
use hadron_raster::texture::{PALETTE_SIZE, TEXTURE_SIZE, TextureMemory};

/// Un petit générateur pseudo-aléatoire (congruentiel), pour une scène toujours la même.
struct Lcg(u32);

impl Lcg {
    fn next(&mut self, below: u32) -> i32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        ((self.0 >> 8) % below) as i32
    }
}

#[test]
#[ignore = "mesure de durée : à lancer en --release"]
fn six_hundred_polygons_fit_the_budget() {
    let mut rng = Lcg(2026);
    let texture: Vec<u8> = (0..TEXTURE_SIZE).map(|i| (i * 7 % 251) as u8).collect();
    let palette: Vec<u8> = (0..PALETTE_SIZE).map(|i| (i * 13 % 256) as u8).collect();
    let memory = TextureMemory::new(&texture, &palette).expect("tailles");

    let polygons: Vec<Polygon> = (0..600)
        .map(|k| {
            let (x, y) = (rng.next(240), rng.next(176));
            let size = 12 + rng.next(9);
            let z = 0x1000 + rng.next(0x8000);
            let corner = |dx: i32, dy: i32, w: i32| Vertex {
                x: x + dx,
                y: y + dy,
                color: [0x1FF, 0x1FF - (k % 200), 0x100],
                tex: [(dx << 4) as i16, (dy << 4) as i16],
                z,
                w,
            };
            Polygon::new(
                Attributes {
                    attr: (31 << 16) | (((k % 64) as u32) << 24),
                    // 256 couleurs, 32 × 32, répété.
                    tex_param: (4 << 26) | (2 << 20) | (2 << 23) | (3 << 16) | (k as u32 * 64),
                    tex_palette: 2,
                    facing_view: true,
                    w_buffer: true,
                },
                vec![
                    corner(0, 0, 0x4000),
                    corner(2, size, 0x5000),
                    corner(size, size + 1, 0x6000),
                    corner(size + 1, 1, 0x4800),
                ],
                false,
            )
        })
        .collect();
    let order = sort_for_drawing(&polygons, false);
    let list: Vec<Polygon> = order.iter().map(|&i| polygons[i].clone()).collect();
    let mut scene = Scene::new(&list, memory);
    scene.disp3dcnt = 0x19;

    let mut renderer = Renderer::new();
    renderer.render(&scene);
    let rounds = 30;
    let start = Instant::now();
    let mut drawn = 0;
    for _ in 0..rounds {
        let out = renderer.render(&scene);
        drawn = out.image.pixels.iter().filter(|&&p| p >> 24 != 0).count();
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds);
    eprintln!("600 polygones, {drawn} pixels couverts : {ms:.2} ms par image");
    assert!(ms < 33.0, "{ms:.2} ms : au-delà du budget");
}
