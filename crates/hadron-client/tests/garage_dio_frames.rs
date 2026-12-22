//! *View Diorama*, *Pose Robo* et *Change Diorama* : les deux écrans contre les captures de
//! BizHawk (EXP-067, Garage, G6 partie d4). Les trois films rejoués tour par tour (comme le juge
//! de l'OAM : l'os saisi, la place et la base du Robo lus dans le film), les écrans composés par
//! le client (`GarageScreens`, la 3D de `ShowcasePainter`) et comparés pixel par pixel à chaque
//! capture (`traces/menus/garage/diorama*/<image>.png`).
//!
//! Comme pour l'établi (G5 d6) : la 2D d'un tour se voit `LAG` images après sa fin d'image, sa
//! 3D après l'échange de ses tampons (lignes `W`) ; les premiers tours (le chargement) ne sont
//! pas jugés. `HADRON_DUMP=dossier;film;images` écrit le jeu, nous et les écarts ;
//! `DIO_FILM=film` ne rejoue que ce film.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_list::ShowcasePainter;
use hadron_client::garage_scene::GarageScreens;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::{repo_root, rom};
use crate::garage_dio_oam::{FilmPicker, film_grab, read_dio_log, words3};

const FILMS: [&str; 3] = ["diorama", "diorama_list", "diorama_pose"];
const LAG: i64 = 2;
const LOADING_TOURS: usize = 3;

/// Les échanges des tampons 3D de chaque tour (lignes `W`), le premier (la création) ôté.
fn swaps(text: &str) -> Vec<i64> {
    let mut out: Vec<i64> = text
        .lines()
        .filter(|l| l.starts_with("W;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let (image, line): (i64, i64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
            image + i64::from(line >= 192)
        })
        .collect();
    if !out.is_empty() {
        out.remove(0);
    }
    out
}

/// Le bilan : comparées, écarts (film, image, haut, bas), non jugées.
type Verdict = (usize, Vec<(usize, i64, usize, usize)>, usize);

/// Tous les films, chacun sur son fil ([`crate::par::films`]) : les bilans additionnés.
/// `enough` : `None` pour le juge (jusqu'au bout, les écarts affichés) ; `Some(n)` pour un
/// témoin, muet, qui s'arrête dès qu'il a plus de `n` écarts (sa preuve est faite).
fn judge(rom: &Rom, lag: i64, enough: Option<usize>) -> Option<Verdict> {
    crate::par::films(FILMS.len(), |k| judge_film(rom, lag, enough, k))
}

