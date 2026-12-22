//! Le juge de la couche son du jeu (EXP-057, palier 3, pas 3f3) : les relevés `driver_film.lua`
//! du pas 3f2 (`stage001`, `stage016`).
//!
//! Image : on donne à notre couche du jeu les mêmes demandes que le combat (cases des pupitres
//! jouées et arrêtées, table de l'arène, musique, arrêt de tout), avec le compteur d'images de
//! chacune, et l'on compare chaque appel qu'elle fait à NitroSystem aux lignes `nA` du relevé,
//! dans l'ordre. NitroSystem tourne dessous comme dans `nitro_film.rs` (départ : l'état relevé
//! au premier `NNS_SndMain`), parce qu'un arrêt par poignée dépend du lecteur qu'elle tient.
//!
//! Les pupitres sont reliés d'après ce qu'ils jouent dans le relevé (leurs noms viennent des
//! fiches des pièces, branchées au palier 5) ; les cases à nom fixe sont vérifiées par la
//! recherche par nom. Sans ROM ou sans relevé : test ignoré.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use hadron_audio::game::{GameSound, NitroCall, Table, handles};
use hadron_audio::nitro::{Handle, Library, arm9_decibels};

use crate::files::{hex_bytes, rom, trace};
use crate::nitro_film::seeded;

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("nombre hexadécimal")
}

fn signed(v: u32) -> i64 {
    i64::from(v as i32)
}

/// Les cases à nom fixe d'un pupitre de Robo et de la table de l'arène (`sound.md`), avec leur
/// priorité (−1 : celle de la fiche).
const ROBO_NAMES: [(usize, &str, i32); 16] = [
    (0, "SE_CANO_ROT_L", -1),
    (1, "SE_CANO_ROT_H", -1),
    (2, "SE_CANO_BOU", -1),
    (3, "SE_CANO_TRA", -1),
    (4, "SE_BODYPULL_S", -1),
    (5, "SE_BODYPULL_L", -1),
    (6, "SE_LAND_L", -1),
    (7, "SE_LAND_S", -1),
    (12, "SE_HIT_ROBO_MAG", -1),
    (17, "SE_SOULBOOST1", 0x7F),
    (20, "SE_HIT_GUN_WAL", -1),
    (21, "SE_HIT_GUN_ROBO", -1),
    (22, "SE_HIT_GUN_MUTEKI", -1),
    (23, "SE_OVERLOAD", 0x7E),
    (27, "SE_BOMBCUR", -1),
    (29, "SE_HIT_POD_WAL", -1),
];
const STAGE_NAMES: [&str; 6] = [
    "SE_POSE",
    "SE_CURMOV",
    "SE_DECIDE",
    "SE_CANCEL",
    "SE_ALERT_TIME",
    "SE_CANO_FIRE",
];

/// Une demande du combat.
enum Ask {
    Play {
        table: Table,
        case: usize,
        vblank: u32,
        last: u32,
    },
    RoboStop {
        robo: usize,
        case: usize,
        fade: i32,
    },
    RoboStopArc {
        robo: usize,
        case: usize,
        fade: i32,
    },
    StageStop {
        case: usize,
        fade: i32,
    },
    PlaySoundA(String),
    BgmPlay(i32),
    BgmStop(i32),
    StopAll,
}

/// Un appel à NitroSystem sous une forme comparable : (sorte, arguments).
fn ours(call: &NitroCall) -> (char, Vec<i64>) {
    let h = |h: &Handle| i64::from(*h);
    match call {
        NitroCall::StartArchived {
            handle,
            group,
            priority,
            arc,
            index,
        } => (
            'S',
            vec![
                h(handle),
                i64::from(*group),
                -1,
                i64::from(*priority),
                i64::from(*arc),
                i64::from(*index),
            ],
        ),
        NitroCall::StartSequence { handle, group, seq } => (
            'Q',
            vec![h(handle), i64::from(*group), -1, -1, i64::from(*seq)],
        ),
        NitroCall::Stop { handle, frames } => ('X', vec![h(handle), i64::from(*frames)]),
        NitroCall::StopArchived { arc, index, frames } => (
            'Y',
            vec![i64::from(*arc), i64::from(*index), i64::from(*frames)],
        ),
        NitroCall::Release(handle) => ('R', vec![h(handle)]),
        NitroCall::StopSoundAll => ('K', vec![]),
    }
}

