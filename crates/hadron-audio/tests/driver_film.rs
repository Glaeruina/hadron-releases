//! Le juge de toute la chaîne du son (EXP-057, palier 3, pas 3d3, 3e2 et 3f3c) : les relevés
//! `driver_film.lua` du pas 3f2 (`stage001`, `stage016` ; `traces/launch_film_<arène>_pilote2.log`)
//! rejoués tour par tour, des appels du jeu jusqu'aux canaux du pilote.
//!
//! Image : on fait jouer notre secrétariat (NitroSystem) et notre musicien (le séquenceur) à
//! côté des vrais. Le secrétariat reçoit les mêmes appels du jeu (départs, arrêts, poignées,
//! volumes des groupes) aux mêmes instants ; ses envois vont à notre musicien, au tour que donne
//! la règle du pas 3f2 (la première lecture des commandes qui suit l'envoi de plus de 1 500
//! cycles) ; il lit le masque de **notre** musicien. On compare, à chaque tour du pilote, les
//! notes demandées et l'état des lecteurs, des pistes et des canaux à la mémoire relevée.
//!
//! Départ du musicien : le premier tour où aucun lecteur ni aucun canal n'est actif dans le
//! relevé (avant, un lecteur lancé avant le relevé occupe pistes et canaux) ; du secrétariat :
//! l'état relevé au premier `NNS_SndMain`. Seuls les instants viennent du relevé (cycles des
//! appels, des envois, des lectures des commandes et des écritures du masque). Sans ROM ou sans
//! relevé : test ignoré.

use std::collections::VecDeque;
use std::sync::Arc;

use hadron_audio::nitro::{Command, Library, Nitro, arm9_decibels};
use hadron_audio::tables::DriverTables;
use hadron_audio::{Channel, NoteOn, Player, Sequencer, Track, Write};

use crate::files::{hex_bytes, rom, trace};
use crate::nitro_film::{apply_call, seeded};

/// Les commandes d'un envoi sont faites à la première lecture de l'ARM7 qui le suit de plus de
/// ce délai (passage par la FIFO, interruption ; pas 3f2 : manquée à 1 212 cycles, faite dès
/// 1 911).
const COMMAND_LATENCY: u64 = 1500;

/// Adresses des tableaux du pilote (`docs/re/systems/sound-driver.md`).
const CHANNELS_AT: u32 = 0x0380_8C04;
const TRACKS_AT: u32 = 0x0380_9384;

/// Ce que le jeu fait faire à NitroSystem (chacun avec son instant, en cycles).
pub(crate) enum Arm9 {
    /// Entrée de `NNS_SndMain`, et la mémoire de NitroSystem qui suit.
    Main {
        dumps: Vec<(String, usize, Vec<u8>)>,
    },
    Call {
        kind: String,
        caller: u32,
        args: Vec<u32>,
    },
    /// Un envoi (`SND_FlushCommand`), et qui l'a fait (`0x020ADB84` :
    /// `SndHeapFlushAndWaitForArm7`, qui réveille l'ARM7).
    Flush {
        caller: u32,
    },
    GroupVolume {
        group: u8,
        volume: u8,
    },
}

