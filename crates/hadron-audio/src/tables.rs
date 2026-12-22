//! Les tables du pilote son et les calculs qui s'en servent (EXP-057, palier 3, pas 3e1 ;
//! règles : `docs/re/systems/sound-driver.md`, sections « Le canal » et « Les tables »).
//!
//! Image : le pilote pense en décibels et en demi-tons ; la puce veut un volume de 0 à 127
//! et une période de minuteur. Les tables sont ses abaques de conversion.
//!
//! - Trois petites tables sont dans le programme ARM7 de la ROM (décibels, sinus du LFO,
//!   attaques) : elles se lisent au lancement, comme le reste (ADR-0008).
//! - Deux tables sont dans le BIOS de l'ARM7, absent de la ROM (volumes, hauteurs) : on les
//!   **calcule** par nos formules (choix du développeur, 2026-11-23), identiques à celles du
//!   BIOS de BizHawk (le « freebios » de DraStic, H-065) sur toutes leurs cases.

use std::sync::OnceLock;

use crate::AudioError;

/// Adresse d'exécution du module 0 de l'ARM7 (le pilote son) et sa place dans le fichier
/// `arm7.bin` (`docs/re/rom-layout.md`, « Programme ARM7 »).
const MODULE_RAM: usize = 0x037F_8000;
const MODULE_FILE: usize = 0x1B0;
/// `Arm7DecibelTable`, `Arm7SineTable`, `SndAttackTable7` (`tools/disasm/names.csv`).
const DECIBELS_AT: usize = 0x0380_7E2C;
const SINE_AT: usize = 0x0380_7E08;
const ATTACK_AT: usize = 0x0380_7F40;

/// Les petites tables du pilote, lues dans le programme ARM7.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverTables {
    /// Volume, expression, vélocité, maintien (0 à 127) → décibels (en dixièmes, −723 à 0 ;
    /// la case 0 vaut −32 768 : silence).
    pub decibels: [i16; 128],
    /// Un quart de période de sinus (33 cases, 0 à 127) : la forme du LFO.
    pub sine: [i8; 33],
    /// Facteur d'attaque des valeurs 109 à 127 (rangées de 127 à 109).
    pub attack: [u8; 19],
}

impl DriverTables {
    /// Lit les tables dans `arm7`, le programme ARM7 de la ROM (`Rom::arm7_data`).
    pub fn from_arm7(arm7: &[u8]) -> Result<Self, AudioError> {
        let at = |addr: usize, len: usize| -> Result<&[u8], AudioError> {
            let start = MODULE_FILE + addr - MODULE_RAM;
            arm7.get(start..start + len)
                .ok_or(AudioError::OutOfData(start + len))
        };
        let mut decibels = [0i16; 128];
        for (n, pair) in at(DECIBELS_AT, 256)?.as_chunks::<2>().0.iter().enumerate() {
            decibels[n] = i16::from_le_bytes(*pair);
        }
        let mut sine = [0i8; 33];
        for (n, &byte) in at(SINE_AT, 33)?.iter().enumerate() {
            sine[n] = byte as i8;
        }
        let attack = at(ATTACK_AT, 19)?.try_into().expect("19 octets");
        Ok(DriverTables {
            decibels,
            sine,
            attack,
        })
    }
}

/// La table des hauteurs du BIOS (appel 0x1B) : pour un reste de 0 à 767 (64ᵉ de demi-ton
/// au-dessus d'une octave), le facteur à ajouter à 65 536 : round(65 536 × (2^(i/768) − 1)).
pub fn pitch_table() -> &'static [u16; 768] {
    static TABLE: OnceLock<[u16; 768]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| (65536.0 * ((i as f64 / 768.0).exp2() - 1.0)).round() as u16)
    })
}

/// La table des volumes du BIOS (appel 0x1C) : pour une atténuation de −723 à 0 dixièmes de
/// décibel (case 0 à 723), le volume du registre, à lire avec le décalage de
/// [`channel_volume`] : round(128 × 10^(dB/200) × diviseur), au plus 127, le diviseur
/// (16, 4, 2 ou 1) compensant le décalage.
pub fn volume_table() -> &'static [u8; 724] {
    static TABLE: OnceLock<[u8; 724]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let db = i as i32 - 723;
            // Les 3 cases juste sous chaque seuil (−121, −61, −1) valent 126 dans le BIOS de
            // BizHawk, là où la formule donne 127.
            if matches!(db, -121 | -61 | -1) {
                return 126;
            }
            // Le diviseur de chaque décalage (0 à 3), que la table compense.
            let gain = [1.0, 2.0, 4.0, 16.0][shift_for(db) as usize];
            ((128.0 * 10f64.powf(f64::from(db) / 200.0) * gain).round() as u32).min(127) as u8
        })
    })
}

