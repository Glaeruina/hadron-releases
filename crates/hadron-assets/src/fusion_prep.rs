//! La Fusion pure telle que la préparation du combat la donne aux deux Robos (M6-b, EXP-074) :
//! la jauge montrée, la Fusion permise (ou automatique) et la jauge de départ de chacun.
//!
//! Image : avant chaque combat, l'arbitre remplit trois cases par Robo d'après trois papiers :
//! la fiche de combat (`perform/rule`), la fiche de règles (`perform/subject`) et la variable
//! de partie `0x1B` (2 dès le jour 8 : la Fusion débloquée).
//!
//! Code lu : `BattleSeriesCopyScenarioParams` (`0x02015A14`), `BattleSoulboostAllowed`
//! (`0x02063EB4`), `MatchSetupFromRequest` (`0x020275F0`), `UpperLoopSeed` (`0x020165A8`)
//! `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, hadron_lv4, arcade_fusion]`.

use hadron_formats::{COMMANDER_SIZE, Commander};
use hadron_rom::Rom;

use crate::AssetError;
use crate::free_battle::BattleRules;
use crate::tuning::read_sheet;

/// La demande qui mène au combat (`UpperLoopInitFromRequest`) : elle choisit la fiche de
/// combat, le mode du match et la règle de la jauge montrée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Demande 1 : un combat de l'histoire (`BattleStart`), match en mode 1.
    Story,
    /// Demande 2 : le rêve du jour 1, mode 6.
    Dream,
    /// Demande 3 : l'essai de tir du Garage (*Test Fire*), mode 2 (la Fusion toujours
    /// interdite, la jauge montrée dès qu'elle est débloquée).
    Trial,
    /// Demande 4 : l'arcade, mode 3.
    Arcade,
    /// Demande 5 : une mission, mode 4.
    Mission,
    /// Demande 6 : la survie, mode 5 (la jauge toujours montrée).
    Survive,
    /// Demande `0xB` : le combat libre de la borne, mode 7 (la Fusion toujours interdite).
    Kiosk,
}

impl Request {
    /// Le mode du match (`UpperLoopSeed`).
    pub fn match_mode(self) -> u8 {
        match self {
            Request::Story => 1,
            Request::Dream => 6,
            Request::Trial => 2,
            Request::Arcade => 3,
            Request::Mission => 4,
            Request::Survive => 5,
            Request::Kiosk => 7,
        }
    }

    /// La fiche de combat (`perform/rule/<nom>.bin`) de la série.
    fn rule_sheet(self) -> &'static str {
        match self {
            Request::Story | Request::Dream | Request::Mission => "scenario",
            Request::Trial => "trial",
            Request::Arcade => "arcade",
            Request::Survive => "survive",
            Request::Kiosk => "free",
        }
    }
}

/// La Fusion pure des deux Robos au départ du combat (`[nous, l'adversaire]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FusionPrep {
    /// La jauge montrée (`Match + 0`, `BattleSoulGaugeShown`) : le premier réglage de l'écran
    /// du bas (`HudInit`).
    pub shown: bool,
    /// La Fusion permise par les règles (`BattleSoulboostAllowed`), avant le mode du match : les
    /// jauges de l'écran d'avant-combat et de la scène de fin (`SoulPanelCreate`) ; `false`, elles
    /// sont dessinées éteintes `[CRA][code lu ; CONFIRMÉ EXP-074 : mis_perfect]`.
    pub allowed: bool,
    /// 0 interdite, 1 permise, 2 permise et automatique (`Match.soulboost_allowed`).
    pub preparation: [i32; 2],
    /// La jauge de départ en 256ᵉ (`Match.soul_start_n`) : la nôtre, la jauge gardée ;
    /// l'adversaire, sa fiche `commander` + `0x0A0`.
    pub start: [i32; 2],
    /// Les gains de jauge de la fiche de combat (`+0x1C` victoire, `+0x20` défaite), tels que la
    /// copie les laisse (effacés quand la jauge est cachée ou la Fusion non permise par la
    /// fiche) : le pourcentage retenu quand les règles disent −2.
    pub entry_rates: [i32; 2],
    /// La saleté active de chaque Robo (`MatchSetRoboContact` : la fiche de combat `+0xC` et
    /// `+0x10`, posés dans `RoboBody + 0x28`) : `SoilRobo` ne salit que si elle l'est. 1 et 1
    /// dans `scenario` (l'histoire, les missions) ; 0 et 0 dans `arcade`, `survive`, `free`,
    /// `demo` et `trial` `[CRA][code lu ; CONFIRMÉ EXP-074 : arcade_fusion, les multiplicateurs
    /// propres après la Fusion]`.
    pub dirt_active: [bool; 2],
}

