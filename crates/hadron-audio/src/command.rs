//! Les commandes d'une partition `SSEQ`, lues comme le pilote son de l'ARM7 les lit
//! (`SND_SeqTrackStepArm7` ; règles : `docs/re/systems/sound-driver.md`, EXP-057 pas 3b).
//!
//! Image : une partition est une bande perforée. Chaque commande commence par un octet qui dit
//! ce qu'elle est (une note, une attente, un saut…), suivi de ses arguments. Ce module sait
//! seulement **découper** la bande en commandes ; ce qu'elles font, c'est le séquenceur qui le
//! décide en jouant (une variable ou un tirage ne prend sa valeur qu'à ce moment-là).
//!
//! Les adresses (sauts, appels, pistes ouvertes) comptent depuis le début de la partition :
//! celle d'un fichier `SSEQ`, ou la partition commune d'une archive `SSAR`.

use crate::AudioError;

/// Où est l'argument d'une commande.
///
/// Le pilote lit l'argument au moment où il joue la commande : un tirage avance alors le
/// générateur du son, une variable donne sa valeur du moment. On garde donc ici la recette,
/// pas le résultat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    /// Écrit dans la partition : un octet, 16 bits ou une longueur variable, selon la
    /// commande (rendu tel que le pilote le lit : sans signe).
    Value(u32),
    /// Tiré au sort entre deux bornes, comprises (préfixe `0xA0`).
    Random { min: i16, max: i16 },
    /// La valeur d'une variable (préfixe `0xA1`) : 0 à 15 celles du lecteur, au-delà les
    /// globales.
    Variable(u8),
}

/// Ce que fait une commande.
///
/// Les familles `0x8_`, `0xB_`, `0xC_` / `0xD_` et `0xE_` gardent leur octet (`code`) : le
/// séquenceur décide de leur effet ; un code sans effet n'en lit pas moins son argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `0x00` à `0x7F` : jouer la note `key` (avant transposition).
    Note { key: u8, velocity: u8, length: Arg },
    /// `0x80` à `0x8F`, argument en longueur variable : `0x80` attente, `0x81` instrument.
    Long { code: u8, value: Arg },
    /// `0x93` : faire partir une autre piste du lecteur à cette adresse.
    OpenTrack { track: u8, offset: u32 },
    /// `0x94` : sauter.
    Jump(u32),
    /// `0x95` : appeler (on reviendra après, au `0xFD`).
    Call(u32),
    /// `0xB0` à `0xBF` : calcul ou comparaison sur une variable.
    Variable { code: u8, var: u8, value: Arg },
    /// `0xC0` à `0xDF`, argument sur un octet : réglages de la piste (volume, panoramique…).
    Byte { code: u8, value: Arg },
    /// `0xE0` à `0xEF`, argument sur 16 bits : délai du LFO, tempo, glissement.
    Word { code: u8, value: Arg },
    /// `0xFC` : fin de boucle.
    LoopEnd,
    /// `0xFD` : retour d'appel.
    Return,
    /// `0xFF` : fin de la piste.
    End,
    /// Lue, sans effet ni argument (les autres `0x9_`, `0xA_`, `0xF_`, dont `0xFE`).
    Nothing(u8),
}

/// Une commande : ce qu'elle fait, et si elle dépend du drapeau de condition (préfixe `0xA2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    /// `true` : la commande n'agit que si le drapeau de condition de la piste est levé
    /// (ses octets sont lus de toute façon).
    pub conditional: bool,
    pub op: Op,
}

/// Comment le pilote lit l'argument par défaut d'une famille de commandes.
#[derive(Clone, Copy)]
enum Width {
    Byte,
    Word,
    VarLen,
}

/// Une tête de lecture sur la partition.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// Un octet, et la tête avance.
    fn u8(&mut self) -> Result<u8, AudioError> {
        let byte = *self
            .data
            .get(self.at)
            .ok_or(AudioError::OutOfData(self.at))?;
        self.at += 1;
        Ok(byte)
    }

    /// 16 bits, petit-boutiste (l'octet faible d'abord).
    fn u16(&mut self) -> Result<u16, AudioError> {
        Ok(u16::from(self.u8()?) | u16::from(self.u8()?) << 8)
    }

    /// 24 bits, petit-boutiste : les adresses des sauts.
    fn u24(&mut self) -> Result<u32, AudioError> {
        Ok(u32::from(self.u16()?) | u32::from(self.u8()?) << 16)
    }

    /// Longueur variable : 7 bits par octet, le bit 7 dit « un octet de plus suit ».
    fn var_len(&mut self) -> Result<u32, AudioError> {
        let mut value = 0u32;
        loop {
            let byte = self.u8()?;
            // Comme le pilote, en 32 bits : les bits qui débordent sont perdus.
            value = value << 7 | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
    }

    /// L'argument d'une commande : la forme imposée par un préfixe, sinon celle de sa famille.
    fn arg(&mut self, prefix: Option<Prefix>, width: Width) -> Result<Arg, AudioError> {
        Ok(match prefix {
            // Les deux bornes, sur 16 bits signés.
            Some(Prefix::Random) => Arg::Random {
                min: self.u16()? as i16,
                max: self.u16()? as i16,
            },
            Some(Prefix::Variable) => Arg::Variable(self.u8()?),
            None => Arg::Value(match width {
                Width::Byte => u32::from(self.u8()?),
                Width::Word => u32::from(self.u16()?),
                Width::VarLen => self.var_len()?,
            }),
        })
    }
}