/// Le film n° `only` seul.
fn judge_film(rom: &Rom, lag: i64, enough: Option<usize>, only: usize) -> Option<Verdict> {
    let (art, tiers, _) = crate::garage_frames::art(rom);
    let input = crate::garage_dio_input::pose_input(rom)?;
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let bbox = |a: &[u8], b: &[u8]| {
        let mut r = (256, 0, 192, 0);
        for (i, _) in a
            .chunks(4)
            .zip(b.chunks(4))
            .enumerate()
            .filter(|(_, (x, y))| x != y)
        {
            let (x, y) = (i % 256, i / 256);
            r = (r.0.min(x), r.1.max(x), r.2.min(y), r.3.max(y));
        }
        r
    };
    let game =
        hadron_formats::read_save(&std::fs::read(repo_root().join("traces/save/sram.bin")).ok()?)
            .ok()?
            .game?;
    let diorama = crate::garage_replay::diorama(&game);
    let dump = std::env::var("HADRON_DUMP").ok();
    let (mut compared, mut bad, mut skipped, mut listed) = (0, Vec::new(), 0, 0);
    let named = std::env::var("DIO_FILM").ok();
    for (film, name) in FILMS.iter().enumerate() {
        if film != only {
            continue;
        }
        if named.as_deref().is_some_and(|o| o != *name) {
            continue;
        }
        let dir = repo_root().join("traces/menus/garage").join(name);
        let text = std::fs::read_to_string(dir.join("garage.log")).ok()?;
        let (_, flags, sessions) = read_dio_log(&text);
        let (mut parts, _) =
            crate::garage_cus_oam::film_parts(rom, &flags[..6.min(flags.len())], false);
        crate::garage_dio_input::film_dioramas(rom, &mut parts, name);
        let swaps = swaps(&text);
        let mut painter = ShowcasePainter::new(rom, &game, &diorama).expect("3D");
        parts.aims = painter.aims(rom, &parts).expect("points visés");
        let tours = sessions.first()?;
        let mut garage = Garage::from_map(-16, tiers).with_parts(parts.clone(), tours[0].rand);
        garage.enter(input.clone());
        let scene3d = painter.paint(rom, &garage).expect("3D");
        let mut screens = GarageScreens::new(&art, &garage, scene3d);
        let mut pad = Pad::default();
        let mut shown: Option<(Vec<u8>, Vec<u8>)> = None;
        let (mut list_until, mut listing) = (i64::MIN, false);
        let mut next = 0;
        let mut pending = std::collections::VecDeque::new();
        let (mut brightness, mut applied) = (garage.fade.brightness(), 0);
        let (start, end) = (tours[0].image, tours[tours.len() - 1].image);
        for frame in start + 2..=end {
            let mut changed = false;
            while next < tours.len() {
                let t = &tours[next];
                let flushed = t.flushed.unwrap_or(i64::MAX);
                let swap = swaps.get(next).copied().unwrap_or(flushed).min(flushed);
                if swap > frame - lag {
                    break;
                }
                for u in tours.get(next + 1).into_iter().chain([t]) {
                    if let Some((_, b)) = u.watch.iter().find(|(z, _)| z == "robo") {
                        garage.robo_place = words3(b, 0);
                        break;
                    }
                }
                for u in tours.get(next + 1).into_iter().chain([t]) {
                    if let Some((_, b)) = u.watch.iter().find(|(z, _)| z == "j0") {
                        garage.robo_base = words3(b, 0xDC);
                        break;
                    }
                }
                let before = if next == 0 {
                    t.frames
                } else {
                    tours[next - 1].frames
                };
                pad.read(t.held, before as u16);
                let p = &t.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                let mut picker = FilmPicker(tours.get(next + 1).and_then(film_grab));
                let out = garage.tour_picking(&mut pad, touch, (0, 0), t.frames, &mut picker);
                painter.polish_tour(rom, &garage, t.frames).expect("suivi");
                if !out.done {
                    screens.scene3d = painter.paint(rom, &garage).expect("3D");
                }
                pending.push_back((flushed, garage.clone(), out, t.frames));
                next += 1;
                changed = true;
            }
            while pending.front().is_some_and(|p| p.0 <= frame - lag) {
                let (_, g, out, frames) = pending.pop_front().expect("tour");
                if !out.done {
                    screens.after_tour(&art, &g, &out, frames);
                }
                brightness = g.fade.brightness();
                applied += 1;
                listing = g.in_list && g.list.slot == 5;
                if listing {
                    list_until = frame + 2;
                }
                changed = true;
            }
            let in_list_recently = listing || frame <= list_until;
            if changed || shown.is_none() {
                shown = Some((
                    screens.top_image(brightness),
                    screens.bottom_image(brightness),
                ));
            }
            if applied <= LOADING_TOURS {
                skipped += 1;
                continue;
            }
            if in_list_recently {
                listed += 1;
            }
            let Ok(capture) = image::open(dir.join(format!("{frame:05}.png"))) else {
                continue;
            };
            let capture = capture.to_rgba8().into_raw();
            let (top, bottom) = capture.split_at(256 * 192 * 4);
            let (ours_top, ours_bottom) = shown.as_ref().expect("dessin");
            compared += 1;
            let (t, b) = (count(ours_top, top), count(ours_bottom, bottom));
            if let Some(d) = &dump {
                let f: Vec<&str> = d.split(';').collect();
                if f[1] == *name && f[2].split(',').any(|v| v == frame.to_string()) {
                    let mut both = vec![0u8; 768 * 384 * 4];
                    for y in 0..384 {
                        let ours = if y < 192 {
                            &ours_top[y * 1024..y * 1024 + 1024]
                        } else {
                            &ours_bottom[(y - 192) * 1024..(y - 192) * 1024 + 1024]
                        };
                        let g = &capture[y * 1024..y * 1024 + 1024];
                        both[y * 3072..y * 3072 + 1024].copy_from_slice(g);
                        both[y * 3072 + 1024..y * 3072 + 2048].copy_from_slice(ours);
                        for x in 0..256 {
                            let (a, o) = (&g[4 * x..4 * x + 4], &ours[4 * x..4 * x + 4]);
                            let px = if a == o {
                                let v = ((u32::from(a[0]) + u32::from(a[1]) + u32::from(a[2])) / 6)
                                    as u8;
                                [v, v, v, 255]
                            } else {
                                [255, 0, 0, 255]
                            };
                            both[y * 3072 + 2048 + 4 * x..y * 3072 + 2048 + 4 * x + 4]
                                .copy_from_slice(&px);
                        }
                    }
                    for (which, g, o) in [("haut", top, ours_top), ("bas", bottom, ours_bottom)] {
                        if let Some(i) =
                            (0..256 * 192).find(|&i| g[4 * i..4 * i + 4] != o[4 * i..4 * i + 4])
                        {
                            eprintln!(
                                "{name} {frame} : premier écart du {which} en ({}, {}) : jeu {:?}, nous {:?}",
                                i % 256,
                                i / 256,
                                &g[4 * i..4 * i + 4],
                                &o[4 * i..4 * i + 4]
                            );
                        }
                    }
                    image::RgbaImage::from_raw(768, 384, both)
                        .expect("image")
                        .save(format!("{}/{name}_{frame}_lag{lag}.png", f[0]))
                        .expect("écriture");
                }
            }
            if t + b > 0 {
                if enough.is_none() && bad.len() < 20000 {
                    eprintln!(
                        "{name}, image {frame} (état {}) : haut {t} {:?}, bas {b} {:?}",
                        garage.state,
                        bbox(ours_top, top),
                        bbox(ours_bottom, bottom)
                    );
                }
                bad.push((film, frame, t, b));
                if enough.is_some_and(|n| bad.len() > n) {
                    return Some((compared, bad, skipped));
                }
            }
        }
    }
    eprintln!("{listed} images de la liste des dioramas jugées");
    Some((compared, bad, skipped))
}

/// Lent (trois films, 29 000 images) : dans la batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn the_diorama_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    // Le juge et son témoin (un retard d'une image de plus) en même temps.
    let (verdict, witness) =
        crate::par::both(|| judge(rom, LAG, None), || judge(rom, LAG + 1, Some(0)));
    let Some((compared, bad, skipped)) = verdict else {
        eprintln!("traces/menus/garage/diorama* absent : test ignoré.");
        return;
    };
    eprintln!(
        "{compared} captures ; différentes : {} (haut {}, bas {}) ; {skipped} non jugées (chargement)",
        bad.len(),
        bad.iter().filter(|m| m.2 > 0).count(),
        bad.iter().filter(|m| m.3 > 0).count(),
    );
    assert!(bad.is_empty(), "écrans différents des captures");
    // Le témoin : un retard d'une image de plus doit se voir.
    let (_, off, _) = witness.expect("relevé");
    eprintln!("témoin (retard + 1) : {} captures différentes", off.len());
    assert!(!off.is_empty(), "le juge ne voit pas un retard d'une image");
}