fn judge(path: &str) {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(path) else { return };
    let decibels = arm9_decibels(rom.arm9_data()).expect("table de l'ARM9");
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let library = Library::new(Arc::from(sdat)).expect("archive son lisible");
    let lines: Vec<Vec<&str>> = log.lines().map(|l| l.split(';').collect()).collect();

    // 1. Où sont les tables dans la mémoire du jeu, et ce que chaque case joue : un départ
    // (ligne nA S) suit la demande qui l'a fait (sR, sA, sC).
    let mut bases: HashMap<Handle, (Table, usize)> = HashMap::new();
    let mut bound: HashMap<(Table, usize), (i32, i32, i32, i32)> = HashMap::new();
    let mut asking: Option<(Table, usize)> = None;
    for f in &lines {
        match f[0] {
            "sR" => {
                asking = Some((
                    Table::Robo(f[3].parse::<usize>().unwrap() - 1),
                    f[4].parse().unwrap(),
                ))
            }
            "sA" => asking = Some((Table::Stage, f[4].parse().unwrap())),
            "sC" => asking = Some((Table::Common, f[3].parse().unwrap())),
            "sX" if f[3] == "RoboSeStopArc" => {
                asking = Some((
                    Table::Robo(f[4].parse::<usize>().unwrap() - 1),
                    f[5].parse().unwrap(),
                ))
            }
            "nA" if f[4] == "S" => {
                if let Some((table, case)) = asking.take() {
                    let raw = hex(f[6]);
                    bases.insert(raw - 0x18 * case as u32, (table, 0));
                    let a: Vec<i32> = f[6..].iter().map(|v| hex(v) as i32).collect();
                    bound.insert((table, case), (a[1], a[3], a[4], a[5]));
                }
            }
            "nA" if f[4] == "Y" => {
                if let Some((table, case)) = asking.take() {
                    bound.entry((table, case)).or_insert((
                        -1,
                        -1,
                        hex(f[6]) as i32,
                        hex(f[7]) as i32,
                    ));
                }
            }
            _ => {}
        }
    }
    // Une poignée du jeu (son adresse) → la nôtre.
    let to_ours = |raw: u32| -> Handle {
        if raw == 0x020C_7F50 {
            return handles::BGM;
        }
        if raw == 0x020C_7F74 {
            return handles::CUE;
        }
        for (&base, &(table, _)) in &bases {
            if raw >= base && (raw - base).is_multiple_of(0x18) && (raw - base) / 0x18 < 71 {
                let case = ((raw - base) / 0x18) as usize;
                return match table {
                    Table::Robo(r) => handles::robo(r, case),
                    Table::Stage => handles::stage(case),
                    Table::Common => handles::common(case),
                    Table::Cue => handles::CUE,
                };
            }
        }
        raw
    };

    // 2. Le rejeu.
    let masks: Vec<(u64, u16)> = lines
        .iter()
        .filter(|f| f[0] == "aK")
        .map(|f| (f[4].parse().unwrap(), hex(f[5]) as u16))
        .collect();
    let mask_at = |c: u64| masks[masks.partition_point(|&(m, _)| m < c).saturating_sub(1)].1;
    let mut library = Some(library);
    let mut game: Option<GameSound> = None;
    let (mut players, mut lists, mut groups) = (
        vec![vec![0u8; 0x44]; 16],
        vec![vec![0u8; 12]; 2],
        vec![vec![0u8; 0x24]; 32],
    );
    let mut bgm_seed = -1;
    let mut pending_main: Option<u64> = None;
    let mut asked: Option<(Table, usize)> = None;
    let mut expected: VecDeque<(char, Vec<i64>)> = VecDeque::new();
    let mut produced: VecDeque<(char, Vec<i64>)> = VecDeque::new();
    let mut seen_last: HashMap<Handle, ()> = HashMap::new();
    let (mut asks, mut compared) = (0, 0);
    let mut frame = 0;
    // Exécute NNS_SndMain dès que sa mémoire est entièrement lue (les lignes nD qui le suivent).
    let run_main = |game: &mut Option<GameSound>,
                    library: &mut Option<Library>,
                    players: &[Vec<u8>],
                    lists: &[Vec<u8>],
                    groups: &[Vec<u8>],
                    bgm: i32,
                    cycles: u64| {
        let g = game.get_or_insert_with(|| {
            let mut nitro = seeded(library.take().unwrap(), decibels, players, lists, groups);
            for p in &mut nitro.players {
                p.handle = p.handle.map(to_ours);
            }
            let mut g = GameSound::new(nitro);
            g.add_robo();
            g.add_robo();
            for (&(table, case), &(group, prio, arc, index)) in &bound {
                g.bind(table, case, group, prio, arc, index);
            }
            g.bgm_current = bgm;
            g
        });
        g.nitro.main(mask_at(cycles));
        g.nitro.take_sent();
    };
    for f in &lines {
        if f[0] != "nD"
            && let Some(c) = pending_main.take()
        {
            run_main(
                &mut game,
                &mut library,
                &players,
                &lists,
                &groups,
                bgm_seed,
                c,
            );
        }
        if f[2].parse::<u32>().is_ok() {
            frame = f[2].parse().unwrap();
        }
        let mut ask: Option<Ask> = None;
        match f[0] {
            "nM" => pending_main = Some(f[3].parse().unwrap()),
            "nD" => match f[3] {
                "P" => players[f[4].parse::<usize>().unwrap()] = hex_bytes(f[5]),
                "L" => lists[f[4].parse::<usize>().unwrap()] = hex_bytes(f[5]),
                "G" => groups[f[4].parse::<usize>().unwrap()] = hex_bytes(f[5]),
                "B" => bgm_seed = hex(f[5].split(',').next().unwrap()) as i32,
                _ => {}
            },
            "nV" => {
                if let Some(g) = game.as_mut() {
                    g.nitro.set_group_volume(hex(f[4]) as u8, hex(f[5]) as u8);
                }
            }
            "sR" => {
                asked = Some((
                    Table::Robo(f[3].parse::<usize>().unwrap() - 1),
                    f[4].parse().unwrap(),
                ))
            }
            "sA" => asked = Some((Table::Stage, f[4].parse().unwrap())),
            "sC" => asked = Some((Table::Common, f[3].parse().unwrap())),
            "sP" => {
                if let Some((table, case)) = asked.take() {
                    ask = Some(Ask::Play {
                        table,
                        case,
                        vblank: f[6].parse().unwrap(),
                        last: f[5].parse().unwrap(),
                    });
                }
            }
            "sX" => {
                let (who, case, fade) = (f[4], f[5].parse().unwrap(), f[6].parse().unwrap());
                ask = Some(match f[3] {
                    "RoboSeStop" => Ask::RoboStop {
                        robo: who.parse::<usize>().unwrap() - 1,
                        case,
                        fade,
                    },
                    "RoboSeStopArc" => Ask::RoboStopArc {
                        robo: who.parse::<usize>().unwrap() - 1,
                        case,
                        fade,
                    },
                    _ => Ask::StageStop { case, fade },
                });
            }
            "sM" => ask = Some(Ask::PlaySoundA(f[3].to_string())),
            // Appelées par PlaySoundA et SoundBgmPlay, elles en font partie.
            "sB" if hex(f[4]) != 0x0203_7148 => ask = Some(Ask::BgmPlay(f[3].parse().unwrap())),
            "sN" if !(0x0203_7154..0x0203_71F4).contains(&hex(f[4])) => {
                ask = Some(Ask::BgmStop(f[3].parse().unwrap()))
            }
            // NNS_SndStopSoundAll appelé par SoundStopAll : la demande, c'est SoundStopAll.
            "nA" if f[4] == "K" && hex(f[5]) == 0x0203_7668 => {
                ask = Some(Ask::StopAll);
                if game.is_some() {
                    expected.push_back(('K', vec![]));
                }
            }
            "nA" if game.is_some() => {
                let caller = hex(f[5]);
                let internal = (f[4] == "A" && (0x020A_BE64..0x020A_BEB8).contains(&caller))
                    || (f[4] == "R" && (0x020A_C498..0x020A_C544).contains(&caller));
                if !internal {
                    let mut args: Vec<i64> = f[6..].iter().map(|v| signed(hex(v))).collect();
                    if matches!(f[4], "S" | "Q" | "X" | "R") {
                        args[0] = i64::from(to_ours(hex(f[6])));
                    }
                    expected.push_back((f[4].chars().next().unwrap(), args));
                }
            }
            _ => {}
        }
        if let (Some(ask), Some(g)) = (ask, game.as_mut()) {
            let at = format!("image {frame}");
            match ask {
                Ask::Play {
                    table,
                    case,
                    vblank,
                    last,
                } => {
                    // La dernière image de départ de la poignée : apprise à son premier départ
                    // relevé (avant, l'histoire n'est pas relevée), comparée ensuite.
                    let handle = match table {
                        Table::Robo(r) => handles::robo(r, case),
                        Table::Stage => handles::stage(case),
                        Table::Common => handles::common(case),
                        Table::Cue => handles::CUE,
                    };
                    let slot = match table {
                        Table::Robo(r) => &mut g.robos[r][case],
                        Table::Stage => &mut g.stage[case],
                        Table::Common => &mut g.common[case],
                        Table::Cue => &mut g.cue[0],
                    };
                    if seen_last.insert(handle, ()).is_none() {
                        slot.last_start = last;
                    }
                    assert_eq!(
                        slot.last_start, last,
                        "{at} : dernier départ de {table:?} {case}"
                    );
                    match table {
                        Table::Robo(r) => g.robo_play(r, case, vblank),
                        Table::Stage => g.stage_play(case, vblank),
                        Table::Common => g.common_play(case, vblank),
                        Table::Cue => unreachable!(),
                    }
                    .expect("départ");
                }
                // En combat, un tour dure 2 images (FramesSinceLastTick).
                Ask::RoboStop { robo, case, fade } => g.robo_stop(robo, case, fade, 2),
                Ask::RoboStopArc { robo, case, fade } => g.robo_stop_archived(robo, case, fade),
                Ask::StageStop { case, fade } => g.stage_stop(case, fade, 2),
                Ask::PlaySoundA(name) => g.play_sound_a(&name).expect("musique"),
                Ask::BgmPlay(seq) => g.bgm_play(seq).expect("musique"),
                Ask::BgmStop(fade) => g.bgm_stop(fade),
                Ask::StopAll => g.stop_all(),
            }
            asks += 1;
            produced.extend(g.take_calls().iter().map(ours));
        }
        while !expected.is_empty() && !produced.is_empty() {
            let (game_call, us) = (expected.pop_front().unwrap(), produced.pop_front().unwrap());
            assert_eq!(
                us, game_call,
                "image {frame} : appel {compared} à NitroSystem"
            );
            compared += 1;
        }
    }
    assert!(
        expected.is_empty() && produced.is_empty(),
        "appels restants : jeu {expected:?}, nous {produced:?}"
    );
    // Les cases à nom fixe : la recherche par nom donne le rang que le jeu joue.
    let lib = &game.as_ref().unwrap().nitro.library;
    for ((table, case), (_, prio, arc, index)) in &bound {
        let named = match table {
            Table::Robo(_) => ROBO_NAMES.iter().find(|n| n.0 == *case).map(|n| (n.1, n.2)),
            Table::Stage => STAGE_NAMES.get(*case).map(|&n| (n, 0x7F)),
            _ => None,
        };
        if let Some((name, priority)) = named {
            assert_eq!(
                lib.archived_index_by_name(*arc as u16, name).map(i32::from),
                Some(*index),
                "{table:?} {case} : {name}"
            );
            assert_eq!(*prio, priority, "{table:?} {case} : priorité");
        }
    }
    println!("{path} : {asks} demandes, {compared} appels à NitroSystem identiques au jeu");
    assert!(compared > 80, "trop peu d'appels jugés : {compared}");
}

