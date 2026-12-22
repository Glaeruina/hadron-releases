//! La puce son de la DS : 16 voix qui lisent leurs échantillons, et le mélangeur qui les additionne
//! (EXP-057, palier 4, partie 4b ; règles : `docs/re/systems/sound-chip.md`).
//!
//! Image : le pilote (le séquenceur) est le musicien qui tourne les boutons ; la puce est
//! l'instrument. Toutes les 1 024 cycles de l'ARM7 (≈ 32 728 fois par seconde), chaque voix
//! avance dans son échantillon au rythme de son minuteur, et le mélangeur fait de toutes les
//! voix un point de son gauche et un point droit.
//!
//! Le comportement suivi est celui de melonDS (`src/SPU.cpp`, commit `c055ed51` de la copie de
//! BizHawk 2.11.1), dont les sorties sont notre référence (`[DS]`, comportement d'émulateur
//! jugé contre le relevé `driver_film.lua` du palier 4). Réécrit d'après notre description, pas
//! recopié ; il en est dérivé : melonDS (Arisotura et l'équipe de melonDS) est sous licence GPL
//! v3 ou ultérieure, comme Hadron (ADR-0013, ADR-0018).

use std::collections::HashMap;

use hadron_formats::{SoundArchive, read_wave_archive};

use crate::AudioError;

/// Cycles de l'ARM7 entre deux mélanges (melonDS : `MixInterval` à 32 kHz).
pub const MIX_CYCLES: u64 = 1024;

/// Ce qu'un mélange ajoute au minuteur d'une voix : la puce compte à 16 756 991 Hz, la moitié
/// de l'horloge de l'ARM7.
const MIX_STEP: u32 = 512;

/// Ce que le pilote écrit dans les registres d'une voix, dans l'ordre de
/// `SND_UpdateExChannelArm7` (une écriture par appel des fonctions du SDK ; les registres
/// touchés sont décrits à chaque cas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// `SND_StopChannelArm7` : bit 31 de `SOUNDxCNT` à 0 (le maintien, bit 15, n'est jamais
    /// demandé par le pilote dans CRA et ne change rien au son).
    Stop { channel: u8 },
    /// `SND_SetupChannelPcmArm7` : `SOUNDxCNT` entier (sans le bit de départ), `SOUNDxTMR` =
    /// −minuteur, `SOUNDxPNT`, `SOUNDxLEN`, `SOUNDxSAD`.
    Setup {
        channel: u8,
        /// L'onde : archive d'ondes et numéro dans l'archive (le `SOUNDxSAD` de notre puce).
        wave: (u16, u16),
        /// 0 PCM 8 bits, 1 PCM 16 bits, 2 ADPCM.
        format: u8,
        /// 1 en boucle, 2 une seule fois.
        repeat: u8,
        /// Début de la boucle et longueur, en mots de 4 octets.
        loop_start: u16,
        length: u32,
        volume: u8,
        shift: u8,
        timer: u16,
        pan: u8,
    },
    /// `SND_SetChannelTimerArm7` : `SOUNDxTMR` = −minuteur.
    Timer { channel: u8, timer: u16 },
    /// `SND_SetChannelVolumeArm7` : les 16 bits bas de `SOUNDxCNT` = volume | décalage << 8.
    Volume { channel: u8, volume: u8, shift: u8 },
    /// `SND_SetChannelPanArm7` : l'octet 2 de `SOUNDxCNT`.
    Pan { channel: u8, pan: u8 },
    /// Après les 16 voix : l'octet 3 de `SOUNDxCNT` | 0x80, le départ.
    Start { channel: u8 },
}

/// Les échantillons de toutes les ondes de l'archive son, rangés par (archive d'ondes, numéro) :
/// ce que la puce lit à l'adresse `SOUNDxSAD`.
#[derive(Debug, Clone, Default)]
pub struct Samples {
    waves: HashMap<(u16, u16), Vec<u8>>,
}

