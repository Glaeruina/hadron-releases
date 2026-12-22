//! Fiche `perform/gun/*.bin` : les caractéristiques d'un pistolet (500 octets).
//!
//! Description complète, avec les preuves : `docs/re/formats/perform.md` et EXP-012.
//! Une fiche contient un en-tête (noms, notes affichées…), puis **deux blocs de tir**
//! de même forme : le tir au sol, puis le tir en l'air.

use binrw::binrw;
use serde::Serialize;

use crate::text;

/// Taille d'une fiche gun, en octets [CRA][CONFIRMÉ EXP-003] (les 74 fichiers).
pub const GUN_SIZE: usize = 500;

/// Une fiche gun.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gun {
    /// 0x000 : nom de la pièce, complété par des `00` (`GU_BASIC`).
    #[serde(serialize_with = "crate::as_text")]
    pub name: [u8; 16],
    /// 0x010 : second nom (`LGU_BASIC`) ; rôle [INCONNU].
    #[serde(serialize_with = "crate::as_text")]
    pub name_10: [u8; 16],
    /// 0x020 : notes affichées dans le garage (Attaque, Vitesse, ?, Recharge) [COMMUNAUTÉ Redux].
    pub display_stats: [u16; 4],
    /// 0x028 : pas encore décodé (`06 00 01 00` pour `GU_BASIC`).
    #[serde(skip)]
    unknown_028: [u8; 4],
    /// 0x02C : nom japonais, en Shift-JIS [CRA] (observation des 74 fiches).
    #[serde(skip)]
    pub japanese_name: [u8; 32],
    /// 0x04C : nom du modèle de la balle, `model_lo/gun_bullet/<nom>.nsbmdlz` (`BLT_BSIC`
    /// pour `GU_BASIC`) [CRA][CONFIRMÉ EXP-046] (code lu, `InitGunModels` ; un modèle existant
    /// pour chacune des 74 fiches ; dessin relevé).
    #[serde(serialize_with = "crate::as_text")]
    pub bullet_name: [u8; 16],
    /// 0x05C et 0x07C : deux noms de son (`SE_GUN_BASI`) : le premier part à chaque salve
    /// (case 18 du pupitre), le second au début de la phase `sound_phase` (case 19)
    /// [CRA][code lu : `RoboSeTableCreate`, `UpdateGun`, EXP-057].
    #[serde(serialize_with = "crate::as_texts")]
    pub sounds: [[u8; 32]; 2],
    /// 0x09C : attente (en pas) entre la dernière salve et le début de la vulnérabilité
    /// (5 pour `GU_BASIC`) [CRA][CONFIRMÉ EXP-019] (code lu, valeur relevée au relevé 4).
    pub last_volley_wait: u8,
    /// 0x09D : si non nul, une balle ne tourne pas vers une cible située derrière elle (code
    /// lu, EXP-019 : `0x020FC21C`) ; à 0, elle fait demi-tour vers elle [CRA][CONFIRMÉ EXP-026]
    /// (`GU_ARC_LEFT`, relevé 6) ; la valeur 1 (54 fiches sur 74) ne la fait pas
    /// virer [CRA][CONFIRMÉ EXP-037] (les 72 pistolets du balayage identiques au jeu).
    pub homing_front_only: u8,
    /// 0x09E : couleur de la traînée à la balle (rouge, vert, bleu, 5 bits chacun) ; 0x0A1 :
    /// couleur au bout de la traînée ; dégradé en quatre anneaux [CRA][CONFIRMÉ EXP-046]
    /// (code lu, `GunTrailDraw` ; couleurs des sommets relevées).
    pub trail_start: [u8; 3],
    pub trail_end: [u8; 3],
    /// 0x0A4 : alpha de la traînée (31 = opaque) [CRA][CONFIRMÉ EXP-046].
    pub trail_alpha: u8,
    /// 0x0A5 à 0x0AA : pas encore décodé.
    #[serde(skip)]
    unknown_0a5: [u8; 6],
    /// 0x0AB : la phase du vol dont le début joue le second son (`sounds[1]`, case 19 du
    /// pupitre : `SE_GUN_FLARE_EXP`, `SE_GUN_SPIKE_EXP`…) ; 0 = jamais (aucune balle ne
    /// *passe* à la phase 0) ; 0 dans 68 fiches, 1 ou 2 dans 6 [CRA][code lu : `UpdateGun`,
    /// `0x020FD50C`, EXP-057].
    pub sound_phase: u8,
    /// 0x0AC : tir au sol.
    pub ground: Shot,
    /// 0x150 : tir en l'air (même forme, `0xA4` octets plus loin) [COMMUNAUTÉ Redux].
    pub air: Shot,
}

