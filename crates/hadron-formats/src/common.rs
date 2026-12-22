//! Fiche `perform/common/cmn001.bin` : réglages communs à tous les Robos (1 792 octets).
//!
//! Le combat y lit les facteurs des multiplicateurs (attaque, défense), le seuil de la
//! jauge supposée de Fusion pure, et la saleté (paliers et effets).
//! Description et preuves : `docs/re/formats/perform.md` et `docs/re/systems/damage.md`
//! (EXP-007).

use binrw::binrw;
use serde::Serialize;

/// Taille de la fiche common, en octets [CRA][CONFIRMÉ EXP-003] (un seul fichier).
pub const COMMON_SIZE: usize = 1792;

/// La fiche common.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Common {
    /// 0x000 : pas d'invulnérabilité après un DOWN (60) : posé dans `S + 9` à la fin du DOWN et
    /// à chaque pas du relevé [CRA] code lu (EXP-022, `ldrsh [r7]`, `0x020F7FE0`) ; 60 relevé
    /// [CRA][CONFIRMÉ EXP-022].
    pub guard_time: i16,
    /// 0x002 : délai de la visée de la bombe (3 pas) : `S + 0x24` et `bombe + 0x12` au départ
    /// de la visée [CRA] code lu (`ldrsh [r7 + 2]`, `0x020F6260`, `0x020EA934`) ; 3 relevé
    /// [CRA][CONFIRMÉ EXP-028] (relevé 7).
    pub bomb_aim_delay: i16,
    /// 0x004 : durée du geste du pod (3 pas) : `S + 0x24` et `S + 0x22` à l'entrée du
    /// sous-état 4 [CRA] code lu (`ldrsh [r7 + 4]`, `0x020F6314`, `0x020F60AC`) ; 3 relevé
    /// [CRA][CONFIRMÉ EXP-030] (films du côté Robo).
    pub pod_gesture: i16,
    /// 0x006 à 0x007 : pas encore décodé (1000 en u16).
    #[serde(skip)]
    unknown_006: [u8; 2],
    /// 0x008 : facteurs des multiplicateurs de chaque Robo.
    pub factors: Factors,
    /// 0x030 à 0x031 : pas encore décodé (256 en u16).
    #[serde(skip)]
    unknown_030: [u8; 0x02],
    /// 0x032 : durée de la pause qui suit la salve d'une bombe de type 2 (`BM_HADRON`, 38
    /// pas) : `S + 0x24` et `S + 0x22` à l'entrée du sous-état 3 [CRA] code lu
    /// (`0x020F67BC`–`0x020F67D8`) ; 38 relevé [CRA][CONFIRMÉ EXP-037] (`bomb037`).
    pub hadron_bomb_pause: i16,
    /// 0x034 : durée du geste du pod de type 2 (`PO_HADRON`, 15 pas), au lieu de `0x004`
    /// [CRA] code lu (`0x020F6308`–`0x020F6348`, `0x020F60A0`–`0x020F60E0`) ; 15 relevé
    /// [CRA][CONFIRMÉ EXP-037] (`pod041`).
    pub hadron_pod_gesture: i16,
    /// 0x036 : force de la projection du coup de lave (fx32 lu sur 16 bits signés : 24 576
    /// = 6,0), recopiée en `+0x28` de la boîte aux lettres ; 0x038 : recopié en `+0x2E` (0) ;
    /// 0x03A : dégâts bruts du coup de lave (100), ajoutés en `+0x18`. Le coup est déposé par
    /// le Robo dans sa propre boîte quand il touche un objet `msh_dmg` (`0x020F9870`)
    /// [CRA][CONFIRMÉ EXP-036] (relevé 16 : boîte et fiche lues au dépôt, `stage009`).
    pub lava: LavaHit,
    /// 0x03C : durée du DOWN d'un coup de genre 6 (30 pas), à la place de celle du corps
    /// [CRA] code lu (EXP-022, `ldrsh [r7 + 0x3C]`, `0x020F8680`) ; genre 6 jamais vu.
    pub long_down_time: i16,
    /// 0x03E à 0x03F : pas encore décodé.
    #[serde(skip)]
    unknown_03e: [u8; 2],
    /// 0x040 : base de la gravité (430) : gravité par pas = `(((base × 716) >> 8) ×
    /// coefficient des jambes) >> 8` [CRA][CONFIRMÉ EXP-017] (relevé 19 : `UpdateRobo` reçoit
    /// l'adresse de cette fiche en 1ᵉʳ argument sur la pile).
    pub gravity_base: i32,
    /// 0x044 : hauteur de chute de référence, fx32 (16,0), pour l'intensité d'une chute
    /// [CRA][CONFIRMÉ EXP-017].
    pub reference_fall: i32,
    /// 0x048 : vitesse de descente (fx32, par pas) d'un Robo qui tire en l'air, une fois le
    /// pistolet parti (0,75) [CRA][CONFIRMÉ EXP-019] (relevé 6 : lue par `UpdateRobo` en
    /// `0x020F65A4`, adresse de cette fiche en `r7`). Même valeur que la descente lente de la
    /// bombe en l'air notée par EXP-013.
    pub shot_descent: i32,
    /// 0x04C : fx32 : l'IA tient le curseur de sa bombe pour le mener vers son point visé tant
    /// qu'il en est plus loin que cela (`AiSteerPadToward`, appelée par `AiDecideBombThrow`
    /// avec `Fight.common + 0x4C`) [CRA] code lu.
    pub ai_bomb_reach: i32,
    /// 0x050 à 0x07F : pas encore décodé.
    #[serde(skip)]
    unknown_050: [u8; 0x30],
    /// 0x080 : seuil de la jauge `S + 0x2C8` (450) [CRA] lu dans le code ; Fusion pure
    /// [CONFIRMÉ EXP-032].
    pub fusion_threshold: u32,
    /// 0x084 : nom de l'attaque chargée en l'air (`ATK_UG05B`), en tête de sa fiche ; le jeu
    /// range `cmn001 + 0x84` dans `[objet + 0x730]` à la place de `body + 0x250` quand X est
    /// appuyé en l'air par un corps à `body + 0x1FA` = 2 (`UG_05`) [CRA] code lu
    /// (`0x020F63BC`–`0x020F63D8`).
    #[serde(serialize_with = "crate::as_text")]
    pub air_charge_name: [u8; 0x20],
    /// 0x0A4 : les réglages de cette attaque en l'air, même forme que `body + 0x270`
    /// [CRA][CONFIRMÉ EXP-037] (film `body_UG_05` : phases de 14, 5 et 12 pas, vitesses 0 ;
    /// 8,0 ; 2,3, angle −30°, animation 37). Ses dégâts (`+0x0A8`, 90) ne sont pas lus : le coup
    /// prend ceux de la fiche du corps (`objet + 0x7A2`, `0x020F79D0`).
    pub air_charge: crate::ChargeBlock,
    /// 0x0D8 à 0x63F : les tables du panneau des résultats (rangs, argent, expérience), une
    /// ligne par classe de combat (1 à 15) `[CRA][code lu, EXP-041 pas C3a]` (`0x020253C8`).
    pub results: ResultTables,
    /// 0x640 à 0x66B : pas encore décodé.
    #[serde(skip)]
    unknown_640: [u8; 0x2C],
    /// 0x66C : paliers de saleté : à partir de `dirt_thresholds[i]`, le niveau vaut `i + 2`
    /// (3 600, 7 500, 15 000, 33 000, 34 000, 40 000) [CRA][CONFIRMÉ EXP-007].
    pub dirt_thresholds: [u32; 6],
    /// 0x684 à 0x687 : pas encore décodé.
    #[serde(skip)]
    unknown_684: [u8; 4],
    /// 0x688 : la saleté que l'animation du Robo dans son dé ajoute au premier compteur du
    /// corps (genre 6 de `SoilRobo`, `UpdateRoboInCube`, `0x020F3F38`) [CRA][code lu].
    pub die_soil: u32,
    /// 0x68C : le pas de la saleté transmise quand deux Robos se touchent (`DirtContactSpread`,
    /// `0x020494EC`) : 50 [CRA][code lu ; CONFIRMÉ EXP-073 : sonde soil_probe.lua].
    pub contact_step: u32,
    /// 0x690 : multiplicateurs selon le niveau de saleté de chaque pièce.
    pub dirt_effects: DirtEffects,
    /// 0x6F2 à 0x6F3 : pas encore décodé.
    #[serde(skip)]
    unknown_6f2: [u8; 2],
    /// 0x6F4, 0x6F8, 0x6FC : le prix du nettoyage (`PartDirtPrice`) : facteur par niveau de
    /// saleté au-dessus de 1, minimum, maximum [CRA][code lu ; EXP-073].
    pub clean_price: [i32; 3],
}