impl Samples {
    /// Toutes les ondes de toutes les archives d'ondes (`SWAR`) de l'archive son.
    pub fn from_sdat(sdat: &[u8], archive: &SoundArchive) -> Result<Self, AudioError> {
        let mut waves = HashMap::new();
        for (n, entry) in archive.wave_archives.iter().enumerate() {
            let Some(entry) = entry else { continue };
            let file = archive
                .file(sdat, entry.info.file)
                .ok_or(AudioError::Format(format!("archive d'ondes {n} absente")))?;
            let list = read_wave_archive(file).map_err(|e| AudioError::Format(e.to_string()))?;
            for (index, wave) in list.iter().enumerate() {
                waves.insert((n as u16, index as u16), wave.data.to_vec());
            }
        }
        Ok(Samples { waves })
    }

    /// L'octet `at` d'une onde ; 0 au-delà de ses données (la puce lirait la mémoire qui suit,
    /// mais n'en joue jamais rien : elle s'arrête ou boucle à la fin de la longueur).
    fn byte(&self, wave: Option<(u16, u16)>, at: u32) -> u8 {
        wave.and_then(|w| self.waves.get(&w))
            .and_then(|data| data.get(at as usize))
            .copied()
            .unwrap_or(0)
    }
}

/// Une voix de la puce : ses registres et où elle en est.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Voice {
    /// `SOUNDxCNT` (bits que la puce garde : masque 0xFF7F837F).
    pub control: u32,
    /// L'onde (notre `SOUNDxSAD`).
    pub wave: Option<(u16, u16)>,
    pub timer_reload: u16,
    /// Début de la boucle et longueur, **en octets** (comme melonDS).
    pub loop_start: u32,
    pub length: u32,
    /// Le bit de départ vient de passer de 0 à 1 : la voix repart au prochain mélange.
    pub key_on: bool,
    pub timer: u32,
    /// Position : en octets (PCM 8), en échantillons (PCM 16), en demi-octets (ADPCM) ;
    /// négative juste après le départ (−3, −2, −1).
    pub pos: i32,
    pub sample: i16,
    /// Amélioration PC (l'interpolation) : les 7 points d'avant `sample`, le plus vieux
    /// d'abord ; tenus seulement quand l'interpolation est allumée (sinon 0).
    pub history: [i16; 7],
    pub adpcm: i32,
    pub adpcm_index: i32,
    pub adpcm_loop: i32,
    pub adpcm_index_loop: i32,
    pub adpcm_byte: u8,
}

