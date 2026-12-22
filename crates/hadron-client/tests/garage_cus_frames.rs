//! Les deux écrans de *Customize* contre les captures de BizHawk (EXP-067, Garage, G2 partie
//! d6) : les séances des trois films (`garage_customize.keys`, tout débloqué, le stylet)
//! rejouées tour par tour, les écrans composés (`GarageScreens` : le menu, puis pendant une
//! liste `ListScreens` ; la 3D de `ShowcasePainter`) et comparés pixel par pixel à chaque
//! capture (`traces/menus/garage/customize*/<image>.png`, 256 × 384 : le haut puis le bas).
//!
//! Comme pour le menu (G1) : la capture de l'image N montre le dernier tour dont la fin d'image
//! (`R`) est passée au plus tard à N − LAG ; les premiers tours d'une séance (le chargement) ne
//! sont pas jugés.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_list::ShowcasePainter;
use hadron_client::garage_scene::GarageScreens;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};

const FILMS: [&str; 3] = ["customize", "customize_unlock", "customize_touch"];

/// Le retard de la capture sur la fin d'image du tour qu'elle montre.
const LAG: i64 = 2;

/// Les premiers tours d'une séance, dont l'affichage est décalé par le chargement.
const LOADING_TOURS: usize = 3;

/// L'image où prend effet l'échange des tampons 3D de chaque tour, par séance (relevé
/// `garage_calls.lua`, lignes `W` de `traces/menus/garage/swap_<film>/calls.log`) : au retour de
/// balayage de son image s'il part avant la ligne 192, à celui de l'image d'après sinon.
fn swaps(film: &str) -> Option<Vec<Vec<i64>>> {
    let path = repo_root().join(format!("traces/menus/garage/swap_{film}/calls.log"));
    let text = std::fs::read_to_string(path).ok()?;
    let mut out: Vec<Vec<i64>> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => out.push(Vec::new()),
            "W" => {
                let (image, line): (i64, i64) = (f[1].parse().ok()?, f[2].parse().ok()?);
                out.last_mut()?.push(image + i64::from(line >= 192));
            }
            _ => {}
        }
    }
    // Le premier échange de chaque séance est celui de la création (`GarageSceneCreate`), avant
    // le premier tour.
    for session in &mut out {
        if !session.is_empty() {
            session.remove(0);
        }
    }
    Some(out)
}

/// Un écart : (film, image, pixels différents en haut, en bas, dans une liste).
type Miss = (usize, i64, usize, usize, bool);

/// Les captures jugées avec le retard `lag` : (comparées, écarts, non jugées).
/// Tous les films, chacun sur son fil ([`crate::par::films`]) : les bilans additionnés.
/// `enough` : `None` pour le juge (jusqu'au bout, les écarts affichés) ; `Some(n)` pour un
/// témoin, muet, qui s'arrête dès qu'il a plus de `n` écarts (sa preuve est faite).
fn judge(rom: &Rom, lag: i64, enough: Option<usize>) -> Option<(usize, Vec<Miss>, usize)> {
    crate::par::films(FILMS.len(), |k| judge_film(rom, lag, enough, k))
}

