//! Le juge de la couche NitroSystem (EXP-057, palier 3, pas 3f3c) : les relevés
//! `driver_film.lua` du pas 3f2 (`stage001`, `stage016`), côté ARM9.
//!
//! Image : on fait travailler notre secrétariat à côté de celui du jeu. On lui transmet les
//! mêmes appels (départs, arrêts, poignées libérées, volumes des groupes), dans le même ordre,
//! et à chaque tour (`NNS_SndMain`) le même masque des lecteurs qui jouent dans le pilote ; on
//! compare chaque envoi, commande par commande, et l'état de ses lecteurs, de ses listes et de
//! ses groupes à chaque tour. Départ : l'état relevé au premier `NNS_SndMain`. Sans ROM ou sans
//! relevé : test ignoré.

use std::collections::VecDeque;
use std::sync::Arc;

use hadron_audio::nitro::{Command, Fader, Handle, Library, Nitro, NitroPlayer, arm9_decibels};
use hadron_audio::tables::DriverTables;

use crate::files::{hex_bytes, rom, trace};

const PLAYERS_AT: u32 = 0x020E_123C;
const GROUPS_AT: u32 = 0x020E_167C;

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("nombre hexadécimal")
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Ce que le relevé montre, dans l'ordre.
enum Event {
    /// Entrée de `NNS_SndMain`, la mémoire qui suit, et le masque du pilote à ce moment.
    Main {
        frame: u32,
        dumps: Vec<(String, usize, Vec<u8>)>,
        playing: u16,
    },
    /// Un appel du jeu : sorte, appelant, arguments.
    Call {
        kind: String,
        caller: u32,
        args: Vec<u32>,
    },
    /// Une commande écrite pour le pilote.
    Cmd {
        kind: String,
        args: Vec<u32>,
    },
    /// Un envoi.
    Flush,
    GroupVolume {
        group: u8,
        volume: u8,
    },
}

/// Un lecteur de NitroSystem d'après sa mémoire (`SndSeqPlayer`, 0x44 octets).
pub(crate) fn player_from(mem: &[u8]) -> NitroPlayer {
    let slot = u32_at(mem, 4);
    let handle = u32_at(mem, 0);
    let i32_at = |at: usize| u32_at(mem, at) as i32;
    NitroPlayer {
        state: mem[0x2C],
        started: mem[0x2D] != 0,
        start_pending: mem[0x2F] != 0,
        tag_sent: mem[0x2D] != 0,
        kind: mem[0x34],
        seq_no: u16_at(mem, 0x38),
        arc_index: u16_at(mem, 0x3A),
        priority: mem[0x3D],
        volume_sent: u16_at(mem, 0x3E) as i16,
        initial_volume: mem[0x40],
        volume: mem[0x41],
        fader: Fader {
            origin: i32_at(0x1C),
            target: i32_at(0x20),
            counter: i32_at(0x24),
            frames: i32_at(0x28),
        },
        group: (slot != 0).then(|| ((slot - GROUPS_AT) / 0x24) as u8),
        handle: (handle != 0).then_some(handle as Handle),
    }
}

/// Suit une liste de NitroSystem (`FndList` : tête, queue, nombre, place du lien).
pub(crate) fn walk(list: &[u8], players: &[Vec<u8>]) -> Vec<u8> {
    let link = usize::from(u16_at(list, 0xA));
    let mut out = Vec::new();
    let mut node = u32_at(list, 0);
    while node != 0 {
        let n = ((node - PLAYERS_AT) / 0x44) as usize;
        out.push(n as u8);
        node = u32_at(&players[n], link + 4);
    }
    out
}

/// Une commande relevée (sorte, arguments) sous la forme de la nôtre, pour comparer.
fn describe(c: &Command) -> (String, Vec<u32>) {
    match c {
        Command::Prepare { player, offset, .. } => ("S".into(), vec![u32::from(*player), *offset]),
        Command::Start(p) => ("G".into(), vec![u32::from(*p)]),
        Command::Stop(p) => ("X".into(), vec![u32::from(*p)]),
        Command::Volume(p, v) => ("V".into(), vec![u32::from(*p), *v as i32 as u32]),
        Command::Priority(p, v) => ("P".into(), vec![u32::from(*p), u32::from(*v)]),
        Command::StopChannels => ("D".into(), Vec::new()),
    }
}

