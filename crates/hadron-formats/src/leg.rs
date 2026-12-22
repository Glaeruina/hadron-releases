//! Fiche `perform/leg/*.bin` : les caractéristiques d'une paire de jambes (200 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md` et EXP-012.

use binrw::binrw;
use serde::Serialize;

use crate::text;

/// Taille d'une fiche leg, en octets [CRA][CONFIRMÉ EXP-003] (les 30 fichiers).
pub const LEG_SIZE: usize = 200;

/// Une fiche leg. Son en-tête diffère des autres pièces : le second nom est en `0x20`.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leg {
    /// 0x000 : nom de la pièce, complété par des `00` (`LG_STANDARD`).
    #[serde(serialize_with = "crate::as_text")]
    pub name: [u8; 16],
    /// 0x010 à 0x01F : pas encore décodé (nul dans les fiches vues).
    #[serde(skip)]
    unknown_010: [u8; 16],
    /// 0x020 : second nom (`LLG_STANDARD`) : le modèle `model_lo/leg_parts/<nom>.nsbmdlz`
    /// [CRA][CONFIRMÉ EXP-027] (relevé 1 : les 30 fiches, modèle chargé).
    #[serde(serialize_with = "crate::as_text")]
    pub name_20: [u8; 16],
    /// 0x030 à 0x05F : pas encore décodé (nom japonais en `0x40`).
    #[serde(skip)]
    unknown_030: [u8; 0x30],
    /// 0x060 : le réacteur (`JET_STANDARD`) : modèle `model_lo/leg_parts/<nom>.nsbmdlz` et son
    /// animation `<nom>.nsbcalz` [CRA][CONFIRMÉ EXP-027] (relevé 1 : les 30 fiches).
    #[serde(serialize_with = "crate::as_text")]
    pub effect_name: [u8; 16],
    /// 0x070 à 0x09F : pas encore décodé (`NULL` en `0x80`).
    #[serde(skip)]
    unknown_070: [u8; 0x30],
    /// 0x0A0 : la saleté que chaque airdash ajoute aux jambes, passé à `SoilRobo` (`0x020E4FAC`) au départ de
    /// l'airdash (`UpdateRobo`, `0x020F5EC0`) [CRA][code lu ; CONFIRMÉ EXP-062].
    pub soil: u16,
    /// 0x0A2 à 0x0A3 : pas encore décodé.
    #[serde(skip)]
    unknown_0a2: [u8; 2],
    /// 0x0A4 : les 14 **curseurs** des réglages de déplacement, en 8.8 de 0 à 2,0
    /// (`0x100` = 1,0 = la valeur « normale » du trio du corps) [CRA][CONFIRMÉ EXP-017]
    /// (relevé 19). Voir [`LegCursors`].
    pub cursors: LegCursors,
    /// 0x0C0 : ajouté au nombre d'airdashes du corps (→ `S + 0x3A28`) ; 1 pour
    /// `LG_PLUSONE` et `LG_RAYDARK` [CRA][CONFIRMÉ EXP-017] (code lu).
    pub airdash_bonus: i16,
    /// 0x0C2 : ajouté au compteur `extra_count` du corps (→ `S + 0x3A2A`) : airdashes (doubles
    /// sauts) rendus à l'atterrissage à un corps de type 1 ; 1 pour `LG_PLUSONE` et
    /// `LG_RAYDARK` [CRA][CONFIRMÉ EXP-027] (relevé 3 : `LS_01` récupère 4 airdashes au lieu de
    /// 3).
    pub extra_bonus: i16,
    /// 0x0C4 à 0x0C7 : nuls dans les 30 fiches (EXP-027).
    #[serde(skip)]
    unknown_0c4: [u8; 4],
}

/// Les curseurs des jambes, un par trio du corps (`body.rs`), dans l'ordre de la fiche.
/// Ce sont des `u16` en 8.8 : `0x80` = 0,5 (vers « petit »), `0x100` = 1,0 (« normal »),
/// `0x200` = 2,0 (« grand »). [CRA][CONFIRMÉ EXP-017]
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LegCursors {
    /// 0x0A4 : vitesse maximale au sol.
    pub ground_max_speed: u16,
    /// 0x0A6 : accélération au sol.
    pub ground_accel: u16,
    /// 0x0A8 : rotation maximale par pas.
    pub max_turn: u16,
    /// 0x0AA : hauteur de saut.
    pub jump_height: u16,
    /// 0x0AC : nombre de poussées du saut.
    pub jump_pushes: u16,
    /// 0x0AE : vitesse maximale en l'air (`0x3` pour les Standard Legs : presque « petit »).
    pub air_max_speed: u16,
    /// 0x0B0 : poussée en l'air.
    pub air_accel: u16,
    /// 0x0B2 : reprise maximale d'une chute.
    pub landing_lag: u16,
    /// 0x0B4 : coefficient de gravité.
    pub gravity_factor: u16,
    /// 0x0B6 : préparation de l'airdash.
    pub airdash_prep: u16,
    /// 0x0B8 : supplément de reprise de l'airdash.
    pub airdash_lag_bonus: u16,
    /// 0x0BA : trio `0x1B0` du corps (rôle [INCONNU]).
    pub trio_1b0: u16,
    /// 0x0BC : pas d'élan de l'airdash.
    pub airdash_steps: u16,
    /// 0x0BE : vitesse de l'élan de l'airdash.
    pub airdash_speed: u16,
}

impl Leg {
    /// Le nom de la pièce, sans les `00` de remplissage.
    pub fn name(&self) -> String {
        text(&self.name)
    }

    /// Le second nom (`LLG_STANDARD`) : celui du modèle des jambes.
    pub fn model_name(&self) -> String {
        text(&self.name_20)
    }

    /// Le nom de l'effet, sans les `00` de remplissage.
    pub fn effect_name(&self) -> String {
        text(&self.effect_name)
    }
}
