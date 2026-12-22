//! *Polish Robo* : les deux écrans de l'établi contre les captures de BizHawk (EXP-067, Garage,
//! G5 partie d6) : les trois films rejoués tour par tour, les écrans composés (`GarageScreens` :
//! le menu ou la liste, puis `PolishScreens` ; la 3D de `ShowcasePainter`, l'établi compris) et
//! comparés pixel par pixel à chaque capture (`traces/menus/garage/polish*/<image>.png`).
//!
//! Comme pour *Load / Save* (G4 d6) : la 2D d'un tour se voit `LAG` images après sa fin
//! d'image, sa 3D après l'échange de ses tampons (lignes `W`) ; les premiers tours (le
//! chargement) ne sont pas jugés. Le rayon : la tache où le film est allé (le rayon lui-même
//! est jugé par `garage_polish_ray`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_list::ShowcasePainter;
use hadron_client::garage_scene::GarageScreens;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Garage;

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::garage_data_oam::input;
use crate::garage_polish_oam::{FILMS, FilmPicker, film_target, polish_lines};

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

/// Le bilan d'un juge : comparées, écarts (film, image, haut, bas), non jugées.
type Verdict = (usize, Vec<(usize, i64, usize, usize)>, usize);

/// Les captures jugées, la 2D d'un tour vue `lag` images après sa fin d'image.
/// Tous les films, chacun sur son fil ([`crate::par::films`]) : les bilans additionnés.
/// `enough` : `None` pour le juge (jusqu'au bout, les écarts affichés) ; `Some(n)` pour un
/// témoin, muet, qui s'arrête dès qu'il a plus de `n` écarts (sa preuve est faite).
fn judge(rom: &Rom, lag: i64, enough: Option<usize>) -> Option<Verdict> {
    crate::par::films(FILMS.len(), |k| judge_film(rom, lag, enough, k))
}

