//! Un canal du pilote (`SndExChannel7`) : ce que le pilote sait d'un des 16 canaux de la puce,
//! et comment il le règle à chaque tour (EXP-057, palier 3, pas 3e2 ; règles :
//! `docs/re/systems/sound-driver.md`, « Le canal »).
//!
//! Image : un canal est un doigt du musicien posé sur une corde. À chaque tour, le pilote
//! regarde où en est son enveloppe (le son monte, retombe, tient, s'éteint), calcule le volume,
//! la hauteur et le panoramique, et note ce qui a changé pour l'écrire dans les registres au
//! tour suivant.

use crate::bank::Wave;
use crate::sequencer::LfoParam;
use crate::tables::{DriverTables, channel_timer, channel_volume, decay_step};

/// Les changements à écrire dans les registres au début du tour suivant (bits 3 à 7 de
/// l'octet 3 du canal).
pub mod sync {
    pub const START: u8 = 1;
    pub const STOP: u8 = 2;
    pub const TIMER: u8 = 4;
    pub const VOLUME: u8 = 8;
    pub const PAN: u8 = 16;
}

/// Les phases de l'enveloppe.
pub mod envelope {
    pub const ATTACK: u8 = 0;
    pub const DECAY: u8 = 1;
    pub const SUSTAIN: u8 = 2;
    pub const RELEASE: u8 = 3;
}

/// Un LFO en marche (`SndLfo7`) : ses réglages, son délai écoulé, sa phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lfo {
    pub param: LfoParam,
    pub delay_counter: u16,
    /// Sur 16 bits ; l'octet haut est l'indice 0 à 127 du sinus.
    pub phase: u16,
}

/// Un canal du pilote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub index: u8,
    /// 0 échantillon (le seul que CRA joue).
    pub kind: u8,
    pub env_state: u8,
    pub active: bool,
    /// Parti à ce tour : le prochain tour le marque « à démarrer » dans les registres.
    pub start: bool,
    /// Le glissement avance à chaque tic (sinon avec la partition).
    pub auto_sweep: bool,
    /// Les changements à écrire (voir [`sync`]).
    pub sync: u8,
    pub pan_range: u8,
    pub root_key: u8,
    pub fader: i16,
    pub key: u8,
    pub velocity: u8,
    pub inst_pan: i8,
    pub pan: i8,
    pub volume: i16,
    pub pitch: i16,
    /// En 128ᵉ de dixième de décibel : −92 544 au départ, 0 au plus fort.
    pub env_level: i32,
    pub sweep_counter: i32,
    pub sweep_length: i32,
    pub attack: u8,
    pub sustain: u8,
    pub decay: u16,
    pub release: u16,
    /// 0 : libre ; 1 : note finie, en relâche.
    pub priority: u8,
    pub out_pan: u8,
    /// Octet bas le volume du registre, octet haut le décalage.
    pub out_volume: u16,
    pub out_timer: u16,
    pub lfo: Lfo,
    pub sweep_pitch: i16,
    /// Pas de partition restants avant la relâche ; −1 sans fin.
    pub length: i32,
    /// L'onde jouée (son en-tête, et où elle est).
    pub wave: Option<Wave>,
    /// La piste qui le joue (le rappel du pilote) ; `None` : libéré.
    pub owner: Option<u8>,
    /// Le canal suivant dans la liste de sa piste.
    pub next: Option<u8>,
}

impl Channel {
    /// Un canal au démarrage du pilote (`SND_ExChannelInitArm7`) : libre, tout à zéro.
    pub(crate) fn idle(index: u8) -> Self {
        Channel {
            index,
            kind: 0,
            env_state: envelope::ATTACK,
            active: false,
            start: false,
            auto_sweep: false,
            sync: 0,
            pan_range: 0,
            root_key: 0,
            fader: 0,
            key: 0,
            velocity: 0,
            inst_pan: 0,
            pan: 0,
            volume: 0,
            pitch: 0,
            env_level: 0,
            sweep_counter: 0,
            sweep_length: 0,
            attack: 0,
            sustain: 0,
            decay: 0,
            release: 0,
            priority: 0,
            out_pan: 0,
            out_volume: 0,
            out_timer: 0,
            lfo: Lfo {
                param: LfoParam {
                    target: 0,
                    speed: 0,
                    depth: 0,
                    range: 0,
                    delay: 0,
                },
                delay_counter: 0,
                phase: 0,
            },
            sweep_pitch: 0,
            length: 0,
            wave: None,
            owner: None,
            next: None,
        }
    }

