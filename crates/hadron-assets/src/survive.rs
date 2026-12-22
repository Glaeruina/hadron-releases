//! La survie (12.5, EXP-073) : ses tables dans la ROM et ce qu'une série écrit dans la partie.
//!
//! Description et preuves : `docs/re/systems/survie.md` ; les règles : `hadron_sim::survive`.

use hadron_rom::Rom;
use hadron_sim::survive::{FOES, Foe, Outcome, record};

use crate::AssetError;
use crate::saved::{arm9_text, arm9_word};

/// Les 20 chefs (`SurviveFoeName`, noms de 8 octets, deux par dizaine).
const BOSS_NAMES: u32 = 0x020B_EB18;
/// Les 123 adversaires ordinaires (noms de 8 octets).
const FOE_NAMES: u32 = 0x020B_EBB8;
/// Les gains par dizaine de victoires, puis à 100 et plus (`SeriesWinsMoneyReward`).
const REWARDS: u32 = 0x020B_EAEC;
/// La fiche des règles des combats de la série (`GameFlowLoop`, état `0x30`).
pub const SURVIVE_RULES: &str = "sys_survive";
/// La place de l'argent dans la partie (centimes) et son plafond (`SaveMoneyAdd`).
const MONEY: usize = 0x18;
const MONEY_MAX: i32 = 9_999_999;
/// Le record de victoires de la survie (`SaveGameWordB20MaxSet`).
pub const SURVIVE_RECORD: usize = 0xB20;

/// Les tables de la survie, lues dans le programme ARM9.
pub struct SurviveTables {
    /// Les fiches `perform/commander` des adversaires ordinaires, du plus facile au plus fort.
    pub foes: Vec<String>,
    /// Celles des chefs.
    pub bosses: Vec<String>,
    /// Les gains (centimes).
    pub rewards: [i32; 11],
    /// La durée d'un combat, en secondes (`perform/rule/survive` `+4` : la fiche du scénario de
    /// la série ; la fiche de règles `sys_survive` dit −2, « celle du scénario ») `[CRA][lu dans
    /// la ROM ; CONFIRMÉ EXP-073 : la demande du match, 120]`.
    pub time_limit: u32,
}

impl SurviveTables {
    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        let names = |base: u32, count: usize| -> Result<Vec<String>, AssetError> {
            (0..count)
                .map(|n| {
                    arm9_text(rom, base + 8 * n as u32)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| AssetError::MissingFile("ARM9 : table de la survie".into()))
                })
                .collect()
        };
        let mut rewards = [0; 11];
        for (n, r) in rewards.iter_mut().enumerate() {
            *r = arm9_word(rom, REWARDS + 4 * n as u32)
                .ok_or_else(|| AssetError::MissingFile("ARM9 : gains de la survie".into()))?
                as i32;
        }
        let rule = crate::plain_file(rom, "perform/rule/survive.bin")?;
        let time_limit = rule
            .get(4..8)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        Ok(Self {
            time_limit,
            foes: names(FOE_NAMES, FOES)?,
            bosses: names(BOSS_NAMES, 20)?,
            rewards,
        })
    }

    /// La fiche `perform/commander` d'un adversaire de la série.
    pub fn name(&self, foe: Foe) -> &str {
        match foe {
            Foe::Ordinary(n) => &self.foes[n],
            Foe::Boss(n) => &self.bosses[n],
        }
    }
}

/// Ce que la série finie écrit dans la partie `block` [CRA][code lu ; CONFIRMÉ EXP-073] :
/// le record de victoires et l'argent (`UpperLoopShutdownWriteResult`), puis les trois
/// variables du script (`GameFlowLoop` : le résultat, l'argent, les victoires).
pub fn store_survive_result(block: &mut [u8], out: &Outcome, vars: [usize; 3]) {
    let read = |block: &[u8], at: usize| {
        i32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
    };
    let best = record(read(block, SURVIVE_RECORD), out.wins);
    block[SURVIVE_RECORD..SURVIVE_RECORD + 4].copy_from_slice(&best.to_le_bytes());
    let money = (read(block, MONEY) + out.money).clamp(0, MONEY_MAX);
    block[MONEY..MONEY + 4].copy_from_slice(&money.to_le_bytes());
    for (var, value) in vars.into_iter().zip([out.result, out.money, out.wins]) {
        let at = crate::game_var_at(var);
        block[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}