/// Un tour du fil du son, tel que le relevé le montre.
#[derive(Default)]
struct Turn {
    number: u32,
    frame: u32,
    /// Cycles de l'entrée du tour (`aU`).
    entered: u64,
    /// Ce qui a changé dans la mémoire du pilote à l'entrée du tour : (sorte, numéro, octets).
    dumps: Vec<(String, usize, Vec<u8>)>,
    /// Cycles de la lecture des commandes (`aP`) et de l'écriture du masque (`aK`).
    read: u64,
    written: u64,
    tic: bool,
    notes: Vec<NoteOn>,
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("nombre hexadécimal")
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Le numéro du canal à une adresse de la mémoire du pilote (0 : aucun).
fn channel_at(address: u32) -> Option<u8> {
    (address != 0).then(|| ((address - CHANNELS_AT) / 0x54) as u8)
}

/// Compare des paires (nom, nous, jeu) ; rend la première différence.
fn first_difference(pairs: &[(&str, i64, i64)]) -> Result<(), String> {
    for &(name, us, game) in pairs {
        if us != game {
            return Err(format!("{name} : nous {us:#x}, jeu {game:#x}"));
        }
    }
    Ok(())
}

/// Notre lecteur contre sa mémoire relevée (`SndPlayer7`) ; `steps` : son compteur de pas
/// dans la zone partagée.
fn compare_player(ours: &Player, mem: &[u8], steps: u32) -> Result<(), String> {
    let active = mem[0] & 1 != 0;
    if ours.active != active {
        return Err(format!("actif : nous {}, jeu {active}", ours.active));
    }
    if !active {
        return Ok(());
    }
    let tracks: Vec<u8> = ours.tracks.iter().map(|t| t.unwrap_or(0xFF)).collect();
    if tracks != mem[8..24] {
        return Err(format!(
            "pistes : nous {tracks:02x?}, jeu {:02x?}",
            &mem[8..24]
        ));
    }
    first_difference(&[
        ("lancé", ours.started.into(), (mem[0] >> 1 & 1).into()),
        ("en pause", 0, (mem[0] >> 2 & 1).into()),
        ("priorité", ours.priority.into(), mem[4].into()),
        ("volume", ours.volume.into(), mem[5].into()),
        (
            "atténuation",
            ours.fader.into(),
            (u16_at(mem, 6) as i16).into(),
        ),
        ("tempo", ours.tempo.into(), u16_at(mem, 0x18).into()),
        (
            "rapport du tempo",
            ours.tempo_ratio.into(),
            u16_at(mem, 0x1A).into(),
        ),
        (
            "compteur du tempo",
            ours.tempo_counter.into(),
            u16_at(mem, 0x1C).into(),
        ),
        ("pas joués", ours.step_count.into(), steps.into()),
    ])
}

/// Notre piste contre sa mémoire relevée (`SndTrack7`) ; `channels` : la mémoire des canaux,
/// pour suivre sa liste.
fn compare_track(
    ours: &Track,
    mem: &[u8],
    channels: &[Vec<u8>],
    seq: &Sequencer,
) -> Result<(), String> {
    let active = mem[0] & 1 != 0;
    if ours.active != active {
        return Err(format!("active : nous {}, jeu {active}", ours.active));
    }
    if !active {
        return Ok(());
    }
    let flags = [
        ours.active,
        ours.note_wait,
        ours.muted,
        ours.tie,
        ours.wait_channels,
        ours.portamento,
        ours.condition,
        ours.arm9_channels,
    ]
    .iter()
    .enumerate()
    .fold(0u8, |acc, (bit, &on)| acc | u8::from(on) << bit);
    let base = u32_at(mem, 0x24);
    let cursor = match u32_at(mem, 0x28) {
        0 => None,
        at => Some(at - base),
    };
    if ours.cursor != cursor {
        return Err(format!(
            "curseur : nous {:x?}, jeu {cursor:x?}",
            ours.cursor
        ));
    }
    // Sa liste de canaux, dans l'ordre.
    let mut game = Vec::new();
    let mut at = channel_at(u32_at(mem, 0x3C));
    while let Some(n) = at {
        game.push(n);
        at = channel_at(u32_at(&channels[n as usize], 0x50));
    }
    let mut us = Vec::new();
    let mut at = ours.channels;
    while let Some(n) = at {
        us.push(n);
        at = seq.channel(n as usize).next;
    }
    if us != game {
        return Err(format!("canaux : nous {us:?}, jeu {game:?}"));
    }
    let depth = mem[0x3B];
    let mut pairs: Vec<(&str, i64, i64)> = vec![
        ("drapeaux", flags.into(), mem[0].into()),
        (
            "portée du panoramique",
            ours.pan_range.into(),
            mem[1].into(),
        ),
        ("instrument", ours.program.into(), u16_at(mem, 2).into()),
        ("volume", ours.volume.into(), mem[4].into()),
        ("expression", ours.expression.into(), mem[5].into()),
        ("bend", ours.pitch_bend.into(), (mem[6] as i8).into()),
        ("portée du bend", ours.bend_range.into(), mem[7].into()),
        ("panoramique", ours.pan.into(), (mem[8] as i8).into()),
        (
            "panoramique de l'ARM9",
            ours.ext_pan.into(),
            (mem[9] as i8).into(),
        ),
        (
            "atténuation de l'ARM9",
            ours.ext_fader.into(),
            (u16_at(mem, 0xA) as i16).into(),
        ),
        (
            "hauteur de l'ARM9",
            ours.ext_pitch.into(),
            (u16_at(mem, 0xC) as i16).into(),
        ),
        ("attaque", ours.attack.into(), mem[0xE].into()),
        ("décroissance", ours.decay.into(), mem[0xF].into()),
        ("maintien", ours.sustain.into(), mem[0x10].into()),
        ("relâche", ours.release.into(), mem[0x11].into()),
        ("priorité", ours.priority.into(), mem[0x12].into()),
        (
            "transposition",
            ours.transpose.into(),
            (mem[0x13] as i8).into(),
        ),
        (
            "note du portamento",
            ours.porta_key.into(),
            mem[0x14].into(),
        ),
        (
            "durée du portamento",
            ours.porta_time.into(),
            mem[0x15].into(),
        ),
        (
            "glissement",
            ours.sweep_pitch.into(),
            (u16_at(mem, 0x16) as i16).into(),
        ),
        ("LFO : cible", ours.lfo.target.into(), mem[0x18].into()),
        ("LFO : vitesse", ours.lfo.speed.into(), mem[0x19].into()),
        ("LFO : profondeur", ours.lfo.depth.into(), mem[0x1A].into()),
        ("LFO : portée", ours.lfo.range.into(), mem[0x1B].into()),
        (
            "LFO : délai",
            ours.lfo.delay.into(),
            u16_at(mem, 0x1C).into(),
        ),
        (
            "canaux permis",
            ours.channel_mask.into(),
            u16_at(mem, 0x1E).into(),
        ),
        (
            "attente",
            ours.wait.into(),
            (u32_at(mem, 0x20) as i32).into(),
        ),
        ("profondeur de la pile", ours.depth.into(), depth.into()),
    ];
    for level in 0..depth as usize {
        pairs.push((
            "pile",
            ours.call_stack[level].into(),
            (u32_at(mem, 0x2C + 4 * level) - base).into(),
        ));
    }
    first_difference(&pairs)
}

/// Notre canal contre sa mémoire relevée (`SndExChannel7`). L'adresse des échantillons
/// n'existe que dans le jeu (une même adresse sert à plusieurs ondes au fil des
/// chargements) : l'onde se juge sur son en-tête.
fn compare_channel(ours: &Channel, mem: &[u8]) -> Result<(), String> {
    let flags = u8::from(ours.active)
        | u8::from(ours.start) << 1
        | u8::from(ours.auto_sweep) << 2
        | ours.sync << 3;
    let owner = match u32_at(mem, 0x48) {
        0 => None,
        _ => Some(((u32_at(mem, 0x4C) - TRACKS_AT) / 0x40) as u8),
    };
    // Ce que la réservation lit aussi sur un canal libre : priorité et volume.
    first_difference(&[
        ("drapeaux", flags.into(), mem[3].into()),
        ("priorité", ours.priority.into(), mem[0x22].into()),
        (
            "volume du registre",
            ours.out_volume.into(),
            u16_at(mem, 0x24).into(),
        ),
        (
            "propriétaire",
            owner.map_or(-1, i64::from),
            ours.owner.map_or(-1, i64::from),
        ),
    ])?;
    if !ours.active {
        return Ok(());
    }
    let wave = ours.wave.expect("un canal en marche a son onde");
    let i16_at = |at: usize| i64::from(u16_at(mem, at) as i16);
    let i32_at = |at: usize| i64::from(u32_at(mem, at) as i32);
    first_difference(&[
        ("numéro", ours.index.into(), mem[0].into()),
        ("sorte", ours.kind.into(), mem[1].into()),
        ("enveloppe", ours.env_state.into(), mem[2].into()),
        (
            "portée du panoramique",
            ours.pan_range.into(),
            mem[4].into(),
        ),
        ("note de base", ours.root_key.into(), mem[5].into()),
        ("atténuation", ours.fader.into(), i16_at(6)),
        ("note", ours.key.into(), mem[8].into()),
        ("vélocité", ours.velocity.into(), mem[9].into()),
        (
            "panoramique de l'instrument",
            ours.inst_pan.into(),
            (mem[0xA] as i8).into(),
        ),
        ("panoramique", ours.pan.into(), (mem[0xB] as i8).into()),
        ("volume", ours.volume.into(), i16_at(0xC)),
        ("hauteur", ours.pitch.into(), i16_at(0xE)),
        ("niveau de l'enveloppe", ours.env_level.into(), i32_at(0x10)),
        (
            "compteur du glissement",
            ours.sweep_counter.into(),
            i32_at(0x14),
        ),
        (
            "durée du glissement",
            ours.sweep_length.into(),
            i32_at(0x18),
        ),
        ("attaque", ours.attack.into(), mem[0x1C].into()),
        ("maintien", ours.sustain.into(), mem[0x1D].into()),
        ("décroissance", ours.decay.into(), u16_at(mem, 0x1E).into()),
        ("relâche", ours.release.into(), u16_at(mem, 0x20).into()),
        (
            "panoramique du registre",
            ours.out_pan.into(),
            mem[0x23].into(),
        ),
        (
            "minuteur du registre",
            ours.out_timer.into(),
            u16_at(mem, 0x26).into(),
        ),
        (
            "LFO : cible",
            ours.lfo.param.target.into(),
            mem[0x28].into(),
        ),
        (
            "LFO : vitesse",
            ours.lfo.param.speed.into(),
            mem[0x29].into(),
        ),
        (
            "LFO : profondeur",
            ours.lfo.param.depth.into(),
            mem[0x2A].into(),
        ),
        (
            "LFO : portée",
            ours.lfo.param.range.into(),
            mem[0x2B].into(),
        ),
        (
            "LFO : délai",
            ours.lfo.param.delay.into(),
            u16_at(mem, 0x2C).into(),
        ),
        (
            "LFO : délai écoulé",
            ours.lfo.delay_counter.into(),
            u16_at(mem, 0x2E).into(),
        ),
        (
            "LFO : phase",
            ours.lfo.phase.into(),
            u16_at(mem, 0x30).into(),
        ),
        (
            "amplitude du glissement",
            ours.sweep_pitch.into(),
            i16_at(0x32),
        ),
        ("durée", ours.length.into(), i32_at(0x34)),
        ("onde : format", wave.format.into(), mem[0x38].into()),
        ("onde : boucle", wave.looped.into(), mem[0x39].into()),
        (
            "onde : fréquence",
            wave.rate.into(),
            u16_at(mem, 0x3A).into(),
        ),
        (
            "onde : minuteur",
            wave.timer.into(),
            u16_at(mem, 0x3C).into(),
        ),
        (
            "onde : début de boucle",
            wave.loop_start.into(),
            u16_at(mem, 0x3E).into(),
        ),
        (
            "onde : longueur",
            wave.length.into(),
            u32_at(mem, 0x40).into(),
        ),
    ])
}

#[test]
fn the_sequencer_plays_like_the_driver_in_the_stage001_fight() {
    replay("traces/launch_film_stage001_pilote2.log");
}

/// `stage016` : `SEQ_BADMEN`.
#[test]
fn the_sequencer_plays_like_the_driver_in_the_stage016_fight() {
    replay("traces/launch_film_stage016_pilote2.log");
}

/// Rejoue un relevé de `driver_film.lua` (pas 3f2) et le compare au jeu. Rend, pour chaque
/// tour joué par notre musicien, ses écritures dans les registres (palier 4b : la puce) ; rien
/// sans ROM ou sans relevé.
/// Ce que fait l'ARM9 dans le relevé `log`, chacun à son instant (en cycles), dans l'ordre :
/// les `NNS_SndMain` et la mémoire de NitroSystem qui les suit, les appels, les envois, les
/// volumes des groupes.
pub(crate) fn arm9_events(log: &str) -> Vec<(u64, Arm9)> {
    let mut arm9: Vec<(u64, Arm9)> = Vec::new();
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let cycles = || f[3].parse::<u64>().expect("cycles");
        match f[0] {
            "nM" => arm9.push((cycles(), Arm9::Main { dumps: Vec::new() })),
            "nD" => {
                if let Some((_, Arm9::Main { dumps })) = arm9.last_mut()
                    && f[3] != "B"
                {
                    dumps.push((f[3].to_string(), f[4].parse().unwrap(), hex_bytes(f[5])));
                }
            }
            "nA" => arm9.push((
                cycles(),
                Arm9::Call {
                    kind: f[4].to_string(),
                    caller: hex(f[5]),
                    args: f[6..].iter().map(|a| hex(a)).collect(),
                },
            )),
            "nF" => arm9.push((cycles(), Arm9::Flush { caller: hex(f[4]) })),
            "nV" => arm9.push((
                cycles(),
                Arm9::GroupVolume {
                    group: hex(f[4]) as u8,
                    volume: hex(f[5]) as u8,
                },
            )),
            _ => {}
        }
    }
    arm9
}