/// Les deux préfixes qui changent la forme de l'argument.
#[derive(Clone, Copy)]
enum Prefix {
    Random,
    Variable,
}

/// Lit la commande qui commence à `at` ; rend la commande et l'adresse de la suivante.
///
/// Les préfixes se lisent dans l'ordre du pilote : `0xA2` (condition), puis `0xA0` (tirage),
/// puis `0xA1` (variable), chacun une fois au plus ; si `0xA0` et `0xA1` se suivent, c'est
/// `0xA1` qui l'emporte.
pub fn read_command(data: &[u8], at: usize) -> Result<(Command, usize), AudioError> {
    let mut reader = Reader { data, at };
    let mut code = reader.u8()?;
    let conditional = code == 0xA2;
    if conditional {
        code = reader.u8()?;
    }
    let mut prefix = None;
    if code == 0xA0 {
        code = reader.u8()?;
        prefix = Some(Prefix::Random);
    }
    if code == 0xA1 {
        code = reader.u8()?;
        prefix = Some(Prefix::Variable);
    }
    let op = if code < 0x80 {
        // La vélocité est toujours un octet ; seule la durée suit le préfixe.
        let velocity = reader.u8()?;
        let length = reader.arg(prefix, Width::VarLen)?;
        Op::Note {
            key: code,
            velocity,
            length,
        }
    } else {
        match code & 0xF0 {
            0x80 => Op::Long {
                code,
                value: reader.arg(prefix, Width::VarLen)?,
            },
            // Les adresses ignorent les préfixes : toujours 24 bits.
            0x90 => match code {
                0x93 => Op::OpenTrack {
                    track: reader.u8()?,
                    offset: reader.u24()?,
                },
                0x94 => Op::Jump(reader.u24()?),
                0x95 => Op::Call(reader.u24()?),
                _ => Op::Nothing(code),
            },
            0xB0 => {
                let var = reader.u8()?;
                Op::Variable {
                    code,
                    var,
                    value: reader.arg(prefix, Width::Word)?,
                }
            }
            0xC0 | 0xD0 => Op::Byte {
                code,
                value: reader.arg(prefix, Width::Byte)?,
            },
            0xE0 => Op::Word {
                code,
                value: reader.arg(prefix, Width::Word)?,
            },
            _ => match code {
                0xFC => Op::LoopEnd,
                0xFD => Op::Return,
                0xFF => Op::End,
                _ => Op::Nothing(code),
            },
        }
    };
    Ok((Command { conditional, op }, reader.at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(bytes: &[u8]) -> (Command, usize) {
        read_command(bytes, 0).expect("commande complète")
    }

    #[test]
    fn a_note_reads_its_velocity_then_a_variable_length() {
        // Note 60, vélocité 100, durée 0x81 0x00 = 128.
        let (command, next) = one(&[60, 100, 0x81, 0x00]);
        assert_eq!(
            command.op,
            Op::Note {
                key: 60,
                velocity: 100,
                length: Arg::Value(128)
            }
        );
        assert!(!command.conditional);
        assert_eq!(next, 4);
    }

    #[test]
    fn prefixes_change_the_argument_and_add_a_condition() {
        // Condition, puis tirage : la durée de la note est tirée entre −2 et 5.
        let (command, next) = one(&[0xA2, 0xA0, 60, 100, 0xFE, 0xFF, 0x05, 0x00]);
        assert!(command.conditional);
        assert_eq!(
            command.op,
            Op::Note {
                key: 60,
                velocity: 100,
                length: Arg::Random { min: -2, max: 5 }
            }
        );
        assert_eq!(next, 8);
        // Variable : le volume (0xC1) prend la valeur de la variable 3.
        let (command, _) = one(&[0xA1, 0xC1, 3]);
        assert_eq!(
            command.op,
            Op::Byte {
                code: 0xC1,
                value: Arg::Variable(3)
            }
        );
    }

    #[test]
    fn addresses_are_24_bits_whatever_the_prefix() {
        let (command, next) = one(&[0xA0, 0x94, 0x34, 0x12, 0x00]);
        assert_eq!(command.op, Op::Jump(0x1234));
        assert_eq!(next, 5);
        let (command, _) = one(&[0x93, 2, 0x10, 0x00, 0x00]);
        assert_eq!(
            command.op,
            Op::OpenTrack {
                track: 2,
                offset: 0x10
            }
        );
    }

    #[test]
    fn each_family_reads_its_own_width() {
        assert_eq!(
            one(&[0xE1, 0x78, 0x00]).0.op,
            Op::Word {
                code: 0xE1,
                value: Arg::Value(120)
            }
        );
        assert_eq!(
            one(&[0xB1, 4, 0xFF, 0xFF]).0.op,
            Op::Variable {
                code: 0xB1,
                var: 4,
                value: Arg::Value(0xFFFF)
            }
        );
        assert_eq!(
            one(&[0x80, 0x30]).0.op,
            Op::Long {
                code: 0x80,
                value: Arg::Value(0x30)
            }
        );
        // 0xFE ne lit rien dans le pas d'une piste (seul le départ d'une séquence lit son masque).
        assert_eq!(
            one(&[0xFE, 0x03, 0x00]),
            (
                Command {
                    conditional: false,
                    op: Op::Nothing(0xFE)
                },
                1
            )
        );
    }

    #[test]
    fn a_cut_command_is_an_error() {
        assert_eq!(
            read_command(&[0x94, 0x00], 0),
            Err(AudioError::OutOfData(2))
        );
    }
}