/// Un bloc de tir (`0xA4` = 164 octets) : la rafale (délai, salves, intervalle…), la
/// dispersion, puis trois tranches. Lu par `UpdateGun` (`0x020FC664`, EXP-019).
///
/// Un tir = `volleys` salves de `per_volley` balles, séparées de `interval + 1` pas
/// [CRA][CONFIRMÉ EXP-019] (relevé 4 : 3 salves aux pas 4442, 4454, 4466).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shot {
    /// +0x00 : angle (unités de 1/65 536 tour) dont la direction de départ tourne autour de
    /// la verticale [CRA][CONFIRMÉ EXP-026] (relevé 8, `GU_SPIKE_R` : 55 524 au sol, 10 012 en
    /// l'air ; 0 pour `GU_BASIC`).
    pub yaw_offset: u16,
    /// +0x02 : angle dont la direction de départ tourne vers le haut ou le bas
    /// [CRA][CONFIRMÉ EXP-026] (relevé 7, `GU_FANG` : 10 923 = 60° vers le haut ; 0 pour
    /// `GU_BASIC`).
    pub pitch_offset: u16,
    /// +0x04 : délai avant la première salve, en pas [COMMUNAUTÉ Redux] ; décompte du Robo
    /// 3, 2, 1 [CRA][CONFIRMÉ EXP-019] (relevé 4).
    pub startup: u8,
    /// +0x05 : nombre de salves d'un tir [CRA][CONFIRMÉ EXP-019] (code lu, 3 balles relevées).
    pub volleys: u8,
    /// +0x06 : balles par salve [CRA][CONFIRMÉ EXP-019] (relevé 4 : 1 balle par salve,
    /// reproduite au bit près) ; 5 balles [CRA][CONFIRMÉ EXP-026] (`GU_FLARECAN`).
    pub per_volley: u8,
    /// +0x07 : si non nul, l'éventail d'une salve s'ouvre autour de la verticale, sinon
    /// autour de l'axe horizontal (code lu, EXP-019 : `0x020FC4EC`) ; valeurs 1 et 0
    /// [CRA][CONFIRMÉ EXP-026] (`GU_FLARECAN` ; `GU_FREEDA`, `GU_FANG`).
    pub fan_around_up: u8,
    /// +0x08 : intervalle entre deux salves : `interval + 1` pas de l'une à l'autre
    /// [CRA][CONFIRMÉ EXP-019] (relevé 4).
    pub interval: u8,
    /// +0x09 : vulnérabilité après le tir, en pas, multipliée par `stun_time` du corps (8.8)
    /// [CRA][CONFIRMÉ EXP-019] (relevé 4 : 20 × 256 >> 8 = 20 pas).
    pub recovery: u8,
    /// +0x0A : la phase du vol où l'éventail et la dispersion sont appliqués, une seule fois, à
    /// son premier pas [CRA][CONFIRMÉ EXP-026] (valeurs 0 et 1 : les 5 balles de
    /// `GU_FLARECAN` volent groupées en phase 0 et s'écartent au premier pas de la phase 1).
    pub spread_range: u8,
    /// +0x0B : si nul, la visée de départ ignore la hauteur [CRA][CONFIRMÉ EXP-026] (relevé 7,
    /// `GU_FREEDA` en l'air, `GU_FANG` au sol ; 1 pour `GU_BASIC`).
    pub keep_height: u8,
    /// +0x0C : la saleté que chaque tir ajoute au pistolet (`u16`), passé à `SoilRobo` (`0x020E4FAC`) par
    /// `GunOrder` au départ du tir : sol `+0xB8`, air `+0x15C` de la fiche [CRA][code lu ;
    /// CONFIRMÉ EXP-062] ; 21 valeurs différentes dans les 74 fiches (11 pour `GU_BASIC` au
    /// sol), affiché par `hadron guns`.
    pub soil: u16,
    /// +0x0E : amplitude de la dispersion au hasard (angle) [CRA][CONFIRMÉ EXP-026] (relevé 6,
    /// `GU_RAYDARK` : 6 372 au sol, 910 en l'air ; 0 pour `GU_BASIC`). Les deux tirages par
    /// balle ont lieu même à 0 [CRA][CONFIRMÉ EXP-019] (relevé 4, état du générateur reproduit).
    pub spread: u16,
    /// +0x10 : angle de la première balle d'une salve [CRA][CONFIRMÉ EXP-026] (`GU_FLARECAN` :
    /// 144°).
    pub fan_base: i16,
    /// +0x12 : angle ajouté pour chaque balle suivante de la salve [CRA][CONFIRMÉ EXP-026]
    /// (`GU_FLARECAN` : 72°, les 5 balles en étoile).
    pub fan_step: i16,
    /// +0x14 : trois tranches de `0x30` octets : les trois **phases du vol** (la balle lit la
    /// tranche `case + 0x06`) [CRA][CONFIRMÉ EXP-026] (passages de phase 0 → 1 → 2 et fin de
    /// vie reproduits au bit près : `GU_SNIPER`, `GU_FLARECAN`).
    pub ranges: [ShotRange; 3],
}