/// NitroSystem dans l'état relevé au premier `NNS_SndMain` : lecteurs, listes, groupes 0, 10, 11.
pub(crate) fn seeded(
    library: Library,
    decibels: [i16; 128],
    players: &[Vec<u8>],
    lists: &[Vec<u8>],
    groups: &[Vec<u8>],
) -> Nitro {
    let mut n = Nitro::new(library, decibels);
    n.players = players.iter().map(|m| player_from(m)).collect();
    n.free = walk(&lists[0], players).into();
    n.active = walk(&lists[1], players);
    for g in [0usize, 10, 11] {
        n.groups[g].players = walk(&groups[g], players);
        n.groups[g].volume = groups[g][0x20];
    }
    n
}

/// Un appel du jeu relevé (ligne `nA` : sorte, appelant, arguments), transmis à NitroSystem.
pub(crate) fn apply_call(n: &mut Nitro, kind: &str, caller: u32, args: &[u32]) {
    let opt = |v: u32| (v as i32 >= 0).then_some(v as u8);
    match kind {
        "S" => {
            let mut request = n
                .library
                .archived(args[4] as u16, args[5] as u16)
                .expect("séquence d'archive");
            if args[2] as i32 >= 0 {
                request.bank = args[2] as u16;
            }
            n.start(args[0], &request, opt(args[1]), opt(args[3]))
                .expect("départ");
        }
        "Q" => {
            let mut request = n.library.sequence(args[4] as u16).expect("séquence");
            if args[2] as i32 >= 0 {
                request.bank = args[2] as u16;
            }
            n.start(args[0], &request, opt(args[1]), opt(args[3]))
                .expect("départ");
        }
        "X" => n.stop_handle(args[0], args[1] as i32),
        "Y" => n.stop_archived(args[0] as u16, args[1] as u16, args[2] as i32),
        "Z" => n.stop_group(args[0] as u8, args[1] as i32),
        // L'arrêt de tout appelé par NNS_SndStopSoundAll en fait partie.
        "A" if !(0x020A_BE64..0x020A_BEB8).contains(&caller) => n.stop_all(args[0] as i32),
        "K" => n.stop_sound_all(),
        // La poignée libérée par un départ (NNSi_SndPlayerAllocSeqPlayer) en fait partie.
        "R" if !(0x020A_C498..0x020A_C544).contains(&caller) => n.release(args[0]),
        _ => {}
    }
}