#[test]
fn the_game_calls_nitro_system_like_the_stage001_fight() {
    judge("traces/launch_film_stage001_pilote2.log");
}

#[test]
fn the_game_calls_nitro_system_like_the_stage016_fight() {
    judge("traces/launch_film_stage016_pilote2.log");
}

/// La règle « une fois par image » de `SoundHandleExPlay`, sur les 44 scènes du relevé
/// `sound_probe.lua` (pas 2b : 54 demandes refusées parce que leur poignée était déjà partie
/// dans l'image). Chaque demande d'une case (ligne `P` : poignée, dernière image de départ,
/// compteur d'images) passe par notre couche ; les départs qu'elle fait doivent être, dans
/// l'ordre, ceux du jeu (lignes `S`). Les cases sont reliées d'après ce qu'elles jouent.
#[test]
fn a_case_starts_at_most_once_per_frame_in_the_pickup_scenes() {
    let Some(rom) = rom() else { return };
    let dir = crate::files::repo_root().join("traces/probe/sound");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("{} absent : test ignoré.", dir.display());
        return;
    };
    let decibels = arm9_decibels(rom.arm9_data()).expect("table de l'ARM9");
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let library = Library::new(Arc::from(sdat)).expect("archive son lisible");
    let table_of = |label: &str| -> Option<(Table, usize)> {
        let (who, case) = label.split_once(':')?;
        Some((
            Table::Robo(who.parse::<usize>().ok()?.checked_sub(1)?),
            case.parse().ok()?,
        ))
    };
    let (mut asks, mut starts, mut refused, mut scenes) = (0, 0, 0, 0);
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with("_sound.log"))
        .collect();
    paths.sort();
    for path in paths {
        let text = std::fs::read_to_string(&path).expect("relevé lisible");
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
        let mut game = GameSound::new(hadron_audio::Nitro::new(library.clone(), decibels));
        game.add_robo();
        game.add_robo();
        // Ce que joue chaque case (ligne S : r1 groupe, r3 priorité, archive, rang).
        for f in lines.iter().filter(|f| f[0] == "S") {
            if let Some((table, case)) = table_of(f[2]) {
                let a: Vec<i32> = f[3..].iter().map(|v| v.parse().unwrap()).collect();
                game.bind(table, case, a[0], a[2], a[3], a[4]);
            }
        }
        let expected: Vec<String> = lines
            .iter()
            .filter(|f| f[0] == "S" && table_of(f[2]).is_some())
            .map(|f| f[2].to_string())
            .collect();
        let mut ours: Vec<String> = Vec::new();
        let mut seen: HashMap<String, ()> = HashMap::new();
        for f in lines.iter().filter(|f| f[0] == "P") {
            let Some((table, case)) = table_of(f[2]) else {
                continue;
            };
            let (last, vblank): (u32, u32) = (f[4].parse().unwrap(), f[5].parse().unwrap());
            let Table::Robo(r) = table else {
                unreachable!()
            };
            let slot = &mut game.robos[r][case];
            if seen.insert(f[2].to_string(), ()).is_none() {
                slot.last_start = last;
            }
            assert_eq!(
                slot.last_start,
                last,
                "{} image {} : dernier départ de {}",
                path.display(),
                f[1],
                f[2]
            );
            game.robo_play(r, case, vblank).expect("départ");
            let calls = game.take_calls();
            if calls.is_empty() {
                refused += 1;
            }
            ours.extend(calls.iter().map(|_| f[2].to_string()));
            asks += 1;
        }
        assert_eq!(ours, expected, "{} : départs", path.display());
        starts += ours.len();
        scenes += 1;
    }
    println!(
        "{scenes} scènes : {asks} demandes, {starts} départs, {refused} refusées, comme le jeu"
    );
    // 42 scènes du pas 2b, plus `double_saut` et `surcharge` (bilan de la Phase 9).
    assert!(
        scenes == 44 && refused > 50,
        "{scenes} scènes, {refused} refus"
    );
}
