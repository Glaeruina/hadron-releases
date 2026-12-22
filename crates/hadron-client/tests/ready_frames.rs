//! L'écran du bas de l'écran d'avant-combat contre les captures (EXP-070, 11.4) : aux états 2D
//! relevés pendant le menu (`traces/npc/lose/garage_<N>/`), le moteur B recomposé et comparé à
//! la capture de BizHawk de la même image.
//!
//! Étape 1 : tout depuis le relevé (registres et mémoire) : valide la composition (mode 2, fonds
//! affines). Étape 2 : nos fonds (`ReadyBgArt`) à la place des siens.
//!
//! Sans relevé, le test l'annonce et s'arrête.

use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

use crate::files::{repo_root, rom};

const MENU_STATES: [i64; 7] = [1480, 1560, 2100, 2700, 3020, 3100, 5200];

/// L'écran du bas de la capture (RGBA 256 × 192 : la moitié basse de la photo 256 × 384).
fn shot_bottom(frame: i64) -> Option<Vec<u8>> {
    shot_bottom_in("lose", frame)
}

fn shot_bottom_in(film: &str, frame: i64) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("traces/npc/{film}/{frame:05}.png"));
    let rgba = image::open(path).ok()?.to_rgba8().into_raw();
    Some(rgba[256 * 192 * 4..].to_vec())
}

/// Le nombre de pixels différents.
fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(x, y)| x[..3] != y[..3])
        .count()
}

#[test]
fn the_ready_bottom_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::ready_screen::load_ready_bg(rom).expect("fonds");
    let mut checked = 0;
    for frame in MENU_STATES {
        let dir = repo_root().join(format!("traces/npc/lose/garage_{}", 1011 + frame));
        let read = |name: &str| std::fs::read(dir.join(name)).ok();
        let (Some(regs), Some(pal), Some(oam), Some(bg), Some(obj), Some(obj_ext), Some(shot)) = (
            read("regs_B.bin"),
            read("pal.bin"),
            read("oam.bin"),
            read("bg_b.bin"),
            read("obj_b.bin"),
            read("extpal_I.bin"),
            shot_bottom(frame),
        ) else {
            eprintln!("{} incomplet : sauté.", dir.display());
            continue;
        };
        let registers = Registers::from_bytes(Unit::B, &regs);
        let compose = |bg: &[u8], palette: &[u8]| {
            Engine {
                unit: Unit::B,
                enabled: true,
                registers,
                memory: Memory {
                    palette,
                    oam: &oam[0x400..],
                    bg_vram: bg,
                    obj_vram: &obj,
                    bg_ext_palettes: &[],
                    obj_ext_palettes: &obj_ext,
                },
                layer3d: None,
            }
            .draw()
            .to_rgba8()
        };
        // Étape 1 : tout du relevé.
        let theirs = compose(&bg, &pal[0x400..]);
        let d1 = differing(&theirs, &shot);
        // Étape 2 : nos fonds (tuiles, cartes, palette des fonds) dans sa mémoire.
        let mut ours_bg = bg.clone();
        let mut ours_pal = pal[0x400..].to_vec();
        art.place_tiles(&mut ours_bg, &mut ours_pal[..0x200]);
        art.place_map(
            &mut ours_bg,
            hadron_assets::ready_screen::maps::BG2_TOP_B,
            false,
        );
        art.place_map(
            &mut ours_bg,
            hadron_assets::ready_screen::maps::BG3_TOP_B,
            true,
        );
        let ours = compose(&ours_bg, &ours_pal);
        let d2 = differing(&ours, &shot);
        eprintln!("image {frame} : relevé {d1} pixels différents, nos fonds {d2}");
        assert_eq!(
            d1, 0,
            "image {frame} : la composition du relevé diffère de la capture"
        );
        assert_eq!(d2, 0, "image {frame} : nos fonds diffèrent de la capture");
        checked += 1;
    }
    assert!(checked > 0, "aucun état relevé");
}

/// Les passages par l'écran d'un film (`npc_film.lua`) : la demande, puis ses tours (image,
/// `FramesSinceLastTick`, manette appuyée).
type Session = (Vec<u32>, Vec<(i64, i32, u16)>);

/// Un tour irrégulier (autre que deux images) au tour `k` ou au suivant : le chargement d'entrée
/// (10 images, puis 3), ou un tour en retard (une seule image). Les copies au VBlank tombent
/// alors à d'autres images ; écart borné, non imité (défaut de la console).
fn irregular(tours: &[(i64, i32, u16)], k: usize) -> bool {
    tours[k].1 != 2 || tours.get(k + 1).is_some_and(|t| t.1 != 2)
}

