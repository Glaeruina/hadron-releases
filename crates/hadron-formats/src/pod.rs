//! Fiche `perform/pod/*.bin` : les caractéristiques d'un pod (300 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md`, EXP-012 et EXP-030. Une fiche
//! contient un en-tête (noms, notes affichées, modèles, effets, sons), les réglages du vol
//! (`0x0A0..0x0FF`, lus par `LaunchPod` et `UpdatePod`), puis l'explosion et la fiche du coup,
//! **de même forme que celles d'un bloc de bombe** et lues par le même code (EXP-030).
//!
//! Plusieurs champs vont par paires : la première valeur sert au sol (ou en mode lent), la
//! seconde en l'air (ou en mode rapide). Le code choisit `fiche + taille × (drapeau)`.

use binrw::binrw;
use serde::Serialize;

use crate::bomb::{BlastSheet, HitSheet};
use crate::text;

/// Taille d'une fiche pod, en octets [CRA][CONFIRMÉ EXP-003] (les 58 fichiers).
pub const POD_SIZE: usize = 300;

/// Une fiche pod. Rôles lus dans le code `[CRA]` (EXP-030, `LaunchPod` `0x020F1950`,
/// `UpdatePod` `0x020F20A0`) ; confirmés par un relevé quand c'est dit.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pod {
    /// 0x000 : nom de la pièce, complété par des `00` (`PO_STANDARD`).
    #[serde(serialize_with = "crate::as_text")]
    pub name: [u8; 16],
    /// 0x010 : modèle de la pièce portée (`LPO_STANDARD`) `[CRA][vérifiée : le Robo assemblé avec ce modèle est identique au jeu, juges du Garage]` (comme `bomb`).
    #[serde(serialize_with = "crate::as_text")]
    pub name_10: [u8; 16],
    /// 0x020 : notes affichées dans le garage, comme pour `gun` [CRA][CONFIRMÉ EXP-067] (les jauges du
    /// panneau des listes, lues en `+0x20`…, identiques au jeu).
    pub display_stats: [u16; 4],
    /// 0x028 à 0x02D : pas encore décodé.
    #[serde(skip)]
    unknown_028: [u8; 6],
    /// 0x02E : la saleté que chaque lancer ajoute au pod, passé à `SoilRobo` (`0x020E4FAC`) par `LaunchPod`
    /// (6 pour `PO_STANDARD`) [CRA][code lu ; CONFIRMÉ EXP-062].
    pub soil: u16,
    /// 0x030 et 0x040 : modèle du projectile, un par joueur (`POD_STND_1P`, `POD_STND_2P`)
    /// `[CRA][vérifiée : pods dessinés d'après ces noms, identiques au jeu, EXP-046 palier 2, juge `bullet_frames`]`.
    #[serde(serialize_with = "crate::as_text")]
    pub model_1p: [u8; 16],
    #[serde(serialize_with = "crate::as_text")]
    pub model_2p: [u8; 16],
    /// 0x050 : effet d'explosion (`XPL_STAND`) `[CRA][vérifiée : explosion dessinée d'après ce nom, identique au jeu, EXP-046 palier 2, juge `bullet_frames`]`.
    #[serde(serialize_with = "crate::as_text")]
    pub explosion: [u8; 16],
    /// 0x060 : son du lancer (`SE_PODFIRE`), case 28 du pupitre [CRA][CONFIRMÉ EXP-057] (palier 5).
    #[serde(serialize_with = "crate::as_text")]
    pub fire_sound: [u8; 32],
    /// 0x080 : son de l'explosion (`SE_EXPLO_N`), case 30 du pupitre [CRA][CONFIRMÉ EXP-057] (palier 5).
    #[serde(serialize_with = "crate::as_text")]
    pub explosion_sound: [u8; 32],
    /// 0x0A0 : pods en vol au plus ; au-delà, le lancer est refusé (2).
    pub max_in_flight: u16,
    /// 0x0A2 : pods par lancer (1 ; 3 au plus, autant que de cases).
    pub per_launch: u16,
    /// 0x0A4 : ouverture de l'éventail d'un lancer de plusieurs pods (angle 16 bits).
    pub fan: u16,
    /// 0x0A6 : vie d'un pod en croisière, en pas (45) [CRA][CONFIRMÉ EXP-030] (relevé 2).
    pub life: i16,
    /// 0x0A8 et 0x0AC : la fusée de proximité est un cylindre autour du centre de
    /// l'adversaire : rayon à plat et demi-hauteur (`fx32`, 10,0 et 10,0).
    pub fuse_radius: i32,
    pub fuse_half_height: i32,
    /// 0x0B0 / 0x0B2 : angle dont tourne la direction d'un pod seul au lancer (sol / air) ;
    /// pour plusieurs pods, celui du premier.
    pub first_angle: [u16; 2],
    /// 0x0B4 / 0x0B6 : angle du dernier pod d'un lancer de plusieurs pods (sol / air).
    pub last_angle: [u16; 2],
    /// 0x0B8 : non nul : les pods du milieu d'un lancer tournent d'un demi-tour de plus.
    pub middle_turn: u16,
    /// 0x0BA à 0x0BB : pas encore décodé (0 dans les 58 fiches).
    #[serde(skip)]
    unknown_0ba: [u8; 2],
    /// 0x0BC : non nul : le mode rapide est permis (82 dans 57 fiches, 0 dans une).
    pub fast_allowed: i32,
    /// 0x0C0 : virage maximal par pas (182 = 1°) ; 0x0C2 : jamais lu dans les relevés.
    pub turn: u16,
    pub field_0c2: u16,
    /// 0x0C4 / 0x0C8 : vitesse en croisière, mode lent / rapide (`fx32`, 1,8 et 2,7)
    /// [CRA][CONFIRMÉ EXP-030] (relevé 2).
    pub speed: [i32; 2],
    /// 0x0CC / 0x0D0 : hauteur visée au-dessus du sol, en plus de 5,0 (`fx32`, 1,0 et 1,0)
    /// [CRA][CONFIRMÉ EXP-030] (relevé 2 : la loi du ressort).
    pub hover: [i32; 2],
    /// 0x0D4 : angle maximal entre la direction du pod et l'adversaire pour le mode rapide
    /// (16 384 = 90°).
    pub fast_angle: u16,
    /// 0x0D6 : pas de pause en entrant en mode rapide (0).
    pub fast_pause: u16,
    /// 0x0D8 : distance à plat sous laquelle le mode rapide commence (`fx32`, 25,0)
    /// [CRA][CONFIRMÉ EXP-030] (relevé 2).
    pub fast_distance: i32,
    /// 0x0DC / 0x0DE : inclinaison vers le haut de la vitesse d'élan (sol / air).
    pub tilt: [u16; 2],
    /// 0x0E0 / 0x0E2 : pas d'élan (sol / air : 5 et 25) [CRA][CONFIRMÉ EXP-030] (au sol).
    pub lead_steps: [u16; 2],
    /// 0x0E4 / 0x0E8 : vitesse d'élan (`fx32`, sol / air : 2,0 et 1,0) [CRA][CONFIRMÉ EXP-030]
    /// (au sol).
    pub lead_speed: [i32; 2],
    /// 0x0EC : non nul : le pod rebondit sur les murs au lieu de glisser.
    pub bounce: i32,
    /// 0x0F0 : rayon de la bulle du pod contre le décor (`fx32`, 4,0).
    pub bubble: i32,
    /// 0x0F4 : lu par `UpdateRobo` au lancer ; non nul pour 2 fiches ; la charge ? [INCONNU]
    pub charge: u16,
    /// 0x0F6 : pas de charge pour arriver au maximum.
    pub charge_steps: u16,
    /// 0x0F8 / 0x0FA : facteurs (8.8) des dégâts et de la taille de l'explosion à pleine
    /// charge ; 256 sans effet.
    pub charged_damage: u16,
    pub charged_size: u16,
    /// 0x0FC : lu au chargement (`0x020F4924`) ; rôle [INCONNU].
    pub field_0fc: u16,
    /// 0x0FE : pas encore décodé.
    #[serde(skip)]
    unknown_0fe: u8,
    /// 0x0FF : le type du coup, passé à l'explosion (0 pour `PO_STANDARD`).
    pub class: u8,
    /// 0x100 à 0x113 : l'explosion (`0x020EA2A4` reçoit `fiche + 0x100`) [CRA][CONFIRMÉ EXP-030]
    /// (relevé 1, lecteurs).
    pub blast: BlastSheet,
    /// 0x114 à 0x12B : la fiche du coup (`AddHit`) [CRA][CONFIRMÉ EXP-030] (relevé 1).
    pub hit: HitSheet,
}