/// Le pas de l'ADPCM selon l'index (la table IMA, celle de la puce `[DS][SOURCE GBATEK]`).
const ADPCM_STEPS: [u16; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Ce que chaque demi-octet ADPCM (ses 3 bits bas) ajoute à l'index.
const ADPCM_INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

const PLAYING: u32 = 1 << 31;

impl Voice {
    fn format(&self) -> u32 {
        self.control >> 29 & 3
    }

    fn repeat(&self) -> u32 {
        self.control >> 27 & 3
    }

    /// Volume 0 à 127 (127 compte pour 128), comme le mélangeur l'emploie.
    fn volume(&self) -> i32 {
        match self.control & 0x7F {
            127 => 128,
            v => v as i32,
        }
    }

    /// Le décalage de `SOUNDxCNT` (bits 8, 9) : 0 → ÷16, 1 → ÷8, 2 → ÷4, 3 → ÷1, en décalage
    /// à gauche de 4, 3, 2, 0.
    fn shift(&self) -> u32 {
        [4, 3, 2, 0][(self.control >> 8 & 3) as usize]
    }

    /// Panoramique 0 (gauche) à 127 (droite), 127 comptant pour 128.
    fn pan(&self) -> i64 {
        match self.control >> 16 & 0x7F {
            127 => 128,
            p => i64::from(p),
        }
    }

    /// Un nouveau `SOUNDxCNT` : le départ est noté si le bit 31 passe de 0 à 1.
    fn set_control(&mut self, value: u32) {
        let old = self.control;
        self.control = value & 0xFF7F_837F;
        if value & PLAYING != 0 && old & PLAYING == 0 {
            self.key_on = true;
        }
    }

    /// Le départ : minuteur rechargé, position à −3 (le premier point est lu au 3ᵉ pas du
    /// minuteur), échantillon à 0.
    fn start(&mut self) {
        self.timer = u32::from(self.timer_reload);
        self.pos = -3;
        self.sample = 0;
        // Les points de l'onde d'avant ne débordent pas sur la nouvelle.
        self.history = [0; 7];
    }

    /// La voix a fini un échantillon joué une fois : elle se tait et efface son bit 31.
    fn finish(&mut self) {
        self.sample = 0;
        self.control &= !PLAYING;
    }

    /// Le point suivant de l'échantillon.
    fn next_sample(&mut self, samples: &Samples) {
        let end = self.loop_start + self.length;
        self.pos += 1;
        match self.format() {
            0 => {
                if self.pos < 0 {
                    return;
                }
                if self.pos as u32 >= end {
                    match self.repeat() {
                        r if r & 1 != 0 => self.pos = self.loop_start as i32,
                        r if r & 2 != 0 => return self.finish(),
                        _ => {}
                    }
                }
                self.sample = i16::from(samples.byte(self.wave, self.pos as u32) as i8) << 8;
            }
            1 => {
                if self.pos < 0 {
                    return;
                }
                if (self.pos as u32) << 1 >= end {
                    match self.repeat() {
                        r if r & 1 != 0 => self.pos = (self.loop_start >> 1) as i32,
                        r if r & 2 != 0 => return self.finish(),
                        _ => {}
                    }
                }
                let at = (self.pos as u32) << 1;
                let low = samples.byte(self.wave, at);
                let high = samples.byte(self.wave, at + 1);
                self.sample = i16::from_le_bytes([low, high]);
            }
            _ => self.next_adpcm(samples, end),
        }
    }

    /// L'ADPCM : un mot d'en-tête (valeur et index de départ, demi-octets 0 à 7), puis un
    /// demi-octet par point, le bas de l'octet d'abord.
    fn next_adpcm(&mut self, samples: &Samples, end: u32) {
        if self.pos < 8 {
            if self.pos == 0 {
                let byte = |k| samples.byte(self.wave, k);
                self.adpcm = i32::from(i16::from_le_bytes([byte(0), byte(1)]));
                self.adpcm_index = i32::from(byte(2) & 0x7F).min(88);
                self.adpcm_loop = self.adpcm;
                self.adpcm_index_loop = self.adpcm_index;
            }
            return;
        }
        if (self.pos as u32) >> 1 >= end {
            match self.repeat() {
                r if r & 1 != 0 => {
                    // Retour au début de la boucle : la valeur et l'index notés à ce point au
                    // premier passage ; l'octet est relu, mais son demi-octet bas n'est pas
                    // redécodé (il l'a été dans la valeur notée).
                    self.pos = (self.loop_start << 1) as i32;
                    self.adpcm = self.adpcm_loop;
                    self.adpcm_index = self.adpcm_index_loop;
                    self.adpcm_byte = samples.byte(self.wave, self.loop_start);
                }
                r if r & 2 != 0 => return self.finish(),
                _ => {}
            }
        } else {
            self.adpcm_byte = if self.pos & 1 == 0 {
                samples.byte(self.wave, (self.pos as u32) >> 1)
            } else {
                self.adpcm_byte >> 4
            };
            let step = ADPCM_STEPS[self.adpcm_index as usize];
            let nibble = self.adpcm_byte;
            let mut diff = step >> 3;
            if nibble & 1 != 0 {
                diff += step >> 2;
            }
            if nibble & 2 != 0 {
                diff += step >> 1;
            }
            if nibble & 4 != 0 {
                diff += step;
            }
            let diff = i32::from(diff); // au plus 61 436 : tient sur 16 bits, comme dans la puce
            self.adpcm = if nibble & 8 != 0 {
                (self.adpcm - diff).max(-0x7FFF)
            } else {
                (self.adpcm + diff).min(0x7FFF)
            };
            self.adpcm_index =
                (self.adpcm_index + ADPCM_INDEX[usize::from(nibble & 7)]).clamp(0, 88);
            if self.pos as u32 == self.loop_start << 1 {
                self.adpcm_loop = self.adpcm;
                self.adpcm_index_loop = self.adpcm_index;
            }
        }
        self.sample = self.adpcm as i16;
    }

    /// Un mélange : la voix avance de 512 unités de son minuteur et rend son point, volume
    /// appliqué (avant le panoramique). `smoothing` (amélioration PC) : le point est pris sur
    /// une courbe tracée par les derniers points, selon l'avancée du minuteur, au lieu de tenir
    /// le point actuel (la puce, en escalier) ; quelques points de retard (1 en ligne droite,
    /// 2 en cubique, 4 en sinc), les mêmes pour les trois formats (l'ADPCM ne se décode pas
    /// d'avance).
    fn run(&mut self, samples: &Samples, smoothing: Smoothing) -> i32 {
        if self.control & PLAYING == 0 {
            return 0;
        }
        // Les ondes carrées et le bruit (format 3) se taisent. Sans effet : aucun instrument de
        // CRA n'en joue `[CRA][CONFIRMÉ]` (test `content::no_instrument_plays_the_square_waves_or_the_noise`).
        if self.format() == 3 {
            return 0;
        }
        // Une onde de moins de 16 octets ne part pas (le départ attend).
        if self.loop_start + self.length < 16 {
            return 0;
        }
        if self.key_on {
            self.start();
            self.key_on = false;
        }
        self.timer += MIX_STEP;
        while self.timer >> 16 != 0 {
            self.timer = u32::from(self.timer_reload) + (self.timer - 0x10000);
            if smoothing != Smoothing::Off {
                self.history.rotate_left(1);
                self.history[6] = self.sample;
            }
            self.next_sample(samples);
            if self.control & PLAYING == 0 {
                break;
            }
        }
        let sample = match smoothing {
            Smoothing::Off => i32::from(self.sample),
            _ => self.interpolated(smoothing),
        };
        (sample << self.shift()) * self.volume()
    }

    /// Le point sur la courbe des derniers points, à la part du minuteur écoulée depuis le
    /// dernier pas (de son rechargement à 0x10000).
    fn interpolated(&self, smoothing: Smoothing) -> i32 {
        let reload = u32::from(self.timer_reload);
        let span = i64::from(0x10000 - reload);
        let done = i64::from(self.timer.saturating_sub(reload)).min(span);
        let h = &self.history;
        match smoothing {
            Smoothing::Off => i32::from(self.sample),
            // En ligne droite, du dernier point d'avant au point actuel.
            Smoothing::Linear => {
                let (from, to) = (i64::from(h[6]), i64::from(self.sample));
                (from + (to - from) * done / span) as i32
            }
            // Catmull-Rom : la courbe passe par h[5] et h[6], penchée selon leurs voisins.
            Smoothing::Cubic => {
                let t = done as f32 / span as f32;
                let [p0, p1, p2] = [h[4], h[5], h[6]].map(f32::from);
                let p3 = f32::from(self.sample);
                let y = p1
                    + 0.5
                        * t
                        * (p2 - p0
                            + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3
                                + t * (3.0 * (p1 - p2) + p3 - p0)));
                y.round() as i32
            }
            // Lanczos à 8 points : entre h[3] et h[4], chaque point pesé par sa distance.
            Smoothing::Sinc => {
                let phase = (done * SINC_PHASES as i64 / span) as usize;
                let weights = &sinc_table()[phase];
                let points = h.iter().copied().chain([self.sample]);
                let sum: i64 = points
                    .zip(weights)
                    .map(|(p, &w)| i64::from(p) * i64::from(w))
                    .sum();
                (sum >> SINC_BITS) as i32
            }
        }
    }
}