/// Le décalage du volume (registre `SOUNDxCNT`, bits 8 et 9) pour une atténuation : 3 (÷16)
/// sous −240, 2 (÷4) sous −120, 1 (÷2) sous −60, sinon 0.
fn shift_for(db: i32) -> u32 {
    match db {
        ..-240 => 3,
        -240..-120 => 2,
        -120..-60 => 1,
        _ => 0,
    }
}

/// Volume et décalage du registre pour une atténuation en dixièmes de décibel
/// (`SND_CalcChannelVolumeArm7`) : octet bas le volume, octet haut le décalage.
pub fn channel_volume(db: i32) -> u16 {
    let db = db.clamp(-723, 0);
    u16::from(volume_table()[(db + 723) as usize]) | (shift_for(db) as u16) << 8
}

/// La période du minuteur d'un canal (`SND_CalcTimerArm7`) : `timer` celle de l'onde, décalée
/// de `pitch` 64ᵉ de demi-ton (une octave = 768) ; bornée à 0x10..0xFFFF.
pub fn channel_timer(timer: u16, pitch: i32) -> u16 {
    // Plus haut = période plus courte : on travaille sur la hauteur retournée, coupée en
    // octaves de 768 et un reste de 0 à 767.
    let lower = -pitch;
    let octave = lower.div_euclid(768);
    let rest = lower.rem_euclid(768) as usize;
    let scaled = u64::from(timer) * (u64::from(pitch_table()[rest]) + 0x10000);
    // ÷ 65 536, puis × 2 par octave plus bas (÷ 2 par octave plus haut).
    let shift = octave - 16;
    let value = if shift <= 0 {
        scaled >> -shift
    } else if shift >= 32 || scaled >> (64 - shift) != 0 {
        return 0xFFFF;
    } else {
        scaled << shift
    };
    value.clamp(0x10, 0xFFFF) as u16
}

/// Le pas de la décroissance ou de la relâche d'une enveloppe, pour une valeur de 0 à 127
/// (`SND_CalcDecayCoeffArm7`).
pub fn decay_step(value: u8) -> u16 {
    match value {
        127 => 0xFFFF,
        126 => 0x3C00,
        0..50 => u16::from(value) * 2 + 1,
        _ => (0x1E00 / (126 - u32::from(value))) as u16,
    }
}

impl DriverTables {
    /// Le facteur d'attaque (sur 256) d'une valeur de 0 à 127 (`SND_SetExChannelAttackArm7`).
    pub fn attack_factor(&self, value: u8) -> u8 {
        if value < 109 {
            255 - value
        } else {
            self.attack[usize::from(127 - value)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pitch_table_climbs_one_octave() {
        let table = pitch_table();
        assert_eq!(&table[..4], &[0, 59, 118, 178]);
        // La case 767 est juste sous l'octave (65 536 de plus doublerait).
        assert!(table[767] > 65300);
        // Aucune case trop près d'une moitié : l'arrondi ne dépend pas de la machine.
        for i in 0..768 {
            let exact = 65536.0 * ((i as f64 / 768.0).exp2() - 1.0);
            assert!((exact.fract() - 0.5).abs() > 1e-6, "case {i} : {exact}");
        }
    }

    #[test]
    fn the_volume_is_a_saw_whose_teeth_match_the_shift() {
        // 0 dB : volume plein, sans décalage ; −60 : 127 avec ÷2… et silence en bas.
        assert_eq!(channel_volume(0), 127);
        assert_eq!(channel_volume(10), 127);
        assert_eq!(channel_volume(-61) >> 8, 1);
        assert_eq!(channel_volume(-241) >> 8, 3);
        assert_eq!(channel_volume(-723) & 0xFF, 0);
        assert_eq!(channel_volume(-5000), channel_volume(-723));
        // Aucune case trop près d'une moitié (même garde-fou que pour les hauteurs).
        for db in -723..=0 {
            let gain = [1.0, 2.0, 4.0, 16.0][shift_for(db) as usize];
            let exact = 128.0 * 10f64.powf(f64::from(db) / 200.0) * gain;
            assert!((exact.fract() - 0.5).abs() > 1e-6, "{db} : {exact}");
        }
    }

    #[test]
    fn the_timer_halves_per_octave_up() {
        assert_eq!(channel_timer(0x400, 0), 0x400);
        assert_eq!(channel_timer(0x400, 768), 0x200);
        assert_eq!(channel_timer(0x400, -768), 0x800);
        // Bornes : jamais sous 0x10, jamais au-dessus de 0xFFFF.
        assert_eq!(channel_timer(0x20, 768 * 3), 0x10);
        assert_eq!(channel_timer(0x8000, -768 * 4), 0xFFFF);
    }

    #[test]
    fn decay_steps_follow_the_driver() {
        assert_eq!(decay_step(127), 0xFFFF);
        assert_eq!(decay_step(126), 0x3C00);
        assert_eq!(decay_step(10), 21);
        assert_eq!(decay_step(120), 0x1E00 / 6);
    }
}
