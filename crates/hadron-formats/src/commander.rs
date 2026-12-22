//! Fiche `perform/commander/*.bin` : un adversaire complet, son Robo et les réglages de son IA
//! (956 octets).
//!
//! Rôles lus dans le code du jeu [CRA] (Phase 10, sous-étape 10.2) ; le sens exact de chaque
//! réglage s'établira décision par décision. Description complète : la section « Fiche
//! `commander` » de `docs/re/formats/perform.md` (et l'atlas `tools/disasm/structs.csv`,
//! structure `Commander`).
//!
//! Conventions des nombres :
//! - `i32` « fx32 » : virgule fixe 1/4096 (`0x1000` = 1,0). Une **chance** fx32 vaut
//!   `0x64000` à 100 % (bornée par `AiRandPercentFx`) ;
//! - « % » : pourcentage entier (tiré par `AiRandPercent`, 1 à 100) ;
//! - « délai » : un nombre de pas ;
//! - **classe** : le mouvement de l'adversaire vu par l'IA (`AiClassifyFoeMotion`, 0 à 5) ;
//!   les tables `[_; 6]` ont une case par classe ;
//! - **manière** de tirer : 0 au sol, 1 saut puis tir, 2 en l'air (tables `[_; 3]` du tir).

use binrw::binrw;
use serde::Serialize;

use crate::text;

/// Taille d'une fiche commander, en octets [CRA] (les 323 fichiers).
pub const COMMANDER_SIZE: usize = 956;

/// Une fiche commander.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Commander {
    /// 0x000 : les noms du Robo, 16 octets chacun : corps, pistolet, bombe, pod, jambes
    /// (`TF_01`, `gun001`, `bomb001`, `pod001`, `leg001`).
    #[serde(serialize_with = "crate::as_texts")]
    pub parts: [[u8; 16]; 5],
    /// 0x050 : l'arène (`stage001`).
    #[serde(serialize_with = "crate::as_text")]
    pub stage: [u8; 16],
    /// 0x060 : le décor (`DIO00_6`).
    #[serde(serialize_with = "crate::as_text")]
    pub diorama: [u8; 16],
    /// 0x070 : un texte (`COM_D0002`, `TF01_D0006`…), lecteur [INCONNU].
    #[serde(serialize_with = "crate::as_text")]
    pub text_70: [u8; 16],
    /// 0x080 : un texte (`C_FV03A`…, 41 fiches), lecteur [INCONNU].
    #[serde(serialize_with = "crate::as_text")]
    pub text_80: [u8; 16],
    /// 0x090 : 0 à 2, recopié par le garage (`GarageSetupLoadoutFromMode`), rôle [INCONNU].
    pub garage_word: i32,
    /// 0x094 à 0x09B : toujours 0 et 4096, aucun lecteur trouvé.
    #[serde(skip)]
    unknown_094: [u8; 8],
    /// 0x09C : niveau de saleté des pièces de l'adversaire (`RoboSetupPartDirt`).
    pub dirt_level: i32,
    /// 0x0A0 : état de départ de la Fusion pure de l'adversaire (`Match.soulboost_allowed`).
    pub soul_start: i32,
    /// 0x0A4 : en mode 1, `soulboost_allowed` passe à 2 si non nul (Robo 1, puis Robo 0).
    pub soul_mode1: [i16; 2],
    /// 0x0A8 : la classe du barème des gains (1 à 14 ; `cmd001` 1, `cmd119` 4), lue par
    /// `ComputeCombatRewards` dans la fiche chargée en `UpperLoop + 0xDD0` (14 sans adversaire)
    /// `[CRA][code lu ; CONFIRMÉ EXP-071]`.
    pub reward_class: i32,
    /// 0x0AC : réglages de la visée du canon au lancement (`AiLauncherAimPad`).
    pub launch: Launch,
    /// 0x0B8 : ce que l'IA a le droit de faire.
    pub allowed: Allowed,
    /// 0x0CC : pourcentage appliqué aux délais et aux chances, au sol (au moins 1 ;
    /// `AiScaleByProfilePercent`).
    pub scale_percent: i16,
    /// 0x0CE : le même, pendant l'élan de transformation.
    pub scale_percent_transform: i16,
    /// 0x0D0 : 4 règles de 5 octets signés pour toucher l'écran (`AiDecideFusionTouch` :
    /// seuils de PV en %, temps, menaces).
    pub fusion_rules: [[i8; 5]; 4],
    /// 0x0E4 : les chemins entre repères de l'arène.
    pub waypoints: Waypoints,
    /// 0x12C : le tir du pistolet.
    pub gun: GunAi,
    /// 0x218 : la bombe.
    pub bomb: BombAi,
    /// 0x280 : le pod.
    pub pod: PodAi,
    /// 0x33C : les réactions aux menaces et les sauts.
    pub react: React,
    /// 0x374 : l'attaque en airdash (`AiAirdashAttackStep`).
    pub airdash: AirdashAi,
    /// 0x38C : la fuite (`AiEscapeManeuverStep`).
    pub escape: EscapeAi,
    /// 0x398 : l'attaque chargée.
    pub charge: ChargeAi,
}

