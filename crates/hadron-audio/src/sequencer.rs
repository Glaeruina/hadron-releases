//! Le séquenceur : les 16 lecteurs et les 32 pistes du pilote son de l'ARM7, leur tempo, et
//! les notes que chaque tour demande (EXP-057, palier 3, pas 3d2 ; règles :
//! `docs/re/systems/sound-driver.md`, sections « Le lecteur » et « La piste »).
//!
//! Image : un lecteur est un pupitre avec une partition ; ses pistes sont les voix de cette
//! partition (jusqu'à 16), prises dans une réserve commune de 32. À chaque tic, le tempo dit
//! combien de pas avancer ; à chaque pas, chaque voix lit ses commandes jusqu'à la prochaine
//! attente, et chaque note lue devient une [`NoteOn`].
//!
//! Les notes prennent un canal (pas 3e2) : le pilote le choisit par priorité, le règle à chaque
//! tour d'après sa piste et son enveloppe ([`Channel`]), et le rend quand l'échantillon se tait.
//! Ce que CRA n'emploie pas (tirages, variables, boucles, notes liées, mise en sourdine, ondes
//! carrées et bruit) rend [`AudioError::Unsupported`] au lieu d'inventer.

use std::sync::Arc;

use hadron_formats::{Sound, Source};

use crate::bank::Bank;
use crate::channel::{Channel, envelope, sync};
use crate::chip::Write;
use crate::tables::{DriverTables, decay_step};
use crate::{Arg, AudioError, Op, read_command};

/// L'ordre dans lequel le pilote cherche un canal (`SndChannelOrder7`).
const CHANNEL_ORDER: [usize; 16] = [4, 5, 6, 7, 2, 0, 3, 1, 8, 9, 10, 11, 14, 12, 15, 13];

/// Une note demandée par une piste : un appel de `SND_SeqTrackNoteOnArm7`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteOn {
    /// Numéro du lecteur (0 à 15).
    pub player: u8,
    /// Numéro de la piste dans la réserve (0 à 31).
    pub track: u8,
    /// Hauteur, transposition comprise, bornée à 0..127.
    pub key: u8,
    pub velocity: u8,
    /// Durée en pas de partition ; −1 : sans fin (une durée de 0 dans la partition).
    pub length: i32,
}

/// Les réglages d'un LFO (`SndLfoParam7`) : recopiés sur les canaux au pas 3e.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LfoParam {
    /// 0 hauteur, 1 volume, 2 panoramique.
    pub target: u8,
    pub speed: u8,
    /// 0 : éteint.
    pub depth: u8,
    pub range: u8,
    pub delay: u16,
}

/// Une piste (`SndTrack7`) : une voix de la partition, avec ses réglages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Prise par un lecteur.
    pub active: bool,
    /// « Attendre la note » : une note fait attendre la piste pendant sa durée.
    pub note_wait: bool,
    pub muted: bool,
    /// Notes liées (jamais employé par CRA).
    pub tie: bool,
    /// La piste attend que ses canaux se taisent (une note de durée 0 en « attendre la note »).
    pub wait_channels: bool,
    pub portamento: bool,
    /// Le drapeau de condition (préfixe `0xA2`).
    pub condition: bool,
    /// Ses canaux ont été donnés par l'ARM9.
    pub arm9_channels: bool,
    pub pan_range: u8,
    pub program: u16,
    pub volume: u8,
    pub expression: u8,
    pub pitch_bend: i8,
    pub bend_range: u8,
    pub pan: i8,
    pub ext_pan: i8,
    pub ext_fader: i16,
    pub ext_pitch: i16,
    /// Enveloppe imposée par la piste (0xFF : celle de l'instrument).
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
    pub priority: u8,
    pub transpose: i8,
    pub porta_key: u8,
    pub porta_time: u8,
    pub sweep_pitch: i16,
    pub lfo: LfoParam,
    pub channel_mask: u16,
    /// Pas d'attente restants.
    pub wait: i32,
    /// Prochain octet à lire, depuis le début de la partition ; `None` : piste prise mais pas
    /// encore partie (elle attend un `0x93`).
    pub cursor: Option<u32>,
    pub call_stack: [u32; 3],
    pub depth: u8,
    /// Le premier canal qu'elle joue (les suivants par [`Channel::next`]).
    pub channels: Option<u8>,
}

impl Track {
    /// Une piste qu'on vient de prendre : les valeurs de départ de `SND_SeqTrackInitArm7`.
    fn fresh() -> Self {
        Track {
            active: true,
            note_wait: true,
            muted: false,
            tie: false,
            wait_channels: false,
            portamento: false,
            condition: true,
            arm9_channels: false,
            pan_range: 127,
            program: 0,
            volume: 127,
            expression: 127,
            pitch_bend: 0,
            bend_range: 2,
            pan: 0,
            ext_pan: 0,
            ext_fader: 0,
            ext_pitch: 0,
            attack: 0xFF,
            decay: 0xFF,
            sustain: 0xFF,
            release: 0xFF,
            priority: 64,
            transpose: 0,
            porta_key: 60,
            porta_time: 0,
            sweep_pitch: 0,
            lfo: LfoParam {
                target: 0,
                speed: 16,
                depth: 0,
                range: 1,
                delay: 0,
            },
            channel_mask: 0xFFFF,
            wait: 0,
            cursor: None,
            call_stack: [0; 3],
            depth: 0,
            channels: None,
        }
    }
}

