//! Fiche `perform/body/*.bin` : les caractéristiques d'un corps de Robo (676 octets).
//!
//! Description complète, avec les preuves : `docs/re/formats/perform.md`.
//! Les zones pas encore comprises sont gardées telles quelles (`unknown_*`), pour que
//! lire puis réécrire une fiche redonne exactement les mêmes octets.

use binrw::binrw;
use serde::Serialize;

use crate::text;

/// Taille d'une fiche body, en octets [CRA][CONFIRMÉ EXP-003] (les 62 fichiers).
pub const BODY_SIZE: usize = 676;

/// Une fiche body.
///
/// `#[binrw]` écrit pour nous la lecture **et** l'écriture : les champs sont lus, ou
/// écrits, l'un après l'autre, dans l'ordre où ils sont déclarés ici.
/// `#[brw(little)]` : tous les nombres sont en little-endian.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Body {
    /// 0x000 : nom du modèle 3D, complété par des `00` (`AB_01_H`) [CONFIRMÉ EXP-025].
    #[serde(serialize_with = "crate::as_text")]
    pub model_name: [u8; 16],
    /// 0x010 : nom court (`AB_01`).
    #[serde(serialize_with = "crate::as_text")]
    pub short_name: [u8; 16],
    /// 0x020 à 0x023 : pas encore décodé.
    #[serde(skip)]
    unknown_020: [u8; 4],
    /// 0x024 : fx32, la « taille » du Robo (12,8 pour `SP_07`). Elle règle le cadrage de la
    /// scène de fin [CRA][code lu `0x0200E114`, CONFIRMÉ EXP-041] (`hadron_sim::ending::Framing`)
    /// et, divisée par 10, l'échelle de l'effet `SB_OFF` à la fin de la Fusion pure
    /// [CRA][code lu `0x02101A1C`, CONFIRMÉ EXP-046] (argument 52 429, échelle 5 242).
    pub size: i32,
    /// 0x028 à 0x041 : pas encore décodé.
    #[serde(skip)]
    unknown_028: [u8; 0x1A],
    /// 0x042 : la saleté que l'attaque chargée en l'air ajoute au corps, passé à `SoilRobo`
    /// (`0x020E4FAC`, genre 1) à son départ (`UpdateRobo`, `0x020F64C4`) [CRA][code lu].
    pub air_charge_soil: u16,
    /// 0x044 à 0x0E3 : pas encore décodé.
    #[serde(skip)]
    unknown_044: [u8; 0xA0],
    /// 0x0E4 : cinq noms de sons de 32 octets (`SE_ROBOMOV_M`…) : cases 8, 9, 10 et 15, 13, 14
    /// du pupitre [CRA][CONFIRMÉ EXP-057] (palier 5).
    #[serde(serialize_with = "crate::as_texts")]
    pub sounds: [[u8; 32]; 5],
    /// 0x184 : seuil d'encaissement avant le DOWN (pas les PV) [CRA][CONFIRMÉ EXP-006].
    pub endurance: u16,
    /// 0x186 : défense, virgule fixe 8.8 (256 = 100 %) : multiplie les dégâts que ce Robo
    /// encaisse [CRA][CONFIRMÉ EXP-007]. Signé : le jeu le lit avec `ldrsh`.
    pub defense: i16,
    /// 0x188 : multiplicateur 8.8 (256 = 100 %) des deux reculs d'un coup reçu, celui du
    /// sursaut et celui du DOWN : `(force du coup × recoil) >> 8` [CRA] code lu (EXP-022,
    /// `0x020F85B8`, `0x020F87F8`, `0x020F8AFC`) ; `SP_05` = 256. Lu avec `ldrsh` (signé).
    pub recoil: i16,
    /// 0x18A : temps d'étourdissement [COMMUNAUTÉ Redux]. Multiplicateur 8.8 (256 = 100 %)
    /// de la vulnérabilité après un tir au pistolet [CRA][CONFIRMÉ EXP-019] (code lu ; relevé
    /// 4 : `SP_07` = 256, 20 pas). Le jeu le lit avec `ldrsh` (signé) ; toutes les fiches
    /// restent sous 32 768.
    pub stun_time: u16,
    /// 0x18C : durée du DOWN, en pas [COMMUNAUTÉ Redux] ; `SP_05` = 75, la durée relevée
    /// [CRA][CONFIRMÉ EXP-022] (relevé 1).
    pub down_time: u16,
    /// 0x18E à 0x18F : pas encore décodé (`SP_05` : 29).
    #[serde(skip)]
    unknown_18e: [u8; 2],
    /// 0x190 : multiplicateurs 8.8 des dégâts reçus **à terre** (DOWN), un par genre de coup :
    /// `[0]` pour les genres 1 et 2 (balles tirées au sol et en l'air), `[genre − 2]` ensuite
    /// [CRA] code lu (EXP-022, `0x020F88B0`, `0x020F88D0`) ; `SP_05` = [77, 128, 128, 77] ; `[0]` confirmé
    /// par les PV relevés (31 → 9) [CRA][CONFIRMÉ EXP-022]. Lus avec `ldrsh`.
    pub down_damage: [i16; 4],
    /// 0x198 : trois valeurs en virgule fixe 8.8 (256 = 100 %), « Power » [COMMUNAUTÉ Redux].
    /// `power[0]` multiplie les dégâts de l'arme de ce Robo [CRA][CONFIRMÉ EXP-007] ;
    /// rôle de `power[1]` et `power[2]` [INCONNU].
    pub power: [u16; 3],
    /// 0x19E à 0x19F : pas encore décodé.
    #[serde(skip)]
    unknown_19e: [u8; 2],

    // Les réglages de déplacement (EXP-017, relevé 19). Presque tous sont des **trios**
    // `[petit, normal, grand]` : le curseur des jambes choisit une valeur entre les trois
    // (`hadron_sim::tuning::trio_lerp`) et le jeu range le résultat dans `S + 0x39F8..`.
    // [CRA][CONFIRMÉ EXP-017] pour tous les trios ci-dessous (relevé 19 : Ray Mk II avec les
    // Standard Legs, puis avec les jambes CARAT, au bit près).
    /// 0x1A0 : pas de préparation de l'airdash (→ `S + 0x3A18`).
    pub airdash_prep: [i16; 3],
    /// 0x1A6 : supplément de reprise posé à la fin de l'élan (→ `S + 0x3A1A`).
    pub airdash_lag_bonus: [i16; 3],
    /// 0x1AC : **type du corps**, lu par 10 fonctions du combat (`[[S + 0x370] + 0x1AC]`)
    /// `[CRA]` (code lu, EXP-025). Valeurs : 0 (40 corps, dont `SP_07`) ; 1 (`AB_*`, `FV_*`,
    /// `LS_*`, `SP_02`, `SP_04`, `SP_11`) ; 2 (`LT_*`, `SP_03`, `SP_10`, `SP_12`, `SP_14` à
    /// `SP_16`) ; 3 (`UG_05`). Il choisit le gestionnaire de l'airdash (`0x020F5DE0`) et le
    /// nombre d'airdashes rendus (`0x020F9574`). Voir `hadron_sim::tuning::BodyType`.
    pub body_type: i16,
    /// 0x1AE : un compteur, ajouté à celui des jambes (→ `S + 0x3A2A`) : les airdashes
    /// rendus à un corps de type 1, à la place de `S + 0x3A28` `[CRA]` (code lu, EXP-025).
    pub extra_count: i16,
    /// 0x1B0 : trio (fx32, normal 16,0) → `S + 0x3A1C`, recalculé à chaque pas ; rôle
    /// [INCONNU].
    pub trio_1b0: [i32; 3],
    /// 0x1BC : nombre d'airdashes [CRA][CONFIRMÉ EXP-006], ajouté à celui des jambes
    /// (→ `S + 0x3A28`) [CRA][CONFIRMÉ EXP-017]. Signé : lu avec `ldrsh`.
    pub airdash_count: i16,
    /// 0x1BE : à 1 (`BB_*`, `SV_*`, `UG_03`), le Robo est **dessiné figé** pendant l'élan d'un
    /// airdash : position et image d'animation de la fin de la préparation (copies `S + 0x88`,
    /// `S + 0x6C`, `0x020F9BD0`), pendant que le vrai Robo file ; à 0 (49 corps), dessin normal
    /// `[CRA][CONFIRMÉ EXP-025]` (relevé 8 : `BB_01`, `SV_01`, films entiers).
    pub frozen_rush: i16,
    /// 0x1C0 : inclinaison de l'élan de l'airdash, en crans d'angle (65 536 = un tour) : l'élan
    /// est tourné de `−angle` autour de l'axe `(0, 1, 0) × orientation` (`0x020F6E18`–
    /// `0x020F6E38`) `[CRA]` (code lu, EXP-025). De −3 641 (−20°, `WS_02`) à 2 185 (12°,
    /// `LR_*`) ; 0 pour `SP_07`.
    pub airdash_tilt: i16,
    /// 0x1C2 : pas d'élan de l'airdash (→ `S + 0x3A20`).
    pub airdash_steps: [i16; 3],
    /// 0x1C8 : vitesse de l'élan de l'airdash, fx32 par pas (→ `S + 0x3A24`).
    pub airdash_speed: [i32; 3],
    /// 0x1D4 : vitesse maximale au sol, fx32 par pas (→ `S + 0x39F8`).
    pub ground_max_speed: [i32; 3],
    /// 0x1E0 : accélération au sol, fx32 par pas (→ `S + 0x3A00`).
    pub ground_accel: [i32; 3],
    /// 0x1EC : rotation maximale de la direction de marche par pas, en crans d'angle
    /// (→ `S + 0x3A04`).
    pub max_turn: [i16; 3],
    /// 0x1F2 : recopié tel quel dans `S + 0x3A06` (910 pour le Ray Mk II) ; rôle [INCONNU].
    pub value_1f2: i16,
    /// 0x1F4 : reprise maximale d'une chute, en pas (→ `S + 0x3A14`) ; effet vu par EXP-006.
    pub landing_lag: [i16; 3],
    /// 0x1FA : la réaction lit ce champ par `[objet + 0x6C] + 0x1FA` : à 1, un coup ne
    /// remplit pas l'usure et ne fait pas sursauter [CRA] code lu (EXP-022, `0x020F8490`,
    /// `0x020F84E0`) ; `SP_03` est à 1 : dégâts non accumulés `[CRA][code lu : EXP-022 ; EXP-036]` ; à **2**, X en l'air lance une attaque chargée
    /// (autre fiche, `[INCONNU]`) `[CRA]` code lu (EXP-031, `0x020F6394`) : seul `UG_05`. Les
    /// 62 fiches : 0, sauf `SP_03` (1) et `UG_05` (2).
    pub value_1fa: i16,
    /// 0x1FC : hauteur de saut visée, fx32 (→ `S + 0x3A08`).
    pub jump_height: [i32; 3],
    /// 0x208 : `n`, le nombre de poussées après la première tant que A est tenu ; il entre
    /// aussi dans le calcul de l'impulsion (→ `s16 S + 0x3A0C`).
    pub jump_pushes: [i32; 3],
    /// 0x214 : vitesse horizontale maximale en l'air, fx32 (→ `u16 S + 0x3A0E`).
    pub air_max_speed: [i32; 3],
    /// 0x220 : poussée de la croix en l'air, fx32 par pas (→ `S + 0x3A10`).
    pub air_accel: [i32; 3],
    /// 0x22C : coefficient de gravité, 8.8 (→ `S + 0x3A16`).
    pub gravity_factor: [i16; 3],
    /// 0x232 : hauteur du centre de la bulle de collision, 8.8 : multipliée par une hauteur
    /// du Robo (`[objet + 0x20]`), `>> 8` (`0x020E5160`) `[CRA][CONFIRMÉ EXP-018]`.
    pub bubble_lift: i16,
    /// 0x234 : rayon de la bulle de collision, fx32 (`SP_07` : 15 974 ≈ 3,9)
    /// `[CRA][CONFIRMÉ EXP-018]`.
    pub bubble_radius: i32,
    /// 0x238 : rayon du cercle de poussée entre Robos (vu de dessus, centre `[objet + 4]`),
    /// fx32 : `0x020E5028`, lu par `PushRobos` [CRA][CONFIRMÉ EXP-021] (relevé 1 : 4,0 pour
    /// `SP_07` et `SP_05`).
    pub push_radius: i32,
    /// 0x23C : rayon de la sphère de touche (balles contre ce Robo), fx32 : `0x020E5104` le
    /// rend avec le centre `[objet + 4]` [CRA][CONFIRMÉ EXP-020] (code lu ; relevé 2 :
    /// `SP_05` = 15 155 ≈ 3,7, lu par le jeu à chaque pas).
    pub hit_radius: i32,
    /// 0x240 : fx32 (5,0 pour `SP_07` ; de 3,0 à 8,0 dans les 62 fiches), rôle [INCONNU].
    pub value_240: i32,
    /// 0x244 : échelle du dessin du Robo, fx32 : `0x020F4CC0` dessine le modèle avec
    /// l'échelle `(e, e, e)` et multiplie par `e` la hauteur animée du bassin `[CRA]` (code
    /// lu, Phase 5). Trois valeurs dans les 62 fiches : 1,0 ; 1,3 (`LS_*`, `SP_11`, `UG_02`) ;
    /// 1,5 (`LR_*`) (`hadron bodies`). Effet à l'écran `[CRA][CONFIRMÉ EXP-025]` (18 corps identiques au jeu, dont `LR_01` à 1,5).
    pub model_scale: i32,
    /// 0x248 : fx32 (3,5 pour `SP_07` ; de 0 à 16,0), rôle [INCONNU].
    pub value_248: i32,
    /// 0x24C à 0x26F : à zéro dans les 62 fiches (`hadron charges`) ; `0x250..0x26F` est le
    /// début de la fiche de l'attaque vue par le jeu (voir [`ChargeBlock`]), non lu par les
    /// passages lus.
    #[serde(skip)]
    unknown_24c: [u8; 0x24],
    /// 0x270 à 0x2A3 : les réglages de l'attaque chargée (EXP-031).
    pub charge: ChargeBlock,
}