    /// Le canal vient d'être pris (`SND_ExChannelSetupArm7`) : les valeurs par défaut.
    pub(crate) fn setup(&mut self, tables: &DriverTables, owner: Option<u8>, priority: u8) {
        self.next = None;
        self.owner = owner;
        self.length = 0;
        self.priority = priority;
        self.out_volume = 0x7F;
        self.start = false;
        self.auto_sweep = true;
        self.key = 60;
        self.root_key = 60;
        self.velocity = 127;
        self.inst_pan = 0;
        self.volume = 0;
        self.fader = 0;
        self.pitch = 0;
        self.pan = 0;
        self.pan_range = 127;
        self.sweep_pitch = 0;
        self.sweep_length = 0;
        self.sweep_counter = 0;
        self.attack = tables.attack_factor(127);
        self.decay = decay_step(127);
        self.sustain = 127;
        self.release = decay_step(127);
        self.lfo.param = LfoParam {
            target: 0,
            speed: 16,
            depth: 0,
            range: 1,
            delay: 0,
        };
    }

    /// Le départ d'un échantillon (`SND_StartExChannelPcmArm7`, `SND_ExChannelStartArm7`).
    pub(crate) fn start_pcm(&mut self, wave: Wave, length: i32) {
        self.kind = 0;
        self.wave = Some(wave);
        // −723 dB × 128 : l'attaque part du silence.
        self.env_level = -92544;
        self.env_state = envelope::ATTACK;
        self.length = length;
        self.lfo.phase = 0;
        self.lfo.delay_counter = 0;
        self.start = true;
        self.active = true;
    }

    /// L'enveloppe (`SND_UpdateExChannelEnvelopeArm7`) : avance au tic, rend son niveau en
    /// dixièmes de décibel.
    fn envelope(&mut self, tic: bool, tables: &DriverTables) -> i32 {
        if tic {
            match self.env_state {
                envelope::ATTACK => {
                    // Chaque tic rapproche le niveau de 0 d'un facteur attaque / 256.
                    self.env_level = -((-self.env_level * i32::from(self.attack)) >> 8);
                    if self.env_level == 0 {
                        self.env_state = envelope::DECAY;
                    }
                }
                envelope::DECAY => {
                    let sustain = i32::from(tables.decibels[usize::from(self.sustain)]) * 128;
                    self.env_level -= i32::from(self.decay);
                    if self.env_level <= sustain {
                        self.env_level = sustain;
                        self.env_state = envelope::SUSTAIN;
                    }
                }
                envelope::RELEASE => self.env_level -= i32::from(self.release),
                _ => {}
            }
        }
        self.env_level >> 7
    }

    /// Le glissement de hauteur restant (`SND_ExChannelSweepUpdateArm7`).
    fn sweep(&mut self, tic: bool) -> i32 {
        if self.sweep_pitch == 0 || self.sweep_counter >= self.sweep_length {
            return 0;
        }
        let left = i64::from(self.sweep_pitch) * i64::from(self.sweep_length - self.sweep_counter);
        let value = (left / i64::from(self.sweep_length)) as i32;
        if tic && self.auto_sweep {
            self.sweep_counter += 1;
        }
        value
    }

