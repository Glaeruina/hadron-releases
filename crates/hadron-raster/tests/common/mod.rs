//! Ce que les bancs partagent : la lecture du relevé `tools/bizhawk-lua/raster_probe.lua`
//! (polygones, registres du dessin et mémoire vidéo des textures de quelques images du jeu)
//! et son dessin par notre rastériseur (EXP-038, palier 3 ; EXP-040, palier B).

use std::collections::BTreeMap;

use hadron_raster::polygon::{Attributes, Polygon, Vertex};
use hadron_raster::render::{Image, Renderer, Scene};
use hadron_raster::texture::{PALETTE_SIZE, TEXTURE_SIZE, TextureMemory};

/// Le dossier des relevés de la 3D (`traces/probe/`).
pub const PROBE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../traces/probe/");

/// Le dossier du relevé lu : `HADRON_PROBE_DIR` (terminé par « / »), sinon [`PROBE_ROOT`] ; son
/// carnet : `HADRON_PROBE_LOG`, sinon `raster_probe.log` (le même format que celui de
/// `npc_launch_draw.lua`, M6-c0).
pub fn probe_dir() -> String {
    std::env::var("HADRON_PROBE_DIR").unwrap_or_else(|_| PROBE_ROOT.to_owned())
}

fn numbers(field: &str) -> Vec<i32> {
    field
        .split(',')
        .map(|v| v.parse().expect("nombre"))
        .collect()
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("hexadécimal")
}

fn hex_list(field: &str) -> Vec<u32> {
    field.split(',').map(hex).collect()
}

/// Les registres du dessin d'une image (ligne R, copies « du dessin ») : DISP3DCNT,
/// CLEAR_COLOR, CLEAR_DEPTH, ALPHA_TEST_REF, table toon, couleurs de contour.
pub type Registers = (u32, u32, u32, u32, Vec<u32>, Vec<u32>);

/// Ce que la puce avait à dessiner pour une image.
#[derive(Default)]
pub struct Seen {
    pub registers: Option<Registers>,
    /// Les polygones dessinés, par rang : attributs et nombre de coins.
    pub polygons: BTreeMap<usize, (Attributes, usize)>,
    /// Leurs coins : (n° du sommet, coin, w nul).
    pub vertices: BTreeMap<usize, Vec<(usize, Vertex, bool)>>,
}

/// Les images du relevé `raster_probe.log`, par numéro d'image ; `None` sans relevé.
pub fn read_raster_probe() -> Option<BTreeMap<i64, Seen>> {
    let log = std::env::var("HADRON_PROBE_LOG").unwrap_or_else(|_| "raster_probe.log".to_owned());
    let text = std::fs::read_to_string(format!("{}{log}", probe_dir())).ok()?;
    let mut frames: BTreeMap<i64, Seen> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let frame = || f[1].parse::<i64>().expect("image");
        match f[0] {
            "R" if f.len() > 14 => {
                frames.entry(frame()).or_default().registers = Some((
                    hex(f[3]),
                    hex(f[6]),
                    hex(f[7]),
                    f[10].parse().expect("ALPHA_TEST_REF"),
                    hex_list(f[12]),
                    hex_list(f[14]),
                ));
            }
            "Y" if f.len() > 14 => {
                let bit = |i: usize| f[i] == "1";
                let attributes = Attributes {
                    attr: hex(f[5]),
                    tex_param: hex(f[6]),
                    tex_palette: hex(f[7]),
                    facing_view: bit(10),
                    w_buffer: bit(12),
                };
                let count = f[8].parse().expect("coins");
                frames
                    .entry(frame())
                    .or_default()
                    .polygons
                    .insert(f[2].parse().expect("rang"), (attributes, count));
            }
            "W" if f.len() > 15 => {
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
                frames
                    .entry(frame())
                    .or_default()
                    .vertices
                    .entry(f[2].parse().expect("rang"))
                    .or_default()
                    .push((f[3].parse().expect("n°"), v, clip[3] == 0));
            }
            _ => {}
        }
    }
    Some(frames)
}

/// L'image `n` du relevé dessinée par notre rastériseur, et son nombre de polygones ; `None`
/// si l'image n'a pas de registres relevés.
pub fn render_probe_frame(renderer: &mut Renderer, n: i64, seen: &Seen) -> Option<(Image, usize)> {
    let (disp, clear_color, clear_depth, alpha_ref, toon, edge) = seen.registers.as_ref()?;
    // La mémoire vidéo de l'image (palettes relevées sur 96 Kio : le reste lit 0).
    let root = probe_dir();
    let texture = std::fs::read(format!("{root}vram/{n}_tex.bin")).expect("textures");
    let mut palette = std::fs::read(format!("{root}vram/{n}_pal.bin")).expect("palettes");
    palette.resize(PALETTE_SIZE, 0);
    assert_eq!(texture.len(), TEXTURE_SIZE);
    let memory = TextureMemory::new(&texture, &palette).expect("tailles");

    // Les polygones dans l'ordre de la liste dessinée (le rang relevé).
    let list: Vec<Polygon> = seen
        .polygons
        .iter()
        .map(|(rank, (attributes, count))| {
            let mut corners = seen.vertices.get(rank).cloned().unwrap_or_default();
            corners.sort_by_key(|c| c.0);
            assert_eq!(corners.len(), *count);
            let zero_w = corners.iter().any(|c| c.2);
            Polygon::new(
                *attributes,
                corners.into_iter().map(|c| c.1).collect(),
                zero_w,
            )
        })
        .collect();
    // (L'ordre de dessin lui-même est vérifié par `probe_frames.rs`, depuis l'ordre d'envoi.)

    let mut scene = Scene::new(&list, memory);
    scene.disp3dcnt = *disp;
    scene.clear_color = *clear_color;
    scene.clear_depth = *clear_depth;
    scene.alpha_test_ref = *alpha_ref;
    for (k, v) in toon.iter().enumerate().take(32) {
        scene.toon_table[k] = *v as u16;
    }
    for (k, v) in edge.iter().enumerate().take(8) {
        scene.edge_colors[k] = *v as u16;
    }
    let image = renderer.render(&scene).image.clone();
    Some((image, list.len()))
}