/// Les tables du panneau des résultats (`cmn001 + 0x0D8`, `0x568` octets) `[CRA][code lu,
/// EXP-041 pas C3a]` (`0x020253C8` et ses aides `0x0202CB40` à `0x0202CE88`). Rangs : 0 = S …
/// 4 = D ; classe : 1 à 15 (ligne `classe − 1`).
///
/// Image : le barème d'un concours. Une ligne de seuils par épreuve (PV, temps, combo), puis
/// ce que rapporte chaque rang.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultTables {
    /// 0x0D8 : seuils du rang HP (PV restants / 10, rang = premier seuil atteint) : 90, 70,
    /// 50, 30 pour toutes les classes.
    pub hp: [[i32; 4]; 15],
    /// 0x1C8 : seuils du rang TIME (durée en secondes, rang = premier seuil non dépassé) : 50,
    /// 60, 70, 80.
    pub time: [[i32; 4]; 15],
    /// 0x2B8 : seuils du rang COMBO (meilleur combo, rang = premier seuil atteint) : 300, 250,
    /// 200, 150.
    pub combo: [[i32; 4]; 15],
    /// 0x3A8 : expérience selon le rang global (0 à 5) ; classe 1 : 14, 11, 11, 8, 5, 3.
    pub exp: [[i32; 6]; 15],
    /// 0x510 : le gain de jauge de Fusion pure selon le rang global (128, 90, 64, 51, 38, 26,
    /// en 256ᵉ de jauge ; `CommonRewardByRank`), quand le pourcentage de la fiche vaut −1
    /// [CRA][code lu ; CONFIRMÉ EXP-074 : hadron18, + 64 au rang 2].
    pub global_values: [i32; 6],
    /// 0x528 : par classe : argent de base (centimes), bonus d'argent « PERFECT », bonus
    /// d'expérience « PERFECT » ; classe 1 : 300, 200, 10.
    pub gains: [[i32; 3]; 15],
    /// 0x5DC : part de la base selon le rang HP (%) : 105, 91, 77, 63, 49.
    pub hp_cash: [i32; 5],
    /// 0x5F0 : part de la base selon le rang TIME (%) : 45, 39, 33, 27, 21.
    pub time_cash: [i32; 5],
    /// 0x604 : part de la base selon le rang COMBO (%) : 30, 25, 20, 10, 0.
    pub combo_cash: [i32; 5],
    /// 0x618 : facteur de l'argent selon un indice des pièces (`info + 0x34`, sens
    /// `[INCONNU]`) : 100, 100, 100, 84, 80.
    pub parts_cash: [i32; 5],
    /// 0x62C : facteur de l'expérience selon le même indice : 100, 100, 100, 80, 75.
    pub parts_exp: [i32; 5],
}

