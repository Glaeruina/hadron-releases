//! Fiche `perform/arcade/acdNNN.bin` : un parcours de l'arcade (88 octets).
//!
//! Description et preuves : `docs/re/systems/arcade.md`, EXP-073 (12.5, l'arcade).
//!
//! Image : la carte d'un parcours de borne d'arcade : les cinq adversaires à battre de suite,
//! la durée de chaque combat, les seuils des trois trophées et ce que chacun rapporte.

use binrw::binrw;
use serde::Serialize;

/// Taille d'une fiche de parcours, en octets [CRA][lu dans la ROM : les 10 fichiers].
pub const ARCADE_COURSE_SIZE: usize = 88;

/// Une fiche de parcours de l'arcade.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArcadeCourse {
    /// 0x00 à 0x0C : des seuils en points, lus par `ArcadeCourseSheetValue` au n° du bit d'un
    /// masque : 1 l'or, 2 l'argent, 3 le bronze ; le n° 0 (999 000 partout) n'est jamais lu
    /// par le classement [CRA][code lu ; CONFIRMÉ EXP-073 : arcade_win].
    pub thresholds: [i32; 4],
    /// 0x10 à 0x1C : les gains en centimes, aux mêmes n° (le n° 0 : 20 000 à 45 000, jamais
    /// lu) [CRA][code lu ; CONFIRMÉ EXP-073 : arcade_win].
    pub awards: [i32; 4],
    /// 0x20 : la durée de chaque combat, en secondes (120 partout) [CRA][code lu].
    pub time_limit: i32,
    /// 0x24 : les cinq adversaires, dans l'ordre (fiches `perform/commander`, 7 octets
    /// chacun : `cmdNNN` et son `00`) [CRA][lu dans les 10 fichiers ; CONFIRMÉ EXP-073 :
    /// arcade_win].
    #[serde(serialize_with = "crate::as_texts")]
    pub commanders: [[u8; 7]; 5],
    /// 0x47 : 17 octets à zéro dans les dix fiches.
    #[serde(skip)]
    pub padding: [u8; 17],
}

impl ArcadeCourse {
    /// Les noms des cinq adversaires, sans les `00`.
    pub fn commander_names(&self) -> [String; 5] {
        self.commanders.map(|c| crate::text(&c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    #[test]
    fn a_made_up_course_reads_its_fields() {
        // Une fiche inventée : seuils 9, 3, 2, 1 ; gains 0, 30, 20, 10 ; 60 s ; cinq noms.
        let mut bytes = vec![0u8; ARCADE_COURSE_SIZE];
        for (k, v) in [9i32, 3, 2, 1, 0, 30, 20, 10, 60].into_iter().enumerate() {
            bytes[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes());
        }
        for n in 0..5 {
            bytes[0x24 + 7 * n..0x24 + 7 * n + 6].copy_from_slice(format!("cmd00{n}").as_bytes());
        }
        let c: ArcadeCourse = read_exact(&bytes, ARCADE_COURSE_SIZE).unwrap();
        assert_eq!(
            (c.thresholds, c.awards, c.time_limit),
            ([9, 3, 2, 1], [0, 30, 20, 10], 60)
        );
        assert_eq!(c.commander_names()[4], "cmd004");
        assert_eq!(write_to_vec(&c).unwrap(), bytes);
    }
}