/// Un lecteur (`SndPlayer7`) : un pupitre, sa partition, son tempo.
#[derive(Debug, Clone)]
pub struct Player {
    pub active: bool,
    /// Lancé : sa partition avance aux tics.
    pub started: bool,
    pub priority: u8,
    pub volume: u8,
    /// Atténuation venue de l'ARM9 (dixièmes de décibel).
    pub fader: i16,
    /// La piste de chaque voix, dans la réserve (`None` : aucune).
    pub tracks: [Option<u8>; 16],
    pub tempo: u16,
    pub tempo_ratio: u16,
    /// Un pas par 240 ; + tempo × rapport / 256 à chaque tic.
    pub tempo_counter: u16,
    /// La banque d'instruments.
    pub bank: Arc<Bank>,
    /// Pas joués depuis le départ (le compteur que la zone partagée montre à l'ARM9).
    pub step_count: u32,
    /// La partition : un fichier `SSEQ`, ou la partition commune d'une archive `SSAR`.
    data: Arc<[u8]>,
}

impl Player {
    /// Un lecteur qu'on prépare : les valeurs de départ de `SND_SeqPlayerInitArm7`.
    fn fresh(data: Arc<[u8]>, bank: Arc<Bank>) -> Self {
        Player {
            active: false,
            started: false,
            priority: 64,
            volume: 127,
            fader: 0,
            tracks: [None; 16],
            tempo: 120,
            tempo_ratio: 256,
            // 240 : le premier tic fait aussitôt un pas.
            tempo_counter: 240,
            bank,
            step_count: 0,
            data,
        }
    }
}

/// Le séquenceur entier : ce que le pilote garde en mémoire pour les partitions.
#[derive(Debug, Clone)]
pub struct Sequencer {
    players: Vec<Player>,
    tracks: Vec<Track>,
    channels: Vec<Channel>,
    tables: DriverTables,
    /// L'horloge, en cycles de l'ARM7 : l'instant du tic du tour en cours.
    now: u64,
    /// Pour chaque canal de la puce : l'instant où son échantillon s'arrête (`u64::MAX` :
    /// une boucle, ou jamais parti).
    chip_end: [u64; 16],
}

/// Un tic du pilote : 2 728 unités de l'horloge F/64 (`SND_StartIntervalTimerArm7`).
const TIC_CYCLES: u64 = 2728 * 64;

impl Sequencer {
    /// 16 lecteurs inactifs, 32 pistes et 16 canaux libres (`SND_SeqInitArm7`,
    /// `SND_ExChannelInitArm7`).
    pub fn new(tables: DriverTables) -> Self {
        let silent = Player::fresh(Arc::from([]), Arc::new(Bank::default()));
        let free = Track {
            active: false,
            ..Track::fresh()
        };
        Sequencer {
            players: vec![silent; 16],
            tracks: vec![free; 32],
            channels: (0..16).map(Channel::idle).collect(),
            tables,
            now: 0,
            chip_end: [u64::MAX; 16],
        }
    }

    pub fn channel(&self, n: usize) -> &Channel {
        &self.channels[n]
    }

    /// Le lecteur dont une piste tient le canal `n` (`None` : canal libéré).
    pub fn channel_player(&self, n: usize) -> Option<u8> {
        let owner = self.channels[n].owner?;
        let p = self
            .players
            .iter()
            .position(|p| p.tracks.contains(&Some(owner)))?;
        Some(p as u8)
    }

    /// Un canal, pour reprendre l'état d'un relevé : un canal libre garde les dernières
    /// valeurs écrites dans ses registres, qui décident de ce qui « change » à sa prochaine
    /// note.
    pub fn channel_mut(&mut self, n: usize) -> &mut Channel {
        &mut self.channels[n]
    }

    /// La priorité d'un lecteur, que l'ARM9 pose après le départ (commande 6).
    pub fn set_player_priority(&mut self, player: usize, priority: u8) {
        self.players[player].priority = priority;
    }

    /// L'atténuation d'un lecteur, que l'ARM9 règle (volume de la séquence, fondus ;
    /// commande 6).
    pub fn set_player_fader(&mut self, player: usize, fader: i16) {
        self.players[player].fader = fader;
    }

