//! Les tirs de l'adversaire dessinés par la puce imitée contre le jeu (intermède « l'IA adverse
//! au banc d'essai », clôture) : ses balles, sa bombe (visée, obus, explosions), ses pods, et
//! les lueurs de charge de sa bombe et de son pod.
//!
//! Image : on rejoue en boucle fermée de vrais combats contre l'IA du jeu, deux films
//! d'EXP-062, préparés par la recette du banc (`Setup` avec `foe_ai` et `foe_whole`) :
//! - `cmd025` dans `stage001` : `LT_02` armé de `gun003`, `bomb002`, `pod051` (trois armes
//!   différentes des nôtres) ;
//! - `sub116` dans `stage023` : `UG_01` armé de `gun035`, `bomb036`, `pod039`, qui charge sa
//!   bombe et son pod (les lueurs ; `cmd025` ne charge jamais).
//!
//! Le combat
//! ne lit du film que nos touches et, au premier tour, le générateur (comme `ai_fight.rs`) ; la
//! place des deux Robos est vérifiée à chaque tour contre le jeu.
//!
//! Deux temps :
//! 1. `FOE_SHOTS_PICK=1` : le rejeu choisit les tours à relever (ceux où l'adversaire a une
//!    balle en vol, vise, a un obus, un pod, une explosion ou une lueur de charge) et écrit
//!    les images des relevés dans `traces/foe_shots/<fiche>_frames.txt`, que lit
//!    `tools/bizhawk-lua/foe_shots_draw.lua` ;
//! 2. sans lui : chaque relevé de `traces/foe_shots/<fiche>.log` est comparé, polygone par
//!    polygone, à notre liste de l'un des trois derniers tours commencés avant lui (le meilleur,
//!    comme `cube_frames.rs`).
//!
//! Exigé identique au jeu : tout, polygone par polygone, et en particulier tous les blocs de
//! l'adversaire (son Robo, ses balles, obus, pods, explosions, lueurs).
//!
//! Notre Robo part avec la saleté de la sauvegarde (`combat_save` du module commun, posée par
//! `load_fight`, EXP-066) : partis propres, nos pièces
//! changeaient de couleur trop tard (EXP-063).
//!
//! Sans ROM, film ou relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use crate::assets_common::{Bytes, hex};
use crate::files::{rom, trace};
use crate::polys::{ListReport, compare, read_game};
use hadron_assets::{Loadout, OUR_BODY};
use hadron_client::setup::{Fight, Setup, load_fight};
use hadron_client::software::DrawList;
use hadron_sim::bomb::ShellState;
use hadron_sim::gun::BulletState;
use hadron_sim::pod::PodState;
use hadron_sim::training::Training;
use hadron_sim::training::launch::Launch;
use hadron_sim::{Buttons, Rand};

/// Les films : l'arène et la fiche de l'adversaire entier.
const FILMS: [(&str, &str); 2] = [("stage001", "cmd025"), ("stage023", "sub116")];
/// Les tours retenus par genre de tir, au plus.
const PER_KIND: usize = 4;

/// Un tour du film : son image de départ, la ligne de l'IA, l'état des deux Robos au début
/// du tour (lignes `R … T`), nos touches lues en fin de tour (ligne `K`).
#[derive(Default)]
struct Tour<'a> {
    image: i64,
    ai: Option<&'a [&'a str]>,
    start: Vec<&'a [&'a str]>,
    read: Option<Buttons>,
}

fn tours<'a>(lines: &'a [Vec<&'a str>]) -> Vec<Tour<'a>> {
    let mut out: Vec<Tour> = Vec::new();
    let mut ai = None;
    for f in lines.iter().filter(|f| f.len() > 3 && f[1] == "combat") {
        match f[0] {
            "AI" => ai = Some(&f[..]),
            "T" => out.push(Tour {
                image: f[2].parse().expect("image du tour"),
                ai: ai.take(),
                ..Tour::default()
            }),
            "R" if f[3] == "T" => {
                if let Some(t) = out.last_mut() {
                    t.start.push(&f[5..]);
                }
            }
            "K" => {
                if let Some(t) = out.last_mut() {
                    t.read = Some(Buttons::from_bits(hex(f[3]) as u16));
                }
            }
            _ => {}
        }
    }
    out
}

/// Les genres de tir de l'adversaire présents à ce tour (après le tour, tels que dessinés).
fn foe_kinds(training: &Training) -> Vec<&'static str> {
    let Some(foe) = &training.foe else {
        return Vec::new();
    };
    let mut kinds = Vec::new();
    if foe
        .gun
        .as_ref()
        .is_some_and(|g| g.bullets.iter().any(|b| b.state != BulletState::Free))
    {
        kinds.push("balle");
    }
    if let Some(arm) = &foe.bomb {
        if arm.bomb.aiming == 1 {
            kinds.push("visée");
        }
        let shells = &arm.bomb.shells;
        if shells
            .iter()
            .any(|s| matches!(s.state, ShellState::Flying | ShellState::Laid))
        {
            kinds.push("obus");
        }
        if shells.iter().any(|s| s.state == ShellState::Blasting) {
            kinds.push("explosion de bombe");
        }
    }
    if let Some(arm) = &foe.pod {
        if arm.pod.slots.iter().any(|s| s.state == PodState::Flying) {
            kinds.push("pod");
        }
        if arm.pod.slots.iter().any(|s| s.state == PodState::Blasting) {
            kinds.push("explosion de pod");
        }
    }
    if foe.glows.bomb.is_some() {
        kinds.push("lueur de bombe");
    }
    if foe.glows.pod.is_some() {
        kinds.push("lueur de pod");
    }
    kinds
}

