//! Les banques d'instruments `SBNK` : pour chaque numéro d'instrument (0 à 127), quel son
//! jouer et comment le faire naître et mourir.
//!
//! Image : un orchestre où chaque pupitre a sa fiche. Un instrument **simple** a un seul son
//! (un échantillon enregistré, une onde carrée ou du bruit), joué plus aigu ou plus grave
//! selon la note. Une **batterie** a un son par touche (la touche 36 = grosse caisse, la 38 =
//! caisse claire…). Un **clavier partagé** change de son selon la hauteur (les graves prennent
//! un échantillon, les aigus un autre). Chaque son porte aussi son enveloppe : attaque,
//! déclin, maintien, relâche (ADSR), et son panoramique.
//!
//! Format du NitroSDK `[DS][COMMUNAUTÉ]`, confirmé par le pilote du jeu `[CRA]` : la fiche de
//! 12 octets que lit `SND_NoteOnArm7` (type en + 0, paramètres en + 2 et + 4, note de base
//! en + 6, ADSR en + 7 à + 10, panoramique en + 11) est celle qu'on lit ici, et ses types
//! 1 à 4 sont ceux de son aiguillage. Vérifié sur les 319 banques de CRA (test `rom_sdat.rs`).
//!
//! Disposition : en-tête des fichiers son, bloc `DATA` (signature, taille, 32 octets que le
//! jeu remplit en mémoire, nombre d'instruments), puis 4 octets par instrument : type `u8`,
//! adresse `u16` (depuis le début du fichier), un octet libre. À cette adresse :
//! - type 1 à 4 (simple) : les 10 octets d'un son ;
//! - type `0x10` (batterie) : touche la plus basse, la plus haute, puis un son de 12 octets
//!   (type `u8`, octet libre, 10 octets) par touche ;
//! - type `0x11` (clavier partagé) : 8 octets, la touche la plus haute de chaque zone
//!   (0 = fin), puis un son de 12 octets par zone.

use binrw::binread;

use crate::FormatError;
use crate::nitro::read_at;
use crate::sseq::check_header;

/// Une banque : ses instruments, rangés par numéro (celui que la partition choisit).
#[derive(Debug, Clone)]
pub struct Bank {
    pub instruments: Vec<Instrument>,
}

/// Un instrument de la banque.
#[derive(Debug, Clone)]
pub enum Instrument {
    /// Numéro sans instrument.
    Empty,
    /// Un seul son, quelle que soit la note.
    Single(Sound),
    /// Un son par touche, de `low` à `low + sounds.len() - 1` ; `None` = touche muette.
    DrumSet { low: u8, sounds: Vec<Option<Sound>> },
    /// Des zones de touches : chaque zone va jusqu'à sa touche `upper` comprise (la première
    /// part de 0, les suivantes de la fin de la précédente + 1).
    KeySplit { zones: Vec<(u8, Option<Sound>)> },
}

/// Un son et la façon de le jouer.
#[derive(Debug, Clone)]
pub struct Sound {
    pub source: Source,
    /// La touche à laquelle le son est joué tel qu'enregistré (60 = do du milieu).
    pub base_key: u8,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    /// `0xFF` : cas à part dans le pilote (`SND_NoteOnArm7` : relâche 0 et durée de la note
    /// forcée à −1) ; sens exact `[INCONNU]`, à lire au palier 3.
    pub release: u8,
    /// Panoramique : 0 = à gauche, 64 = au centre, 127 = à droite.
    pub pan: u8,
}

/// D'où vient le son.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Type 1 : l'onde n° `wave` de l'archive d'ondes n° `archive` de la banque (0 à 3, dans
    /// les 4 cases de [`crate::BankInfo::wave_archives`]).
    Pcm { wave: u16, archive: u16 },
    /// Type 2 : onde carrée de la puce (canaux 8 à 13), rapport cyclique `duty` (0 à 7).
    Psg { duty: u16 },
    /// Type 3 : bruit de la puce (canaux 14 et 15).
    Noise,
    /// Type 4 : un échantillon à cette adresse en mémoire.
    DirectPcm { address: u32 },
}