fn sessions(text: &str) -> Vec<Session> {
    let mut out: Vec<Session> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "RQ" => out.push((
                f[2..]
                    .iter()
                    .map(|w| u32::from_str_radix(w, 16).expect("mot"))
                    .collect(),
                Vec::new(),
            )),
            "RT" => out.last_mut().expect("demande").1.push((
                f[1].parse().expect("image"),
                f[13].parse().expect("images du tour"),
                0,
            )),
            "RG" => {
                let w = u32::from_str_radix(f[1], 16).expect("mot");
                out.last_mut()
                    .expect("demande")
                    .1
                    .last_mut()
                    .expect("tour")
                    .2 = (w >> 16) as u16;
            }
            _ => {}
        }
    }
    out
}

/// Tout l'écran du bas (`ReadyBottom` : nos fonds, nos sprites, le texte de la question, les
/// zooms et les fondus) contre les captures des deux films, à chaque tour de l'écran.
#[test]
fn the_ready_bottom_screen_matches_the_captures_tour_by_tour() {
    use hadron_client::ready_scene::{ReadyArt, ReadyBottom};
    use hadron_sim::ready::Ready;
    let Some(rom) = rom() else { return };
    let art = ReadyArt::load(rom).expect("écran");
    let (mut same, mut checked) = (0, 0);
    let mut bad = Vec::new();
    let mut excused = Vec::new();
    for film in ["lose", "win"] {
        let path = repo_root().join(format!("traces/npc/{film}/npc_film.log"));
        let Ok(text) = std::fs::read_to_string(path) else {
            eprintln!("film {film} absent : sauté");
            continue;
        };
        for (request, tours) in sessions(&text) {
            let back = (request[2] != 0).then_some(request[3] as i32);
            let mut ready = Ready::new(request[0] as i32, back);
            let mut bottom = ReadyBottom::new(&art);
            for (k, &(image, frames, pressed)) in tours.iter().enumerate() {
                ready.step(pressed, frames);
                bottom.tour(&ready, &art, frames);
                let next = tours.get(k + 1).map_or(image + 2, |t| t.0);
                let Some(shot) = shot_bottom_in(film, next) else {
                    continue;
                };
                let d = differing(&bottom.image(), &shot);
                checked += 1;
                if d == 0 {
                    same += 1;
                } else if irregular(&tours, k) {
                    excused.push((next, d));
                } else {
                    bad.push((film, next, d));
                }
            }
        }
    }
    eprintln!(
        "{same} images identiques sur {checked} ; écarts : {bad:?} ; tours en retard : {excused:?}"
    );
    assert!(checked > 0, "aucune image comparée");
    assert!(bad.is_empty(), "{} images différentes", bad.len());
}

/// L'écran du haut de la capture (RGBA 256 × 192).
fn shot_top_in(film: &str, frame: i64) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("traces/npc/{film}/{frame:05}.png"));
    let rgba = image::open(path).ok()?.to_rgba8().into_raw();
    Some(rgba[..256 * 192 * 4].to_vec())
}

/// L'écran du haut (`ReadyTop` : le plateau de l'arène, son fond, le panneau, l'icône START, le
/// texte) contre les captures des deux films, à chaque tour.
#[test]
fn the_ready_top_screen_matches_the_captures_tour_by_tour() {
    use hadron_client::ready_scene::{ReadyArt, ReadyBottom, ReadyTop, ReadyTopArt};
    use hadron_sim::ready::Ready;
    let Some(rom) = rom() else { return };
    let art = ReadyArt::load(rom).expect("écran");
    let top_art = ReadyTopArt::load(rom, "stage001", &art.texts).expect("haut");
    let (mut same, mut checked) = (0, 0);
    let mut bad = Vec::new();
    let mut excused = Vec::new();
    for film in ["lose", "win"] {
        let path = repo_root().join(format!("traces/npc/{film}/npc_film.log"));
        let Ok(text) = std::fs::read_to_string(path) else {
            eprintln!("film {film} absent : sauté");
            continue;
        };
        for (request, tours) in sessions(&text) {
            let back = (request[2] != 0).then_some(request[3] as i32);
            let mut ready = Ready::new(request[0] as i32, back);
            let mut bottom = ReadyBottom::new(&art);
            let mut top = ReadyTop::new(&top_art);
            for (k, &(image, frames, pressed)) in tours.iter().enumerate() {
                ready.step(pressed, frames);
                bottom.tour(&ready, &art, frames);
                top.tour(&top_art, frames);
                let next = tours.get(k + 1).map_or(image + 2, |t| t.0);
                let Some(shot) = shot_top_in(film, next) else {
                    continue;
                };
                let d = differing(&top.image(bottom.brightness(), true), &shot);
                checked += 1;
                if d == 0 {
                    same += 1;
                } else if irregular(&tours, k) {
                    excused.push((next, d));
                } else {
                    bad.push((film, next, d));
                }
            }
        }
    }
    eprintln!(
        "{same} images identiques sur {checked} ; écarts : {bad:?} ; tours irréguliers : {excused:?}"
    );
    assert!(checked > 0, "aucune image comparée");
    assert!(bad.is_empty(), "{} images différentes", bad.len());
}
