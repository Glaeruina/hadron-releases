//! Nos moteurs 2D (`hadron_raster::engine2d`) sur l'état 2D du jeu, comparés aux deux écrans
//! du jeu, pixel par pixel sur l'écran entier (EXP-040, palier B ; relevé
//! `tools/bizhawk-lua/probe2d.lua`, 15 images du film des jambes Standard dans `stage018`,
//! `stage030` et `stage009`).
//!
//! Image : on donne à nos moteurs exactement ce que le jeu avait en mémoire à la fin de
//! l'image N (registres, palettes, OAM, mémoire des fonds et des sprites, palettes étendues),
//! et on compare l'écran qu'ils dessinent à la capture de l'image N + 1 (BizHawk : les lignes
//! de N + 1 sont dessinées avec l'état de la fin de N, `[CRA][CONFIRMÉ EXP-040]`, palier A).
//! - **Écran du bas** : le moteur B seul.
//! - **Écran du haut** : le moteur A, avec l'image 3D à la place de BG0. Pour `stage018`, la
//!   3D est celle que notre rastériseur dessine à partir des polygones du jeu de la même image
//!   (relevé `raster_probe`, `tests/common`), elle-même identique au jeu (EXP-038). Pour
//!   `stage030` et `stage009`, nous n'avons pas les polygones du jeu de ces images : l'écran
//!   du haut entier s'y vérifie avec **notre** 3D (`SoftwareScene`), dans le banc des arènes
//!   de `hadron-client` (`tests/arena_frames.rs`, qui rejoue le film) ; ici, il n'est dessiné
//!   que sans 3D, à titre indicatif (voir [`compare_without_3d`]).
//!
//! Couleurs comparées en 8 bits, tels que BizHawk les écrit. Planches (jeu | nous | écarts)
//! dans `CARGO_TARGET_TMPDIR` (`screen2d-<scène>-<N>-<haut|bas>.png`).
//!
//! Sans relevé, le test l'annonce et s'arrête.

use crate::common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{read_raster_probe, render_probe_frame};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_raster::render::{Image, Renderer};

/// Le dossier des relevés 2D.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../traces/probe2d/");

/// Un relevé : la scène, l'image N, et ses fichiers.
struct Probe {
    scene: String,
    frame: i64,
    dir: PathBuf,
}

/// Les relevés présents, dans l'ordre (scène, image).
fn probes() -> Vec<Probe> {
    let Ok(entries) = std::fs::read_dir(ROOT) else {
        return Vec::new();
    };
    let mut out: Vec<Probe> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().join("etat.txt").exists())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (scene, frame) = name.rsplit_once('_')?;
            Some(Probe {
                scene: scene.to_owned(),
                frame: frame.parse().ok()?,
                dir: e.path(),
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.scene, a.frame).cmp(&(&b.scene, b.frame)));
    out
}

fn read(dir: &Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap_or_default()
}

/// `POWCNT1` lu dans `etat.txt` (ligne `G;POWCNT1;valeur`).
fn powcnt1(dir: &Path) -> u32 {
    let text = std::fs::read_to_string(dir.join("etat.txt")).expect("etat.txt");
    text.lines()
        .find_map(|l| l.strip_prefix("G;POWCNT1;"))
        .and_then(|v| u32::from_str_radix(v.trim(), 16).ok())
        .expect("POWCNT1")
}

/// Le bilan d'un écran.
#[derive(Clone, Copy, Debug, Default)]
struct Report {
    /// Pixels comparés, dont identiques.
    compared: usize,
    same: usize,
    /// Pixels différents sur un pixel 3D (alpha 31, alpha 1 à 30) ou sans 3D.
    off_opaque3d: usize,
    off_partial3d: usize,
    off_2d: usize,
    /// Plus grand écart (8 bits, sur un canal).
    worst: u8,
    /// Pixels 3D d'alpha 1 à 30 (bords anticrénelés, polygones translucides) comparés, dont
    /// identiques : le mélange de la 3D avec la 2D selon son alpha.
    partial3d: usize,
    partial3d_same: usize,
}

impl Report {
    fn add(&mut self, r: &Report) {
        self.compared += r.compared;
        self.same += r.same;
        self.off_opaque3d += r.off_opaque3d;
        self.off_partial3d += r.off_partial3d;
        self.off_2d += r.off_2d;
        self.worst = self.worst.max(r.worst);
        self.partial3d += r.partial3d;
        self.partial3d_same += r.partial3d_same;
    }
}