/// Une tranche d'un tir (`0x30` = 48 octets) : ce que fait la balle pendant une phase de son
/// vol. Les angles sont en unités de 1/65 536 tour ; les longueurs en `fx32` (4096 = 1).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShotRange {
    /// +0x00 : « nez » de la balle : le segment testé contre le décor à chaque pas mesure
    /// `speed + nose`, et une balle arrêtée est reposée à `nose` devant la surface
    /// [CRA][CONFIRMÉ EXP-019] (relevé 4 : trois arrêts contre la caisse au bit près ; 3,0
    /// pour `GU_BASIC`).
    pub nose: i32,
    /// +0x04 : fx32, l'échelle du modèle de la balle pendant cette phase, sur les trois axes
    /// (4,0 pour `GU_BASIC` ; de 0,1 à 8,0 ailleurs) [CRA][CONFIRMÉ EXP-046] (code lu,
    /// `GunTrailDraw`).
    pub bullet_scale: i32,
    /// +0x08 : une balle arrêtée (contre le décor) reste encore `stop_time + 2` pas avant
    /// que sa case soit libérée [CRA][CONFIRMÉ EXP-019] (relevé 4, valeur 0 seulement : arrêtée
    /// au pas 4460, libérée au pas 4464). Le même octet règle la traînée : un anneau tous les
    /// `(stop_time + 3) / 4` pas de l'historique, aucune traînée si c'est 0 [CRA][CONFIRMÉ
    /// EXP-046] (code lu, `GunTrailDraw`).
    pub stop_time: u8,
    /// +0x09 : si non nul, la balle vise notre propre Robo au lieu de l'adversaire
    /// [CRA][CONFIRMÉ EXP-026] (relevé 7, `GU_FREEDA` en l'air : phase 1 immobile).
    pub track_self: u8,
    /// +0x0A : si non nul, la balle **s'éteint** pendant cette phase quand son tireur est mis à
    /// terre par une balle (`GunQuenchBullets`, `0x020FC020` : case libérée, effet `OVER_LOAD`
    /// à sa place) [CRA][code lu ; CONFIRMÉ EXP-046] (scène `surcharge` : 8 mines de `GU_TRAP`
    /// éteintes). 1 pour `GU_BASIC` et presque toutes les fiches, 0 pour quelques-unes ;
    /// affiché par `hadron guns` ; `hadron_sim::gun::PhaseParams::quench`.
    pub field_0a: u8,
    /// +0x0B : pas encore décodé (même valeur dans les 74 fiches).
    #[serde(skip)]
    unknown_0b: u8,
    /// +0x0C : durée de cette phase du vol, en pas ; 0 = phase sautée ; après la 3ᵉ, la
    /// balle disparaît [CRA][CONFIRMÉ EXP-026] (les trois phases de `GU_SNIPER` ; la 3ᵉ phase
    /// sautée de `GU_FLARECAN` ; 13 pour `GU_BASIC`).
    pub duration: i16,
    /// +0x0E : virage maximal par pas autour de la verticale [CRA][CONFIRMÉ EXP-019]
    /// (relevé 4 : directions reproduites au bit près ; 182 ≈ 1° pour `GU_BASIC`).
    pub yaw_rate: u16,
    /// +0x10 : virage maximal par pas vers le haut ou le bas [CRA][CONFIRMÉ EXP-019] (idem).
    pub pitch_rate: u16,
    /// +0x12 à +0x13 : pas encore décodé.
    #[serde(skip)]
    unknown_12: [u8; 2],
    /// +0x14 : vitesse de la balle, en `fx32` par pas [CRA][CONFIRMÉ EXP-019] (relevé 4,
    /// positions au bit près ; 4,4 pour `GU_BASIC`).
    pub speed: i32,
    /// +0x18 : dégâts de base d'un projectile [CRA][CONFIRMÉ EXP-012] ; formule des dégâts
    /// en combat : `docs/re/systems/damage.md` (EXP-007). Ce sont les dégâts **de la phase
    /// du vol** où la balle touche (26 puis 18 pour `GU_BASIC` au sol) [CRA][CONFIRMÉ EXP-020].
    ///
    /// De `+0x18` à `+0x2F`, la tranche est la « fiche du coup » que le pistolet passe à
    /// `AddHit` (`0x020F13A4`) quand la balle touche : chaque champ est recopié (ou ajouté)
    /// dans la boîte aux lettres du Robo touché [CRA][CONFIRMÉ EXP-020] (code lu, relevé 2).
    pub damage: u16,
    /// +0x1A : ajouté, × facteur >> 8, à la boîte aux lettres (`+0x1A`) ; rôle [INCONNU]
    /// (endurance vers le DOWN ? sous-étape 4) ; 280 pour `GU_BASIC`, tranche 1 au sol.
    pub hit_1a: i16,
    /// +0x1C : recopié × facteur >> 8 (`+0x1C`) ; fx32 ; rôle [INCONNU] (0,2 pour `GU_BASIC`).
    pub hit_1c: i32,
    /// +0x20 : recopié (`+0x20`) ; rôle [INCONNU].
    pub hit_20: u16,
    /// +0x22 : étourdissement infligé [COMMUNAUTÉ Redux] ; recopié (`+0x22`).
    pub hitstun: u16,
    /// +0x24 : recopié (`+0x24`) ; rôle [INCONNU] (256 pour `GU_BASIC`).
    pub hit_24: u16,
    /// +0x26 à +0x27 : pas encore décodé (non lu par `AddHit`).
    #[serde(skip)]
    unknown_26: [u8; 2],
    /// +0x28 : recopié (`+0x28`) ; fx32 ; rôle [INCONNU] (2,0 pour `GU_BASIC`).
    pub hit_28: i32,
    /// +0x2C : recopié (`+0x2C`) ; rôle [INCONNU].
    pub hit_2c: u16,
    /// +0x2E : recopié (`+0x2E`) ; rôle [INCONNU] (256 pour `GU_BASIC`).
    pub hit_2e: u16,
}

