//! Fiche `perform/bomb/*.bin` : les caractéristiques d'une bombe (464 octets).
//!
//! Description et preuves : `docs/re/formats/perform.md`, EXP-012 et EXP-028. Une fiche
//! contient un en-tête (noms, notes affichées, effets, sons), puis **deux blocs de lancer** de
//! même forme : au sol, puis en l'air (comme les deux blocs de tir de `gun`).

use binrw::binrw;
use serde::Serialize;

use crate::text;

/// Taille d'une fiche bomb, en octets [CRA][CONFIRMÉ EXP-003] (les 58 fichiers).
pub const BOMB_SIZE: usize = 464;

/// Une fiche bomb.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bomb {
    /// 0x000 : nom de la pièce, complété par des `00` (`BM_STANDARD`).
    #[serde(serialize_with = "crate::as_text")]
    pub name: [u8; 16],
    /// 0x010 : second nom (`LBM_STANDARD`) : le modèle de la pièce (comme `gun`) [CRA][CONFIRMÉ EXP-037] (274 fiches identiques au jeu).
    #[serde(serialize_with = "crate::as_text")]
    pub name_10: [u8; 16],
    /// 0x020 : notes affichées dans le garage, comme pour `gun` [CRA][CONFIRMÉ EXP-067] (les
    /// jauges du panneau des listes, lues en `+0x20`…, identiques au jeu).
    pub display_stats: [u16; 4],
    /// 0x028 à 0x02D : pas encore décodé.
    #[serde(skip)]
    unknown_028: [u8; 6],
    /// 0x02E : la saleté que chaque salve ajoute à la bombe, passé à `SoilRobo` (`0x020E4FAC`) par
    /// `BombCall` quand le dernier obus de la salve part [CRA][code lu ; CONFIRMÉ EXP-062].
    pub soil: u16,
    /// 0x030 : modèle de l'explosion, `model_lo/explosion/<nom>` (`.nsbmdlz`, `.nsbtalz`,
    /// `.nsbcalz`) (`XPL_STAND`) [CRA][CONFIRMÉ EXP-046] (code lu, `InitBombModels`).
    #[serde(serialize_with = "crate::as_text")]
    pub explosion: [u8; 16],
    /// 0x040 : modèle de l'obus, `model_lo/bomb_bullet/<nom>.nsbmdlz` (`MSL_STND`)
    /// [CRA][CONFIRMÉ EXP-046] (code lu, `InitBombModels`).
    #[serde(serialize_with = "crate::as_text")]
    pub shell_model: [u8; 16],
    /// 0x050 : son du tir (`SE_BOMBFIRE`), case 24 du pupitre ; 0x070 : son de l'explosion
    /// (`SE_EXPLO_N`), case 26 (`RoboSeTableCreate`) [CRA][CONFIRMÉ EXP-057] (palier 5 : les départs des
    /// scènes de `sound_probe.lua` identiques au jeu).
    #[serde(serialize_with = "crate::as_text")]
    pub fire_sound: [u8; 32],
    #[serde(serialize_with = "crate::as_text")]
    pub blast_sound: [u8; 32],
    /// 0x090 : rayon de la fusée de proximité (`fx32`, 10,0 pour `BM_STANDARD`) : un obus en vol
    /// explose dès qu'il passe à moins de ce rayon du centre de l'adversaire ; une mine posée,
    /// dès qu'un des deux Robos s'en approche autant [CRA][CONFIRMÉ EXP-028] (code lu
    /// `0x020EB9A8`, `0x020EBAE4` ; relevé 5).
    pub fuse_radius: i32,
    /// 0x094 à 0x096 : pas encore décodé.
    #[serde(skip)]
    unknown_094: [u8; 3],
    /// 0x097 : le type du coup passé à `AddHit` (0 pour `BM_STANDARD`) ; 1 change aussi le
    /// lancer : l'obus part à plat, sans arc (`N` = 0) [CRA] (code lu `0x020EAE44`,
    /// `0x020EBB98` ; jamais relevé : 1 pour `BM_SMASH`, 2 `BM_HADRON`, 3 `BM_ACROBAT`).
    pub class: u8,
    /// 0x098 : lancer au sol.
    pub ground: BombShot,
    /// 0x134 : lancer en l'air (`0x9C` octets plus loin, fin exacte du fichier). Le code choisit
    /// `fiche + 0x9C × (en l'air)` [CRA][CONFIRMÉ EXP-028] (code lu, `0x020EA944`).
    pub air: BombShot,
}