    /// La valeur du LFO, mise à l'échelle de sa cible (`SND_ExChannelLfoUpdateArm7`) ; au
    /// tic, le LFO avance (même éteint : son délai et sa phase tournent).
    fn lfo(&mut self, tic: bool, tables: &DriverTables) -> i32 {
        let lfo = &mut self.lfo;
        let p = lfo.param;
        let raw = if p.depth == 0 || lfo.delay_counter < p.delay {
            0
        } else {
            i64::from(sine(tables, usize::from(lfo.phase >> 8)))
                * i64::from(p.depth)
                * i64::from(p.range)
        };
        let scaled = match p.target {
            0 | 2 => raw * 64,
            1 => raw * 60,
            _ => raw,
        } >> 14;
        if tic {
            if p.delay <= lfo.delay_counter {
                let step = u32::from(p.speed) * 0x40;
                let index = ((u32::from(lfo.phase) + step) >> 8) % 128;
                lfo.phase = (lfo.phase.wrapping_add(step as u16) & 0xFF) | (index as u16) << 8;
            } else {
                lfo.delay_counter += 1;
            }
        }
        scaled as i32
    }

    /// Le tour d'un canal (`SND_ExChannelMainArm7`). `playing` : la puce le joue encore
    /// (bit 31 de `SOUNDxCNT`). Rend vrai s'il vient de finir : l'appelant prévient sa piste.
    pub(crate) fn update(&mut self, tic: bool, playing: bool, tables: &DriverTables) -> bool {
        if !self.active {
            return false;
        }
        if self.start {
            self.sync |= sync::START;
            self.start = false;
        } else if !playing {
            // L'échantillon (sans boucle) est arrivé au bout.
            self.out_volume = 0;
            self.active = false;
            return true;
        }
        let velocity = i32::from(tables.decibels[usize::from(self.velocity)]);
        let env = self.envelope(tic, tables);
        let sweep = self.sweep(tic);
        let mut volume = velocity + env + i32::from(self.volume) + i32::from(self.fader);
        let mut pitch =
            (i32::from(self.key) - i32::from(self.root_key)) * 64 + sweep + i32::from(self.pitch);
        let lfo = self.lfo(tic, tables);
        let mut pan = 0;
        match self.lfo.param.target {
            0 => pitch += lfo,
            1 if volume > -0x8000 => volume += lfo,
            2 => pan = lfo,
            _ => {}
        }
        pan += i32::from(self.inst_pan);
        if self.pan_range != 127 {
            pan = (pan * i32::from(self.pan_range) + 64) >> 7;
        }
        // Fin de la relâche : le son est devenu inaudible.
        if self.env_state == envelope::RELEASE && volume <= -723 {
            self.sync = sync::STOP;
            self.out_volume = 0;
            self.active = false;
            return true;
        }
        let out_volume = channel_volume(volume);
        let timer = self.wave.map_or(0, |w| w.timer);
        let out_timer = channel_timer(timer, pitch);
        let out_pan = (pan + i32::from(self.pan) + 64).clamp(0, 127) as u8;
        if out_volume != self.out_volume {
            self.out_volume = out_volume;
            self.sync |= sync::VOLUME;
        }
        if out_timer != self.out_timer {
            self.out_timer = out_timer;
            self.sync |= sync::TIMER;
        }
        if out_pan != self.out_pan {
            self.out_pan = out_pan;
            self.sync |= sync::PAN;
        }
        false
    }

    /// Ce que la réservation compare entre deux canaux de même priorité : le volume du
    /// registre ramené par son décalage (`SND_ExChannelVolumeCmpArm7`).
    pub(crate) fn loudness(&self) -> i32 {
        const SHIFTS: [u32; 4] = [0, 1, 2, 4];
        i32::from((self.out_volume & 0xFF) << 4) >> SHIFTS[usize::from(self.out_volume >> 8 & 3)]
    }
}

/// Le sinus signé d'un indice de 0 à 127 (une période), d'après le quart de période de la
/// table (`SND_SinIdxArm7`).
fn sine(tables: &DriverTables, index: usize) -> i32 {
    let s = |i: usize| i32::from(tables.sine[i]);
    match index {
        0..32 => s(index),
        32..64 => s(64 - index),
        64..96 => -s(index - 64),
        _ => -s(128 - index),
    }
}