/// Amélioration PC : comment une voix passe d'un point de son échantillon au suivant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Smoothing {
    /// La puce de la DS : chaque point tenu jusqu'au suivant (en escalier).
    #[default]
    Off,
    /// En ligne droite entre deux points.
    Linear,
    /// Une courbe par quatre points (Catmull-Rom).
    Cubic,
    /// La courbe idéale approchée sur huit points (Lanczos, a = 4).
    Sinc,
}

/// Le nombre de positions entre deux points pour lesquelles les poids du sinc sont calculés.
const SINC_PHASES: usize = 256;
/// Les poids du sinc, en nombres entiers : 1,0 vaut `1 << SINC_BITS`.
const SINC_BITS: u32 = 14;

/// Les poids des 8 points (h[0] … h[6], `sample`) pour chaque position entre h[3] et h[4] :
/// noyau de Lanczos `sinc(x) · sinc(x / 4)`, normalisé pour que les 8 poids fassent 1.
fn sinc_table() -> &'static [[i32; 8]; SINC_PHASES + 1] {
    static TABLE: std::sync::OnceLock<[[i32; 8]; SINC_PHASES + 1]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let sinc = |x: f64| {
            if x.abs() < 1e-9 {
                1.0
            } else {
                let px = std::f64::consts::PI * x;
                px.sin() / px
            }
        };
        let mut table = [[0; 8]; SINC_PHASES + 1];
        for (phase, row) in table.iter_mut().enumerate() {
            let t = phase as f64 / SINC_PHASES as f64;
            // Le point k est à la distance (k − 3) − t de la position voulue.
            let raw: Vec<f64> = (0..8)
                .map(|k| {
                    let x = (k as f64 - 3.0) - t;
                    if x.abs() < 4.0 {
                        sinc(x) * sinc(x / 4.0)
                    } else {
                        0.0
                    }
                })
                .collect();
            let total: f64 = raw.iter().sum();
            for (w, r) in row.iter_mut().zip(&raw) {
                *w = (r / total * f64::from(1 << SINC_BITS)).round() as i32;
            }
        }
        table
    })
}