/// 0x0AC : la visée du canon au lancement (`AiLauncherAimPad`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Launch {
    /// 0x0AC : mode 0 à 5 (neutre, hasard, vers le point de chute, croix de l'adversaire…).
    pub aim_mode: i32,
    /// 0x0B0 : non nul : corrige la visée dans les 30 derniers pas du minuteur (hors mode 4).
    pub aim_fix: i32,
    /// 0x0B4 : 0 vise tout de suite, sinon attend les 30 derniers pas ; 2 n'agit pas.
    pub wait: i32,
}

/// 0x0B8 : les interrupteurs (0 = jamais) ; `try001` : 1, 0, 0, 0, 0 ; `freOFF` : tout à 0.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Allowed {
    /// 0x0B8 : bouger et sauter (`AiJumpButtonStep`, `AiSteerPadForManeuver`).
    pub moving: i32,
    /// 0x0BC : tirer (`AiDecideGunShot`).
    pub gun: i32,
    /// 0x0C0 : lancer la bombe (`AiDecideBombThrow`).
    pub bomb: i32,
    /// 0x0C4 : lancer le pod (`AiDecidePodThrow`).
    pub pod: i32,
    /// 0x0C8 : l'attaque chargée (`AiDecideChargeAttack`).
    pub charge: i32,
}

/// 0x0E4 : les chemins entre repères (3 modes, rôle des modes [INCONNU]).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Waypoints {
    /// 0x0E4 : par mode, les 3 paramètres de la note de distance d'un repère
    /// (`AiWaypointDistanceScore`).
    pub score: [[i32; 3]; 3],
    /// 0x108 : par mode, fx32 : la pénalité d'un repère, `[0]` si le drapeau du repère dans
    /// l'autre cerveau (`+ 0xF8 + 4 × repère` : le rayon de l'autre Robo vers le repère touche
    /// le décor, EXP-062) est levé, `[1]` sinon.
    pub penalty: [[i32; 2]; 3],
    /// 0x120 : par situation de Fusion (cerveau + 0x08 : 0, 1, 2), les pas où l'IA s'arrête
    /// après 5 repères ou plus quand le suivant ne vaut pas mieux que celui où elle est
    /// (`AiWaypointNavigateStep`) ; 0 : jamais.
    pub pause: [i32; 3],
}

/// 0x12C : le tir du pistolet (`AiDecideGunShot`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GunAi {
    /// 0x12C : délai plafond (au sol, en l'air ; `AiClampActionDelays`).
    pub delay_cap: [i32; 2],
    /// 0x134 : délai avant le prochain examen (au sol, en l'air).
    pub retry: [i32; 2],
    /// 0x13C : tir après un saut : fraction de la hauteur du saut (256 = 1,0).
    pub jump_height: i32,
    /// 0x140 : fx32 : les distances des 3 points de la courbe de chance, par manière.
    pub curve_distance: [[i32; 3]; 3],
    /// 0x164 : fx32 : les chances à ces 3 points (droite entre deux points).
    pub curve_chance: [[i32; 3]; 3],
    /// 0x188 : fx32 : la chance par classe quand une touche est prédite, par manière.
    pub chance_hit: [[i32; 6]; 3],
    /// 0x1D0 : fx32 : la chance par classe quand aucune touche n'est prédite, par manière.
    pub chance_miss: [[i32; 6]; 3],
}

/// 0x218 : la bombe (`AiDecideBombThrow`, `AiPickBombCharge`, `AiBombAimTarget`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BombAi {
    /// 0x218 : délai plafond.
    pub delay_cap: i32,
    /// 0x21C : délai avant le prochain examen.
    pub retry: i32,
    /// 0x220 : fx32 : distance maximale de l'adversaire.
    pub max_distance: i32,
    /// 0x224 : fx32 : chance par classe, adversaire en vue.
    pub chance_seen: [i32; 6],
    /// 0x23C : fx32 : chance par classe, adversaire hors de vue.
    pub chance_unseen: [i32; 6],
    /// 0x254 : poids des durées de charge de 1 à 30 pas (tirage pondéré).
    pub charge_weights: [i8; 30],
    /// 0x272 : 2 octets nuls.
    #[serde(skip)]
    unknown_272: [u8; 2],
    /// 0x274 : mode de visée.
    pub aim_mode: i32,
    /// 0x278 : fx32 : avance du point visé.
    pub aim_lead: i32,
    /// 0x27C : charge minimale (pas).
    pub min_charge: i32,
}

