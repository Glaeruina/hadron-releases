//! L'arcade (12.5, EXP-073) : ses fiches dans la ROM et ce qu'un parcours écrit dans la partie.
//!
//! Description et preuves : `docs/re/systems/arcade.md` ; les règles : `hadron_sim::arcade`.

use hadron_formats::{ARCADE_COURSE_SIZE, ArcadeCourse};
use hadron_rom::Rom;
use hadron_sim::arcade::{BEST_SCORE_MAX, Session, Trophy};

use crate::AssetError;
use crate::saved::{ARCADE_FLAGS, catalog_attr, catalog_line};

/// Les records des dix parcours (`ArcadeBestScoreSet`, partie + `0x2EF0 + 4 n`).
pub const ARCADE_BEST_SCORES: usize = 0x2EF0;
/// Les drapeaux des dix parcours (les trophées acquis, partie + `0x2F18 + n`).
pub const ARCADE_COURSE_FLAGS: usize = 0x2F18;
/// La place de l'argent dans la partie (centimes).
const MONEY: usize = 0x18;

/// La fiche du parcours n° `course` (depuis 0 : `perform/arcade/acd001.bin` pour 0).
pub fn load_arcade_course(rom: &Rom, course: usize) -> Result<ArcadeCourse, AssetError> {
    crate::tuning::read_sheet(
        rom,
        &format!("perform/arcade/acd{:03}.bin", course + 1),
        ARCADE_COURSE_SIZE,
    )
}

/// Le nombre de pièces « illégales » d'un Robo (corps, pistolet, bombe, pod, jambes) : celles
/// dont l'attribut du catalogue porte un des bits `0x18` (`PartInfo + 0x28`) [CRA][code lu].
pub fn illegal_part_count(rom: &Rom, loadout: &[String; 5]) -> usize {
    // Les genres du catalogue dans l'ordre du Robo (`ArcadeEndPanelComputeScore`).
    [5u32, 8, 9, 10, 11]
        .iter()
        .zip(loadout)
        .filter(|(genre, name)| {
            catalog_line(rom, **genre, name)
                .is_some_and(|k| catalog_attr(rom, **genre, k) & 0x18 != 0)
        })
        .count()
}

fn read_u32(block: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
}

/// Les drapeaux des dix parcours lus dans la partie.
pub fn arcade_course_flags(block: &[u8]) -> [u8; 10] {
    std::array::from_fn(|n| block[ARCADE_COURSE_FLAGS + n])
}

/// Le mot de drapeaux de l'arcade lu dans la partie.
pub fn arcade_flags(block: &[u8]) -> u16 {
    u16::from_le_bytes([block[ARCADE_FLAGS], block[ARCADE_FLAGS + 1]])
}

/// Ce qu'un parcours fini (cinq victoires) écrit dans la partie [CRA][code lu ; CONFIRMÉ
/// EXP-073 : arcade_win] : le record du parcours (le plus grand du record et du `total`, borné),
/// les drapeaux du parcours (les trophées remis), l'argent des trophées (chacun compté deux
/// fois : [`Trophy::money`]), puis les drapeaux de l'arcade (`hadron_sim::arcade::arcade_flags`).
pub fn store_arcade_course(block: &mut [u8], s: &Session, total: i32, trophies: &[Trophy]) {
    let at = ARCADE_BEST_SCORES + 4 * s.course;
    let best = (read_u32(block, at) as i32).max(total).min(BEST_SCORE_MAX);
    block[at..at + 4].copy_from_slice(&best.to_le_bytes());
    for t in trophies {
        block[ARCADE_COURSE_FLAGS + s.course] |= 1 << t.bit;
    }
    let money =
        read_u32(block, MONEY).wrapping_add(trophies.iter().map(Trophy::money).sum::<i32>() as u32);
    block[MONEY..MONEY + 4].copy_from_slice(&money.to_le_bytes());
    let flags =
        hadron_sim::arcade::arcade_flags(arcade_flags(block), s, true, &arcade_course_flags(block));
    block[ARCADE_FLAGS..ARCADE_FLAGS + 2].copy_from_slice(&flags.to_le_bytes());
}
