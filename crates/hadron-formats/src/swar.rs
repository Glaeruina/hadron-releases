//! Les enregistrements : archives d'ondes `SWAR`, chacune une liste d'ondes (`SWAV`).
//!
//! Image : la bande magnétique de chaque son. Une onde dit comment elle est codée (8 bits,
//! 16 bits, ou ADPCM : 4 bits par échantillon, chacun calculé à partir du précédent), à
//! quelle vitesse la lire, et où reprendre quand elle arrive au bout (le point de boucle,
//! pour les sons tenus).
//!
//! Format du NitroSDK `[DS][COMMUNAUTÉ]`, confirmé par le pilote `[CRA]` :
//! `SND_StartExChannelPcmArm7` recopie les 12 premiers octets de l'onde et place ses données
//! juste après (+ 0x0C). Disposition :
//! - `SWAR` : en-tête des fichiers son, bloc `DATA` (signature, taille, 32 octets remplis par
//!   le jeu en mémoire, nombre d'ondes, puis l'adresse `u32` de chacune depuis le début du
//!   fichier) ;
//! - onde : codage `u8`, boucle `u8`, fréquence `u16` (Hz), minuteur `u16` (période,
//!   voir [`Wave::timer`]), début de la boucle `u16` et longueur de la boucle `u32` (en mots de
//!   4 octets, les valeurs de `SOUNDxPNT` et `SOUNDxLEN`), puis les données.
//!
//! ADPCM : décodeur de la puce d'après GBATEK `[DS][SOURCE GBATEK]`, écrit comme celui de
//! melonDS (`SPUChannel::NextSample_ADPCM`, copie de BizHawk 2.11.1), notre référence de
//! comparaison.

use binrw::binread;

use crate::FormatError;
use crate::nitro::read_at;
use crate::sseq::check_header;

/// Une onde : son codage, sa lecture, ses données.
#[derive(Debug, Clone)]
pub struct Wave<'a> {
    pub format: WaveFormat,
    /// Vrai : arrivée au bout, la lecture reprend au début de la boucle ; faux : elle s'arrête.
    pub looped: bool,
    /// Fréquence d'enregistrement, en Hz.
    pub rate: u16,
    /// Période d'un échantillon, en cycles de l'horloge de la puce (16 756 991 Hz) : dans
    /// CRA, `16 756 991 / rate` (division entière), sauf 6 ondes qui ont 1 de moins (H-064).
    /// Le registre `SOUNDxTMR` en est le complément (`0x10000 −` cette période, ajustée à la
    /// note) `[DS][SOURCE GBATEK]` ; calcul du pilote à lire au palier 3.
    pub timer: u16,
    /// Début de la boucle, en mots de 4 octets depuis le début des données (`SOUNDxPNT`).
    /// En ADPCM, le mot d'en-tête (valeur et index de départ) compte dedans.
    pub loop_start: u16,
    /// Longueur de la boucle, en mots de 4 octets (`SOUNDxLEN`).
    pub loop_length: u32,
    /// Les données : `(loop_start + loop_length) × 4` octets.
    pub data: &'a [u8],
}

/// Les trois codages d'un échantillon (bits 29 et 30 de `SOUNDxCNT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaveFormat {
    Pcm8,
    Pcm16,
    Adpcm,
}

/// Lit une archive `SWAR` : ses ondes, rangées par numéro (celui des instruments).
pub fn read_wave_archive(bytes: &[u8]) -> Result<Vec<Wave<'_>>, FormatError> {
    let data = check_header(bytes, b"SWAR")?;
    if bytes.get(data..data + 4) != Some(b"DATA".as_slice()) {
        return Err(FormatError::MissingBlock("DATA"));
    }
    let count: u32 = read_at(bytes, data + 40)?;
    (0..count as usize)
        .map(|n| {
            let at: u32 = read_at(bytes, data + 44 + 4 * n)?;
            wave(bytes, at as usize)
        })
        .collect()
}

/// L'onde dont l'en-tête commence à `at`.
fn wave(bytes: &[u8], at: usize) -> Result<Wave<'_>, FormatError> {
    let head: WaveHeader = read_at(bytes, at)?;
    let format = match head.format {
        0 => WaveFormat::Pcm8,
        1 => WaveFormat::Pcm16,
        2 => WaveFormat::Adpcm,
        other => {
            return Err(FormatError::UnknownValue {
                field: "SWAV, codage",
                value: other as u32,
            });
        }
    };
    // Les données s'arrêtent à la fin de la boucle : tout ce que la puce peut lire.
    let size = (head.loop_start as usize + head.loop_length as usize) * 4;
    let data = bytes
        .get(at + 12..at + 12 + size)
        .ok_or(FormatError::OutOfBounds("SWAV, données"))?;
    Ok(Wave {
        format,
        looped: head.looped != 0,
        rate: head.rate,
        timer: head.timer,
        loop_start: head.loop_start,
        loop_length: head.loop_length,
        data,
    })
}