/// Compare `ours` à `game` (RGBA, 256 × 192) sur les pixels où `keep` est vrai ; écrit la
/// planche (jeu | nous | écarts : gris identique, rouge écart sur la 3D opaque, orange sur
/// une 3D d'alpha intermédiaire, bleu sur la 2D seule, noir non comparé).
fn compare(
    game: &[u8],
    ours: &[u8],
    alpha3d: Option<&Image>,
    keep: impl Fn(usize) -> bool,
    sheet: &Path,
) -> Report {
    let mut r = Report::default();
    let mut out = vec![0u8; 3 * 256 * 192 * 4];
    for i in 0..256 * 192 {
        let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
        let a = alpha3d.map_or(0, |img| (img.pixels[i] >> 24) & 0x1F);
        let delta = (0..3).map(|c| g[c].abs_diff(o[c])).max().unwrap_or(0);
        let diff = if !keep(i) {
            [0, 0, 0]
        } else {
            r.compared += 1;
            if (1..31).contains(&a) {
                r.partial3d += 1;
                r.partial3d_same += usize::from(delta == 0);
            }
            if delta == 0 {
                r.same += 1;
                let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
                [grey; 3]
            } else {
                r.worst = r.worst.max(delta);
                match a {
                    31 => {
                        r.off_opaque3d += 1;
                        [255, 0, 0]
                    }
                    0 => {
                        r.off_2d += 1;
                        [0, 80, 255]
                    }
                    _ => {
                        r.off_partial3d += 1;
                        [255, 160, 0]
                    }
                }
            }
        };
        let (x, y) = (i % 256, i / 256);
        for (panel, px) in [[g[0], g[1], g[2]], [o[0], o[1], o[2]], diff]
            .iter()
            .enumerate()
        {
            let j = 4 * (y * 768 + panel * 256 + x);
            out[j..j + 3].copy_from_slice(px);
            out[j + 3] = 255;
        }
    }
    image::save_buffer(sheet, &out, 768, 192, image::ExtendedColorType::Rgba8).expect("planche");
    r
}

/// Sans 3D, l'écran du haut ne se compare que là où la capture montre la 2D seule. On ne le
/// sait pas : on garde les pixels où notre écran sans 3D est égal à la capture **ou** où la
/// 2D est seule à coup sûr (pixel de sprite du HUD), et l'on ne compte que ceux-là. Ce chiffre
/// ne prouve donc rien sur le fond caché par la 3D ; il montre seulement que la 2D visible
/// (fond de l'arène hors des Robos et du décor, étiquettes) tombe juste.
fn compare_without_3d(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 192)
        .filter(|&i| game[4 * i..4 * i + 3] == ours[4 * i..4 * i + 3])
        .count()
}

/// Un moteur et sa mémoire, depuis un relevé.
struct Unit2d {
    registers: Registers,
    palette: Vec<u8>,
    oam: Vec<u8>,
    bg_vram: Vec<u8>,
    obj_vram: Vec<u8>,
    bg_ext: Vec<u8>,
}

impl Unit2d {
    fn load(dir: &Path, unit: Unit) -> Self {
        let pal = read(dir, "pal.bin");
        let oam = read(dir, "oam.bin");
        let (regs, base, bg, obj, ext) = match unit {
            Unit::A => ("regs_A.bin", 0, "bg_a.bin", "obj_a.bin", ""),
            // La banque H en palettes étendues des fonds de B (VRAMCNT_H = 0x82).
            Unit::B => ("regs_B.bin", 0x400, "bg_b.bin", "obj_b.bin", "extpal_H.bin"),
        };
        Self {
            registers: Registers::from_bytes(unit, &read(dir, regs)),
            palette: pal.get(base..base + 0x400).unwrap_or_default().to_vec(),
            oam: oam.get(base..base + 0x400).unwrap_or_default().to_vec(),
            bg_vram: read(dir, bg),
            obj_vram: read(dir, obj),
            bg_ext: if ext.is_empty() {
                Vec::new()
            } else {
                read(dir, ext)
            },
        }
    }

    fn engine<'a>(&'a self, unit: Unit, enabled: bool, layer3d: Option<&'a Image>) -> Engine<'a> {
        Engine {
            unit,
            enabled,
            registers: self.registers,
            memory: Memory {
                palette: &self.palette,
                oam: &self.oam,
                bg_vram: &self.bg_vram,
                obj_vram: &self.obj_vram,
                bg_ext_palettes: &self.bg_ext,
                obj_ext_palettes: &[],
            },
            layer3d,
        }
    }
}