/// Les facteurs des multiplicateurs (`0x28` octets), en virgule fixe 8.8 (256 = 100 %).
///
/// Chaque ligne a 4 colonnes. Le jeu lit la colonne `mode + 1`, la colonne 0 n'est jamais lue :
/// colonne 1 = combat normal, 2 = Fusion pure [CONFIRMÉ EXP-032], 3 = tout à 100 %.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Factors {
    /// 0x008 : facteur de la défense (`body +0x186`) [CRA][CONFIRMÉ EXP-007]. La colonne 0
    /// (`0x8000`), jamais lue par les dégâts, sert de seuil du virage serré dans
    /// `UpdateRobo` (`u16 [arg + 8]`) [CRA][CONFIRMÉ EXP-017].
    pub defense: [u16; 4],
    /// 0x010, 0x018, 0x020 : facteurs des trois puissances de `body` (`+0x198`, `+0x19A`,
    /// `+0x19C`) ; `power[0]` = pistolet [CRA][CONFIRMÉ EXP-007], les deux autres bombe et pod
    /// [CRA][CONFIRMÉ EXP-028 et EXP-030] (bombes et pods rejoués identiques au jeu avec ces
    /// facteurs ; docs/re/systems/damage.md).
    pub power: [[u16; 4]; 3],
    /// 0x028 : facteur du champ `body +0x274` (rôle [INCONNU]).
    pub extra: [u16; 4],
}