/// Le film n° `only` seul.
fn judge_film(
    rom: &Rom,
    lag: i64,
    enough: Option<usize>,
    only: usize,
) -> Option<(usize, Vec<Miss>, usize)> {
    let (mut art, tiers, _) = crate::garage_frames::art(rom);
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    // Le cadre des pixels différents : (x min, x max, y min, y max).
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
    let (mut compared, mut bad, mut skipped) = (0, Vec::new(), 0);
    for (film, name) in FILMS.iter().enumerate() {
        if film != only {
            continue;
        }
        let dir = repo_root().join("traces/menus/garage").join(name);
        let text = std::fs::read_to_string(dir.join("garage.log")).ok()?;
        let (_, unlock, flags, sessions) = read_log(&text);
        let swaps = swaps(name)?;
        let (mut parts, game) = film_parts(rom, &flags, unlock);
        let diorama = crate::garage_replay::diorama(&game);
        let mut painter = ShowcasePainter::new(rom, &game, &diorama).expect("3D");
        parts.aims = painter.aims(rom, &parts).expect("points visés");
        art.list = hadron_client::garage_list::ListArt::load(rom).expect("liste");
        for (tours, swaps) in sessions.iter().zip(&swaps) {
            let mut garage = Garage::from_map(-16, tiers).with_parts(parts.clone(), tours[0].rand);
            let scene3d = painter.paint(rom, &garage).expect("3D");
            let mut screens = GarageScreens::new(&art, &garage, scene3d);
            let mut pad = Pad::default();
            let mut shown: Option<(Vec<u8>, Vec<u8>)> = None;
            let mut next = 0;
            // La 3D d'un tour suit l'échange de ses tampons (d'ordinaire une image avant sa
            // fin d'image, donc une image avant sa 2D, comme Items) : la simulation et la 3D
            // avancent quand l'échange a pris effet au plus tard à N − `lag`, la 2D (et la
            // luminosité) quand la fin d'image est passée au plus tard à N − `lag`, d'après une
            // copie du Garage gardée à chaque tour.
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
                    let before = if next == 0 {
                        tour.frames
                    } else {
                        tours[next - 1].frames
                    };
                    pad.read(tour.held, before as u16);
                    let p = &tour.touch;
                    let touch = Touch {
                        was_down: p[2] == 1,
                        down: p[6] == 1,
                        x: p[4] as i32,
                        y: p[5] as i32,
                    };
                    let out = garage.tour(&mut pad, touch, tour.frames);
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
                // Pour regarder : `HADRON_DUMP=<dossier>;<film>;<image>,<image>…` écrit, côte à
                // côte, la capture et nos deux écrans.
                if let Ok(dump) = std::env::var("HADRON_DUMP") {
                    let f: Vec<&str> = dump.split(';').collect();
                    if f[1] == *name && f[2].split(',').any(|v| v == frame.to_string()) {
                        let mut both = vec![0u8; 512 * 384 * 4];
                        for y in 0..384 {
                            let ours = if y < 192 {
                                &ours_top[y * 1024..y * 1024 + 1024]
                            } else {
                                &ours_bottom[(y - 192) * 1024..(y - 192) * 1024 + 1024]
                            };
                            both[y * 2048..y * 2048 + 1024]
                                .copy_from_slice(&capture[y * 1024..y * 1024 + 1024]);
                            both[y * 2048 + 1024..y * 2048 + 2048].copy_from_slice(ours);
                        }
                        image::RgbaImage::from_raw(512, 384, both)
                            .expect("image")
                            .save(format!("{}/{name}_{frame}.png", f[0]))
                            .expect("écriture");
                    }
                }
                if t + b > 0 {
                    if enough.is_none() && bad.len() < 40 {
                        eprintln!(
                            "{name}, image {frame} ({}) : haut {t} {:?}, bas {b} {:?}",
                            if garage.in_list { "liste" } else { "menu" },
                            bbox(ours_top, top),
                            bbox(ours_bottom, bottom)
                        );
                    }
                    bad.push((film, frame, t, b, garage.in_list));
                    if enough.is_some_and(|n| bad.len() > n) {
                        return Some((compared, bad, skipped));
                    }
                }
            }
        }
    }
    Some((compared, bad, skipped))
}

/// Lent (trois films, environ 1 min 40) : dans la batterie complète (`--include-ignored`) ; le
/// juge de la boucle du client (`garage_cus_flow`) garde ces écrans pendant le travail.
#[test]
#[ignore]
fn the_customize_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    let Some((compared, bad, skipped)) = judge(rom, LAG, None) else {
        eprintln!("traces/menus/garage/customize* absent : test ignoré.");
        return;
    };
    let in_list = bad.iter().filter(|m| m.4).count();
    eprintln!(
        "{compared} captures ; différentes : {} ({in_list} pendant une liste ; haut {}, bas {}) ; {skipped} non jugées (chargement)",
        bad.len(),
        bad.iter().filter(|m| m.2 > 0).count(),
        bad.iter().filter(|m| m.3 > 0).count(),
    );
    assert!(bad.is_empty(), "écrans différents des captures");
}

/// Le témoin : un retard d'une image de trop ou de moins fait échouer des centaines de
/// captures. Arrêté dès plus de 100 écarts (≈ 7 s) ; dans la batterie complète
/// (`--include-ignored`).
#[test]
#[ignore]
fn a_shifted_lag_fails_the_customize_captures() {
    let Some(rom) = rom() else { return };
    let (early, late) = crate::par::both(
        || judge(rom, LAG - 1, Some(100)),
        || judge(rom, LAG + 1, Some(100)),
    );
    for (lag, verdict) in [(LAG - 1, early), (LAG + 1, late)] {
        let Some((compared, bad, _)) = verdict else {
            return;
        };
        eprintln!(
            "témoin, retard {lag} : {} captures sur {compared} différentes",
            bad.len()
        );
        assert!(bad.len() > 100, "le retard {lag} aurait dû échouer");
    }
}