    /// Le début d'un tour (`SND_UpdateExChannelArm7`) : `tic` si c'est un tic (sinon un
    /// réveil par l'ARM9, compté au même instant que le tic d'avant). Les changements notés
    /// au tour précédent partent dans les registres : un canal arrêté se tait, un canal parti
    /// commence son échantillon. Rend ces écritures, dans l'ordre du pilote (palier 4 : la
    /// puce les reçoit) : pour chaque canal, l'arrêt, puis le départ (tous ses registres) ou
    /// les seuls minuteur, volume et panoramique changés ; enfin les bits de départ.
    pub fn begin_turn(&mut self, tic: bool) -> Vec<Write> {
        if tic {
            self.now += TIC_CYCLES;
        }
        let mut writes = Vec::new();
        for (n, c) in self.channels.iter_mut().enumerate() {
            let channel = n as u8;
            if c.sync & sync::STOP != 0 {
                self.chip_end[n] = self.now;
                writes.push(Write::Stop { channel });
            }
            let volume = c.out_volume as u8;
            let shift = (c.out_volume >> 8) as u8;
            if c.sync & sync::START != 0 {
                self.chip_end[n] = match c.wave {
                    Some(wave) if !wave.looped => self.now + chip_duration(&wave, c.out_timer),
                    _ => u64::MAX,
                };
                if let Some(wave) = c.wave {
                    writes.push(Write::Setup {
                        channel,
                        wave: (wave.archive, wave.index),
                        format: wave.format,
                        repeat: if wave.looped { 1 } else { 2 },
                        loop_start: wave.loop_start,
                        length: wave.length,
                        volume,
                        shift,
                        timer: c.out_timer,
                        pan: c.out_pan,
                    });
                }
            } else {
                if c.sync & sync::TIMER != 0 {
                    writes.push(Write::Timer {
                        channel,
                        timer: c.out_timer,
                    });
                }
                if c.sync & sync::VOLUME != 0 {
                    writes.push(Write::Volume {
                        channel,
                        volume,
                        shift,
                    });
                }
                if c.sync & sync::PAN != 0 {
                    writes.push(Write::Pan {
                        channel,
                        pan: c.out_pan,
                    });
                }
            }
        }
        for (n, c) in self.channels.iter_mut().enumerate() {
            if c.sync & sync::START != 0 {
                writes.push(Write::Start { channel: n as u8 });
            }
            c.sync = 0;
        }
        writes
    }

    pub fn player(&self, n: usize) -> &Player {
        &self.players[n]
    }

    pub fn track(&self, n: usize) -> &Track {
        &self.tracks[n]
    }

    /// Prépare une séquence sur le lecteur `player` (commande 2 de l'ARM9,
    /// `SND_PrepareSeqArm7`) : `data` est la partition, `offset` son début.
    pub fn prepare(
        &mut self,
        player: usize,
        data: Arc<[u8]>,
        offset: u32,
        bank: Arc<Bank>,
    ) -> Result<(), AudioError> {
        if self.players[player].active {
            self.stop_player(player);
        }
        self.players[player] = Player::fresh(Arc::clone(&data), bank);
        // Plus de piste libre : le lecteur reste inactif, comme dans le pilote.
        let Some(first) = self.take_track() else {
            return Ok(());
        };
        self.tracks[first].cursor = Some(offset);
        self.players[player].tracks[0] = Some(first as u8);
        // Un 0xFE en tête : un masque de 16 bits dit quelles autres voix prendre une piste
        // (le bit k pour la voix k, à partir de 1) ; elles partiront par un 0x93.
        let at = offset as usize;
        if data.get(at) == Some(&0xFE) {
            let low = *data.get(at + 1).ok_or(AudioError::OutOfData(at + 1))?;
            let high = *data.get(at + 2).ok_or(AudioError::OutOfData(at + 2))?;
            let mut mask = u16::from_le_bytes([low, high]);
            self.tracks[first].cursor = Some(offset + 3);
            let mut voice = 1;
            loop {
                mask >>= 1;
                if mask == 0 {
                    break;
                }
                if mask & 1 != 0 {
                    let Some(track) = self.take_track() else {
                        break;
                    };
                    self.tracks[track].cursor = None;
                    self.players[player].tracks[voice] = Some(track as u8);
                }
                voice += 1;
            }
        }
        self.players[player].active = true;
        Ok(())
    }

    /// Lance la séquence préparée (commande 3) : elle avancera dès le prochain tic.
    pub fn start_prepared(&mut self, player: usize) {
        self.players[player].started = true;
    }

    /// Les 16 voix de la puce coupées net (commande 0xD, `SND_StopTimerArm7`) : chaque canal
    /// voit au tour même que sa voix s'est tue, et se libère `[DS][code lu]`.
    pub(crate) fn cut_channels(&mut self) {
        self.chip_end = [self.now; 16];
    }

    /// Arrête un lecteur s'il est actif (commande 1, `SND_StopSeqArm7`).
    pub fn stop(&mut self, player: usize) {
        if self.players[player].active {
            self.stop_player(player);
        }
    }