/// Le coup de lave (`0x036` à `0x03B`), que le Robo dépose dans sa propre boîte aux lettres
/// quand il touche un objet `msh_dmg` [CRA][CONFIRMÉ EXP-036] (relevé 16).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LavaHit {
    /// 0x036 : force de la projection (24 576 = 6,0 par pas, vers le haut), boîte `+0x28`.
    pub launch: i16,
    /// 0x038 : recopié en `+0x2E` de la boîte (0) ; il pèse la gravité du DOWN.
    pub weight: i16,
    /// 0x03A : dégâts bruts (100), ajoutés en `+0x18`.
    pub damage: i16,
}

/// Multiplicateurs (8.8) selon le niveau de saleté, de 1 à 7 : l'élément `niveau − 1`.
///
/// Lus toutes les 2 images par le combat (`0x020F4328`) [CRA][CONFIRMÉ EXP-007].
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DirtEffects {
    /// 0x690 : corps, appliqué à la défense (plus grand = plus de dégâts subis). Le jeu ne lit
    /// que les 4 premiers éléments : au-delà du niveau 4, il prend le 4e. Il sert aussi au champ
    /// `body +0x274`, sous la forme `512 − valeur`.
    pub body: [i16; 7],
    /// 0x69E : pistolet [CRA][CONFIRMÉ EXP-007].
    pub gun: [i16; 7],
    /// 0x6AC : bombe.
    pub bomb: [i16; 7],
    /// 0x6BA : pod.
    pub pod: [i16; 7],
    /// 0x6C8, 0x6D6, 0x6E4 : jambes, trois effets (rôles [INCONNU]).
    pub legs: [[i16; 7]; 3],
}

impl Common {
    /// Le niveau de saleté (1 à 7) qui correspond à un compteur de saleté d'une pièce.
    ///
    /// Le niveau part de 1 et gagne 1 pour chaque palier atteint (`>=`).
    pub fn dirt_level(&self, counter: u16) -> u8 {
        let reached = self
            .dirt_thresholds
            .iter()
            .filter(|&&threshold| u32::from(counter) >= threshold)
            .count();
        // `reached` vaut au plus 6 : la conversion en u8 ne peut pas échouer.
        1 + reached as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    /// Une fausse fiche : des zéros, les paliers réels, et un octet inconnu à la fin.
    fn fake_common() -> Vec<u8> {
        let mut bytes = vec![0u8; COMMON_SIZE];
        for (i, t) in [3600u32, 7500, 15000, 33000, 34000, 40000]
            .iter()
            .enumerate()
        {
            bytes[0x66C + 4 * i..0x670 + 4 * i].copy_from_slice(&t.to_le_bytes());
        }
        bytes[0x012..0x014].copy_from_slice(&307u16.to_le_bytes()); // pistolet, colonne 1
        bytes[0x69E..0x6A0].copy_from_slice(&256i16.to_le_bytes()); // saleté pistolet, niveau 1
        bytes[0x0D8..0x0DC].copy_from_slice(&90i32.to_le_bytes()); // seuil HP S, classe 1
        bytes[0x3BC..0x3C0].copy_from_slice(&3i32.to_le_bytes()); // expérience, rang global 5
        bytes[0x62C..0x630].copy_from_slice(&100i32.to_le_bytes()); // facteur d'expérience
        bytes[0x6FF] = 0xAB;
        bytes
    }

    #[test]
    fn fields_land_on_known_offsets() {
        let common: Common = read_exact(&fake_common(), COMMON_SIZE).unwrap();
        assert_eq!(common.factors.power[0][1], 307);
        assert_eq!(common.dirt_thresholds[0], 3600);
        assert_eq!(common.dirt_effects.gun[0], 256);
        assert_eq!(common.results.hp[0][0], 90);
        assert_eq!(common.results.exp[0][5], 3);
        assert_eq!(common.results.parts_exp[0], 100);
    }

    /// Les relevés d'EXP-007 : 3 553 → 1, 3 600 → 2 (palier atteint), 15 000 → 4.
    #[test]
    fn dirt_level_follows_thresholds() {
        let common: Common = read_exact(&fake_common(), COMMON_SIZE).unwrap();
        assert_eq!(common.dirt_level(0), 1);
        assert_eq!(common.dirt_level(3553), 1);
        assert_eq!(common.dirt_level(3600), 2);
        assert_eq!(common.dirt_level(15000), 4);
        assert_eq!(common.dirt_level(u16::MAX), 7);
    }

    #[test]
    fn round_trip_keeps_every_byte() {
        let bytes = fake_common();
        let common: Common = read_exact(&bytes, COMMON_SIZE).unwrap();
        assert_eq!(write_to_vec(&common).unwrap(), bytes);
    }
}
