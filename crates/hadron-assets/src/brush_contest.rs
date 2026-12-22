//! Le concours de nettoyage (`BrushBattle`, état de jeu `0x2E` de `GameFlowLoop`) : 12.5, partie B,
//! EXP-073. Description et preuves : `docs/re/systems/brush-contest.md`.
//!
//! Image : un concours de lavage de voitures. Le patron tire une voiture dans sa liste (jamais
//! deux fois la même de suite), la salit selon sa fiche, chronomètre le client ; la prime dépend
//! du temps.

use hadron_rom::Rom;

use crate::AssetError;

/// La place, dans le bloc de partie, du dernier Robo tiré (`0x020CEDD4`) `[CRA][code lu ;
/// CONFIRMÉ EXP-073 : 0, 8, 10 dans les photos des films enchaînés]`.
pub const BRUSH_LAST_PICK: usize = 0x38EC;

/// Une ligne d'une liste `perform/brush` (`+0xA0 + 0x28 × i`) `[CRA][lu dans la ROM]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrushLine {
    /// La fiche d'adversaire du Robo à nettoyer (`perform/commander/<nom>`).
    pub commander: String,
    /// Les deux seuils, en secondes.
    pub thresholds: [i32; 2],
    /// Les gains (en centimes) des rangs 3, 2, 1.
    pub gains: [i32; 3],
    /// Les niveaux de saleté du corps, du pistolet, de la bombe, du pod, des jambes (1 à 4).
    pub dirt: [i32; 5],
}

/// Une liste `perform/brush/<nom>` : ses lignes, jusqu'au premier nom vide (20 au plus).
pub fn load_brush_list(rom: &Rom, name: &str) -> Result<Vec<BrushLine>, AssetError> {
    let path = format!("perform/brush/{name}.bin");
    let b = crate::plain_file(rom, &path)?;
    if b.len() < 0xA0 + 20 * 0x28 {
        return Err(AssetError::MissingFile(path));
    }
    let word = |at: usize| i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let mut lines = Vec::new();
    for i in 0..20 {
        let raw = &b[8 * i..8 * i + 8];
        let end = raw.iter().position(|&c| c == 0).unwrap_or(8);
        if end == 0 {
            break;
        }
        let at = 0xA0 + 0x28 * i;
        lines.push(BrushLine {
            commander: String::from_utf8_lossy(&raw[..end]).into_owned(),
            thresholds: [word(at), word(at + 4)],
            gains: [word(at + 8), word(at + 0xC), word(at + 0x10)],
            dirt: std::array::from_fn(|k| word(at + 0x14 + 4 * k)),
        });
    }
    Ok(lines)
}

/// Le tirage du Robo (`GameFlowLoop`, état `0x2E`) : `RandNext(nombre)`, retiré tant qu'il vaut
/// le dernier tiré `last` `[CRA][code lu ; CONFIRMÉ EXP-073 : brush_film.lua, trois films]`.
pub fn brush_pick(count: usize, last: u8, rand: &mut hadron_sim::Rand) -> usize {
    loop {
        let k = usize::from(rand.draw(count as u32));
        if k != usize::from(last) {
            return k;
        }
    }
}

/// Le rang et le gain du concours (`GameFlowLoop`, état `0x2E`) `[CRA][code lu ; CONFIRMÉ
/// EXP-073 : 25 s rang 2, 54 s rang 1, l'abandon 0]` : pas tout propre → 0 et 0 ; sinon la durée
/// en secondes au plus au premier seuil → rang 3 ; au plus au second → rang 2 ; sinon rang 1.
pub fn brush_result(line: &BrushLine, all_clean: bool, seconds: i32) -> (i32, i32) {
    if !all_clean {
        (0, 0)
    } else if seconds <= line.thresholds[0] {
        (3, line.gains[0])
    } else if seconds <= line.thresholds[1] {
        (2, line.gains[1])
    } else {
        (1, line.gains[2])
    }
}

/// La durée du concours en secondes (`BrushScreenResult`) : les tics de la console
/// (33 513 982 / 64 par seconde) de l'ouverture de l'écran au tout propre,
/// `tics × 64 / 33 514 / 1 000`, divisions entières.
pub fn brush_seconds(ticks: u64) -> i32 {
    (ticks * 64 / 0x82EA / 1000) as i32
}

/// La durée du concours d'après les images jouées depuis l'ouverture de l'écran (le client) :
/// 560 190 cycles par image, soit 8 752,97 tics. Le jeu compte en plus le chargement de l'écran
/// par la console (≈ 33 images, 0,55 s), que le client n'imite pas `[CRA][CONFIRMÉ EXP-073 :
/// 25 s et 54 s pour le jeu, 24 s et 53 s ainsi ; mêmes rangs]`.
pub fn brush_seconds_from_frames(frames: u64) -> i32 {
    brush_seconds(frames * 560_190 / 64)
}

/// Les niveaux de saleté des cinq pièces du Robo à nettoyer, comme l'établi les lit
/// (`DirtSetLevelByPartName` sur les fiches du mode : le corps a ses 7 cases au même niveau, les
/// jambes leurs 2).
pub fn brush_levels(line: &BrushLine) -> hadron_sim::garage::polish::Levels {
    let l = |k: usize| line.dirt[k].clamp(0, 4) as u8;
    hadron_sim::garage::polish::Levels {
        body: [l(0); 7],
        gun: l(1),
        bomb: l(2),
        pod: l(3),
        legs: [l(4); 2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> BrushLine {
        BrushLine {
            commander: "cmd009".to_owned(),
            thresholds: [20, 40],
            gains: [1200, 500, 250],
            dirt: [2, 3, 4, 1, 2],
        }
    }

    #[test]
    fn the_rank_follows_the_two_thresholds() {
        assert_eq!(brush_result(&line(), false, 5), (0, 0));
        assert_eq!(brush_result(&line(), true, 20), (3, 1200));
        assert_eq!(brush_result(&line(), true, 25), (2, 500));
        assert_eq!(brush_result(&line(), true, 41), (1, 250));
    }

    #[test]
    fn the_pick_never_repeats_the_last_robo() {
        let mut rand = hadron_sim::Rand::from_seed(1);
        for _ in 0..200 {
            assert_ne!(brush_pick(20, 7, &mut rand), 7);
        }
    }

    #[test]
    fn the_duration_counts_console_ticks() {
        // 25,1 s du film rapide : 0x1FEE1133 − 0x1F258545 tics.
        assert_eq!(brush_seconds(0x1FEE_1133 - 0x1F25_8545), 25);
    }
}