/// La puce entière : 16 voix et les réglages du mélangeur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub voices: [Voice; 16],
    /// Volume général 0 à 127 (127 compte pour 128) : `SOUNDCNT`, posé à 127 par le pilote.
    pub master: u8,
    /// `SOUNDBIAS` : 0x200, le milieu.
    pub bias: u16,
    /// La dernière sortie (gauche, droite).
    pub last: [i16; 2],
    /// Amélioration PC (Phase 13, volumes de la musique et des effets) : le volume de chaque
    /// voix, en pour cent, appliqué à sa sortie avant le panoramique. 100 (le départ) : la voix
    /// telle que la puce la rend, sans calcul de plus.
    pub gains: [u8; 16],
    /// Amélioration PC : l'interpolation des échantillons (voir `Voice::run`) ; éteinte au
    /// départ, la puce de la DS.
    pub smoothing: Smoothing,
    /// Amélioration PC : la sortie gardée sur 16 bits, au lieu d'être réduite à 10 bits comme
    /// sur la DS (moins de souffle dans les passages calmes).
    pub full_depth: bool,
}

impl Default for Chip {
    fn default() -> Self {
        Self::new()
    }
}

impl Chip {
    /// La puce telle que le pilote la règle au démarrage (`SOUNDCNT` = 0x807F, `SOUNDBIAS` =
    /// 0x200 ; relevé `[CRA][CONFIRMÉ EXP-057]`) : toutes les voix muettes.
    pub fn new() -> Self {
        Chip {
            voices: [Voice::default(); 16],
            master: 127,
            bias: 0x200,
            last: [0; 2],
            gains: [100; 16],
            smoothing: Smoothing::Off,
            full_depth: false,
        }
    }