/// Les réglages de l'attaque chargée (X), `body + 0x270..0x2A3` (52 octets), même forme dans
/// les 62 fiches.
///
/// Image : un formulaire aux cases toujours dans le même ordre ; l'employé qui le lit est
/// `UpdateRobo` (`0x020F5050`) dans le sous-état 8. Ce n'est **pas** un script : H-007
/// réfutée (EXP-031, code lu). Le jeu pointe la fiche à `body + 0x250` (case `objet + 0x730`)
/// et lit chaque champ par rapport à ce point ; les 32 premiers octets (`0x250..0x26F`) sont
/// à zéro et ne sont lus par aucun des passages lus.
///
/// L'attaque a **trois phases** (élan, ruée, fin) ; les trois tableaux `phase_*` sont lus à
/// l'indice de la phase. Types : ceux des lectures du jeu (`ldrh` → `u16`, `ldrsh` → `i16`).
/// Valeurs citées : `SP_07`.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct ChargeBlock {
    /// 0x270 : drapeaux. Bits 0 à 2, un par phase : pendant la phase dont le bit est mis, la
    /// fin commune d'`UpdateRobo` rend 1 (comme quand `S + 9` > 0) et appelle `0x020F4C2C`,
    /// le Robo ne prend pas le coup et rougeoie (`ChargeGlow`) `[CRA][CONFIRMÉ H-040, EXP-049, EXP-062]` ; **bit 3 : pas de test de touche**
    /// `[CRA]` code lu (EXP-031). `SP_07` : 2 (bit 1, la ruée).
    pub flags: i16,
    /// 0x272 : un bit par phase : pendant cette phase, le **dessin est figé** (position du
    /// dessin `S + 0x88` non recopiée, image de l'animation reposée par `0x020F9BD0` ; le Robo
    /// passe aussi à l'alpha 16, `0x020F4B40`, EXP-048), comme
    /// l'élan d'airdash des corps à `0x1BE` ≠ 0 `[CRA][CONFIRMÉ EXP-031]` (relevé 3, `SF_01` :
    /// le centre du corps, donc la poussée entre Robos, en dépend). `SP_07` : 0.
    pub frozen_phases: i16,
    /// 0x274 : dégâts de l'attaque avant le facteur de `cmn001` : recopié à `objet + 0x7A2`
    /// (`0x02101804`), ajouté aux dégâts de la boîte aux lettres à la touche
    /// `[CRA][CONFIRMÉ EXP-031]` (135 → 161 dans la boîte aux lettres, relevé 2).
    pub damage: i16,
    /// 0x276 : variante d'animation : à 2, état 37 au lieu de 32, et un autre drapeau
    /// d'affichage `[CRA]` code lu ; 0 dans les 62 fiches.
    pub alt_animation: i16,
    /// 0x278 : vitesse de la projection (fx32), recopiée dans la boîte aux lettres (`+0x28`)
    /// `[CRA][CONFIRMÉ EXP-031]` (2,4 ; l'adversaire part à 2,4 × cos 20° par pas, relevé 1).
    pub knock_speed: i32,
    /// 0x27C : angle de la projection (crans, `+0x2C` de la boîte aux lettres)
    /// `[CRA][CONFIRMÉ EXP-031]` (20°).
    pub knock_angle: u16,
    /// 0x27E : rotation maximale par pas de la direction de la ruée vers l'adversaire, en
    /// crans, pendant les phases 0 et 1 `[CRA]` code lu ; 182 = 1° (film `charge_cote`).
    pub max_turn: u16,
    /// 0x280 : vitesse de chaque phase (fx32) : 1,6 ; 5,8 ; 0,4.
    pub phase_speed: [i32; 3],
    /// 0x28C : durée de chaque phase, en pas : 1, 7, 13.
    pub phase_steps: [i16; 3],
    /// 0x292 : inclinaison de la vitesse de chaque phase (crans) : (cos à plat, sin en
    /// hauteur) ; 0°, −20°, −20°.
    pub phase_angle: [u16; 3],
    /// 0x298 : rayon de la boule de l'attaque (fx32) : 5,0 `[CRA]` code lu (`0x020E5080`).
    pub sphere_radius: i32,
    /// 0x29C : avance du centre de la boule le long de la direction de la ruée (fx32) : 0.
    pub sphere_forward: i32,
    /// 0x2A0 : hauteur ajoutée au centre de la boule (fx32) : 4,5.
    pub sphere_lift: i32,
}