/// Le film n° `only` seul.
fn judge_film(rom: &Rom, lag: i64, enough: Option<usize>, only: usize) -> Option<Verdict> {
    let (art, tiers, _) = crate::garage_frames::art(rom);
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
    let (mut compared, mut bad, mut skipped) = (0, Vec::new(), 0);
    for (film, (name, cloths)) in FILMS.iter().enumerate() {
        if film != only {
            continue;
        }
        let dir = repo_root().join("traces/menus/garage").join(name);
        let text = std::fs::read_to_string(dir.join("garage.log")).ok()?;
        let (_, unlock, flags, sessions) = read_log(&text);
        let (mut parts, _) = film_parts(rom, &flags, unlock);
        if *cloths {
            parts.cloths = [parts.cloths[0], 1, 2];
            parts.wear = 340;
        }
        let lines = polish_lines(&text);
        let swaps = swaps(&text);
        let mut painter = ShowcasePainter::new(rom, &game, &diorama).expect("3D");
        parts.aims = painter.aims(rom, &parts).expect("points visés");
        let tours = sessions.first()?;
        let mut garage = Garage::from_map(-16, tiers).with_parts(parts.clone(), tours[0].rand);
        let scene3d = painter.paint(rom, &garage).expect("3D");
        let mut screens = GarageScreens::new(&art, &garage, scene3d);
        let mut pad = Pad::default();
        let mut shown: Option<(Vec<u8>, Vec<u8>)> = None;
        let mut next = 0;
        let mut pending = std::collections::VecDeque::new();
        let (mut brightness, mut applied) = (garage.fade.brightness(), 0);
        let (start, end) = (tours[0].image, tours[tours.len() - 1].image);
        for frame in start + 2..=end {
            let mut changed = false;
            while next < tours.len() {
                let tour = &tours[next];
                let flushed = tour.flushed.unwrap_or(i64::MAX);
                let swap = swaps.get(next).copied().unwrap_or(flushed).min(flushed);
                if swap > frame - lag {
                    break;
                }
                let touch = input(&mut pad, tours, next);
                let p = &tour.touch;
                let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
                let mut picker = FilmPicker(film_target(&lines, next));
                let out = garage.tour_picking(&mut pad, touch, delta, tour.frames, &mut picker);
                painter
                    .polish_tour(rom, &garage, tour.frames)
                    .expect("établi");
                if !out.done {
                    screens.scene3d = painter.paint(rom, &garage).expect("3D");
                }
                pending.push_back((flushed, garage.clone(), out, tour.frames));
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
                changed = true;
            }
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
            let Ok(capture) = image::open(dir.join(format!("{frame:05}.png"))) else {
                continue;
            };
            let capture = capture.to_rgba8().into_raw();
            let (top, bottom) = capture.split_at(256 * 192 * 4);
            let (ours_top, ours_bottom) = shown.as_ref().expect("dessin");
            compared += 1;
            let (t, b) = (count(ours_top, top), count(ours_bottom, bottom));
            if let Ok(dump) = std::env::var("HADRON_DUMP") {
                let f: Vec<&str> = dump.split(';').collect();
                if f[1] == *name && f[2].split(',').any(|v| v == frame.to_string()) {
                    // Le jeu, nous, puis les écarts en rouge (le reste en gris sombre).
                    let mut both = vec![0u8; 768 * 384 * 4];
                    for y in 0..384 {
                        let ours = if y < 192 {
                            &ours_top[y * 1024..y * 1024 + 1024]
                        } else {
                            &ours_bottom[(y - 192) * 1024..(y - 192) * 1024 + 1024]
                        };
                        let game = &capture[y * 1024..y * 1024 + 1024];
                        both[y * 3072..y * 3072 + 1024].copy_from_slice(game);
                        both[y * 3072 + 1024..y * 3072 + 2048].copy_from_slice(ours);
                        for x in 0..256 {
                            let (g, o) = (&game[4 * x..4 * x + 4], &ours[4 * x..4 * x + 4]);
                            let px = if g == o {
                                let v = ((u32::from(g[0]) + u32::from(g[1]) + u32::from(g[2])) / 6)
                                    as u8;
                                [v, v, v, 255]
                            } else {
                                [255, 0, 0, 255]
                            };
                            both[y * 3072 + 2048 + 4 * x..y * 3072 + 2048 + 4 * x + 4]
                                .copy_from_slice(&px);
                        }
                    }
                    let mut img = image::RgbaImage::from_raw(768, 384, both).expect("image");
                    // `HADRON_DUMP=dossier;film;images;x,y,l,h` : un cadre du bas (jeu, nous,
                    // écarts), agrandi ×4.
                    if let Some(r) = f.get(3) {
                        let r: Vec<u32> = r.split(',').map(|v| v.parse().unwrap()).collect();
                        let (x, y, w, h) = (r[0], 192 + r[1], r[2], r[3]);
                        let mut out = image::RgbaImage::new(w * 3 + 4, h);
                        for (k, dx) in [0u32, 256, 512].into_iter().enumerate() {
                            image::imageops::replace(
                                &mut out,
                                &image::imageops::crop_imm(&img, dx + x, y, w, h).to_image(),
                                i64::from((w + 2) * k as u32),
                                0,
                            );
                        }
                        img = image::imageops::resize(
                            &out,
                            out.width() * 4,
                            h * 4,
                            image::imageops::FilterType::Nearest,
                        );
                    }
                    if let Some(i) = (0..256 * 192)
                        .find(|&i| top[4 * i..4 * i + 4] != ours_top[4 * i..4 * i + 4])
                    {
                        eprintln!(
                            "{name} {frame} : premier écart du haut en ({}, {}) : jeu {:?}, nous {:?}",
                            i % 256,
                            i / 256,
                            &top[4 * i..4 * i + 4],
                            &ours_top[4 * i..4 * i + 4]
                        );
                    }
                    if let Some((x, y)) = (0..256 * 192).find_map(|i| {
                        let (g, o) = (&bottom[4 * i..4 * i + 4], &ours_bottom[4 * i..4 * i + 4]);
                        (g != o).then_some((i % 256, i / 256))
                    }) {
                        let i = 4 * (y * 256 + x);
                        eprintln!(
                            "{name} {frame} : premier écart du bas en ({x}, {y}) : jeu {:?}, nous {:?}",
                            &bottom[i..i + 4],
                            &ours_bottom[i..i + 4]
                        );
                    }
                    img.save(format!("{}/{name}_{frame}.png", f[0]))
                        .expect("écriture");
                }
            }
            if t + b > 0 {
                if enough.is_none() && bad.len() < 400 {
                    eprintln!(
                        "{name}, image {frame} : haut {t} {:?}, bas {b} {:?}",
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
    Some((compared, bad, skipped))
}

/// Lent (trois films, 20 000 images) : dans la batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn the_polish_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    // Le juge et son témoin (un retard d'une image de plus) en même temps.
    let (verdict, witness) =
        crate::par::both(|| judge(rom, LAG, None), || judge(rom, LAG + 1, Some(0)));
    let Some((compared, bad, skipped)) = verdict else {
        eprintln!("traces/menus/garage/polish* absent : test ignoré.");
        return;
    };
    eprintln!(
        "{compared} captures ; différentes : {} (haut {}, bas {}) ; {skipped} non jugées (chargement)",
        bad.len(),
        bad.iter().filter(|m| m.2 > 0).count(),
        bad.iter().filter(|m| m.3 > 0).count(),
    );
    // décision : 24 images isolées du bas restent différentes, où le jeu écrit la mémoire vidéo
    // au VBlank suivant (texture de saleté changée, carte de BG2 vidée : une image plus tard
    // que nous) : les copies différées de la console, non imitées.
    assert!(bad.len() <= 24, "écrans différents des captures");
    // Le témoin : un retard d'une image de plus doit se voir.
    let (_, off, _) = witness.expect("relevé");
    eprintln!("témoin (retard + 1) : {} captures différentes", off.len());
    assert!(!off.is_empty(), "le juge ne voit pas un retard d'une image");
}
