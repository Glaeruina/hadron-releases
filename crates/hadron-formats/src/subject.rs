//! Fiche `perform/subject/*.bin` : les règles d'un combat (148 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md` (fiche `subject`), EXP-073.
//!
//! Image : la feuille de règles que l'arbitre lit avant le combat. Elle peut imposer les PV de
//! départ, une limite de temps, interdire le KO, ou imposer les cinq pièces de notre Robo (le
//! rêve de l'ouverture). `MatchSetupFromRequest` la lit (`MatchSetup.rules`), et
//! `BattleRulesApplyPartLimits` ses pièces.

use binrw::binrw;
use serde::Serialize;

/// Taille d'une fiche subject, en octets [CRA][CONFIRMÉ EXP-003] (les 92 fichiers).
pub const SUBJECT_SIZE: usize = 148;

/// Une fiche subject.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Subject {
    /// 0x00 : 0 pose le drapeau `0x1000` du match ; 1 dans `sys_battle` et `sys_demo`, 0 dans
    /// `sys_dream` ; rôle [INCONNU].
    pub soulboost: i32,
    /// 0x04, 0x08 : nos PV de départ et ceux de l'adversaire, en 256ᵉ de 1 000 (256 : 1 000 ;
    /// 128 : 500) ; 0 : ceux de la fiche de combat [CRA][code lu ; CONFIRMÉ EXP-073].
    pub hp: [i32; 2],
    /// 0x0C : non nul, pas de KO (`MatchSetNoKo`) [CRA][code lu].
    pub no_ko: i32,
    /// 0x10 : non lu.
    #[serde(skip)]
    unknown_10: i32,
    /// 0x14 : la Fusion pure de notre Robo : −1 celle de la fiche de combat (`perform/rule`
    /// `+0x18`), 0 interdite, 1 permise (`BattleSoulboostAllowed`) [CRA][code lu, EXP-074].
    pub soulboost_force: i32,
    /// 0x18, 0x1C : le gain de jauge de Fusion pure d'une victoire, d'une défaite, en
    /// pourcentage (20 et 0 dans les missions) ; −2 : celui de la fiche de combat ; −1 : selon
    /// le rang (`ComputeCombatRewards` : `CombatRewards.rank_rate`, ajouté à la jauge de la
    /// partie par le panneau de fin) [CRA][code lu ; CONFIRMÉ EXP-073 : photos de la partie].
    pub rates: [i32; 2],
    /// 0x20 : la limite de temps en secondes ; −2 : celle de la fiche de combat
    /// [CRA][code lu ; CONFIRMÉ EXP-068, EXP-073].
    pub time_limit: i32,
    /// 0x24 : le combo demandé par une mission (0 : aucun ; 110 à 380 dans les `sub_combo*`) :
    /// un KO avec un plus gros combo plus petit devient une défaite (`ComputeCombatRewards`)
    /// [CRA][code lu ; CONFIRMÉ EXP-073 : mis_combo, mis_combo_failed].
    pub combo_goal: i32,
    /// 0x28 : non nul, le drapeau `0x8000` du match : notre Robo part avec 1 PV (`MatchStart`) ;
    /// la seule fiche `sub_perfect` [CRA][code lu].
    pub flag_8000: i32,
    /// 0x2C : non nul (1 partout), la saleté des cinq pièces équipées est mise de côté avant
    /// le combat et remise s'il est repris ou abandonné (`UpperLoopRecordLoadoutParts`)
    /// [CRA][code lu].
    pub restore_dirt: i32,
    /// 0x30 à 0x7F : corps, pistolet, bombe, pod, jambes imposés, 16 octets chacun ; un nom
    /// de drapeau (`LEGAL…`) filtre les pièces, un nom de pièce n'autorise qu'elle, vide :
    /// rien (`BattleRulesApplyPartLimits`) [CRA][code lu].
    #[serde(serialize_with = "crate::as_texts")]
    pub parts: [[u8; 16]; 5],
    /// 0x80 : un texte recopié dans le match s'il n'est pas vide [CRA][code lu].
    #[serde(serialize_with = "crate::as_text")]
    pub setup_text: [u8; 16],
    /// 0x90 : 1, les pièces nommées sont données (`OwnedPartsAddByName`) [CRA][code lu].
    pub give_parts: i32,
}

impl Subject {
    /// Les noms des cinq pièces imposées, sans les `00` (vides s'il n'y en a pas).
    pub fn part_names(&self) -> [String; 5] {
        self.parts.map(|p| crate::text(&p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    #[test]
    fn a_made_up_sheet_reads_its_fields() {
        // Une fiche inventée comme `sys_dream` : PV 128 des deux côtés, 30 s, un corps imposé.
        let mut bytes = vec![0u8; SUBJECT_SIZE];
        bytes[4..8].copy_from_slice(&128i32.to_le_bytes());
        bytes[8..12].copy_from_slice(&128i32.to_le_bytes());
        bytes[0x20..0x24].copy_from_slice(&30i32.to_le_bytes());
        bytes[0x30..0x35].copy_from_slice(b"SF_01");
        bytes[0x90..0x94].copy_from_slice(&1i32.to_le_bytes());
        let s: Subject = read_exact(&bytes, SUBJECT_SIZE).unwrap();
        assert_eq!((s.hp, s.time_limit, s.give_parts), ([128, 128], 30, 1));
        assert_eq!(s.part_names()[0], "SF_01");
        assert_eq!(s.part_names()[1], "");
        assert_eq!(write_to_vec(&s).unwrap(), bytes);
    }
}