    /// Une écriture du pilote.
    pub fn write(&mut self, write: &Write) {
        match *write {
            Write::Stop { channel } => {
                let v = &mut self.voices[usize::from(channel)];
                v.set_control(v.control & !PLAYING);
            }
            Write::Setup {
                channel,
                wave,
                format,
                repeat,
                loop_start,
                length,
                volume,
                shift,
                timer,
                pan,
            } => {
                let v = &mut self.voices[usize::from(channel)];
                v.set_control(
                    u32::from(volume)
                        | u32::from(format) << 29
                        | u32::from(repeat) << 27
                        | u32::from(pan) << 16
                        | u32::from(shift) << 8,
                );
                v.timer_reload = timer.wrapping_neg();
                v.loop_start = u32::from(loop_start) << 2;
                v.length = (length & 0x1F_FFFF) << 2;
                v.wave = Some(wave);
            }
            Write::Timer { channel, timer } => {
                self.voices[usize::from(channel)].timer_reload = timer.wrapping_neg();
            }
            Write::Volume {
                channel,
                volume,
                shift,
            } => {
                let v = &mut self.voices[usize::from(channel)];
                v.set_control(v.control & 0xFFFF_0000 | u32::from(volume) | u32::from(shift) << 8);
            }
            Write::Pan { channel, pan } => {
                let v = &mut self.voices[usize::from(channel)];
                v.set_control(v.control & 0xFF00_FFFF | u32::from(pan) << 16);
            }
            Write::Start { channel } => {
                let v = &mut self.voices[usize::from(channel)];
                v.set_control(v.control | PLAYING);
            }
        }
    }