    /// Un tour du fil du son, après les ordres de l'ARM9 : les partitions
    /// (`SND_SeqMainArm7` : à un tic, chaque lecteur lancé avance selon son tempo ; à chaque
    /// tour, ses pistes recopient leurs réglages sur leurs canaux), puis les canaux
    /// (`SND_ExChannelMainArm7`), qui voient si la puce joue encore leur échantillon (bit 31
    /// de `SOUNDxCNT`). Rend les notes demandées, dans l'ordre du pilote.
    pub fn turn(&mut self, tic: bool) -> Result<Vec<NoteOn>, AudioError> {
        let mut notes = Vec::new();
        for player in 0..16 {
            let p = &self.players[player];
            if p.active && p.started {
                if tic {
                    self.advance(player, &mut notes)?;
                }
                for voice in 0..16 {
                    if let Some(track) = self.players[player].tracks[voice] {
                        self.update_track_channels(player, track as usize, true);
                    }
                }
            }
        }
        for n in 0..16 {
            let plays = self.now < self.chip_end[n];
            if self.channels[n].update(tic, plays, &self.tables) {
                self.channel_done(n);
            }
        }
        Ok(notes)
    }

    /// Le tempo d'un lecteur pour un tic (`SND_SeqPlayerMainArm7`).
    fn advance(&mut self, player: usize, notes: &mut Vec<NoteOn>) -> Result<(), AudioError> {
        let p = &mut self.players[player];
        let mut steps = 0;
        while p.tempo_counter >= 240 {
            p.tempo_counter -= 240;
            steps += 1;
        }
        let mut done = 0;
        while done < steps {
            if self.step_voices(player, notes)? {
                // Toutes les voix sont finies : le lecteur s'arrête.
                self.stop_player(player);
                break;
            }
            done += 1;
        }
        let p = &mut self.players[player];
        p.step_count += done;
        // En 16 bits, comme le pilote.
        let more = (u32::from(p.tempo) * u32::from(p.tempo_ratio)) >> 8;
        p.tempo_counter = p.tempo_counter.wrapping_add(more as u16);
        Ok(())
    }

    /// Un pas pour chaque voix partie (`SND_SeqPlayerSeqMainArm7`) ; une voix finie libère
    /// sa piste. Rend vrai si plus aucune voix ne joue.
    fn step_voices(&mut self, player: usize, notes: &mut Vec<NoteOn>) -> Result<bool, AudioError> {
        let mut playing = false;
        for voice in 0..16 {
            let Some(track) = self.players[player].tracks[voice] else {
                continue;
            };
            if self.tracks[track as usize].cursor.is_none() {
                continue;
            }
            if self.step_track(player, track as usize, notes)? {
                self.stop_voice(player, voice);
            } else {
                playing = true;
            }
        }
        Ok(!playing)
    }

    /// Un pas d'une piste (`SND_SeqTrackStepArm7`) : rend vrai si elle a lu sa fin.
    fn step_track(
        &mut self,
        player: usize,
        track: usize,
        notes: &mut Vec<NoteOn>,
    ) -> Result<bool, AudioError> {
        // La partition est partagée (Arc) : on en garde une poignée pour pouvoir modifier
        // lecteurs et pistes pendant la lecture.
        let data = Arc::clone(&self.players[player].data);
        // Ses canaux comptent le pas : durée de la note, glissement qui suit la partition.
        let mut next = self.tracks[track].channels;
        while let Some(n) = next {
            let c = &mut self.channels[n as usize];
            if c.length > 0 {
                c.length -= 1;
            }
            if !c.auto_sweep && c.sweep_counter < c.sweep_length {
                c.sweep_counter += 1;
            }
            next = c.next;
        }
        let t = &mut self.tracks[track];
        // Une piste qui attend ses canaux ne repart que lorsqu'ils se sont tus.
        if t.wait_channels {
            if t.channels.is_some() {
                return Ok(false);
            }
            t.wait_channels = false;
        }
        if t.wait > 0 {
            t.wait -= 1;
            if t.wait > 0 {
                return Ok(false);
            }
        }
        loop {
            let t = &mut self.tracks[track];
            if t.wait != 0 || t.wait_channels {
                return Ok(false);
            }
            let cursor = t.cursor.expect("une piste qui avance est partie");
            let (command, next) = read_command(&data, cursor as usize)?;
            t.cursor = Some(next as u32);
            // Une commande sous condition n'agit que si le drapeau est levé.
            let act = !command.conditional || t.condition;
            match command.op {
                Op::Note {
                    key,
                    velocity,
                    length,
                } => {
                    let length = value(length)? as i32;
                    let key = i32::from(key) + i32::from(t.transpose);
                    if act {
                        let key = key.clamp(0, 127) as u8;
                        if !t.muted {
                            if t.tie {
                                return Err(AudioError::Unsupported("notes liées"));
                            }
                            let length = if length > 0 { length } else { -1 };
                            notes.push(NoteOn {
                                player: player as u8,
                                track: track as u8,
                                key,
                                velocity,
                                length,
                            });
                            self.note_on(player, track, key, velocity, length)?;
                        }
                        let t = &mut self.tracks[track];
                        t.porta_key = key;
                        if t.note_wait {
                            t.wait = length;
                            t.wait_channels = length == 0;
                        }
                    }
                }
                Op::Long { code, value: v } => {
                    let v = value(v)?;
                    match code {
                        0x80 if act => t.wait = v as i32,
                        0x81 if act && v < 0x10000 => t.program = v as u16,
                        _ => {}
                    }
                }
                Op::OpenTrack {
                    track: voice,
                    offset,
                } => {
                    if act {
                        let other = self.players[player]
                            .tracks
                            .get(voice as usize)
                            .copied()
                            .flatten();
                        if let Some(other) = other.filter(|&o| o as usize != track) {
                            self.close_track(player, other as usize);
                            self.tracks[other as usize].cursor = Some(offset);
                        }
                    }
                }
                Op::Jump(to) if act => t.cursor = Some(to),
                Op::Call(to) if act && t.depth < 3 => {
                    t.call_stack[t.depth as usize] = next as u32;
                    t.depth += 1;
                    t.cursor = Some(to);
                }
                Op::Return if act && t.depth > 0 => {
                    t.depth -= 1;
                    t.cursor = Some(t.call_stack[t.depth as usize]);
                }
                Op::End if act => return Ok(true),
                Op::Byte { code, value: v } => {
                    let v = value(v)? as u8;
                    if act {
                        self.set_byte(player, track, code, v)?;
                    }
                }
                Op::Word { code, value: v } => {
                    let v = value(v)? as u16;
                    if act {
                        match code {
                            0xE0 => t.lfo.delay = v,
                            0xE1 => self.players[player].tempo = v,
                            0xE3 => t.sweep_pitch = v as i16,
                            _ => {}
                        }
                    }
                }
                Op::Variable { .. } => return Err(AudioError::Unsupported("variables")),
                Op::LoopEnd if act => return Err(AudioError::Unsupported("boucles")),
                _ => {}
            }
        }
    }