/// Un bloc de lancer (`0x9C` = 156 octets). Les décalages sont relatifs au début du bloc.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BombShot {
    /// +0x00 : obus par salve (1 pour `BM_STANDARD`, 2 pour `BM_GEMINI_B` et `BM_DIRECT`)
    /// [CRA] (code lu `0x020EADF8` : le lancer s'arrête quand le compte l'atteint).
    pub shells_per_volley: i32,
    /// +0x04 : non nul, la visée **charge** : un compteur monte de 1 par pas tant que R est
    /// tenu, jusqu'à `charge_steps` [CRA] (code lu `0x020EB2AC` ; jamais relevé : seules
    /// `BM_NAGAMITU` et `BM_CHARGE` l'ont).
    pub charge: u16,
    /// +0x06 : pas de charge pour arriver au maximum [CRA] (code lu, jamais relevé).
    pub charge_steps: u16,
    /// +0x08 : facteur des dégâts (8.8) à pleine charge ; 256 sans charge [CRA] (code lu
    /// `0x020EAC34` : facteur = `256 + (ceci − 256) × charge / charge_steps`, passé à `AddHit`).
    pub charged_damage: u16,
    /// +0x0A : facteur de la taille de l'explosion (8.8) à pleine charge (durées et rayons des
    /// boules) ; 256 sans charge [CRA] (code lu `0x020EAC14`, `0x020EA2C4`).
    pub charged_size: u16,
    /// +0x0C : où se pose le curseur de visée, en fraction 8.8 du chemin du point de départ
    /// (`bombe + 0x3C`) à l'adversaire (218 = 0,85 pour `BM_STANDARD` au sol)
    /// [CRA][CONFIRMÉ EXP-028] (code lu `0x020EA968`, relevé 2).
    pub lead: u16,
    /// +0x0E : recharge après une salve, en pas (45 pour `BM_STANDARD`) : recopiée dans
    /// `bombe + 0x1C` et `bombe + 0x12` à la fin du lancer [CRA][CONFIRMÉ EXP-028] (code lu
    /// `0x020EAE10`, relevé 2).
    pub cooldown: u16,
    /// +0x10 : délai d'explosion d'une mine posée, en pas (Burrow Bomb en l'air : 5 → 40 dans
    /// Redux) [COMMUNAUTÉ Redux] ; `BM_IDLING_D` : 60, explosion 61 pas après la pose
    /// [CRA][CONFIRMÉ EXP-028] (code lu `0x020EBB14`, relevé 6).
    pub fuse: u16,
    /// +0x12 : si non nul, le curseur se pose sur l'adversaire lui-même, sans fil à plomb, et
    /// le suit tant que R est tenu [CRA] (code lu `0x020EA950`, `0x020EB2F0`).
    pub lock_on: u16,
    /// +0x14 : en fin d'arc (pas `k` ≥ `N`), non nul : la case passe à l'état 2 ; nul : l'obus
    /// continue tout droit à `direction × speed` [CRA] (code lu `0x020EB81C`).
    pub after_arc: u16,
    /// +0x16 : pas entre deux obus d'une salve (0 : tous au même pas) [CRA] (code lu
    /// `0x020EADE0`).
    pub interval: u16,
    /// +0x18 : vitesse de l'obus, en `fx32` par pas (3,2 pour `BM_STANDARD` au sol) : le nombre
    /// de pas de l'arc vaut `N = |cible − départ| / speed` (`FX_Div`, `0x020EAD28`)
    /// [CRA][CONFIRMÉ EXP-028] (code lu, relevé 4).
    pub speed: i32,
    /// +0x1C : échelle du dessin de l'obus (`fx32`, 4,0 dans les 58 fiches), multipliée par le
    /// facteur de taille de la case (`case + 0x0A`, 8.8) [CRA][CONFIRMÉ EXP-046] (code lu,
    /// `DrawBombs`).
    pub shell_scale: i32,
    /// +0x20 à +0x33 : l'explosion (`0x020EA2A4` reçoit `bloc + 0x20`) [CRA][CONFIRMÉ EXP-028]
    /// (code lu, relevé 5).
    pub blast: BlastSheet,
    /// +0x34 à +0x4B : la « fiche du coup » passée à `AddHit` (`bloc + 0x34`, même forme que
    /// les tranches de `gun` à partir de `+0x18`) [CRA][CONFIRMÉ EXP-028] (relevé 2 : `AddHit`
    /// lit `fiche + 0xCC`).
    pub hit: HitSheet,
    /// +0x4C : une entrée par obus d'une salve (jusqu'à 4, autant que de cases de projectile
    /// dans l'objet bombe) [CRA][CONFIRMÉ EXP-028] (code lu `0x020EACA8` : `bloc + 0x4C + 20 × i`).
    pub shells: [ShellParams; 4],
}