impl FusionPrep {
    /// Le pourcentage du gain de jauge d'une victoire (`won`) ou d'une défaite
    /// (`ComputeCombatRewards`) : celui des règles, sinon (−2) celui de la fiche de combat.
    pub fn rate(&self, rules: &BattleRules, won: bool) -> i32 {
        let i = usize::from(!won);
        match rules.gauge_rates[i] {
            -2 => self.entry_rates[i],
            rate => rate,
        }
    }

    /// Le gain de jauge (en 256ᵉ) que le panneau de fin d'une victoire ajoute à la jauge gardée
    /// (`ModeRatingAdd(rank_rate)`) : le pourcentage retenu, ou (−1) la table du rang global
    /// selon le barème de la classe de l'adversaire `commander` et le combat `fight`.
    pub fn gain(
        &self,
        rom: &Rom,
        rules: &BattleRules,
        commander: &str,
        fight: &hadron_sim::rewards::Fight,
    ) -> Result<i32, AssetError> {
        let rate = self.rate(rules, true);
        let tables = if rate == -1 {
            crate::load_reward_tables(rom, crate::commander_reward_class(rom, commander)?)?
        } else {
            crate::load_reward_tables(rom, 1)?
        };
        Ok(hadron_sim::rewards::gauge_gain(&tables, rate, fight))
    }

    /// Pose la préparation sur les deux Robos de `training` : leur jauge (`Soul::new`) et leur
    /// saleté active.
    pub fn apply(&self, training: &mut hadron_sim::training::Training) {
        let foe = training.foe.as_mut().and_then(|f| f.fusion.as_mut());
        for (i, fusion) in [training.fusion.as_mut(), foe].into_iter().enumerate() {
            if let Some(f) = fusion {
                f.soul =
                    hadron_sim::soul::Soul::new(f.soul.max, self.preparation[i], self.start[i]);
                f.soiling = self.dirt_active[i];
                f.shown = Some(self.shown);
            }
        }
    }
}

/// La préparation de la Fusion pure du combat de la demande `request` contre `commander`,
/// selon les règles `rules`, la variable de partie `0x1B` (`unlocked` : elle vaut 2) et la
/// jauge gardée `kept` (0 à 256).
pub fn fusion_prep(
    rom: &Rom,
    request: Request,
    rules: &BattleRules,
    commander: &str,
    unlocked: bool,
    kept: i32,
) -> Result<FusionPrep, AssetError> {
    let entry = crate::plain_file(rom, &format!("perform/rule/{}.bin", request.rule_sheet()))?;
    let word = |at: usize| {
        entry
            .get(at..at + 4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| {
                AssetError::MissingFile(format!("perform/rule/{}.bin", request.rule_sheet()))
            })
    };
    let sheet: Commander = read_sheet(
        rom,
        &format!("perform/commander/{commander}.bin"),
        COMMANDER_SIZE,
    )?;
    Ok(FusionPrep {
        dirt_active: [word(0xC)? != 0, word(0x10)? != 0],
        ..prepare(
            request,
            rules.soulboost_force,
            [word(0x18)?, word(0x1C)?, word(0x20)?],
            (sheet.soul_start, sheet.soul_mode1),
            unlocked,
            kept,
        )
    })
}