/// Lit une banque `SBNK`.
pub fn read_bank(bytes: &[u8]) -> Result<Bank, FormatError> {
    // Le bloc DATA : 8 octets (signature, taille), 32 octets libres, puis le nombre.
    let data = check_header(bytes, b"SBNK")?;
    if bytes.get(data..data + 4) != Some(b"DATA".as_slice()) {
        return Err(FormatError::MissingBlock("DATA"));
    }
    let count: u32 = read_at(bytes, data + 40)?;
    let mut instruments = Vec::with_capacity(count as usize);
    for n in 0..count as usize {
        let record: Record = read_at(bytes, data + 44 + 4 * n)?;
        let at = record.offset as usize;
        instruments.push(match record.kind {
            0 => Instrument::Empty,
            1..=4 => match sound(record.kind, read_at(bytes, at)?)? {
                Some(single) => Instrument::Single(single),
                None => Instrument::Empty,
            },
            0x10 => {
                let (low, high): (u8, u8) = (read_at(bytes, at)?, read_at(bytes, at + 1)?);
                let keys = (high as usize + 1).saturating_sub(low as usize);
                let sounds = (0..keys)
                    .map(|k| tagged(bytes, at + 2 + 12 * k))
                    .collect::<Result<_, _>>()?;
                Instrument::DrumSet { low, sounds }
            }
            0x11 => {
                let uppers: [u8; 8] = read_at(bytes, at)?;
                // Les zones s'arrêtent à la première touche 0.
                let zones = uppers
                    .iter()
                    .take_while(|&&upper| upper != 0)
                    .enumerate()
                    .map(|(z, &upper)| Ok((upper, tagged(bytes, at + 8 + 12 * z)?)))
                    .collect::<Result<_, FormatError>>()?;
                Instrument::KeySplit { zones }
            }
            other => {
                return Err(FormatError::UnknownValue {
                    field: "SBNK, type d'instrument",
                    value: other as u32,
                });
            }
        });
    }
    Ok(Bank { instruments })
}

/// La fiche d'un instrument dans la liste : son type et l'adresse de ses données.
#[binread]
#[br(little)]
struct Record {
    kind: u8,
    offset: u16,
    #[br(temp)]
    _padding: u8,
}

/// Les 10 octets d'un son, tels qu'écrits dans le fichier.
#[binread]
#[br(little)]
struct RawSound {
    /// Le sens dépend du type : onde et archive (1), rapport cyclique (2), adresse (4).
    params: [u16; 2],
    base_key: u8,
    attack: u8,
    decay: u8,
    sustain: u8,
    release: u8,
    pan: u8,
}

/// Un son de 12 octets précédé de son type (batteries et claviers partagés).
fn tagged(bytes: &[u8], at: usize) -> Result<Option<Sound>, FormatError> {
    let kind: u8 = read_at(bytes, at)?;
    sound(kind, read_at(bytes, at + 2)?)
}

/// Donne son sens à un son brut selon son type ; `None` pour le type 0 (rien à jouer).
fn sound(kind: u8, raw: RawSound) -> Result<Option<Sound>, FormatError> {
    let [low, high] = raw.params;
    let source = match kind {
        0 => return Ok(None),
        1 => Source::Pcm {
            wave: low,
            archive: high,
        },
        2 => Source::Psg { duty: low },
        3 => Source::Noise,
        4 => Source::DirectPcm {
            address: low as u32 | (high as u32) << 16,
        },
        other => {
            return Err(FormatError::UnknownValue {
                field: "SBNK, type de son",
                value: other as u32,
            });
        }
    };
    Ok(Some(Sound {
        source,
        base_key: raw.base_key,
        attack: raw.attack,
        decay: raw.decay,
        sustain: raw.sustain,
        release: raw.release,
        pan: raw.pan,
    }))
}