/// La « fiche du coup » d'un bloc de lancer (24 octets), telle qu'`AddHit` la lit : mêmes
/// champs que les tranches de la fiche `gun` (`+0x18..+0x2F`, voir `hadron_formats::ShotRange`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HitSheet {
    /// +0x00 : dégâts de base (75 pour `BM_STANDARD` au sol) [CRA][CONFIRMÉ EXP-028].
    pub damage: u16,
    /// +0x02 : ajouté à la boîte aux lettres ; rôle [INCONNU].
    pub hit_1a: i16,
    /// +0x04 : fx32, recopié ; rôle [INCONNU].
    pub hit_1c: i32,
    /// +0x08 : recopié ; rôle [INCONNU].
    pub hit_20: u16,
    /// +0x0A : étourdissement [COMMUNAUTÉ Redux], recopié.
    pub hitstun: u16,
    /// +0x0C : recopié ; rôle [INCONNU].
    pub hit_24: u16,
    /// +0x0E à +0x0F : non lu par `AddHit`.
    #[serde(skip)]
    unknown_0e: [u8; 2],
    /// +0x10 : fx32, recopié ; rôle [INCONNU].
    pub hit_28: i32,
    /// +0x14 : recopié ; rôle [INCONNU].
    pub hit_2c: u16,
    /// +0x16 : recopié ; rôle [INCONNU].
    pub hit_2e: u16,
}

/// L'explosion d'un bloc de lancer (20 octets, bloc `+0x20`) : une ou plusieurs boules qui
/// grandissent puis tiennent.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BlastSheet {
    /// +0x00 : nombre de boules (1 pour `BM_STANDARD`) [CRA][CONFIRMÉ EXP-028] (code lu ;
    /// `BM_WAVE`, 3 boules : 3 coups pour une explosion, film identique).
    pub balls: u16,
    /// +0x02 : pas entre deux boules [CRA][CONFIRMÉ EXP-028] (code lu ; film `BM_WAVE`).
    pub interval: u16,
    /// +0x04 : pas de croissance (8) [CRA][CONFIRMÉ EXP-028].
    pub grow: u16,
    /// +0x06 : pas de tenue (10) [CRA][CONFIRMÉ EXP-028].
    pub hold: u16,
    /// +0x08 : rayon en fin de croissance (`fx32`, 10,1) [CRA][CONFIRMÉ EXP-028].
    pub grown_radius: i32,
    /// +0x0C : rayon en fin de tenue (`fx32`, 12,9) [CRA][CONFIRMÉ EXP-028].
    pub final_radius: i32,
    /// +0x10 : hauteur du cylindre de touche : demi-hauteur = rayon du Robo + rayon de la boule
    /// × (`height` + 128) / 256 (141 pour `BM_STANDARD`) [CRA][CONFIRMÉ EXP-028].
    pub height: u16,
    /// +0x12 : non nul : la direction du coup va du lanceur vers la cible, et non du centre de
    /// la boule [CRA][CONFIRMÉ EXP-028] (code lu `0x020EA5B4` ; film `BM_NAGAMITU`).
    pub from_owner: u16,
}

