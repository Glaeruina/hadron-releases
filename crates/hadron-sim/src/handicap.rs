//! Les PV de départ des Robos, et le handicap du mode histoire (EXP-033).
//! Référence : `docs/experiments/EXP-033-handicap.md`.
//!
//! Image : avant le combat, le jeu remplit une fiche de match (`prep`). Pour chaque Robo, il y
//! écrit des PV de départ : 1 000, rabotés par deux facteurs. Après des défaites de suite
//! dans l'histoire, il propose de raboter ceux de l'adversaire de 25, 50 ou 75 % : l'un des
//! facteurs passe de 256 (100 %) à 192, 128 ou 64. Le combat crée ensuite chaque Robo avec les PV de la
//! fiche. Au coup d'envoi, un autre réglage (le bit `0x400000`, rôle inconnu) peut encore
//! écraser les PV d'un Robo.
//!
//! En vrai, trois étapes `[CRA]` (code lu ; valeurs relevées, EXP-033) :
//! 1. programme principal, `0x02027858..0x020278EC` : `prep + 0x34 + 4 × n°` ←
//!    `(((1000 × a) >> 8) × b) >> 8` (multiplications sur 32 bits, décalages signés), avec
//!    `a` = un facteur 8.8 lu ailleurs (256 dans nos relevés, rôle `[INCONNU]`) et `b` = le
//!    **handicap** (256, 192, 128, 64 pour aucun, 25, 50, 75 %) `[CONFIRMÉ EXP-033]`
//!    (relevé 2) ;
//! 2. ov2, `0x020E5EE4` (création des Robos d'un vrai combat) : PV (`S + 0x34`) ←
//!    `u16 (prep + 0x34 + 4 × n°)` ; l'arène de test passe ses PV max à la place ;
//! 3. ov2, `0x020E747C` (coup d'envoi) : si le bit `0x400000` de `prep + 0xC0` est levé et
//!    `prep + 0x30` > 0, PV du Robo `prep + 0x24` ← `prep + 0x30 × prep + 0x34 / 1000`
//!    `[CONFIRMÉ EXP-033]` (relevé 1, bit forcé) ; jamais levé par le jeu dans nos relevés.

use crate::hit::START_HP;

/// Facteur 8.8 « 100 % ».
pub const FULL: i32 = 256;

/// Le choix proposé par l'histoire après des défaites de suite : « Set your opponent's HP
/// handicap. » Selon le développeur : 25 % après trois défaites, 50 % après cinq, 75 % après
/// sept (le menu montre alors les quatre boutons) `[témoignage]` ; facteurs relevés pour les
/// quatre choix `[CRA][CONFIRMÉ EXP-033]` (relevé 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Handicap {
    /// « No handicap ». (Pas `None` : ce nom masquerait celui d'`Option` partout où l'on
    /// importerait les variantes.)
    #[default]
    Off,
    /// « HP down 25% ».
    Down25,
    /// « HP down 50% ».
    Down50,
    /// « HP down 75% ».
    Down75,
}

impl Handicap {
    /// Le facteur 8.8 `b` des PV de fiche de l'adversaire : 256, 192, 128, 64 (relevé 2).
    pub const fn factor(self) -> i32 {
        match self {
            Self::Off => FULL,
            Self::Down25 => 192,
            Self::Down50 => 128,
            Self::Down75 => 64,
        }
    }

    /// Les facteurs des deux Robos d'un combat de l'histoire : nous (Robo 0) jamais
    /// handicapés, l'adversaire (Robo 1) selon le choix.
    pub const fn story_factors(self) -> [HpFactors; 2] {
        [
            HpFactors::PLAIN,
            HpFactors {
                a: FULL,
                handicap: self.factor(),
            },
        ]
    }
}

/// Les deux facteurs des PV d'un Robo dans la fiche de match (étape 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpFactors {
    /// `a` : `[r5 + 4 + 4 × n°]` s'il est non nul, sinon `[r11 + 0x28 + 4 × n°]` (deux
    /// structures du programme principal) ; 256 dans tous nos relevés. Rôle `[INCONNU]`.
    pub a: i32,
    /// `b` : le handicap, `[r8 + 0x28 + 4 × n°]` ; [`Handicap::factor`] pour l'adversaire,
    /// [`FULL`] pour nous.
    pub handicap: i32,
}

impl HpFactors {
    /// Sans handicap ni autre rabot : 1 000 PV.
    pub const PLAIN: Self = Self {
        a: FULL,
        handicap: FULL,
    };
}

/// Étape 1 : les PV que le programme principal écrit dans la fiche de match pour un Robo.
///
/// `1000 × a`, décalé de 8 (division par 256 arrondie vers le bas : `asr`), puis `× b`,
/// décalé de 8 encore. Deux arrondis successifs, comme la saleté (EXP-007).
pub fn sheet_hp(f: HpFactors) -> i32 {
    let first = START_HP.wrapping_mul(f.a) >> 8;
    first.wrapping_mul(f.handicap) >> 8
}