impl Pod {
    /// Le nom de la pièce, sans les `00` de remplissage.
    pub fn name(&self) -> String {
        text(&self.name)
    }

    /// Le second nom (`LPO_STANDARD`) : le modèle `model_lo/pod_parts/<nom>.nsbmdlz` porté
    /// sur le dos `[CRA][vérifiée : juges du Garage]` (comme [`crate::Bomb::model_name`]).
    pub fn model_name(&self) -> String {
        text(&self.name_10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    /// Une fausse fiche : des zéros, puis quelques valeurs aux décalages absolus connus.
    fn fake_pod() -> Vec<u8> {
        let mut bytes = vec![0u8; POD_SIZE];
        bytes[0x00..0x0B].copy_from_slice(b"PO_STANDARD");
        bytes[0xA6..0xA8].copy_from_slice(&45i16.to_le_bytes());
        bytes[0xC8..0xCC].copy_from_slice(&11059i32.to_le_bytes());
        bytes[0xE2..0xE4].copy_from_slice(&25u16.to_le_bytes());
        bytes[0xFE] = 0xAB; // un octet inconnu
        bytes[0x100..0x102].copy_from_slice(&1u16.to_le_bytes()); // boules
        bytes[0x114..0x116].copy_from_slice(&42u16.to_le_bytes()); // dégâts
        bytes
    }

    /// Les champs tombent sur les décalages lus dans le code.
    #[test]
    fn fields_land_on_known_offsets() {
        let pod: Pod = read_exact(&fake_pod(), POD_SIZE).unwrap();
        assert_eq!(pod.name(), "PO_STANDARD");
        assert_eq!(pod.life, 45);
        assert_eq!(pod.speed[1], 11059);
        assert_eq!(pod.lead_steps[1], 25);
        assert_eq!(pod.blast.balls, 1);
        assert_eq!(pod.hit.damage, 42);
    }

    #[test]
    fn round_trip_keeps_every_byte() {
        let bytes = fake_pod();
        let pod: Pod = read_exact(&bytes, POD_SIZE).unwrap();
        assert_eq!(write_to_vec(&pod).unwrap(), bytes);
    }
}