/// 0x280 : le pod (`AiDecidePodThrow`, `AiRollPodChargeSteps`, `AiStrafePadDirection`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PodAi {
    /// 0x280 : délai plafond.
    pub delay_cap: i32,
    /// 0x284 : délai avant le prochain examen.
    pub retry: i32,
    /// 0x288 : fx32 : distance maximale de l'adversaire.
    pub max_distance: i32,
    /// 0x28C : fx32 : longueur du pas de côté avant le lancer.
    pub strafe_length: i32,
    /// 0x290 : deux angles du pas de côté (1/65 536 de tour : 910 = 5°).
    pub strafe_angles: [u16; 2],
    /// 0x294 : fx32 : chance par classe, adversaire en vue.
    pub chance_seen: [i32; 6],
    /// 0x2AC : fx32 : chance par classe, adversaire hors de vue.
    pub chance_unseen: [i32; 6],
    /// 0x2C4 : poids des durées de charge de 1 à 30 pas.
    pub charge_weights: [i32; 30],
}

/// 0x33C : les réactions aux menaces et les sauts.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct React {
    /// 0x33C : pas avant le tir qui suit un saut d'esquive (`AiReactToIncomingBullets`).
    pub shot_after_dodge: i32,
    /// 0x340 : pas entre deux examens des menaces (balles, bombes, pods).
    pub scan_steps: i32,
    /// 0x344 : % : sauter devant des balles, X devant des balles imminentes, esquiver une
    /// bombe, esquiver un pod, sauter devant une attaque chargée, X devant une attaque
    /// chargée (leur moyenne : `AiProfileAverage`).
    pub percent: [i32; 6],
    /// 0x35C : saut au hasard : pas entre deux essais (`AiJumpButtonStep`).
    pub random_jump_steps: i32,
    /// 0x360 : fx32 : chance du saut au hasard.
    pub random_jump_chance: i32,
    /// 0x364 : toujours 0, aucun lecteur trouvé.
    #[serde(skip)]
    unknown_364: i32,
    /// 0x368 : second appui en l'air : pas entre deux essais.
    pub air_press_steps: i32,
    /// 0x36C : fx32 : chance du second appui en l'air.
    pub air_press_chance: i32,
    /// 0x370 : fx32 : 0, 1,0, 20,0 ou 90,0 ; aucun lecteur trouvé.
    #[serde(skip)]
    unknown_370: i32,
}

/// 0x374 : l'attaque en airdash (`AiAirdashAttackStep`, `AiStartAirdashMove`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AirdashAi {
    /// 0x374 : mode (0, 1, 2).
    pub mode: i32,
    /// 0x378 : fx32 : distance minimale de l'adversaire.
    pub min_distance: i32,
    /// 0x37C : fx32 : distance maximale de l'adversaire.
    pub max_distance: i32,
    /// 0x380 : paramètre passé à `AiStartAirdashMove`.
    pub param: i32,
    /// 0x384 : angle passé à `AiStartAirdashMove` (1/65 536 de tour).
    pub angle: i16,
    /// 0x386 : toujours 0.
    #[serde(skip)]
    unknown_386: i16,
    /// 0x388 : 0, ou non nul (le jeu passe alors 100 à `AiStartAirdashMove`).
    pub flag: i32,
}

/// 0x38C : la fuite (`AiEscapeManeuverStep`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EscapeAi {
    /// 0x38C : mode.
    pub mode: i32,
    /// 0x390 : fx32 : distance de l'adversaire qui déclenche la fuite.
    pub distance: i32,
    /// 0x394 : paramètre de l'esquive (`AiStartEvadeMove`).
    pub param: i32,
}

/// 0x398 : l'attaque chargée (`AiDecideChargeAttack`, `AiPredictChargeHit`).
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChargeAi {
    /// 0x398 : délai plafond.
    pub delay_cap: i32,
    /// 0x39C : délai posé après une décision.
    pub delay: i32,
    /// 0x3A0 : fx32 : facteur de la portée prédite.
    pub reach_factor: i32,
    /// 0x3A4 : fx32 : chance par classe.
    pub chance: [i32; 6],
}

impl Commander {
    /// Le nom du corps, sans les `00` de remplissage.
    pub fn body(&self) -> String {
        text(&self.parts[0])
    }

    /// Le nom de l'arène.
    pub fn stage(&self) -> String {
        text(&self.stage)
    }
}