/// Étape 2 : les PV avec lesquels le combat crée un Robo à partir de la fiche. Le jeu ne
/// passe que les 16 bits du bas, sans signe (`lsl 16` puis `lsr 16`, puis `ldrh`).
pub fn created_hp(sheet: i32) -> i32 {
    i32::from(sheet as u16)
}

/// Étape 3 : le réglage du bit `0x400000` de la fiche (rôle `[INCONNU]` ; ce n'est pas le
/// handicap de l'histoire, relevé 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpOverride {
    /// Le Robo visé (`prep + 0x24`) : 0 = le premier Robo du combat (nous), 1 = le second.
    pub robo: usize,
    /// `prep + 0x30` (s32). S'il vaut 0 ou moins, le jeu ne touche pas aux PV.
    pub value_30: i32,
    /// `prep + 0x34` (s32) : les PV de fiche du Robo 0 (étape 1).
    pub value_34: i32,
}

/// Les PV de départ des deux Robos d'un vrai combat : étapes 1, 2 et 3.
///
/// L'étape 3 fait `value_30 × value_34 / 1000` : produit sur 32 bits (`wrapping_mul`, le
/// `mul` de l'ARM), puis division signée arrondie vers zéro (`0x02093D10`), le `/` de Rust.
/// Un numéro de Robo autre que 0 ou 1 n'y change rien (le jeu écrirait hors de son tableau ;
/// jamais vu).
pub fn start_hp(factors: [HpFactors; 2], over: Option<HpOverride>) -> [i32; 2] {
    let mut hp = factors.map(|f| created_hp(sheet_hp(f)));
    if let Some(o) = over
        && o.value_30 > 0
        && let Some(slot) = hp.get_mut(o.robo)
    {
        *slot = o.value_30.wrapping_mul(o.value_34) / 1000;
    }
    hp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(robo: usize, value_30: i32, value_34: i32) -> Option<HpOverride> {
        Some(HpOverride {
            robo,
            value_30,
            value_34,
        })
    }

    #[test]
    fn without_handicap_both_start_full() {
        assert_eq!(start_hp([HpFactors::PLAIN; 2], None), [1000, 1000]);
    }

    /// Relevé 2 : les quatre choix ; l'adversaire seul est raboté.
    #[test]
    fn each_story_choice_matches_the_game() {
        let hp = |h: Handicap| start_hp(h.story_factors(), None);
        assert_eq!(hp(Handicap::Off), [1000, 1000]);
        assert_eq!(hp(Handicap::Down25), [1000, 750]);
        assert_eq!(hp(Handicap::Down50), [1000, 500]);
        assert_eq!(hp(Handicap::Down75), [1000, 250]);
    }

    /// Deux arrondis successifs : a = 255, 1000 × 255 >> 8 = 996, puis 996 × 192 >> 8 = 747.
    /// Le cas qui distingue de « un seul arrondi à la fin » : a = 1, b = 255 :
    /// 1000 >> 8 = 3, puis 3 × 255 >> 8 = 2 ; un seul arrondi donnerait 255 000 >> 16 = 3.
    #[test]
    fn the_sheet_rounds_twice() {
        let f = |a, handicap| sheet_hp(HpFactors { a, handicap });
        assert_eq!(f(255, Handicap::Down25.factor()), 747);
        assert_eq!(f(1, 255), 2);
    }

    /// Le combat ne garde que 16 bits sans signe : 70 000 → 4 464, −1 → 65 535.
    #[test]
    fn creation_keeps_sixteen_bits() {
        assert_eq!(created_hp(70_000), 4_464);
        assert_eq!(created_hp(-1), 65_535);
    }

    /// Relevé 1, scènes 2 et 3 : bit forcé, 700 × 900 / 1000 = 630 pour le Robo désigné.
    #[test]
    fn the_override_hits_the_chosen_robo_only() {
        let plain = [HpFactors::PLAIN; 2];
        assert_eq!(start_hp(plain, over(0, 700, 900)), [630, 1000]);
        assert_eq!(start_hp(plain, over(1, 700, 900)), [1000, 630]);
        assert_eq!(start_hp(plain, over(1, 0, 250)), [1000, 1000]);
    }

    /// Division entière vers zéro : 999 × 333 / 1000 = 332 ; −1 / 1000 = 0 (et non −1).
    #[test]
    fn the_override_division_rounds_toward_zero() {
        let plain = [HpFactors::PLAIN; 2];
        assert_eq!(start_hp(plain, over(1, 999, 333)), [1000, 332]);
        assert_eq!(start_hp(plain, over(0, 1, -1)), [0, 1000]);
    }
}
