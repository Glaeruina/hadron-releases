//! La table recalculée par `hadron-fx` contre la **vraie** table du jeu, lue dans la ROM
//! (programme ARM9, adresse `0x020B1ECC`, EXP-010). Sans ROM, le test l'annonce et s'arrête.

use hadron_fx::{ATAN, ATAN_SIZE, SIN_COS, TABLE_SIZE};

use crate::files::rom;

/// Adresse de la table dans la mémoire de la console (ROM USA). `[CRA][CONFIRMÉ EXP-010]`
const TABLE_ADDRESS: u32 = 0x020B_1ECC;

#[test]
fn computed_table_equals_the_game_table() {
    let Some(rom) = rom() else {
        return;
    };
    // Le programme ARM9 est copié tel quel à `ram_address` : la table est à cette distance
    // du début du programme.
    let start = (TABLE_ADDRESS - rom.header().arm9.ram_address) as usize;
    let game = &rom.arm9_data()[start..start + TABLE_SIZE * 4];

    for (k, ours) in SIN_COS.iter().enumerate() {
        let at = |i: usize| i16::from_le_bytes([game[k * 4 + i], game[k * 4 + i + 1]]);
        assert_eq!(*ours, [at(0), at(2)], "case {k}");
    }
    eprintln!("les {TABLE_SIZE} paires (sin, cos) sont identiques à la table du jeu");
}

/// Adresse de la table d'arc tangente (lue dans `FX_Atan2`, EXP-017). `[CRA][CONFIRMÉ EXP-017]`
const ATAN_ADDRESS: u32 = 0x020B_5ECC;

#[test]
fn computed_atan_table_equals_the_game_table() {
    let Some(rom) = rom() else {
        return;
    };
    let start = (ATAN_ADDRESS - rom.header().arm9.ram_address) as usize;
    let game = &rom.arm9_data()[start..start + ATAN_SIZE * 2];
    for (k, ours) in ATAN.iter().enumerate() {
        assert_eq!(
            *ours,
            i16::from_le_bytes([game[k * 2], game[k * 2 + 1]]),
            "case {k}"
        );
    }
    eprintln!("les {ATAN_SIZE} cases d'arc tangente sont identiques à la table du jeu");
}
