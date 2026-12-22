//! *Polish Robo* : le Robo de l'établi contre le jeu (EXP-067, Garage, G5 partie d4) : les
//! films de l'établi rejoués par `hadron_sim::garage::Garage`, et `ShownRobo::load_polish`
//! (socle `DIO_BRUSH`, pose n° 12, saleté au niveau des taches du moment) reposé par les
//! pivots et vu par la caméra de l'établi ; à chaque relevé de la puce de
//! `garage_cus_view.lua`, nos polygones contre ceux du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{DirtLevels, Loadout};
use hadron_client::garage_polish_view::{
    FramingSheet, PolishCamera, PolishFramings, PolishSkeleton, hit_boxes, polish_joints,
    polish_offset,
};
use hadron_client::garage_robo::ShownRobo;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Garage;
use hadron_sim::garage::polish::{BODY_SPOTS, Gloss, Polish, Wiggle};
use hadron_sim::part_view::MenuCamera;

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::garage_data_oam::input;
use crate::garage_polish_oam::{FILMS, FilmPicker, film_target, polish_lines};
use crate::polys::{compare, read_game};

/// Un tour de l'établi : sa fin, le Robo, sa saleté, ses pivots et la caméra.
struct Drawn {
    flushed: i64,
    /// L'établi est ouvert à ce tour.
    open: bool,
    loadout: [String; 5],
    dirt: DirtLevels,
    wiggle: [Wiggle; 20],
    camera: MenuCamera,
    gloss: Option<[i32; 3]>,
}

/// La saleté montrée : le niveau de chaque tache, rangé par pièce.
fn dirt_of(polish: &Polish) -> DirtLevels {
    let level = |s: usize| polish.segments.save_level(s) as u8;
    DirtLevels {
        body: BODY_SPOTS.map(level),
        gun: level(6),
        bomb: level(4),
        pod: level(11),
        legs: [level(8), level(10)],
    }
}

fn replay(rom: &hadron_rom::Rom, film: &str, cloths: bool) -> Option<Vec<Drawn>> {
    let text = std::fs::read_to_string(
        repo_root()
            .join("traces/menus/garage")
            .join(film)
            .join("garage.log"),
    )
    .ok()?;
    let (_, unlock, flags, sessions) = read_log(&text);
    let (mut parts, _) = film_parts(rom, &flags, unlock);
    if cloths {
        parts.cloths = [parts.cloths[0], 1, 2];
        parts.wear = 340;
    }
    let lines = polish_lines(&text);
    let mut out = Vec::new();
    let mut at = 0;
    for tours in &sessions {
        let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
        let mut pad = Pad::default();
        let mut cam: Option<(PolishCamera, PolishFramings, PolishSkeleton, [String; 5])> = None;
        for k in 0..tours.len() {
            let touch = input(&mut pad, tours, k);
            let p = &tours[k].touch;
            let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
            let mut picker = FilmPicker(film_target(&lines, at + k));
            garage.tour_picking(&mut pad, touch, delta, tours[k].frames, &mut picker);
            let t = &tours[k];
            let flushed = t.flushed.unwrap_or(t.image + i64::from(t.frames));
            let Some(polish) = &garage.polish else {
                cam = None;
                out.push(Drawn {
                    flushed,
                    open: false,
                    loadout: Default::default(),
                    dirt: DirtLevels::CLEAN,
                    wiggle: Default::default(),
                    camera: MenuCamera::default(),
                    gloss: None,
                });
                continue;
            };
            let (c, framings, skeleton, names) = cam.get_or_insert_with(|| {
                let n: [String; 5] = std::array::from_fn(|s| {
                    garage.parts.catalogs[s].lines[garage.polish_lines[s]]
                        .file
                        .clone()
                });
                let loadout = loadout_of(&n);
                let sheet = FramingSheet::load(rom, &loadout.body).unwrap();
                let boxes = hit_boxes(rom, &loadout).unwrap();
                let joints = polish_joints(rom, &loadout.body).unwrap();
                let offset = polish_offset(rom, &loadout.body, &joints).unwrap();
                let framings = PolishFramings::new(&loadout, &sheet, &boxes, offset);
                let skeleton = PolishSkeleton::load(rom, &loadout.body).unwrap();
                (PolishCamera::open(&framings), framings, skeleton, n)
            });
            let joints = skeleton.matrices(&polish.wiggle);
            c.tour(polish, framings, &joints, tours[k].frames);
            out.push(Drawn {
                flushed,
                open: true,
                loadout: names.clone(),
                dirt: dirt_of(polish),
                wiggle: polish.wiggle,
                camera: c.cam,
                gloss: (polish.gloss.flags & Gloss::SHOWN != 0).then_some(polish.gloss.pos),
            });
        }
        at += tours.len();
    }
    Some(out)
}