    /// Les réglages sur un octet (`0xC0` à `0xDF`).
    fn set_byte(&mut self, player: usize, track: usize, code: u8, v: u8) -> Result<(), AudioError> {
        let t = &mut self.tracks[track];
        match code {
            // Le panoramique est écrit de 0 à 127, centré sur 64.
            0xC0 => t.pan = v.wrapping_sub(64) as i8,
            0xC1 => t.volume = v,
            0xC2 => self.players[player].volume = v,
            0xC3 => t.transpose = v as i8,
            0xC4 => t.pitch_bend = v as i8,
            0xC5 => t.bend_range = v,
            0xC6 => t.priority = v,
            0xC7 => t.note_wait = v & 1 != 0,
            0xC8 => return Err(AudioError::Unsupported("notes liées")),
            0xC9 => {
                t.porta_key = v.wrapping_add(t.transpose as u8);
                t.portamento = true;
            }
            0xCA => t.lfo.depth = v,
            0xCB => t.lfo.speed = v,
            0xCC => t.lfo.target = v,
            0xCD => t.lfo.range = v,
            0xCE => t.portamento = v & 1 != 0,
            0xCF => t.porta_time = v,
            0xD0 => t.attack = v,
            0xD1 => t.decay = v,
            0xD2 => t.sustain = v,
            0xD3 => t.release = v,
            0xD4 => return Err(AudioError::Unsupported("boucles")),
            0xD5 => t.expression = v,
            0xD7 => return Err(AudioError::Unsupported("mise en sourdine")),
            // 0xD6 (afficher une variable) et les codes sans effet.
            _ => {}
        }
        Ok(())
    }

    /// La première piste libre de la réserve, désormais prise.
    fn take_track(&mut self) -> Option<usize> {
        let free = self.tracks.iter().position(|t| !t.active)?;
        self.tracks[free] = Track::fresh();
        Some(free)
    }

    /// Libère la piste d'une voix (`SND_SeqPlayerStopTrackArm7`) : ses notes passent en
    /// relâche, ses canaux sont libérés.
    fn stop_voice(&mut self, player: usize, voice: usize) {
        if let Some(track) = self.players[player].tracks[voice] {
            self.close_track(player, track as usize);
            self.tracks[track as usize].active = false;
            self.players[player].tracks[voice] = None;
        }
    }

    /// Ferme une piste (`SND_SeqTrackCloseArm7`) : ses canaux qui sonnent passent en relâche
    /// (priorité 1), puis tous sont libérés et sa liste vidée.
    fn close_track(&mut self, player: usize, track: usize) {
        self.update_track_channels(player, track, false);
        let mut next = self.tracks[track].channels;
        while let Some(n) = next {
            let c = &mut self.channels[n as usize];
            if c.active {
                c.priority = 1;
                c.env_state = envelope::RELEASE;
            }
            next = c.next;
        }
        let mut next = self.tracks[track].channels.take();
        while let Some(n) = next {
            let c = &mut self.channels[n as usize];
            c.owner = None;
            next = c.next;
        }
    }

