//! La carte reprise au retour d'un combat ou d'un film (EXP-071, EXP-073), commune aux juges de
//! la logique (`hadron-assets`) et du dessin (`hadron-client`).

use hadron_assets::{restore_map_state, store_map_state};
use hadron_sim::Rand;
use hadron_sim::adventure::{Field, Pad};

/// La variable du résultat de `BattleStart` (EXP-070).
pub const RESULT_VAR: usize = 0x72;

/// Le générateur remonté de `n` tirages.
pub fn rand_back(mut state: u32, n: usize) -> u32 {
    // L'inverse du multiplicateur modulo 2^32 (Newton : chaque pas double les bits justes).
    let m: u32 = 0x5D58_8B65;
    let mut inv: u32 = m;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(m.wrapping_mul(inv)));
    }
    for _ in 0..n {
        state = state.wrapping_sub(0x0026_9EC3).wrapping_mul(inv);
    }
    state
}

/// La carte rangée puis reprise (`AdvDirectorStateStore`, `AdvDirectorInit`), le résultat dans
/// sa variable (0 : rien d'écrit), le premier dessin (`Field::come_back` avec `keys`) ; le
/// générateur repart de l'état relevé au premier tour (`rand`), remonté du nombre de tirages
/// du premier dessin (cherché : celui qui y ramène exactement) ; `white` : l'entrée depuis le
/// blanc ; `pad` : la manette relevée au premier tour (commune à toutes les scènes, lue pendant
/// que la carte dormait).
pub fn come_back_to(field: &Field, at: (u32, u16, bool, Pad), result: i32) -> Option<Field> {
    come_back_writing(field, at, (result != 0).then_some((RESULT_VAR, result)))
}

/// Comme [`come_back_to`], le résultat écrit dans la variable donnée, 0 compris (une mission :
/// `GameFlowLoop`, code 0x15, écrit toujours la variable de son `SubjectBattle`).
pub fn come_back_writing(
    field: &Field,
    back: (u32, u16, bool, Pad),
    result: Option<(usize, i32)>,
) -> Option<Field> {
    come_back_writing_all(field, back, result.as_slice())
}

/// Comme [`come_back_writing`], avec plusieurs variables posées au retour (le concours de
/// nettoyage : le rang et le gain).
pub fn come_back_writing_all(
    field: &Field,
    (rand, keys, white, pad): (u32, u16, bool, Pad),
    results: &[(usize, i32)],
) -> Option<Field> {
    let mut block = vec![0u8; 0x56B8];
    store_map_state(&mut block, field, 0xC);
    for n in 0..64 {
        let mut f = field.clone();
        assert!(restore_map_state(&block, &mut f), "carte reprise");
        for &(var, value) in results {
            f.scene.vars[var] = value;
        }
        f.rand = Rand::from_seed(rand_back(rand, n));
        f.saved_white = white;
        f.come_back(keys, 2);
        f.pad = pad.clone();
        if f.rand.state() == rand {
            return Some(f);
        }
    }
    None
}
