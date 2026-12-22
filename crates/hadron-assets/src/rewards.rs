//! Le barème des récompenses d'une victoire (EXP-041, pas C3c) : les tables de
//! `perform/common/cmn001.bin` pour une classe de combat, et la table des combinaisons de rangs
//! rangée dans le programme ARM9 (`data_020B92D0`), lue dans la ROM au lancement (ADR-0008).

use hadron_formats::{COMMON_SIZE, Common};
use hadron_rom::Rom;
use hadron_sim::rewards::Tables;

use crate::AssetError;
use crate::tuning::{COMMON_FILE, read_sheet};

/// La table des combinaisons de rangs dans le programme ARM9 : 35 entrées de `0x18` octets
/// (nombre de rangs S, A, B, C, D parmi les trois, puis le rang global ; 6 mots de 32 bits)
/// `[CRA][code lu ; CONFIRMÉ EXP-041, relevé 9]` (`0x0202CCCC`).
const GLOBAL_TABLE: u32 = 0x020B_92D0;
const GLOBAL_ENTRIES: usize = 35;

/// Le barème de la classe `class` (1 à 15) : celle de l'adversaire, `[[G + 0xDD0] + 0xA8]`
/// ([`crate::commander_reward_class`] ; 1 pour `cmd001` et `cmd002`, 4 pour `cmd119` : 2 000
/// centimes et 26 d'expérience pour un « PERFECT », comme le jeu, EXP-071).
pub fn load_reward_tables(rom: &Rom, class: usize) -> Result<Tables, AssetError> {
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    let r = &common.results;
    let k = class.clamp(1, 15) - 1;
    let start = (GLOBAL_TABLE - rom.header().arm9.ram_address) as usize;
    let code = rom.arm9_data();
    let word = |at: usize| -> Result<i32, AssetError> {
        code.get(at..at + 4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| {
                AssetError::MissingFile("table des rangs globaux (programme ARM9)".to_owned())
            })
    };
    let mut global = Vec::with_capacity(GLOBAL_ENTRIES);
    for e in 0..GLOBAL_ENTRIES {
        let at = start + 0x18 * e;
        let mut counts = [0; 5];
        for (i, c) in counts.iter_mut().enumerate() {
            *c = word(at + 4 * i)?;
        }
        global.push((counts, word(at + 0x14)?));
    }
    Ok(Tables {
        hp: r.hp[k],
        time: r.time[k],
        combo: r.combo[k],
        exp: r.exp[k],
        base: r.gains[k][0],
        perfect_cash: r.gains[k][1],
        perfect_exp: r.gains[k][2],
        hp_cash: r.hp_cash,
        time_cash: r.time_cash,
        combo_cash: r.combo_cash,
        parts_cash: r.parts_cash,
        parts_exp: r.parts_exp,
        global,
        gauge: r.global_values,
    })
}
