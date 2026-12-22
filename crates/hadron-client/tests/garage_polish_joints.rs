//! *Polish Robo* : le squelette et la caméra de l'établi contre le jeu (EXP-067, Garage, G5
//! partie d4) : les 20 matrices des os (lignes `I` de `garage_cus_view.lua`) et la caméra de
//! l'établi à chaque tour (lignes `B` : œil, point visé, distance, angles), les films rejoués.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_polish_view::{
    FramingSheet, PolishCamera, PolishFramings, PolishSkeleton, hit_boxes, polish_joints,
};
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Garage;

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::garage_data_oam::input;
use crate::garage_polish_oam::{FILMS, FilmPicker, film_target, polish_lines};

#[test]
fn the_polish_skeleton_matches_the_game() {
    let Some(rom) = rom() else { return };
    let Ok(log) = std::fs::read_to_string(
        repo_root().join("traces/menus/garage/polish_view/garage_cus_view.log"),
    ) else {
        eprintln!("relevé absent : test ignoré.");
        return;
    };
    let ours = polish_joints(rom, "SP_07").expect("os");
    let mut bad = 0;
    for line in log.lines().filter(|l| l.starts_with("I;1198;")) {
        let f: Vec<i32> = line
            .split(';')
            .skip(2)
            .map(|v| v.parse().unwrap())
            .collect();
        let k = f[0] as usize;
        if ours[k][..] != f[1..13] {
            bad += 1;
            eprintln!("os {k} : nous {:?}\n      jeu  {:?}", ours[k], &f[1..13]);
        }
    }
    assert_eq!(bad, 0, "matrices des os différentes du jeu");
}

/// Les lignes `B` du relevé : image → (œil, point visé, distance, angles).
fn camera_lines(log: &str) -> std::collections::BTreeMap<i64, Vec<i64>> {
    log.lines()
        .filter(|l| l.starts_with("B;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let n: i64 = f[1].parse().unwrap();
            let mut v: Vec<i64> = f[3..9].iter().map(|x| x.parse().unwrap()).collect();
            // La distance et trois angles (le 4ᵉ mot n'est pas un angle : 11 pendant une
            // transition).
            v.extend(f[12..16].iter().map(|x| x.parse::<i64>().unwrap()));
            (n, v)
        })
        .collect()
}

#[test]
fn the_polish_camera_follows_the_game() {
    let Some(rom) = rom() else { return };
    let (mut judged, mut bad) = (0, 0);
    let (mut bone_checks, mut bone_bad) = (0, 0);
    for (film, cloths) in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let view = repo_root()
            .join("traces/menus/garage")
            .join(format!("{film}_view"));
        let (Ok(text), Ok(log)) = (
            std::fs::read_to_string(dir.join("garage.log")),
            std::fs::read_to_string(view.join("garage_cus_view.log")),
        ) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let game = camera_lines(&log);
        let mut bones: std::collections::BTreeMap<i64, Vec<(usize, Vec<i32>)>> = Default::default();
        for l in log.lines().filter(|l| l.starts_with("I;")) {
            let f: Vec<i64> = l.split(';').skip(1).map(|v| v.parse().unwrap()).collect();
            bones
                .entry(f[0])
                .or_default()
                .push((f[1] as usize, f[2..14].iter().map(|&v| v as i32).collect()));
        }
        let (_, unlock, flags, sessions) = read_log(&text);
        let (mut parts, _) = film_parts(rom, &flags, unlock);
        if cloths {
            parts.cloths = [parts.cloths[0], 1, 2];
            parts.wear = 340;
        }
        let lines = polish_lines(&text);
        let mut at = 0;
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut cam: Option<(PolishCamera, PolishFramings, PolishSkeleton)> = None;
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                let p = &tours[k].touch;
                let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
                let mut picker = FilmPicker(film_target(&lines, at + k));
                garage.tour_picking(&mut pad, touch, delta, tours[k].frames, &mut picker);
                let Some(polish) = &garage.polish else {
                    cam = None;
                    continue;
                };
                let (c, framings, skeleton) = cam.get_or_insert_with(|| {
                    let n: [String; 5] = std::array::from_fn(|s| {
                        garage.parts.catalogs[s].lines[garage.polish_lines[s]]
                            .file
                            .clone()
                    });
                    let loadout = hadron_assets::Loadout {
                        body: n[0].clone(),
                        gun: n[1].clone(),
                        bomb: n[2].clone(),
                        pod: n[3].clone(),
                        legs: n[4].clone(),
                    };
                    let sheet = FramingSheet::load(rom, &loadout.body).unwrap();
                    let boxes = hit_boxes(rom, &loadout).unwrap();
                    let joints = polish_joints(rom, &loadout.body).unwrap();
                    let offset = hadron_client::garage_polish_view::polish_offset(
                        rom,
                        &loadout.body,
                        &joints,
                    )
                    .unwrap();
                    let framings = PolishFramings::new(&loadout, &sheet, &boxes, offset);
                    let skeleton = PolishSkeleton::load(rom, &loadout.body).unwrap();
                    (PolishCamera::open(&framings), framings, skeleton)
                });
                let joints = skeleton.matrices(&polish.wiggle);
                // Les os relevés à cette fin d'image (lignes `I`), pivots compris.
                let t = &tours[k];
                let flush = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                if let Some(rows) = bones.get(&flush) {
                    for (j, m) in rows {
                        bone_checks += 1;
                        if joints[*j][..] != m[..] {
                            bone_bad += 1;
                            if bone_bad <= 4 {
                                eprintln!(
                                    "{film} {flush} os {j} : nous {:?}
   jeu {:?} pivots {:?}",
                                    joints[*j], m, polish.wiggle[*j]
                                );
                            }
                        }
                    }
                }
                c.tour(polish, framings, &joints, tours[k].frames);
                let t = &tours[k];
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                let Some(g) = game.get(&end) else { continue };
                let m = &c.cam;
                let mut ours: Vec<i64> = m
                    .eye
                    .iter()
                    .chain(&m.target)
                    .map(|&v| i64::from(v))
                    .collect();
                ours.push(i64::from(m.distance));
                ours.extend(m.angles[..3].iter().map(|&a| i64::from(a)));
                judged += 1;
                if &ours != g {
                    bad += 1;
                    if bad <= 6 {
                        eprintln!("{film} {end} : nous {ours:?}\n       jeu  {g:?}");
                    }
                }
            }
            at += tours.len();
        }
    }
    eprintln!(
        "{bone_checks} os relevés : identiques sur {}",
        bone_checks - bone_bad
    );
    eprintln!(
        "{judged} tours de l'établi : caméra identique sur {}",
        judged - bad
    );
    assert!(judged > 1000);
    assert_eq!(bad, 0, "caméra de l'établi différente du jeu");
}