/// Le calcul de [`fusion_prep`], sans la ROM : `force` (`subject + 0x14`), `entry` (la fiche de
/// combat : `+0x18` permise, `+0x1C` et `+0x20` les gains), `foe` (la fiche `commander` :
/// `0x0A0` la jauge de départ, `0x0A4` et `0x0A6` l'automatique en mode 1).
fn prepare(
    request: Request,
    force: i32,
    entry: [i32; 3],
    foe: (i32, [i16; 2]),
    unlocked: bool,
    kept: i32,
) -> FusionPrep {
    // `BattleSeriesCopyScenarioParams` : la jauge montrée, puis les gains effacés.
    let shown = request == Request::Survive || unlocked;
    let entry_rates = if shown && entry[0] != 0 {
        [entry[1], entry[2]]
    } else {
        [0, 0]
    };
    // `BattleSoulboostAllowed`, puis `MatchSetupFromRequest`.
    let allowed = match force {
        -1 => entry[0] != 0,
        f => f == 1,
    };
    let mode = request.match_mode();
    let both = i32::from(allowed && shown && mode != 2 && mode != 7);
    let mut preparation = [both; 2];
    if mode == 1 {
        preparation[1] = if foe.1[0] != 0 { 2 } else { 1 };
        if foe.1[1] != 0 {
            preparation[0] = 2;
        }
    }
    FusionPrep {
        shown,
        allowed,
        preparation,
        start: [kept.clamp(0, 256), foe.0],
        entry_rates,
        dirt_active: [true; 2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENARIO: [i32; 3] = [1, -1, 0];
    const PLAIN: (i32, [i16; 2]) = (256, [0, 0]);

    /// L'histoire : la Fusion cachée et interdite pour nous avant le jour 8, l'adversaire
    /// toujours permis ; après, permise et montrée, le gain d'une victoire selon le rang.
    #[test]
    fn the_story_unlocks_on_day_eight() {
        let before = prepare(Request::Story, -1, SCENARIO, PLAIN, false, 0);
        assert_eq!(
            (before.shown, before.preparation, before.entry_rates),
            (false, [0, 1], [0, 0])
        );
        let after = prepare(Request::Story, -1, SCENARIO, PLAIN, true, 128);
        assert_eq!(
            (
                after.shown,
                after.preparation,
                after.start,
                after.entry_rates
            ),
            (true, [1, 1], [128, 256], [-1, 0])
        );
    }

    /// Les deux combats de boss du jour 18 : `cmd099` (l'adversaire automatique), `cmd118` (les
    /// deux).
    #[test]
    fn the_bosses_fuse_on_their_own() {
        let p = |a4, a6| prepare(Request::Story, -1, SCENARIO, (256, [a4, a6]), true, 256);
        assert_eq!(p(1, 0).preparation, [1, 2]);
        assert_eq!(p(1, 1).preparation, [2, 2]);
    }

    /// Missions, borne : interdite aux deux Robos ; survie : toujours montrée et permise.
    #[test]
    fn the_other_modes() {
        let mission = prepare(Request::Mission, 0, SCENARIO, PLAIN, true, 0);
        assert_eq!((mission.shown, mission.preparation), (true, [0, 0]));
        let kiosk = prepare(Request::Kiosk, 0, [1, 0, 0], PLAIN, true, 0);
        assert_eq!(kiosk.preparation, [0, 0]);
        let survive = prepare(Request::Survive, -1, [1, 20, 20], (0, [0, 0]), false, 256);
        assert_eq!(
            (survive.shown, survive.preparation, survive.start),
            (true, [1, 1], [256, 0])
        );
        let trial = prepare(Request::Trial, -1, [0, 0, 0], PLAIN, true, 128);
        assert_eq!(
            (trial.shown, trial.preparation, trial.start[0]),
            (true, [0, 0], 128)
        );
        let arcade = prepare(Request::Arcade, -1, [1, 20, 20], PLAIN, false, 256);
        assert_eq!((arcade.shown, arcade.preparation), (false, [0, 0]));
    }
}