    /// Recopie les réglages d'une piste sur ses canaux (`SND_SeqTrackUpdateChannelArm7`) ;
    /// `release_ended` : une note dont la durée est épuisée passe en relâche.
    fn update_track_channels(&mut self, player: usize, track: usize, release_ended: bool) {
        let db = |v: u8| i32::from(self.tables.decibels[usize::from(v)]);
        let p = &self.players[player];
        let t = &self.tracks[track];
        let volume = (db(p.volume) + db(t.volume) + db(t.expression)).max(-0x8000) as i16;
        let fader = (i32::from(t.ext_fader) + i32::from(p.fader)).max(-0x8000) as i16;
        let bend = (i32::from(t.pitch_bend) * i32::from(t.bend_range) * 64) >> 7;
        let pitch = (i32::from(t.ext_pitch) + bend) as i16;
        let mut pan = i32::from(t.pan);
        if t.pan_range != 127 {
            pan = (pan * i32::from(t.pan_range) + 64) >> 7;
        }
        let pan = (pan + i32::from(t.ext_pan)).clamp(-128, 127) as i8;
        let (pan_range, lfo) = (t.pan_range, t.lfo);
        let mut next = t.channels;
        while let Some(n) = next {
            let c = &mut self.channels[n as usize];
            c.fader = fader;
            if c.env_state != envelope::RELEASE {
                c.volume = volume;
                c.pitch = pitch;
                c.pan = pan;
                c.pan_range = pan_range;
                c.lfo.param = lfo;
                if c.length == 0 && release_ended {
                    c.priority = 1;
                    c.env_state = envelope::RELEASE;
                }
            }
            next = c.next;
        }
    }

    /// Une note de la piste prend un canal (`SND_SeqTrackNoteOnArm7`, après la note demandée).
    fn note_on(
        &mut self,
        player: usize,
        track: usize,
        key: u8,
        velocity: u8,
        length: i32,
    ) -> Result<(), AudioError> {
        let bank = Arc::clone(&self.players[player].bank);
        let t = &self.tracks[track];
        let Some(sound) = bank.sound(t.program, key) else {
            return Ok(());
        };
        let mask = match sound.source {
            Source::Pcm { .. } | Source::DirectPcm { .. } => 0xFFFF,
            Source::Psg { .. } => 0x3F00,
            Source::Noise => 0xC000,
        };
        let priority = i32::from(self.players[player].priority) + i32::from(t.priority);
        let Some(n) = self.alloc(mask & t.channel_mask, priority, track as u8) else {
            return Ok(());
        };
        if !self.start_note(n, key, velocity, length, &bank, sound)? {
            let c = &mut self.channels[n];
            c.priority = 0;
            c.owner = None;
            return Ok(());
        }
        // En tête de la liste de la piste.
        self.channels[n].next = self.tracks[track].channels;
        self.tracks[track].channels = Some(n as u8);
        let t = &self.tracks[track];
        let c = &mut self.channels[n];
        if t.attack != 0xFF {
            c.attack = self.tables.attack_factor(t.attack);
        }
        if t.decay != 0xFF {
            c.decay = decay_step(t.decay);
        }
        if t.sustain != 0xFF {
            c.sustain = t.sustain;
        }
        if t.release != 0xFF {
            c.release = decay_step(t.release);
        }
        c.sweep_pitch = t.sweep_pitch;
        if t.portamento {
            c.sweep_pitch = c
                .sweep_pitch
                .wrapping_add(((i32::from(t.porta_key) - i32::from(key)) * 64) as i16);
        }
        if t.porta_time == 0 {
            c.sweep_length = length;
            c.auto_sweep = false;
        } else {
            let time = i32::from(t.porta_time);
            c.sweep_length = (time * time * i32::from(c.sweep_pitch).abs()) >> 11;
        }
        c.sweep_counter = 0;
        Ok(())
    }

    /// Le départ d'un son sur le canal `n` (`SND_NoteOnArm7`) ; faux si son onde manque.
    fn start_note(
        &mut self,
        n: usize,
        key: u8,
        velocity: u8,
        length: i32,
        bank: &Bank,
        sound: &Sound,
    ) -> Result<bool, AudioError> {
        // Une relâche de 0xFF : la note dure sans fin, sans relâche.
        let (length, release) = if sound.release == 0xFF {
            (-1, 0)
        } else {
            (length, sound.release)
        };
        match sound.source {
            Source::Pcm { .. } => {
                let Some(&wave) = bank.wave(sound) else {
                    return Ok(false);
                };
                self.channels[n].start_pcm(wave, length);
            }
            _ => {
                return Err(AudioError::Unsupported(
                    "ondes carrées, bruit, échantillons directs",
                ));
            }
        }
        let c = &mut self.channels[n];
        c.key = key;
        c.root_key = sound.base_key;
        c.velocity = velocity;
        c.attack = self.tables.attack_factor(sound.attack);
        c.decay = decay_step(sound.decay);
        c.sustain = sound.sustain;
        c.release = decay_step(release);
        c.inst_pan = (i32::from(sound.pan) - 64) as i8;
        Ok(true)
    }