    /// Un mélange (toutes les [`MIX_CYCLES`] cycles) : les 16 voix avancent, et la sortie
    /// (gauche, droite) sur 16 bits, réduite à 10 bits comme sur la DS.
    pub fn mix(&mut self, samples: &Samples) -> [i16; 2] {
        let (mut left, mut right) = (0i32, 0i32);
        for (v, &gain) in self.voices.iter_mut().zip(&self.gains) {
            let out = i64::from(v.run(samples, self.smoothing));
            let out = if gain == 100 {
                out
            } else {
                out * i64::from(gain) / 100
            };
            let pan = v.pan();
            left += ((out * (128 - pan)) >> 10) as i32;
            right += ((out * pan) >> 10) as i32;
        }
        let master = i64::from(if self.master == 127 { 128 } else { self.master });
        let bias = (i32::from(self.bias) << 6) - 0x8000;
        let keep = if self.full_depth { !0 } else { !0x3F };
        let out = |side: i32| {
            let x = (((i64::from(side) * master) >> 7) as i32 >> 8) + bias;
            (x.clamp(-0x8000, 0x7FFF) as i16) & keep
        };
        self.last = [out(left), out(right)];
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(data: Vec<u8>) -> Samples {
        Samples {
            waves: HashMap::from([((0, 0), data)]),
        }
    }

    fn setup(format: u8, repeat: u8, loop_start: u16, length: u32, timer: u16) -> Write {
        Write::Setup {
            channel: 0,
            wave: (0, 0),
            format,
            repeat,
            loop_start,
            length,
            volume: 127,
            shift: 3,
            timer,
            pan: 0,
        }
    }

    /// Les courbes (amélioration PC) : une sinusoïde aiguë (5 points par période), lue un point
    /// tous les 4 mélanges, est retrouvée de mieux en mieux : escalier, ligne droite, cubique,
    /// sinc. L'écart est mesuré contre la meilleure sinusoïde idéale (chaque méthode a son
    /// retard). Sur un son grave (32 points), le sinc à 8 points est un peu moins exact que le
    /// cubique (≈ 0,1 %, inaudible) : son avantage est dans les aigus.
    #[test]
    fn each_smoothing_follows_a_sine_closer_than_the_one_before() {
        // En PCM 16 bits : l'arrondi d'une source en 8 bits masquerait l'écart des courbes.
        let data: Vec<u8> = (0..240)
            .flat_map(|k| {
                let x = (k as f64 * std::f64::consts::TAU / 5.0).sin() * 20000.0;
                (x.round() as i16).to_le_bytes()
            })
            .collect();
        let s = samples(data);
        let error = |smoothing: Smoothing| {
            let mut chip = Chip::new();
            chip.smoothing = smoothing;
            chip.full_depth = true;
            chip.write(&setup(1, 1, 0, 120, 2048));
            chip.write(&Write::Start { channel: 0 });
            let out: Vec<f64> = (0..600).map(|_| f64::from(chip.mix(&s)[0])).collect();
            let out = &out[100..];
            // Pour chaque décalage, l'amplitude par les moindres carrés, puis l'écart restant.
            (0..512)
                .map(|step| {
                    let ideal: Vec<f64> = (0..out.len())
                        .map(|j| {
                            ((j as f64 / 4.0 - step as f64 / 16.0) * std::f64::consts::TAU / 5.0)
                                .sin()
                        })
                        .collect();
                    let dot: f64 = out.iter().zip(&ideal).map(|(o, i)| o * i).sum();
                    let norm: f64 = ideal.iter().map(|i| i * i).sum();
                    let a = dot / norm;
                    out.iter()
                        .zip(&ideal)
                        .map(|(o, i)| (o - a * i).powi(2))
                        .sum::<f64>()
                })
                .fold(f64::MAX, f64::min)
        };
        let e = [
            Smoothing::Off,
            Smoothing::Linear,
            Smoothing::Cubic,
            Smoothing::Sinc,
        ]
        .map(error);
        assert!(e[0] > e[1] && e[1] > e[2] && e[2] > e[3], "écarts : {e:?}");
    }

    /// Les poids du sinc font 1 à chaque position : un son constant reste constant.
    #[test]
    fn the_sinc_weights_add_up_to_one() {
        for row in sinc_table() {
            let total: i32 = row.iter().sum();
            assert!((total - (1 << SINC_BITS)).abs() <= 4, "{row:?}");
        }
    }

    /// L'interpolation (amélioration PC) : éteinte, la voix tient chaque point (en escalier :
    /// deux mélanges de suite rendent le même point quand elle avance d'un point tous les deux
    /// mélanges) ; allumée, elle glisse d'un point au suivant (des valeurs entre les deux).
    #[test]
    fn interpolation_smooths_the_steps_and_is_off_by_default() {
        let data: Vec<u8> = (0..64)
            .map(|k| if k % 2 == 0 { 0x40 } else { 0xC0 })
            .collect();
        let s = samples(data);
        let run = |smoothing: Smoothing| {
            let mut chip = Chip::new();
            chip.smoothing = smoothing;
            // Un point tous les deux mélanges (période 1 024, deux pas de 512).
            chip.write(&setup(0, 1, 0, 64, 1024));
            chip.write(&Write::Start { channel: 0 });
            (0..40).map(|_| chip.mix(&s)[0]).collect::<Vec<_>>()
        };
        assert_eq!(Chip::new().smoothing, Smoothing::Off);
        let (stairs, smooth) = (run(Smoothing::Off), run(Smoothing::Linear));
        let held = |v: &[i16]| v.windows(2).filter(|w| w[0] == w[1]).count();
        assert!(held(&stairs[8..]) >= 15, "en escalier : {stairs:?}");
        assert!(
            held(&smooth[8..]) < held(&stairs[8..]),
            "lissé : {smooth:?}"
        );
        // Les valeurs lissées restent entre le plus bas et le plus haut du son brut.
        let (lo, hi) = (stairs.iter().min(), stairs.iter().max());
        assert!(smooth.iter().all(|x| Some(x) >= lo && Some(x) <= hi));
    }

    /// Le volume d'une voix (amélioration PC) : 0 la tait, 50 la met entre le silence et le
    /// son plein, 100 ne change rien.
    #[test]
    fn a_voice_gain_scales_that_voice_and_100_changes_nothing() {
        let s = samples(vec![100; 64]);
        let run = |gain: Option<u8>| {
            let mut chip = Chip::new();
            if let Some(gain) = gain {
                chip.gains[0] = gain;
                chip.write(&setup(0, 1, 0, 16, 512));
                chip.write(&Write::Start { channel: 0 });
            }
            (0..20).map(|_| chip.mix(&s)[0]).collect::<Vec<_>>()
        };
        let (silent, full, half) = (run(None), run(Some(100)), run(Some(50)));
        assert_ne!(full, silent);
        assert_eq!(run(Some(0)), silent);
        let loudness = |v: &[i16]| v.iter().map(|&x| i32::from(x).abs()).sum::<i32>();
        let base = loudness(&silent);
        assert!(loudness(&half) - base > 0 && loudness(&half) < loudness(&full));
    }

    /// Un PCM 8 bits joué une fois, un point par mélange (minuteur 512) : la position part de
    /// −3, donc 2 mélanges muets, puis les octets un à un, puis le silence et le bit 31 effacé.
    #[test]
    fn a_one_shot_pcm8_starts_after_two_silent_steps_then_plays_each_byte_and_stops() {
        let data: Vec<u8> = (1..=16).collect();
        let s = samples(data);
        let mut chip = Chip::new();
        chip.write(&setup(0, 2, 0, 4, 512));
        assert!(!chip.voices[0].key_on, "pas de départ sans le bit 31");
        chip.write(&Write::Start { channel: 0 });
        assert!(chip.voices[0].key_on);
        let mut seen = Vec::new();
        for _ in 0..21 {
            chip.mix(&s);
            seen.push(chip.voices[0].sample >> 8);
        }
        let mut expected = vec![0, 0];
        expected.extend(1..=16);
        expected.extend([0, 0, 0]);
        assert_eq!(seen, expected);
        assert_eq!(chip.voices[0].control & PLAYING, 0, "fin : bit 31 effacé");
    }

    /// Le mélangeur : volume 127 (128), décalage 3 (×1), panoramique tout à gauche, volume
    /// général 128 : un octet 0x40 (16 384) sort à 16 384 × 128 × 128 >> 10, × 128 >> 7, >> 8
    /// = 1 024 à gauche, 0 à droite.
    #[test]
    fn the_mixer_scales_by_volume_pan_and_master_then_keeps_ten_bits() {
        let s = samples(vec![0x40; 16]);
        let mut chip = Chip::new();
        chip.write(&setup(0, 1, 0, 4, 512));
        chip.write(&Write::Start { channel: 0 });
        for _ in 0..4 {
            chip.mix(&s);
        }
        assert_eq!(chip.last, [1024, 0]);
    }

    /// L'ADPCM : l'en-tête (valeur 0, index 0), puis le demi-octet 7 (pas 7 : 7/8 + 7/4 +
    /// 7/2 + 7 = 0 + 1 + 3 + 7 = 11, index + 8).
    #[test]
    fn adpcm_reads_its_header_then_decodes_low_nibble_first() {
        let mut data = vec![0, 0, 0, 0, 0x07];
        data.resize(16, 0);
        let s = samples(data);
        let mut chip = Chip::new();
        chip.write(&setup(2, 2, 0, 4, 512));
        chip.write(&Write::Start { channel: 0 });
        // 2 muets (−2, −1), pos 0 (en-tête), 1 à 7 (rien), 8 : le premier demi-octet.
        for _ in 0..11 {
            chip.mix(&s);
        }
        assert_eq!(chip.voices[0].pos, 8);
        assert_eq!(chip.voices[0].adpcm, 11);
        assert_eq!(chip.voices[0].adpcm_index, 8);
    }
}