/// Ce que rend le juge du séquenceur : notre musicien tel qu'il part (au premier tour jugé) et
/// ses écritures, tour par tour (numéro du tour, écritures).
pub(crate) struct Replay {
    pub start: Sequencer,
    pub writes: Vec<(u32, Vec<Write>)>,
    /// Au départ du juge : l'entrée du tour (cycles), réveillé par un tic ou par l'ARM9 ;
    /// NitroSystem, les envois pas encore lus (instant, commandes), ceux faits mais pas encore
    /// envoyés, et le rang du prochain événement de l'ARM9 ([`arm9_events`]).
    pub entered: u64,
    pub tic: bool,
    pub nitro: Option<Nitro>,
    pub mail: Vec<(u64, Vec<Command>)>,
    pub undated: Vec<Vec<Command>>,
    pub next_event: usize,
}

pub(crate) fn replay(path: &str) -> Replay {
    let none = || Replay {
        start: Sequencer::new(DriverTables {
            decibels: [0; 128],
            sine: [0; 33],
            attack: [0; 19],
        }),
        writes: Vec::new(),
        entered: 0,
        tic: false,
        nitro: None,
        mail: Vec::new(),
        undated: Vec::new(),
        next_event: 0,
    };
    let Some(rom) = rom() else { return none() };
    let Some(log) = trace(path) else {
        return none();
    };
    let tables = DriverTables::from_arm7(rom.arm7_data()).expect("tables du pilote");
    let decibels = arm9_decibels(rom.arm9_data()).expect("table de l'ARM9");
    let sdat = rom.file("music/sound_data.sdat").expect("archive son").data;
    let mut library = Some(Library::new(Arc::from(sdat)).expect("archive son lisible"));

    // 1. Le relevé : les tours de l'ARM7, et ce que fait l'ARM9, chacun à son instant.
    let mut turns: Vec<Turn> = Vec::new();
    let arm9 = arm9_events(&log);
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "aU" => turns.push(Turn {
                number: f[3].parse().expect("tour"),
                frame: f[2].parse().expect("image"),
                entered: f[4].parse().expect("cycles"),
                ..Turn::default()
            }),
            _ if turns.is_empty() => {}
            "aD" => {
                let n = f[5].parse().expect("numéro");
                turns
                    .last_mut()
                    .unwrap()
                    .dumps
                    .push((f[4].to_string(), n, hex_bytes(f[6])));
            }
            "aP" => turns.last_mut().unwrap().read = f[4].parse().expect("cycles"),
            "aK" => turns.last_mut().unwrap().written = f[4].parse().expect("cycles"),
            "aM" => turns.last_mut().unwrap().tic = f[4] == "1",
            "aN" => turns.last_mut().unwrap().notes.push(NoteOn {
                player: hex(f[4]) as u8,
                track: hex(f[5]) as u8,
                key: hex(f[6]) as u8,
                velocity: hex(f[7]) as u8,
                length: hex(f[8]) as i32,
            }),
            _ => {}
        }
    }

    // 2. Le rejeu.
    let mut players = vec![vec![0u8; 0x24]; 16];
    let mut tracks = vec![vec![0u8; 0x40]; 32];
    let mut channels = vec![vec![0u8; 0x54]; 16];
    let mut shared = vec![0u8; 0x2A0];
    let mut nitro_players = vec![vec![0u8; 0x44]; 16];
    let mut nitro_lists = vec![vec![0u8; 12]; 2];
    let mut nitro_groups = vec![vec![0u8; 0x24]; 32];
    let mut nitro: Option<Nitro> = None;
    let mut seq: Option<Sequencer> = None;
    // Nos envois en attente d'être lus par l'ARM7 : (instant de l'envoi, commandes).
    let mut queued: VecDeque<(u64, Vec<Command>)> = VecDeque::new();
    // Nos envois faits mais pas encore datés : ils partent au prochain envoi relevé.
    let mut undated: Vec<Vec<Command>> = Vec::new();
    let mut k = 0;
    let mut written = Vec::new();
    let mut start: Option<Sequencer> = None;
    let mut at_start = (0, false, None, Vec::new(), Vec::new(), 0);
    let (mut judged, mut notes, mut tics, mut sounding, mut applied) = (0, 0, 0, 0, 0);
    for turn in &turns {
        for (kind, n, bytes) in &turn.dumps {
            match kind.as_str() {
                "P" => players[*n] = bytes.clone(),
                "K" => tracks[*n] = bytes.clone(),
                "C" => channels[*n] = bytes.clone(),
                "W" => shared = bytes.clone(),
                _ => {}
            }
        }
        // Ce que fait l'ARM9 avant que ce tour n'écrive son masque : il voit celui du tour
        // d'avant (le nôtre une fois notre musicien parti, celui du relevé avant).
        let mask = match &seq {
            Some(s) => (0..16)
                .filter(|&p| s.player(p).active)
                .fold(0u16, |m, p| m | 1 << p),
            None => (u32_at(&shared, 4) & 0xFFFF) as u16,
        };
        while k < arm9.len() && arm9[k].0 < turn.written {
            let (cycles, event) = &arm9[k];
            match event {
                Arm9::Main { dumps } => {
                    for (kind, n, bytes) in dumps {
                        match kind.as_str() {
                            "P" => nitro_players[*n] = bytes.clone(),
                            "L" => nitro_lists[*n] = bytes.clone(),
                            "G" => nitro_groups[*n] = bytes.clone(),
                            _ => {}
                        }
                    }
                    let n = nitro.get_or_insert_with(|| {
                        seeded(
                            library.take().unwrap(),
                            decibels,
                            &nitro_players,
                            &nitro_lists,
                            &nitro_groups,
                        )
                    });
                    n.main(mask);
                    undated.extend(n.take_sent());
                }
                Arm9::Call { kind, caller, args } => {
                    if let Some(n) = nitro.as_mut() {
                        apply_call(n, kind, *caller, args);
                        undated.extend(n.take_sent());
                    }
                }
                Arm9::GroupVolume { group, volume } => {
                    if let Some(n) = nitro.as_mut() {
                        n.set_group_volume(*group, *volume);
                    }
                }
                // Nos envois faits depuis le précédent partent à cet instant.
                Arm9::Flush { .. } => {
                    for batch in undated.drain(..) {
                        queued.push_back((*cycles, batch));
                    }
                }
            }
            k += 1;
        }
        let quiet = players.iter().all(|p| p[0] & 1 == 0) && channels.iter().all(|c| c[3] & 1 == 0);
        if seq.is_none() && quiet {
            let mut fresh = Sequencer::new(tables.clone());
            // Les dernières valeurs écrites aux registres, laissées par ce qui a joué avant.
            for (n, mem) in channels.iter().enumerate() {
                let c = fresh.channel_mut(n);
                c.out_volume = u16_at(mem, 0x24);
                c.out_pan = mem[0x23];
                c.out_timer = u16_at(mem, 0x26);
            }
            // Ce qui a été lu avant ce tour appartient à ce qui jouait avant.
            queued.retain(|(c, _)| c + COMMAND_LATENCY >= turn.read);
            start = Some(fresh.clone());
            seq = Some(fresh);
            at_start = (
                turn.entered,
                turn.tic,
                nitro.clone(),
                queued.iter().cloned().collect(),
                undated.clone(),
                k,
            );
            println!(
                "départ du juge : tour {}, image {}",
                turn.number, turn.frame
            );
        }
        let Some(seq) = seq.as_mut() else { continue };
        let at = |what: String| format!("tour {} (image {}), {what}", turn.number, turn.frame);
        // L'état laissé par le tour d'avant.
        for (n, mem) in players.iter().enumerate() {
            let steps = u32_at(&shared, 0x40 + 0x24 * n);
            compare_player(seq.player(n), mem, steps)
                .unwrap_or_else(|e| panic!("{}", at(format!("lecteur {n} : {e}"))));
        }
        for (n, mem) in tracks.iter().enumerate() {
            compare_track(seq.track(n), mem, &channels, seq)
                .unwrap_or_else(|e| panic!("{}", at(format!("piste {n} : {e}"))));
        }
        for (n, mem) in channels.iter().enumerate() {
            compare_channel(seq.channel(n), mem)
                .unwrap_or_else(|e| panic!("{}", at(format!("canal {n} : {e}"))));
            sounding += usize::from(seq.channel(n).active);
        }
        judged += 1;
        // Les registres, nos commandes lues à ce tour, puis partitions et canaux.
        written.push((turn.number, seq.begin_turn(turn.tic)));
        while queued
            .front()
            .is_some_and(|(c, _)| c + COMMAND_LATENCY < turn.read)
        {
            let (_, batch) = queued.pop_front().unwrap();
            for command in &batch {
                seq.apply(command)
                    .unwrap_or_else(|e| panic!("{}", at(e.to_string())));
                applied += 1;
            }
        }
        let ours = seq
            .turn(turn.tic)
            .unwrap_or_else(|e| panic!("{}", at(e.to_string())));
        assert_eq!(ours, turn.notes, "{}", at("notes".into()));
        notes += ours.len();
        tics += usize::from(turn.tic);
    }
    println!(
        "{judged} tours jugés ({tics} tics), {applied} commandes de NitroSystem, {notes} notes et {sounding} états de canaux en marche identiques au jeu"
    );
    assert!(notes > 400, "trop peu de notes jugées : {notes}");
    let (entered, tic, nitro, mail, undated, next_event) = at_start;
    Replay {
        start: start.expect("départ du juge"),
        writes: written,
        entered,
        tic,
        nitro,
        mail,
        undated,
        next_event,
    }
}