/// `PER_KIND` tours répartis parmi `turns` (le premier, puis à intervalles égaux).
fn spread(turns: &[usize]) -> Vec<usize> {
    if turns.len() <= PER_KIND {
        return turns.to_vec();
    }
    (0..PER_KIND)
        .map(|i| turns[i * (turns.len() - 1) / (PER_KIND - 1)])
        .collect()
}

#[test]
fn foe_shots_draw_like_the_game() {
    for (arena, foe) in FILMS {
        check(arena, foe);
    }
}

/// Rejoue le film de `foe` dans `arena` ; choisit les relevés ou les compare (voir l'en-tête).
fn check(arena: &str, foe: &str) {
    let film_path = format!("traces/launch_film_{arena}_ai_combat_foe_{foe}.log");
    let (Some(rom), Some(film)) = (rom(), trace(film_path)) else {
        return;
    };
    let pick = std::env::var("FOE_SHOTS_PICK").is_ok();
    let log = if pick {
        None
    } else {
        let Some(log) = trace(format!("traces/foe_shots/{foe}.log")) else {
            return;
        };
        Some(log)
    };
    let lines: Vec<Vec<&str>> = film.lines().map(|l| l.split(';').collect()).collect();
    let tours = tours(&lines);
    // L'apparition du canon imposée par le relevé, sinon le « pop » (comme `ai_fight.rs`).
    let intro = lines
        .iter()
        .filter(|f| f.len() > 3 && f[0] == "#" && f[1] == "combat")
        .find_map(|f| {
            f[3].strip_prefix("intro ")?
                .split(" -> ")
                .nth(1)?
                .parse()
                .ok()
        })
        .unwrap_or(0);
    // Le combat par la recette du banc : l'adversaire entier de la fiche, dans son arène ; notre
    // saleté de départ, celle de la sauvegarde, posée par `load_fight` comme dans le client.
    let Some(save) = crate::assets_common::combat_save() else {
        return;
    };
    let setup = Setup {
        save: Some(std::sync::Arc::new(save)),
        arena: arena.to_owned(),
        foe_ai: Some(foe.to_owned()),
        foe_whole: true,
        cannon_intro: Some(intro),
        ..Setup::default()
    };
    assert_eq!(
        setup.loadout,
        Loadout::new(OUR_BODY),
        "nos pièces : celles du film"
    );
    let Fight {
        params,
        arena,
        launch_data,
        software,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut scene = software.expect("scène logicielle");
    let mut training = params
        .duel()
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let mut launch = Some(Launch::start(
        launch_data.expect("arène à cube"),
        &mut training,
    ));

    // Les relevés du jeu, et les tours à dessiner pour eux.
    let game = log.as_deref().map(read_game).unwrap_or_default();
    let images: Vec<i64> = tours.iter().map(|t| t.image).collect();
    let candidates = |n: i64| -> Vec<i64> {
        let before: Vec<i64> = images.iter().copied().filter(|&t| t < n).collect();
        before.iter().rev().take(3).copied().collect()
    };
    let wanted: Vec<i64> = game.keys().flat_map(|&n| candidates(n)).collect();
    let mut lists: BTreeMap<i64, DrawList> = BTreeMap::new();
    let mut by_kind: BTreeMap<&str, Vec<usize>> = BTreeMap::new();

    let first = tours
        .iter()
        .position(|t| t.ai.is_some())
        .expect("lignes AI");
    let mut checked = 0;
    for (k, tour) in tours.iter().enumerate().skip(first) {
        let Some(ai) = tour.ai else { continue };
        if k == first {
            training.rand = Rand::from_seed(hex(ai[3]));
        }
        match &mut launch {
            Some(l) => l.tick(&mut training),
            None => {
                training.tick();
            }
        }
        if launch.as_ref().is_some_and(Launch::done) {
            launch = None;
        }
        training.read_input(tour.read.unwrap_or(Buttons::NONE), false);
        if wanted.contains(&tour.image) {
            lists.insert(tour.image, scene.draw_list_with(&training, launch.as_ref()));
        }
        for kind in foe_kinds(&training) {
            by_kind.entry(kind).or_default().push(k);
        }
        // Les deux Robos sortis : à la place du jeu au début du tour suivant.
        let Some(next) = tours.get(k + 1).filter(|n| n.start.len() == 2) else {
            continue;
        };
        let ours = [
            training.mover.walker.position.raw(),
            training
                .foe
                .as_ref()
                .expect("adversaire")
                .mover
                .walker
                .position
                .raw(),
        ];
        for (i, place) in ours.into_iter().enumerate() {
            if launch.as_ref().is_none_or(|l| l.released(i)) {
                let game = Bytes::robo(next.start[i]).vec(0x70).raw();
                assert_eq!(place, game, "Robo {i}, tour {k} (image {})", tour.image);
                checked += 1;
            }
        }
    }
    let counts: Vec<String> = by_kind
        .iter()
        .map(|(kind, turns)| format!("{kind} {}", turns.len()))
        .collect();
    eprintln!(
        "{foe} : {} tours rejoués, {checked} places identiques au jeu ; tirs de l'adversaire : {}",
        tours.len() - first,
        counts.join(", ")
    );

    if pick {
        // Pour un tour qui part à l'image F : relevés à la fin de F + 2 et F + 3 (règle de
        // `cube_draw.lua`, EXP-038), captures de F + 3 et F + 4.
        let mut frames: Vec<i64> = by_kind
            .values()
            .flat_map(|turns| spread(turns))
            .flat_map(|k| [tours[k].image + 2, tours[k].image + 3])
            .collect();
        frames.sort_unstable();
        frames.dedup();
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let text: String = frames.iter().map(|f| format!("{f}\n")).collect();
        let path = format!("traces/foe_shots/{foe}_frames.txt");
        std::fs::write(format!("{root}{path}"), text).expect("traces/foe_shots/ existe");
        eprintln!("{foe} : {} images à relever → {path}", frames.len());
        return;
    }

    let (mut probes, mut identical, mut total) = (0, 0, 0);
    let (mut foe_same, mut foe_total) = (0, 0);
    // Les modèles de l'adversaire relevés (son Robo, ses tirs, ses lueurs), et leurs polygones.
    let mut foe_models: BTreeMap<String, usize> = BTreeMap::new();
    for (&n, list) in &game {
        let best: Option<(i64, ListReport)> = candidates(n)
            .into_iter()
            .filter_map(|t| Some((t, compare(n, list, lists.get(&t)?))))
            .max_by_key(|(_, r)| (r.identical, std::cmp::Reverse(r.ours.abs_diff(r.game))));
        let Some((t, report)) = best else {
            continue;
        };
        probes += 1;
        assert!(
            report.missing.is_empty() && report.extra.is_empty() && report.ours == report.game,
            "{foe} {n} (tour {t}) : {} polygones à nous pour {} ; blocs manquants {:?}, en trop {:?}",
            report.ours,
            report.game,
            report.missing,
            report.extra
        );
        identical += report.identical;
        total += report.game;
        for (name, _, g, _, same) in &report.blocks {
            if let Some(rest) = name.strip_prefix("adversaire : ") {
                foe_same += same;
                foe_total += g;
                let model = rest.split(' ').next().unwrap_or(rest).to_owned();
                *foe_models.entry(model).or_default() += g;
            }
        }
        if report.identical != report.game {
            eprintln!(
                "{foe} {n} (tour {t}) : {} / {} identiques, {} à nous ; manquent {:?} ; en trop {:?}",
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
    }
    eprintln!(
        "{foe} : {probes} relevés : {identical} polygones identiques sur {total} ; ceux de l'adversaire {foe_same} sur {foe_total}"
    );
    let models: Vec<String> = foe_models.iter().map(|(m, n)| format!("{m} {n}")).collect();
    eprintln!(
        "{foe} : modèles de l'adversaire relevés : {}",
        models.join(", ")
    );
    assert!(probes > 0, "{foe} : aucun relevé comparé");
    assert!(
        foe_total > 0,
        "{foe} : aucun polygone de l'adversaire relevé"
    );
    assert_eq!(
        foe_same, foe_total,
        "{foe} : polygones de l'adversaire différents du jeu"
    );
    assert_eq!(identical, total, "{foe} : polygones différents du jeu");
}