/// Les 12 octets d'en-tête d'une onde.
#[binread]
#[br(little)]
struct WaveHeader {
    format: u8,
    looped: u8,
    rate: u16,
    timer: u16,
    loop_start: u16,
    loop_length: u32,
}

/// L'état du décodeur ADPCM entre deux échantillons : la dernière valeur et la taille du
/// prochain pas (un index dans [`ADPCM_STEPS`]).
///
/// Image : on ne garde pas le son, on garde « où on en est » et « de combien on bouge » ;
/// chaque demi-octet dit seulement « monte ou descends, d'à peu près tant ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdpcmState {
    /// Valeur courante, toujours entre −0x7FFF et +0x7FFF.
    pub value: i32,
    /// Index du pas, entre 0 et 88.
    pub index: u8,
}

impl AdpcmState {
    /// L'état de départ, lu dans le premier mot des données : valeur sur 16 bits signés,
    /// puis index sur 7 bits (ramené à 88 au plus).
    pub fn from_header(word: u32) -> Self {
        Self {
            value: word as u16 as i16 as i32,
            index: ((word >> 16) & 0x7F).min(88) as u8,
        }
    }

    /// Décode un demi-octet (`nibble`, les 4 bits bas comptent) et rend la nouvelle valeur.
    pub fn step(&mut self, nibble: u8) -> i16 {
        let step = ADPCM_STEPS[self.index as usize] as i32;
        // Le pas est fait de quatre morceaux : 1/8 toujours, puis 1/4, 1/2 et 1 selon les
        // bits 0, 1 et 2 ; le bit 3 donne le sens.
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
        self.value = match nibble & 8 {
            0 => (self.value + diff).min(0x7FFF),
            _ => (self.value - diff).max(-0x7FFF),
        };
        // Le prochain pas grandit après un grand écart, rétrécit après un petit.
        let index = self.index as i32 + ADPCM_INDEX_STEPS[(nibble & 7) as usize] as i32;
        self.index = index.clamp(0, 88) as u8;
        self.value as i16
    }
}

/// Changement de l'index selon les 3 bits bas du demi-octet `[DS][SOURCE GBATEK]`.
const ADPCM_INDEX_STEPS: [i8; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Les 89 tailles de pas de l'ADPCM IMA `[DS][SOURCE GBATEK]` (table standard du codage).
const ADPCM_STEPS: [u16; 89] = [
    0x0007, 0x0008, 0x0009, 0x000A, 0x000B, 0x000C, 0x000D, 0x000E, 0x0010, 0x0011, 0x0013, 0x0015,
    0x0017, 0x0019, 0x001C, 0x001F, 0x0022, 0x0025, 0x0029, 0x002D, 0x0032, 0x0037, 0x003C, 0x0042,
    0x0049, 0x0050, 0x0058, 0x0061, 0x006B, 0x0076, 0x0082, 0x008F, 0x009D, 0x00AD, 0x00BE, 0x00D1,
    0x00E6, 0x00FD, 0x0117, 0x0133, 0x0151, 0x0173, 0x0198, 0x01C1, 0x01EE, 0x0220, 0x0256, 0x0292,
    0x02D4, 0x031C, 0x036C, 0x03C3, 0x0424, 0x048E, 0x0502, 0x0583, 0x0610, 0x06AB, 0x0756, 0x0812,
    0x08E0, 0x09C3, 0x0ABD, 0x0BD0, 0x0CFF, 0x0E4C, 0x0FBA, 0x114C, 0x1307, 0x14EE, 0x1706, 0x1954,
    0x1BDC, 0x1EA5, 0x21B6, 0x2515, 0x28CA, 0x2CDF, 0x315B, 0x364B, 0x3BB9, 0x41B2, 0x4844, 0x4F7E,
    0x5771, 0x602F, 0x69CE, 0x7462, 0x7FFF,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Les bornes : la valeur ne dépasse jamais ±0x7FFF (et pas −0x8000), l'index reste
    /// entre 0 et 88, l'en-tête ramène un index trop grand à 88.
    #[test]
    fn adpcm_saturates_like_the_chip() {
        let mut up = AdpcmState {
            value: 0x7FF0,
            index: 88,
        };
        assert_eq!(up.step(0x7), 0x7FFF);
        assert_eq!(up.index, 88);
        let mut down = AdpcmState {
            value: -0x7FF0,
            index: 88,
        };
        assert_eq!(down.step(0xF), -0x7FFF);
        let mut small = AdpcmState { value: 0, index: 0 };
        // Pas 7 : 7 >> 3 = 0, puis + 7 >> 2 = 1 (bit 0) : la valeur monte de 1.
        assert_eq!(small.step(0x1), 1);
        assert_eq!(small.index, 0);
        assert_eq!(
            AdpcmState::from_header(0x007F_FFFF),
            AdpcmState {
                value: -1,
                index: 88
            }
        );
    }
}
