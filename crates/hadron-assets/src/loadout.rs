//! L'équipement de notre Robo : un corps et ses quatre pièces (Phase 8, sous-étape 7,
//! palier 1).
//!
//! Image : le bon de commande du garage. On y écrit cinq références (le corps, le pistolet, la
//! bombe, le pod, les jambes) ; tout ce qui prépare notre Robo (son dessin, ses réglages, sa
//! pose) lit ce bon au lieu de puiser dans un placard fixe.
//!
//! Une référence est le **nom de fichier** de la fiche (`gun005` pour
//! `perform/gun/gun005.bin`) : c'est par lui que le jeu demande une pièce
//! `[CRA][CONFIRMÉ EXP-026]`, et il est unique (le nom affiché `PO_STANDARD` existe en
//! 5 copies, EXP-030).

use std::fmt;

use hadron_rom::Rom;

use crate::{
    AssetError, PartKind, bomb_model_path, gun_model_path, leg_model_path, pod_model_path,
    sheet_names,
};

/// Le corps de notre Robo dans tous les relevés (EXP-017 à EXP-024) : le Ray Mk II. Le client
/// en accepte un autre (`--body`, Phase 8, sous-étape 1) ; les tests rejouent celui-ci.
pub const OUR_BODY: &str = "SP_07";

/// Le pistolet de notre Robo dans les relevés : le Basic Gun, fiche `gun001` (`GU_BASIC`) ;
/// le jeu le demande par ce nom de fichier `[CRA][CONFIRMÉ EXP-026]` (relevé 1). D'autres
/// pistolets sont équipés en mémoire depuis la Phase 8 (`equip_gun.lua`).
pub const OUR_GUN: &str = "gun001";

/// La bombe de notre Robo dans l'arène de test : `bomb001` (`BM_STANDARD`), celle que le jeu
/// demande pour notre sauvegarde `[CRA][CONFIRMÉ EXP-028]` (relevé 6, lignes `L`).
pub const OUR_BOMB: &str = "bomb001";

/// Notre pod : `PO_STANDARD`, celui de la sauvegarde des relevés (EXP-030).
pub const OUR_POD: &str = "pod001";

/// Les jambes de notre Robo : les Standard Legs, fiche `leg001`, comme dans les traces
/// (EXP-017) ; d'autres sont équipées en mémoire depuis EXP-027 (`equip_leg.lua`).
pub const OUR_LEGS: &str = "leg001";

/// L'équipement de notre Robo : cinq noms de fiches. Par défaut, celui de tous les relevés
/// (`SP_07`, `gun001`, `bomb001`, `pod001`, `leg001`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loadout {
    /// Le corps (`perform/body/<corps>.bin`) : `SP_07`, `LR_01`…
    pub body: String,
    /// Le pistolet (`perform/gun/`) : `gun001`…
    pub gun: String,
    /// La bombe (`perform/bomb/`) : `bomb001`…
    pub bomb: String,
    /// Le pod (`perform/pod/`) : `pod001`…
    pub pod: String,
    /// Les jambes (`perform/leg/`) : `leg001`…
    pub legs: String,
}

impl Default for Loadout {
    fn default() -> Self {
        Self::new(OUR_BODY)
    }
}

impl Loadout {
    /// Le corps `body` avec les quatre pièces des relevés.
    pub fn new(body: &str) -> Self {
        Self {
            body: body.to_owned(),
            gun: OUR_GUN.to_owned(),
            bomb: OUR_BOMB.to_owned(),
            pod: OUR_POD.to_owned(),
            legs: OUR_LEGS.to_owned(),
        }
    }

    /// Les cinq cases du bon : (dossier de `perform/`, nom de la pièce en clair, fiche
    /// choisie).
    fn slots(&self) -> [(&'static str, &'static str, &str); 5] {
        [
            ("body", "corps", &self.body),
            ("gun", "pistolet", &self.gun),
            ("bomb", "bombe", &self.bomb),
            ("pod", "pod", &self.pod),
            ("leg", "jambes", &self.legs),
        ]
    }

    /// Vérifie que les cinq fiches existent dans la ROM : sinon, la première inconnue, avec
    /// la liste des fiches de sa famille (pour corriger la faute de frappe).
    pub fn check(&self, rom: &Rom) -> Result<(), UnknownSheet> {
        for (family, label, name) in self.slots() {
            let known = sheet_names(rom, family);
            if !known.iter().any(|k| k == name) {
                return Err(UnknownSheet {
                    label,
                    name: name.to_owned(),
                    known,
                });
            }
        }
        Ok(())
    }

    /// Les modèles des quatre pièces à accrocher au corps, chacun nommé par sa fiche
    /// (second nom ; [`crate::gun_model_path`] et ses voisines). Même ordre que
    /// [`crate::OUR_PARTS`] : jambes, pistolet, bombe, pod.
    pub fn part_models(&self, rom: &Rom) -> Result<[(PartKind, String); 4], AssetError> {
        Ok([
            (PartKind::Legs, leg_model_path(rom, &self.legs)?),
            (PartKind::Gun, gun_model_path(rom, &self.gun)?),
            (PartKind::Bomb, bomb_model_path(rom, &self.bomb)?),
            (PartKind::Pod, pod_model_path(rom, &self.pod)?),
        ])
    }
}

/// `SP_07 (gun001, bomb001, pod001, leg001)` : pour les messages.
impl fmt::Display for Loadout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({}, {}, {}, {})",
            self.body, self.gun, self.bomb, self.pod, self.legs
        )
    }
}

/// Une fiche du bon de commande absente de la ROM.
#[derive(Debug, thiserror::Error)]
#[error("{label} {name} : fiche inconnue (fiches de la ROM : {})", known.join(", "))]
pub struct UnknownSheet {
    /// La pièce, en clair (« pistolet »).
    pub label: &'static str,
    /// Le nom demandé.
    pub name: String,
    /// Les fiches de cette famille dans la ROM.
    pub known: Vec<String>,
}