fn judge(path: &str) {
    let Some(rom) = rom() else { return };
    let Some(log) = trace(path) else { return };
    let tables = DriverTables::from_arm7(rom.arm7_data()).expect("tables du pilote");
    // La table des décibels de NitroSystem n'est pas celle du pilote (amplitude, et non carré).
    let decibels = arm9_decibels(rom.arm9_data()).expect("table de l'ARM9");
    assert_eq!((decibels[64], tables.decibels[64]), (-60, -119));
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let library = Library::new(Arc::from(sdat)).expect("archive son lisible");

    // 0. Le masque des lecteurs qui jouent, tel que NNS_SndMain le lit : le dernier écrit par
    // le pilote avant lui (fin de SND_SeqMainArm7, ligne aK). Un délai fixe après la lecture
    // des commandes ne suffit pas : à 4 089 cycles, le masque n'était pas encore écrit.
    let written: Vec<(u64, u16)> = log
        .lines()
        .filter(|l| l.starts_with("aK;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[4].parse().unwrap(), hex(f[5]) as u16)
        })
        .collect();
    let playing_at = |cycles: u64| -> u16 {
        let i = written.partition_point(|&(c, _)| c < cycles);
        written[i.saturating_sub(1)].1
    };

    // 1. Le relevé, en événements.
    let mut events: Vec<Event> = Vec::new();
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "nM" => events.push(Event::Main {
                frame: f[2].parse().unwrap(),
                dumps: Vec::new(),
                playing: playing_at(f[3].parse().unwrap()),
            }),
            "nD" => {
                if let Some(Event::Main { dumps, .. }) = events.last_mut()
                    && f[3] != "B"
                {
                    dumps.push((f[3].to_string(), f[4].parse().unwrap(), hex_bytes(f[5])));
                }
            }
            "nA" => events.push(Event::Call {
                kind: f[4].to_string(),
                caller: hex(f[5]),
                args: f[6..].iter().map(|a| hex(a)).collect(),
            }),
            "nC" => events.push(Event::Cmd {
                kind: f[4].to_string(),
                args: f[5..].iter().map(|a| hex(a)).collect(),
            }),
            "nF" => events.push(Event::Flush),
            "nV" => events.push(Event::GroupVolume {
                group: hex(f[4]) as u8,
                volume: hex(f[5]) as u8,
            }),
            _ => {}
        }
    }

    // 2. Le rejeu.
    let mut nitro: Option<Nitro> = None;
    let mut players = vec![vec![0u8; 0x44]; 16];
    let mut lists = vec![vec![0u8; 12]; 2];
    let mut groups = vec![vec![0u8; 0x24]; 32];
    let mut relevé: Vec<(String, Vec<u32>)> = Vec::new();
    let mut ours: VecDeque<Vec<Command>> = VecDeque::new();
    let (mut mains, mut batches, mut commands, mut calls) = (0, 0, 0, 0);
    let mut frame = 0;
    let mut library = Some(library);
    for event in &events {
        match event {
            Event::Main {
                frame: f,
                dumps,
                playing,
            } => {
                frame = *f;
                for (kind, n, bytes) in dumps {
                    match kind.as_str() {
                        "P" => players[*n] = bytes.clone(),
                        "L" => lists[*n] = bytes.clone(),
                        "G" => groups[*n] = bytes.clone(),
                        _ => {}
                    }
                }
                let n = nitro.get_or_insert_with(|| {
                    seeded(library.take().unwrap(), decibels, &players, &lists, &groups)
                });
                let at = format!("image {frame}, tour {mains} de NitroSystem");
                for (k, mem) in players.iter().enumerate() {
                    let game = player_from(mem);
                    let us = &n.players[k];
                    if game.state == 0 && us.state == 0 {
                        continue;
                    }
                    let mut us = us.clone();
                    us.tag_sent = game.tag_sent;
                    assert_eq!(us, game, "{at} : lecteur {k}");
                }
                assert_eq!(
                    n.free,
                    VecDeque::from(walk(&lists[0], &players)),
                    "{at} : lecteurs libres"
                );
                assert_eq!(
                    n.active,
                    walk(&lists[1], &players),
                    "{at} : lecteurs actifs"
                );
                for g in [0usize, 10, 11] {
                    assert_eq!(
                        n.groups[g].players,
                        walk(&groups[g], &players),
                        "{at} : groupe {g}"
                    );
                    assert_eq!(
                        n.groups[g].volume, groups[g][0x20],
                        "{at} : volume du groupe {g}"
                    );
                }
                n.main(*playing);
                ours.extend(n.take_sent());
                mains += 1;
            }
            Event::Call { kind, caller, args } => {
                let Some(n) = nitro.as_mut() else { continue };
                apply_call(n, kind, *caller, args);
                ours.extend(n.take_sent());
                calls += 1;
            }
            Event::Cmd { kind, args } => {
                if nitro.is_some() {
                    let mut args = args.clone();
                    if kind == "S" {
                        // Lecteur et début de la partition (données et banque : des adresses du jeu).
                        args = vec![args[0], args[2]];
                    }
                    if kind == "V" {
                        args[1] = args[1] as i32 as i16 as i32 as u32;
                    }
                    relevé.push((kind.clone(), args));
                }
            }
            Event::Flush => {
                if nitro.is_none() {
                    continue;
                }
                let game = std::mem::take(&mut relevé);
                if game.is_empty() {
                    continue;
                }
                // Notre prochain envoi non vide.
                let batch = loop {
                    let mut b = ours.pop_front().unwrap_or_else(|| {
                        panic!("image {frame} : le jeu envoie {game:?}, nous rien")
                    });
                    // (Le carnet ne note pas `SND_StopTimer`.)
                    b.retain(|c| !matches!(c, Command::StopChannels));
                    if !b.is_empty() {
                        break b;
                    }
                };
                let us: Vec<(String, Vec<u32>)> = batch.iter().map(describe).collect();
                assert_eq!(us, game, "image {frame} : envoi {batches}");
                batches += 1;
                commands += us.len();
            }
            Event::GroupVolume { group, volume } => {
                if let Some(n) = nitro.as_mut() {
                    n.set_group_volume(*group, *volume);
                }
            }
        }
    }
    assert!(
        ours.iter().all(Vec::is_empty),
        "des envois en trop : {ours:?}"
    );
    println!(
        "{path} : {mains} tours de NitroSystem, {calls} appels, {batches} envois et {commands} commandes identiques au jeu"
    );
    assert!(batches > 80, "trop peu d'envois jugés : {batches}");
}

#[test]
fn nitro_system_sends_what_the_game_sends_in_the_stage001_fight() {
    judge("traces/launch_film_stage001_pilote2.log");
}

#[test]
fn nitro_system_sends_what_the_game_sends_in_the_stage016_fight() {
    judge("traces/launch_film_stage016_pilote2.log");
}