    /// Prend un canal parmi ceux du masque (`SND_AllocExChannelArm7`) : le moins prioritaire,
    /// à priorité égale le moins fort, dans l'ordre du pilote ; aucun si même lui dépasse la
    /// priorité demandée. Son ancien propriétaire le perd ; il sera arrêté au prochain tour.
    // Les canaux réservés par l'ARM9 (commandes 0x1A, 0x1B) ne sont pas suivis. Sans effet :
    // la seule réservation (0x1A, `0x02098250`) vient de la conversation vocale sans fil
    // (`WirelessVoiceChatStart` → `0x020553EC` → `0x020554C0` → `0x020ACFC8` → `0x020AC064`),
    // hors du projet `[CRA][code lu]`.
    fn alloc(&mut self, mask: u16, priority: i32, owner: u8) -> Option<usize> {
        let mut best: Option<usize> = None;
        for &n in &CHANNEL_ORDER {
            if mask & (1 << n) == 0 {
                continue;
            }
            best = Some(match best {
                None => n,
                Some(b) => {
                    let (old, new) = (&self.channels[b], &self.channels[n]);
                    let quieter = new.loudness() < old.loudness();
                    if new.priority < old.priority || (new.priority == old.priority && quieter) {
                        n
                    } else {
                        b
                    }
                }
            });
        }
        let n = best?;
        if priority < i32::from(self.channels[n].priority) {
            return None;
        }
        if let Some(old) = self.channels[n].owner {
            self.unlink(old as usize, n);
        }
        let c = &mut self.channels[n];
        c.sync = sync::STOP;
        c.active = false;
        c.setup(&self.tables, Some(owner), priority as u8);
        Some(n)
    }

    /// Un canal vient de finir (rappel du pilote, état 1) : libre, et retiré de sa piste.
    fn channel_done(&mut self, n: usize) {
        let c = &mut self.channels[n];
        c.priority = 0;
        if let Some(track) = c.owner.take() {
            self.unlink(track as usize, n);
        }
    }

    /// Retire le canal `n` de la liste de la piste `track` (`SND_SeqChannelCallbackArm7`).
    fn unlink(&mut self, track: usize, n: usize) {
        let after = self.channels[n].next;
        if self.tracks[track].channels == Some(n as u8) {
            self.tracks[track].channels = after;
            return;
        }
        let mut at = self.tracks[track].channels;
        while let Some(m) = at {
            let next = self.channels[m as usize].next;
            if next == Some(n as u8) {
                self.channels[m as usize].next = after;
                return;
            }
            at = next;
        }
    }

    /// Libère toutes les voix et rend le lecteur inactif (`SND_SeqPlayerStopArm7`).
    fn stop_player(&mut self, player: usize) {
        for voice in 0..16 {
            self.stop_voice(player, voice);
        }
        self.players[player].active = false;
    }
}

/// Combien de cycles de l'ARM7 la puce joue un échantillon sans boucle : ses échantillons
/// (en ADPCM, 8 par mot de 4 octets, moins le mot d'en-tête), plus 3, chacun durant
/// `timer` cycles de l'horloge de la puce (la moitié de celle de l'ARM7)
/// `[CRA][hypothèse vérifiée EXP-057, H-066]` : 402 fins sur 402 au tour près dans le relevé
/// du pas 3c, pour un reste de 3 à 11 (3 retenu).
// Les PCM 8 et 16 bits suivent la même règle sans avoir été relevés : CRA n'a que de l'ADPCM
// `[CRA][CONFIRMÉ]` (test `content::every_wave_is_adpcm`). Un minuteur changé pendant la
// lecture n'est pas suivi : rien ne change la hauteur d'une note en cours (ni LFO, ni
// glissement, ni portamento ; `C4` jamais après une note tenue), test
// `sequences::every_reachable_command_of_the_game_reads`.
fn chip_duration(wave: &crate::Wave, timer: u16) -> u64 {
    let words = u64::from(wave.loop_start) + u64::from(wave.length);
    let samples = match wave.format {
        0 => words * 4,
        1 => words * 2,
        _ => (words * 8).saturating_sub(8),
    };
    (samples + 3) * 2 * u64::from(timer)
}