impl Gun {
    /// Le nom de la pièce, sans les `00` de remplissage.
    pub fn name(&self) -> String {
        text(&self.name)
    }

    /// Le second nom (`LGU_BASIC`) : c'est aussi le nom du modèle
    /// `model_lo/gun_parts/<nom>.nsbmdlz` [CRA][CONFIRMÉ EXP-026 et EXP-037] (les 74 fiches
    /// désignent un modèle qui existe, `hadron guns` ; les 72 pistolets du balayage sont
    /// identiques au jeu).
    pub fn model_name(&self) -> String {
        text(&self.name_10)
    }

    /// Le nom du modèle de la balle (`BLT_BSIC`), sans les `00` de remplissage.
    pub fn bullet_model_name(&self) -> String {
        text(&self.bullet_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_exact, write_to_vec};

    /// Une fausse fiche : des zéros, puis quelques valeurs aux décalages absolus connus.
    fn fake_gun() -> Vec<u8> {
        let mut bytes = vec![0u8; GUN_SIZE];
        bytes[0x00..0x08].copy_from_slice(b"GU_BASIC");
        bytes[0x20..0x22].copy_from_slice(&4u16.to_le_bytes());
        bytes[0x4C..0x54].copy_from_slice(b"BLT_BSIC"); // modèle de la balle
        bytes[0x5C..0x67].copy_from_slice(b"SE_GUN_BASI"); // premier son
        bytes[0x9C] = 5; // attente après la dernière salve
        bytes[0x9E..0xA5].copy_from_slice(&[31, 31, 0, 31, 0, 0, 28]); // traînée
        bytes[0xAE..0xB0].copy_from_slice(&0x1234u16.to_le_bytes()); // pitch_offset (sol)
        bytes[0xB0] = 3; // startup (sol)
        bytes[0xB1] = 3; // salves (sol)
        bytes[0xBC..0xBE].copy_from_slice(&(-7i16).to_le_bytes()); // fan_base (sol)
        bytes[0xC0..0xC4].copy_from_slice(&0x3000i32.to_le_bytes()); // nez, tranche 1 (sol)
        bytes[0xCE..0xD0].copy_from_slice(&182u16.to_le_bytes()); // virage, tranche 1 (sol)
        bytes[0xD4..0xD8].copy_from_slice(&0x4666i32.to_le_bytes()); // vitesse, tranche 1 (sol)
        bytes[0x15A] = 9; // spread_range (air) : 0x150 + 0x0A
        bytes[0xD8..0xDA].copy_from_slice(&26u16.to_le_bytes()); // dégâts, tranche 1 (sol)
        bytes[0x108..0x10A].copy_from_slice(&18u16.to_le_bytes()); // dégâts, tranche 2 (sol)
        bytes[0x142..0x144].copy_from_slice(&7u16.to_le_bytes()); // hitstun, tranche 3 (sol)
        bytes[0xDA..0xDC].copy_from_slice(&280i16.to_le_bytes()); // hit_1a, tranche 1 (sol)
        bytes[0xE8..0xEC].copy_from_slice(&0x2000i32.to_le_bytes()); // hit_28, tranche 1 (sol)
        bytes[0xEE..0xF0].copy_from_slice(&256u16.to_le_bytes()); // hit_2e, tranche 1 (sol)
        bytes[0x17C..0x17E].copy_from_slice(&30u16.to_le_bytes()); // dégâts, tranche 1 (air)
        bytes[0x1F3] = 0xAB; // un octet inconnu à la toute fin
        bytes
    }

    /// Les décalages des blocs imbriqués tombent au bon endroit dans le fichier.
    #[test]
    fn nested_blocks_land_on_known_offsets() {
        let gun: Gun = read_exact(&fake_gun(), GUN_SIZE).unwrap();
        assert_eq!(gun.name(), "GU_BASIC");
        assert_eq!(gun.display_stats[0], 4);
        assert_eq!(gun.last_volley_wait, 5);
        assert_eq!(gun.bullet_model_name(), "BLT_BSIC");
        assert_eq!(text(&gun.sounds[0]), "SE_GUN_BASI");
        assert_eq!(gun.trail_start, [31, 31, 0]);
        assert_eq!(gun.trail_end, [31, 0, 0]);
        assert_eq!(gun.trail_alpha, 28);
        assert_eq!(gun.ground.pitch_offset, 0x1234);
        assert_eq!(gun.ground.startup, 3);
        assert_eq!(gun.ground.volleys, 3);
        assert_eq!(gun.ground.fan_base, -7);
        assert_eq!(gun.ground.ranges[0].nose, 0x3000);
        assert_eq!(gun.ground.ranges[0].yaw_rate, 182);
        assert_eq!(gun.ground.ranges[0].speed, 0x4666);
        assert_eq!(gun.air.spread_range, 9);
        assert_eq!(gun.ground.ranges[0].damage, 26);
        assert_eq!(gun.ground.ranges[1].damage, 18);
        assert_eq!(gun.ground.ranges[2].hitstun, 7);
        assert_eq!(gun.ground.ranges[0].hit_1a, 280);
        assert_eq!(gun.ground.ranges[0].hit_28, 0x2000);
        assert_eq!(gun.ground.ranges[0].hit_2e, 256);
        assert_eq!(gun.air.ranges[0].damage, 30);
    }

    #[test]
    fn round_trip_keeps_every_byte() {
        let bytes = fake_gun();
        let gun: Gun = read_exact(&bytes, GUN_SIZE).unwrap();
        assert_eq!(write_to_vec(&gun).unwrap(), bytes);
    }
}