#[test]
fn engines_draw_both_game_screens() {
    let probes = probes();
    if probes.is_empty() {
        eprintln!("traces/probe2d/ sans relevé : test ignoré.");
        return;
    }
    // La 3D de l'arène de test : les polygones du jeu des mêmes images, dessinés par nous.
    let mut images3d: BTreeMap<i64, Image> = BTreeMap::new();
    if let Some(frames) = read_raster_probe() {
        let mut renderer = Renderer::new();
        for (&n, seen) in &frames {
            if let Some((image, _)) = render_probe_frame(&mut renderer, n, seen) {
                images3d.insert(n, image);
            }
        }
    } else {
        eprintln!("traces/probe/raster_probe.log absent : écran du haut sans 3D.");
    }

    let out_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (mut bottom_total, mut top_total) = (Report::default(), Report::default());
    let mut timing = Duration::ZERO;
    let mut draws = 0u32;
    for probe in &probes {
        let shot = image::open(probe.dir.join("shot.png"))
            .expect("shot.png")
            .to_rgba8()
            .into_raw();
        assert_eq!(shot.len(), 256 * 384 * 4, "capture de 256 × 384");
        let power = powcnt1(&probe.dir);
        // Bit 15 : moteur A sur l'écran du haut ; bits 1 et 9 : moteurs allumés.
        let a_on_top = power & 0x8000 != 0;
        let (top_shot, bottom_shot) = shot.split_at(256 * 192 * 4);
        let (shot_a, shot_b) = if a_on_top {
            (top_shot, bottom_shot)
        } else {
            (bottom_shot, top_shot)
        };
        let tag = format!("{}-{}", probe.scene, probe.frame);

        // Moteur B.
        let b = Unit2d::load(&probe.dir, Unit::B);
        let engine = b.engine(Unit::B, power & 0x200 != 0, None);
        let start = Instant::now();
        let screen_b = engine.draw();
        timing += start.elapsed();
        draws += 1;
        let sheet = out_dir.join(format!("screen2d-{tag}-bas.png"));
        let rb = compare(shot_b, &screen_b.to_rgba8(), None, |_| true, &sheet);
        bottom_total.add(&rb);

        // Moteur A (avec la 3D si nous l'avons).
        let a = Unit2d::load(&probe.dir, Unit::A);
        let layer3d = (probe.scene == "leg_leg001")
            .then(|| images3d.get(&probe.frame))
            .flatten();
        let engine = a.engine(Unit::A, power & 0x2 != 0, layer3d);
        let start = Instant::now();
        let screen_a = engine.draw();
        timing += start.elapsed();
        draws += 1;
        let ours_a = screen_a.to_rgba8();
        let sheet = out_dir.join(format!("screen2d-{tag}-haut.png"));
        let top = if layer3d.is_some() {
            let ra = compare(shot_a, &ours_a, layer3d, |_| true, &sheet);
            top_total.add(&ra);
            format!(
                "haut {} / {} ({:.3} %), dont 3D partielle {} / {} ; écarts : 3D opaque {}, \
                 3D partielle {}, 2D {}, pire {}",
                ra.same,
                ra.compared,
                100.0 * ra.same as f64 / ra.compared as f64,
                ra.partial3d_same,
                ra.partial3d,
                ra.off_opaque3d,
                ra.off_partial3d,
                ra.off_2d,
                ra.worst
            )
        } else {
            compare(shot_a, &ours_a, None, |_| true, &sheet);
            format!(
                "haut sans 3D : {} pixels égaux à la capture (2D visible)",
                compare_without_3d(shot_a, &ours_a)
            )
        };
        eprintln!(
            "{tag} : bas {} / {} ({:.3} %), pire {} ; {top}",
            rb.same,
            rb.compared,
            100.0 * rb.same as f64 / rb.compared as f64,
            rb.worst,
        );
    }
    eprintln!(
        "écran du bas : {} / {} pixels identiques ; écran du haut (avec 3D) : {} / {} ; \
         planches dans {}",
        bottom_total.same,
        bottom_total.compared,
        top_total.same,
        top_total.compared,
        out_dir.display()
    );
    eprintln!(
        "durée moyenne d'un écran 2D : {:.3} ms ({draws} écrans)",
        timing.as_secs_f64() * 1000.0 / f64::from(draws)
    );
    assert_eq!(
        bottom_total.same, bottom_total.compared,
        "écran du bas : des pixels diffèrent"
    );
    assert_eq!(
        top_total.same, top_total.compared,
        "écran du haut : des pixels diffèrent"
    );
}
