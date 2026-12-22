//! Le lancement dessiné par la puce imitée contre le jeu (Phase 9, EXP-053, pas 3b) : polygone
//! par polygone, aux relevés de `tools/bizhawk-lua/cube_draw.lua` (relevé 1, `stage001`) et de
//! `cube_draw2.lua` (relevé 2, palier 4 : scène `gauche` dans quatre arènes à cube).
//!
//! Image : le relevé a recopié, à des moments choisis de trois lancements (`rien`, `toupie`,
//! `chute`), ce que la puce 3D allait dessiner. Nous rejouons chaque lancement tour par tour
//! avec ce que le film donne de l'extérieur (comme `hadron-assets/tests/kickoff_trace.rs` :
//! touches, générateur, l'état de départ des Robos et des caméras), et après chaque tour nous
//! envoyons la scène à notre puce (`SoftwareScene::draw_list_with`). Pour un relevé pris à la
//! fin de l'image N, le tour dessiné est l'un des trois derniers commencés avant N
//! (d'habitude N − 2 ou N − 3 ; autrement après un tour qui a débordé) : le test les essaie
//! et garde le meilleur (comme `end_frames.rs`).
//!
//! Exigé identique au jeu : tout, polygone par polygone (l'arène, le canon, les dés fermés et
//! ouverts, la fumée, la traînée, les ombres des dés, et les Robos posés dans leur dé ouvert :
//! compensation d'échelle Maya et échelle de repos des os d'accroche selon l'animation,
//! EXP-053, pas 3c). `CUBE_DEBUG=<image>` : l'écart des coins des Robos à ce relevé.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use crate::assets_common as common;
use crate::polys;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::{Bytes, C_WORDS, camera_from, camera_params, camera_words, hex, rider_from};
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::load_launch;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_client::software::{DrawList, SoftwareScene};
use hadron_fx::{Fx32, Vec3};
use hadron_sim::camera::Camera;
use hadron_sim::kickoff::{Body, Fighters, Kickoff, Phase, Setting};
use hadron_sim::launch::Launcher;
use hadron_sim::rider::Rider;
use hadron_sim::training::launch::Launch;
use hadron_sim::{Buttons, Rand};
use polys::{ListReport, compare, read_game};

use crate::files::{rom, trace};

const BODIES: [&str; 2] = ["SP_07", "TF_01"];
const SIZES: [Fx32; 2] = [Fx32::from_raw(0x3800), Fx32::from_raw(0x6000)];

/// Le pas du combat tel que le film le donne (voir `kickoff_trace.rs`).
struct FromFilm {
    rand: Rand,
    held: [u16; 2],
    hits: [i16; 2],
    places: [Vec3; 2],
}

impl Fighters for FromFilm {
    fn rand(&mut self) -> &mut Rand {
        &mut self.rand
    }
    fn in_die(&mut self, i: usize, _: &[Rider; 2]) -> (u16, i16) {
        (self.held[i], self.hits[i])
    }
    fn fight(&mut self, i: usize, _: &[Rider; 2], _: &[Camera; 2]) -> Vec3 {
        self.places[i]
    }
}

/// Un tour du film : ses lignes utiles.
#[derive(Default)]
struct Turn<'a> {
    image: u32,
    start: Vec<&'a [&'a str]>,
    step: Vec<&'a [&'a str]>,
    held: Option<[Buttons; 2]>,
    touches: Option<[Buttons; 2]>,
    dice: Vec<&'a [&'a str]>,
    cameras_in: Vec<&'a [&'a str]>,
}