fn loadout_of(n: &[String; 5]) -> Loadout {
    Loadout {
        body: n[0].clone(),
        gun: n[1].clone(),
        bomb: n[2].clone(),
        pod: n[3].clone(),
        legs: n[4].clone(),
    }
}

#[test]
fn the_polish_robo_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let (mut same, mut total, mut dumps, mut extra, mut shown) = (0, 0, 0, 0, 0);
    for (film, cloths) in FILMS {
        let Some(drawn) = replay(rom, film, cloths) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let Ok(log) = std::fs::read_to_string(
            repo_root()
                .join("traces/menus/garage")
                .join(format!("{film}_view"))
                .join("garage_cus_view.log"),
        ) else {
            eprintln!("{film}_view absent : test ignoré.");
            return;
        };
        let game = hadron_formats::read_save(
            &std::fs::read(repo_root().join("traces/save/sram.bin")).expect("sauvegarde"),
        )
        .expect("sauvegarde")
        .game
        .expect("partie");
        let garage_diorama = crate::garage_replay::diorama(&game);
        let mut robos: Vec<(([String; 5], DirtLevels), ShownRobo, PolishSkeleton)> = Vec::new();
        for (&g, polys) in &read_game(&log) {
            let Some(at) = drawn.iter().rposition(|d| d.flushed <= g) else {
                continue;
            };
            let d = &drawn[at];
            if !d.open {
                continue;
            }
            let key = (d.loadout.clone(), d.dirt);
            let i = match robos.iter().position(|(k, _, _)| *k == key) {
                Some(i) => i,
                None => {
                    let loadout = loadout_of(&d.loadout);
                    let joints = polish_joints(rom, &loadout.body).expect("os");
                    let offset = polish_offset(rom, &loadout.body, &joints).expect("décalage");
                    let robo = ShownRobo::load_polish(
                        rom,
                        &loadout,
                        &d.dirt,
                        Some(&garage_diorama),
                        offset,
                    )
                    .expect("Robo de l'établi");
                    let skeleton = PolishSkeleton::load(rom, &loadout.body).expect("os");
                    robos.push((key, robo, skeleton));
                    robos.len() - 1
                }
            };
            let (_, robo, skeleton) = &mut robos[i];
            robo.set_draw_matrices(&skeleton.matrices(&d.wiggle));
            robo.set_gloss(d.gloss);
            robo.set_projection(hadron_client::part_view::camera_projection(&d.camera));
            let list = robo.draw_list();
            let report = compare(g, polys, &list);
            dumps += 1;
            if report.identical != report.game || report.ours != report.game {
                shown += 1;
                if shown <= 8 {
                    eprintln!(
                        "{film}, relevé {g} : {} identiques sur {} (nous : {}) ; manquants {:?}, en trop {:?}",
                        report.identical, report.game, report.ours, report.missing, report.extra
                    );
                    for e in report.errors.iter().take(3) {
                        eprintln!("  {e}");
                    }
                }
            }
            same += report.identical;
            total += report.game;
            extra += report.ours.saturating_sub(report.game);
        }
    }
    eprintln!(
        "{dumps} relevés : {same} polygones identiques sur {total} ({shown} relevés différents)"
    );
    assert!(dumps >= 10, "trop peu de relevés jugés");
    assert_eq!(same, total, "polygones différents du jeu");
    assert_eq!(extra, 0, "polygones en trop");
}