/// Une entrée d'obus (20 octets) d'un bloc de lancer : où il vise et comment se courbe son arc.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ShellParams {
    /// +0x00 : décale la cible **sur le côté**, à angle droit du chemin à plat (±25 pour les
    /// deux obus de `BM_GEMINI_B` au sol) [CRA] (code lu `0x020EACC8` : direction à plat
    /// tournée d'un quart de tour, `VEC_RotateY`).
    pub offset_side: i32,
    /// +0x04 : ajouté à la hauteur de la cible [CRA] (code lu `0x020EACE0`).
    pub target_lift: i32,
    /// +0x08 : décale la cible **le long** du chemin à plat (−24 et 20 pour `BM_GEMINI_B` en
    /// l'air) [CRA] (code lu `0x020EACFC`).
    pub offset_along: i32,
    /// +0x0C : hauteur de la bosse de l'arc, en fraction de la distance (`fx32`, 0,5 pour
    /// `BM_STANDARD`) [CRA][CONFIRMÉ EXP-028] (code lu `0x020EB760`, relevé 4). Ses 16 bits du
    /// bas servent aussi d'angle à la direction de départ (`0x020EAD68`).
    pub arc_lift: i32,
    /// +0x10 : déviation de l'arc sur le côté, en fraction de la distance (`fx32`, 0 pour
    /// `BM_STANDARD`) (code lu `0x020EB7C0`) [CRA][CONFIRMÉ EXP-028] (film `BM_R_SHOOT`, `bomb008` :
    /// arc dévié sur le côté, identique au jeu ; ±1106, ±2253 et ±614 dans la ROM).
    pub arc_sway: i32,
}

impl Bomb {
    /// Le nom de la pièce, sans les `00` de remplissage.
    pub fn name(&self) -> String {
        text(&self.name)
    }

    /// Le second nom (`LBM_STANDARD`) : le modèle `model_lo/bomb_parts/<nom>.nsbmdlz`
    /// [CRA][CONFIRMÉ EXP-037] (les 58 fiches désignent un modèle qui existe, test
    /// `part_models` de `hadron-assets` ; balayage de 274 fiches identiques au jeu ; le
    /// chargement par le jeu n'est relevé que pour `bomb001`).
    pub fn model_name(&self) -> String {
        text(&self.name_10)
    }

    /// Le nom du modèle de l'obus (`MSL_STND`).
    pub fn shell_model_name(&self) -> String {
        text(&self.shell_model)
    }

    /// Le nom du modèle de l'explosion (`XPL_STAND`).
    pub fn explosion_name(&self) -> String {
        text(&self.explosion)
    }

    /// Le bloc qui correspond au lancer (`air` : la bombe est lancée en l'air).
    pub fn block(&self, air: bool) -> &BombShot {
        if air { &self.air } else { &self.ground }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    /// Une fausse fiche : des zéros, puis quelques valeurs aux décalages absolus connus.
    fn fake_bomb() -> Vec<u8> {
        let mut bytes = vec![0u8; BOMB_SIZE];
        bytes[0x00..0x0B].copy_from_slice(b"BM_STANDARD");
        bytes[0xA4..0xA6].copy_from_slice(&218u16.to_le_bytes()); // lead (sol)
        bytes[0xAA..0xAC].copy_from_slice(&1u16.to_le_bytes()); // lock_on (sol)
        bytes[0x30..0x39].copy_from_slice(b"XPL_STAND"); // explosion
        bytes[0x40..0x48].copy_from_slice(b"MSL_STND"); // obus
        bytes[0xB4..0xB8].copy_from_slice(&0x4000i32.to_le_bytes()); // échelle de l'obus (sol)
        bytes[0x144..0x146].copy_from_slice(&40u16.to_le_bytes()); // fuse (air)
        bytes[0x1CF] = 0xAB; // un octet inconnu à la toute fin
        bytes
    }

    /// Les blocs tombent sur les décalages lus dans le code (`0xA4`, `0xAA` depuis la fiche).
    #[test]
    fn blocks_land_on_known_offsets() {
        let bomb: Bomb = read_exact(&fake_bomb(), BOMB_SIZE).unwrap();
        assert_eq!(bomb.name(), "BM_STANDARD");
        assert_eq!(bomb.ground.lead, 218);
        assert_eq!(bomb.ground.lock_on, 1);
        assert_eq!(bomb.explosion_name(), "XPL_STAND");
        assert_eq!(bomb.shell_model_name(), "MSL_STND");
        assert_eq!(bomb.ground.shell_scale, 0x4000);
        assert_eq!(bomb.air.fuse, 40);
        assert_eq!(bomb.block(true).fuse, 40);
    }

    #[test]
    fn round_trip_keeps_every_byte() {
        let bytes = fake_bomb();
        let bomb: Bomb = read_exact(&bytes, BOMB_SIZE).unwrap();
        assert_eq!(write_to_vec(&bomb).unwrap(), bytes);
    }
}