/// La valeur d'un argument écrit dans la partition ; CRA n'emploie ni tirage ni variable.
fn value(arg: Arg) -> Result<u32, AudioError> {
    match arg {
        Arg::Value(v) => Ok(v),
        Arg::Random { .. } => Err(AudioError::Unsupported("tirages")),
        Arg::Variable(_) => Err(AudioError::Unsupported("variables")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Joue `turns` tics ; rend, pour chaque note, (rang du tour depuis 0, piste, note, durée).
    fn play(seq: &mut Sequencer, turns: usize) -> Vec<(usize, u8, u8, i32)> {
        let mut out = Vec::new();
        for turn in 0..turns {
            let _ = seq.begin_turn(true);
            for n in seq.turn(true).expect("partition jouable") {
                out.push((turn, n.track, n.key, n.length));
            }
        }
        out
    }

    fn started(bytes: &[u8]) -> Sequencer {
        // Tables neutres et banque vide : aucune note ne prend de canal.
        let tables = DriverTables {
            decibels: [0; 128],
            sine: [0; 33],
            attack: [0; 19],
        };
        let mut seq = Sequencer::new(tables);
        seq.prepare(0, Arc::from(bytes), 0, Arc::new(Bank::default()))
            .expect("préparée");
        seq.start_prepared(0);
        seq
    }

    #[test]
    fn at_tempo_120_a_step_takes_two_tics_and_the_first_tic_steps() {
        // Attendre la note coupé ; note 60, attente 1, note 62, attente 2, note 64, fin.
        let mut seq = started(&[
            0xC7, 0, 60, 100, 5, 0x80, 1, 62, 100, 0, 0x80, 2, 64, 100, 1, 0xFF,
        ]);
        // Pas aux tours 0, 2, 4, 6… ; la 2e note un pas après la 1re, la 3e deux pas après.
        assert_eq!(
            play(&mut seq, 10),
            vec![(0, 0, 60, 5), (2, 0, 62, -1), (6, 0, 64, 1)]
        );
        // La fin lue, le lecteur s'arrête et rend sa piste.
        assert!(!seq.player(0).active);
        assert!(!seq.track(0).active);
        assert_eq!(seq.player(0).step_count, 3);
    }

    #[test]
    fn a_note_waits_its_length_unless_note_wait_is_off() {
        // Attendre la note (par défaut) : la 2e note 3 pas après la 1re.
        let mut seq = started(&[0xE1, 240, 0, 60, 100, 3, 62, 100, 1, 0xFF]);
        assert_eq!(play(&mut seq, 6), vec![(0, 0, 60, 3), (3, 0, 62, 1)]);
    }

    #[test]
    fn the_track_mask_takes_tracks_and_0x93_starts_them() {
        // 0 : masque 0b110 (voix 1 et 2) ; 3 : la voix 2 part en 14 ; 8 : attendre la note
        // coupé ; 10 : note 60 ; 13 : fin. 14 : (voix 2) attendre la note coupé, note 72, fin.
        let mut seq = started(&[
            0xFE, 0b110, 0, 0x93, 2, 14, 0, 0, 0xC7, 0, 60, 100, 0, 0xFF, 0xC7, 0, 72, 90, 0, 0xFF,
        ]);
        assert_eq!(seq.player(0).tracks[..3], [Some(0), Some(1), Some(2)]);
        // Même pas : la voix 0 lance la voix 2 puis joue sa note ; la voix 2 joue la sienne
        // dans le même pas (elle vient après dans l'ordre des voix). La voix 1 ne part jamais.
        assert_eq!(play(&mut seq, 1), vec![(0, 0, 60, -1), (0, 2, 72, -1)]);
        // Les deux voix parties sont finies : le lecteur s'arrête (la voix 1 n'est jamais partie).
        assert!(!seq.player(0).active);
    }

    #[test]
    fn calls_return_and_jumps_go_where_the_partition_says() {
        // 0 : attendre la note coupé ; 2 : appel de 13 ; 6 : note 64 ; 9 : saut en 17 ;
        // 13 : note 62 ; 16 : retour ; 17 : fin.
        let mut seq = started(&[
            0xC7, 0, 0x95, 13, 0, 0, 64, 100, 0, 0x94, 17, 0, 0, 62, 100, 0, 0xFD, 0xFF,
        ]);
        assert_eq!(play(&mut seq, 1), vec![(0, 0, 62, -1), (0, 0, 64, -1)]);
        assert!(!seq.player(0).active);
    }

    #[test]
    fn cutting_the_channels_frees_them_at_once() {
        // Un canal en marche dont la voix boucle : il dure, jusqu'à la coupure.
        let mut seq = started(&[0xFF]);
        seq.channels[3].active = true;
        seq.turn(true).unwrap();
        assert!(seq.channel(3).active);
        seq.cut_channels();
        seq.turn(true).unwrap();
        assert!(!seq.channel(3).active);
    }

    #[test]
    fn what_cra_never_uses_stops_the_sequencer() {
        let mut seq = started(&[0xA0, 60, 100, 0, 0, 5, 0]);
        assert_eq!(seq.turn(true), Err(AudioError::Unsupported("tirages")));
    }

    #[test]
    fn a_wake_up_turn_does_not_advance() {
        let mut seq = started(&[60, 100, 1, 0xFF]);
        assert_eq!(seq.turn(false), Ok(vec![]));
        assert_eq!(seq.player(0).tempo_counter, 240);
    }
}