fn turns<'a>(scene: &str, lines: &'a [Vec<&'a str>]) -> Vec<Turn<'a>> {
    let mut out: Vec<Turn> = Vec::new();
    let buttons = |a: &str, b: &str| [a, b].map(|s| Buttons::from_bits(hex(s) as u16));
    for f in lines.iter().filter(|f| f.len() > 2 && f[1] == scene) {
        if f[0] == "T" {
            out.push(Turn {
                image: f[2].parse().expect("image"),
                ..Turn::default()
            });
            continue;
        }
        let Some(turn) = out.last_mut() else { continue };
        match f[0] {
            "R" if f[3] == "T" => turn.start.push(&f[5..]),
            "R" => turn.step.push(&f[5..]),
            "P0" => turn.held = Some(buttons(f[3], f[4])),
            "I" => turn.touches = Some(buttons(f[4], f[5])),
            "D" => turn.dice.push(f),
            "C" => turn.cameras_in.push(f),
            _ => {}
        }
    }
    out
}

/// Les lignes d'une scène du relevé de la puce (de son `#;scène;nom` à la suivante).
fn section(log: &str, name: &str) -> String {
    let mut inside = false;
    let mut out = String::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("#;scène;") {
            inside = rest == name;
            continue;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Les compteurs d'un relevé.
#[derive(Default)]
struct Totals {
    probes: usize,
    skipped: usize,
    identical: usize,
    total: usize,
    /// Hors Robos, puis Robos : polygones identiques, polygones du jeu.
    scene: (usize, usize),
    robo: (usize, usize),
}

/// Le relevé 1 (`cube_draw.lua`) : `stage001`, scènes `rien`, `toupie`, `chute`.
#[test]
fn the_launch_draws_like_the_game() {
    let runs = [("rien", "rien"), ("toupie", "toupie"), ("chute", "chute")];
    let Some(totals) = check(
        "launch_film_stage001_draw.log",
        "cube_draw.log",
        "stage001",
        &runs,
    ) else {
        return;
    };
    assert!(totals.probes > 100, "trop peu de relevés comparés");
}

/// Le relevé 2 (`cube_draw2.lua`, palier 4) : la scène `gauche` dans quatre arènes à cube ;
/// dans `stage001`, notre dé tombe sur le smiley (face 1, `DICE_TOP`).
#[test]
fn the_launch_draws_like_the_game_in_other_arenas() {
    let mut probes = 0;
    for arena in ["stage001", "stage014", "stage022", "stage033"] {
        let film = format!("launch_film_{arena}_draw2.log");
        let section = format!("{arena}_gauche");
        let Some(totals) = check(
            &film,
            "cube_draw2.log",
            arena,
            &[("gauche", section.as_str())],
        ) else {
            return;
        };
        probes += totals.probes;
    }
    assert!(probes > 100, "trop peu de relevés comparés");
}

/// Rejoue les scènes `runs` (scène du film, section du relevé de la puce) du film
/// `traces/<film>` dans l'arène `arena`, et compare chaque relevé de `traces/cube_draw/<log>`
/// à notre liste : tout doit être identique au jeu. `None` (annoncé) sans ROM ou sans relevé.
/// Un relevé pris après la sortie d'un Robo est sauté : sorti, il se bat, ce que ce test ne
/// simule pas.
fn check(film: &str, log: &str, arena: &str, runs: &[(&str, &str)]) -> Option<Totals> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let (Some(rom), Some(film), Some(log)) = (
        rom(),
        trace(format!("traces/{film}")),
        trace(format!("traces/cube_draw/{log}")),
    ) else {
        return None;
    };
    // L'arène relevée, mais l'adversaire du vrai combat : le relevé réécrit seulement la fiche
    // de l'arène de `stage001` (EXP-036), `TF_01` et ses pièces restent.
    let real = Venue::real();
    let venue = if arena == "stage001" {
        real
    } else {
        let mut venue = Venue::load(rom, arena).expect("lieu");
        venue.foe_body = real.foe_body;
        venue.foe_parts = real.foe_parts;
        venue.foe_legs = real.foe_legs;
        venue
    };
    let loadout = Loadout::new(OUR_BODY);
    let params = load_our_params(rom, &venue, &loadout).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let data = Arc::new(load_launch(rom, &venue, OUR_BODY).expect("lancement"));

    // Ce que l'arbitre lit (comme `kickoff_trace.rs`).
    let layout = hadron_assets::load_stage(rom, arena).expect("fiche de l'arène");
    let mut world =
        hadron_assets::load_collision_world(rom, layout.collision.as_deref().expect("collisions"))
            .expect("monde");
    hadron_assets::load_arena_motion(rom, &layout.model, layout.belt_speed, &world)
        .expect("ce qui bouge")
        .apply(&mut world);
    let rig = hadron_assets::load_cannon_rig(rom).expect("canon");
    let intro = hadron_assets::load_intro_path(rom, layout.intro.as_deref().expect("intro"))
        .expect("trajet de l'intro");
    let base = layout.marker("nul_cannon").expect("nul_cannon").raw();
    let tables = hadron_assets::load_cannon_intro(rom).expect("tables");
    let trail = hadron_assets::load_trail_frames(rom).expect("traînée");
    let clips = BODIES.map(|b| hadron_assets::load_body_clips(rom, b).expect("animations"));
    let rigs = BODIES.map(|b| hadron_assets::load_body_rig(rom, b).expect("squelette"));
    let scales = BODIES.map(|b| {
        hadron_assets::load_model_scale(rom, &format!("perform/body/{b}.bin")).expect("échelle")
    });
    let markers = BODIES.map(|b| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/body/{b}.bin")).expect("fiche");
        i16::from_le_bytes([sheet[0x184], sheet[0x185]])
    });
    let lines: Vec<Vec<&str>> = film.lines().map(|l| l.split(';').collect()).collect();

    let mut totals = Totals::default();
    for &(scene_name, section_name) in runs {
        let game = read_game(&section(&log, section_name));
        let kind = lines
            .iter()
            .filter(|f| f.len() > 3 && f[0] == "#" && f[1] == scene_name)
            .find_map(|f| {
                f[3].strip_prefix("intro ")?
                    .split(" -> ")
                    .nth(1)?
                    .parse()
                    .ok()
            })
            .unwrap_or(0);
        let turns = turns(scene_name, &lines);
        let first = &turns[0];
        let riders = [0, 1].map(|n| rider_from(&Bytes::robo(first.start[n])));
        let cameras = [0, 1].map(|i| camera_from(&camera_words(first.cameras_in[i], C_WORDS)));
        let heights =
            [0, 1].map(|i| Fx32::from_raw(first.cameras_in[i][14].parse().expect("hauteur")));
        let setting = Setting {
            world: Some(&world),
            intro: &intro,
            camera: camera_params(first.cameras_in[0]),
            bodies: [0, 1].map(|n| Body {
                rig: &rigs[n],
                clips: &clips[n],
                scale: scales[n],
                marker: markers[n],
            }),
        };
        let launcher = Launcher::new(SIZES)
            .with_rig(rig)
            .with_base(base)
            .with_intro(kind, tables)
            .with_trail_frames(trail);

        // Notre scène et notre lancement, l'arbitre remplacé par celui que pilote le film.
        let mut scene = SoftwareScene::load(rom, &venue, &loadout).expect("scène");
        let mut training = params
            .duel()
            .with_terrain(terrain.clone())
            .with_poser(poser.clone());
        let mut launch = Launch::start(data.clone(), &mut training);
        launch.kickoff = Kickoff::new(launcher, riders, cameras, heights);

        // Les tours à dessiner : pour chaque relevé N, les trois derniers commencés au plus
        // tard à N − 1 (d'habitude N − 2 ou N − 3 ; après un tour qui a débordé, deux tours
        // peuvent commencer à une image d'écart).
        let images: Vec<i64> = turns.iter().map(|t| i64::from(t.image)).collect();
        let candidates = |n: i64| -> Vec<i64> {
            let before: Vec<i64> = images.iter().copied().filter(|&t| t < n).collect();
            before.iter().rev().take(3).copied().collect()
        };
        let wanted: Vec<i64> = game.keys().flat_map(|&n| candidates(n)).collect();
        let mut lists: BTreeMap<i64, DrawList> = BTreeMap::new();
        for (k, turn) in turns.iter().enumerate() {
            // Un Robo sorti se bat : nous ne le simulons pas ici, la suite n'est plus dessinée.
            if launch.kickoff.phase == Phase::Fight
                || launch.kickoff.riders.iter().any(|r| r.aboard == 3)
            {
                break;
            }
            let next = |n: usize| {
                turns
                    .get(k + 1)
                    .and_then(|t| t.start.get(n))
                    .map(|w| Bytes::robo(w))
            };
            let mut film = FromFilm {
                rand: turn
                    .dice
                    .first()
                    .map_or(Rand::from_seed(0), |f| Rand::from_seed(hex(f[4]))),
                held: [0, 1].map(|n| next(n).map_or(0, |b| b.u16(0x3AC0))),
                hits: [0, 1].map(|n| {
                    turn.step
                        .get(n)
                        .map_or(0, |w| Bytes::robo(w).u16(0x376) as i16)
                }),
                places: [0, 1].map(|n| next(n).map_or(Vec3::ZERO, |b| b.vec(0x70))),
            };
            launch.kickoff.tick_watched(
                &setting,
                turn.held.unwrap_or([Buttons::NONE; 2]),
                turn.touches.unwrap_or([Buttons::NONE; 2]),
                &mut film,
                &mut |_| {},
            );
            if launch.kickoff.riders.iter().any(|r| r.aboard == 3) {
                break;
            }
            training.camera = launch.kickoff.cameras[0];
            let image = i64::from(turn.image);
            if wanted.contains(&image) {
                let list = scene.draw_list_with(&training, Some(&launch));
                // Débogage (`CUBE_PNG=<image du tour>`) : notre 3D de ce tour, en PNG.
                if std::env::var("CUBE_PNG").is_ok_and(|v| v == turn.image.to_string()) {
                    let rgba = scene.render(&list).to_rgba8();
                    let dir = format!("{root}out/hadron/cube_frames");
                    std::fs::create_dir_all(&dir).expect("dossier");
                    let path = format!("{dir}/{arena}_{scene_name}_{image}.png");
                    image::save_buffer(&path, &rgba, 256, 192, image::ExtendedColorType::Rgba8)
                        .expect("image");
                    eprintln!("PNG {path}");
                }
                lists.insert(image, list);
            }
        }

        for (&n, list) in &game {
            let best: Option<(i64, ListReport)> = candidates(n)
                .into_iter()
                .filter_map(|t| Some((t, compare(n, list, lists.get(&t)?))))
                // Le plus de polygones identiques, puis le compte le plus proche du jeu.
                .max_by_key(|(_, r)| (r.identical, std::cmp::Reverse(r.ours.abs_diff(r.game))));
            let Some((t, report)) = best else {
                totals.skipped += 1;
                continue;
            };
            if std::env::var("CUBE_DEBUG")
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
                == Some(n)
            {
                debug_robots(list, &lists[&t]);
            }
            totals.probes += 1;
            totals.identical += report.identical;
            totals.total += report.game;
            assert!(
                report.missing.is_empty() && report.extra.is_empty() && report.ours == report.game,
                "{arena} {scene_name} {n} (tour {t}) : {} polygones à nous pour {} ; blocs manquants {:?}, en trop {:?}",
                report.ours,
                report.game,
                report.missing,
                report.extra
            );
            if report.identical != report.game || report.ours != report.game {
                eprintln!(
                    "{arena} {scene_name} {n} (tour {t}) : {} / {} identiques, {} à nous ; manquent {:?} ; en trop {:?}",
                    report.identical, report.game, report.ours, report.missing, report.extra
                );
                for (name, attr, g, o, same) in &report.blocks {
                    if same != g || o != g {
                        eprintln!("    {name} {attr:08X} : jeu {g}, nous {o}, identiques {same}");
                    }
                }
                for e in report.errors.iter().take(2) {
                    eprintln!("    {e}");
                }
            }
            for (name, _, g, _, same) in &report.blocks {
                let robo = name.starts_with("nous") || name.starts_with("adversaire");
                let counts = if robo {
                    &mut totals.robo
                } else {
                    &mut totals.scene
                };
                counts.0 += same;
                counts.1 += g;
            }
        }
    }
    eprintln!(
        "{arena} : {} relevés ({} sautés, Robo sorti) : {} polygones identiques sur {} ; hors Robos {} sur {} ; Robos {} sur {}",
        totals.probes,
        totals.skipped,
        totals.identical,
        totals.total,
        totals.scene.0,
        totals.scene.1,
        totals.robo.0,
        totals.robo.1
    );
    assert_eq!(
        totals.identical, totals.total,
        "{arena} : polygones différents du jeu"
    );
    Some(totals)
}

/// Débogage (`CUBE_DEBUG=<image>`) : les blocs appariés comme dans `compare`, et pour chaque
/// bloc d'un Robo, l'écart (nous − jeu) du premier coin de quelques polygones (coordonnées de
/// découpe).
fn debug_robots(game: &[polys::Poly], ours: &DrawList) {
    let mine: Vec<polys::Poly> = ours.polygons.iter().map(polys::as_poly).collect();
    let (gb, ob) = (polys::blocks(game), polys::blocks(&mine));
    let key = |p: &polys::Poly| (p.attr & !0x001F_0000, p.tex & 0xFFFF_0000);
    let gk: Vec<_> = gb.iter().map(|r| key(&game[r.start])).collect();
    let ok: Vec<_> = ob.iter().map(|r| key(&mine[r.start])).collect();
    for (i, j) in polys::align(&gk, &ok) {
        let (g, o) = (&gb[i], &ob[j]);
        let label = ours
            .blocks
            .iter()
            .find(|b| b.range.contains(&o.start))
            .map_or("?", |b| b.label.as_str());
        if !(label.starts_with("nous") || label.starts_with("adversaire")) {
            continue;
        }
        eprintln!("{label} : jeu {}, nous {}", g.len(), o.len());
        for k in [0, g.len() / 2, g.len().saturating_sub(1)] {
            if k >= o.len() {
                continue;
            }
            let (a, b) = (&game[g.start + k], &mine[o.start + k]);
            let (gc, oc) = (a.vertices[0].clip, b.vertices[0].clip);
            let d: Vec<i32> = (0..4).map(|n| oc[n] - gc[n]).collect();
            eprintln!("   {k:3} jeu {gc:?}  écart {d:?}");
        }
    }
}