impl Body {
    /// Le nom court, sans les `00` de remplissage.
    pub fn short_name(&self) -> String {
        text(&self.short_name)
    }

    /// Le nom du modèle, sans les `00` de remplissage.
    pub fn model_name(&self) -> String {
        text(&self.model_name)
    }

    /// Les cinq noms de sons, sans les `00` de remplissage.
    pub fn sound_names(&self) -> Vec<String> {
        self.sounds.iter().map(|s| text(s)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FormatError, read_exact, write_to_vec};

    /// Une fausse fiche : des zéros, puis quelques valeurs aux décalages connus.
    fn fake_body() -> Vec<u8> {
        let mut bytes = vec![0u8; BODY_SIZE];
        bytes[0x10..0x15].copy_from_slice(b"AB_01");
        bytes[0xE4..0xF0].copy_from_slice(b"SE_ROBOMOV_M");
        bytes[0x184..0x186].copy_from_slice(&1000u16.to_le_bytes());
        bytes[0x1BC..0x1BE].copy_from_slice(&3u16.to_le_bytes());
        for (i, lag) in [2u16, 8, 16].iter().enumerate() {
            bytes[0x1F4 + 2 * i..0x1F6 + 2 * i].copy_from_slice(&lag.to_le_bytes());
        }
        for (i, speed) in [5014i32, 8356, 11674].iter().enumerate() {
            bytes[0x1D4 + 4 * i..0x1D8 + 4 * i].copy_from_slice(&speed.to_le_bytes());
        }
        bytes[0x22C..0x22E].copy_from_slice(&(-1i16).to_le_bytes()); // un signé négatif
        bytes[0x244..0x248].copy_from_slice(&6144i32.to_le_bytes()); // 1,5 en fx32
        bytes[0x274..0x276].copy_from_slice(&135i16.to_le_bytes());
        bytes[0x292..0x294].copy_from_slice(&61895u16.to_le_bytes()); // −20° en crans
        bytes[0x2A0..0x2A4].copy_from_slice(&(-12288i32).to_le_bytes()); // −3,0 à la toute fin
        bytes
    }

    #[test]
    fn reads_known_fields() {
        let body: Body = read_exact(&fake_body(), BODY_SIZE).unwrap();
        assert_eq!(body.short_name(), "AB_01");
        assert_eq!(body.sound_names()[0], "SE_ROBOMOV_M");
        assert_eq!(body.endurance, 1000);
        assert_eq!(body.airdash_count, 3);
        assert_eq!(body.landing_lag, [2, 8, 16]);
        assert_eq!(body.ground_max_speed, [5014, 8356, 11674]);
        assert_eq!(body.gravity_factor, [-1, 0, 0]);
        assert_eq!(body.model_scale, 6144);
        assert_eq!(body.charge.damage, 135);
        assert_eq!(body.charge.sphere_lift, -12288);
        assert_eq!(body.charge.phase_angle, [61895, 0, 0]);
    }

    /// Lire puis réécrire redonne exactement les mêmes octets, inconnus compris.
    #[test]
    fn round_trip_keeps_every_byte() {
        let bytes = fake_body();
        let body: Body = read_exact(&bytes, BODY_SIZE).unwrap();
        assert_eq!(write_to_vec(&body).unwrap(), bytes);
    }

    #[test]
    fn rejects_wrong_size() {
        let result: Result<Body, _> = read_exact(&[0u8; 100], BODY_SIZE);
        assert!(matches!(
            result,
            Err(FormatError::WrongSize {
                expected: 676,
                found: 100
            })
        ));
    }
}
