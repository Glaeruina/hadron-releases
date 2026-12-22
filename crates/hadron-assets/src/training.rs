//! Ce qui prépare le combat de `hadron_sim::training::Training` : les réglages de notre Robo et
//! de l'adversaire, la pose, l'arène des collisions et la Fusion pure, lus dans la ROM ; et
//! l'équipement de l'arène de test (venus du client au palier 2 de l'intermède « ménage et
//! optimisation », 2026-11-22).
//!
//! Image : l'équipe qui monte le plateau avant le tournage. Elle lit les fiches, règle chaque
//! Robo, pose le décor des collisions ; le combat lui-même se joue dans `hadron-sim`.

use std::sync::Arc;

use hadron_fx::Fx32;
use hadron_rom::Rom;
use hadron_sim::ai::waypoints::Waypoints;
use hadron_sim::bomb::BombParams;
use hadron_sim::camera::Camera;
use hadron_sim::charge::ChargeParams;
use hadron_sim::dirt::Dirt;
use hadron_sim::effects::EffectLengths;
use hadron_sim::gun::GunParams;
use hadron_sim::handicap::{Handicap, start_hp};
use hadron_sim::pod::PodParams;
use hadron_sim::react::{LavaHit, ReactParams};
use hadron_sim::soul::Soul;
// Les types et les constantes du combat que ces chargements remplissent (Training, Foe,
// Fusion, Poser, FLOOR…).
use hadron_sim::training::*;
use hadron_sim::walk::{MoverParams, Terrain};

use crate::venue::Venue;
use crate::{
    AssetError, Loadout, OUR_LEGS, PartKind, load_body_clips, load_body_rig, load_body_traits,
    load_gun_muzzle, load_model_scale, load_tuning,
};

/// Le corps de l'adversaire de l'arène de test.
pub const TARGET_BODY: &str = "SP_05";

/// La fiche d'un corps : `SP_07` → `perform/body/SP_07.bin`.
pub fn body_sheet(body: &str) -> String {
    format!("perform/body/{body}.bin")
}

/// Les pièces que le combat charge pour chaque Robo de l'arène de test
/// (`tools/bizhawk-lua/load_trace.lua`) `[CRA][CONFIRMÉ]` : tout vient de `model_lo`.
/// Le réacteur des jambes (`JET_STANDARD`, animé) n'est pas encore dessiné.
pub const OUR_PARTS: [(PartKind, &str); 4] = [
    (PartKind::Legs, "model_lo/leg_parts/LLG_STANDARD.nsbmdlz"),
    (PartKind::Gun, "model_lo/gun_parts/LGU_BASIC.nsbmdlz"),
    (PartKind::Bomb, "model_lo/bomb_parts/LBM_STANDARD.nsbmdlz"),
    (PartKind::Pod, "model_lo/pod_parts/LPO_STANDARD.nsbmdlz"),
];
/// Dans le garage, l'adversaire porte des pièces factices (`LLG_DUMMY`, `LGU_DUMMY`) ; depuis
/// le palier 3 de la sous-étape 5, il se bat avec des Standard Legs (ses réglages) et un
/// Basic Gun : on les montre.
pub const TARGET_PARTS: [(PartKind, &str); 4] = [
    (PartKind::Legs, "model_lo/leg_parts/LLG_STANDARD.nsbmdlz"),
    (PartKind::Gun, "model_lo/gun_parts/LGU_BASIC.nsbmdlz"),
    (PartKind::Bomb, "model_lo/bomb_parts/LBM_DUMMY.nsbmdlz"),
    (PartKind::Pod, "model_lo/pod_parts/LPO_DUMMY.nsbmdlz"),
];

/// L'arène de test du garage : `stage018` (fichiers chargés à l'ouverture, `load_trace.lua` ;
/// départs `nul_1p` = (−60, 0, 0) et `nul_2p` = (60, 0, 0) dans son modèle de collision,
/// nos positions de départ). Ce n'est pas `stage001`, l'arène du combat de test d'EXP-014.
pub const ARENA_COLLISION: &str = "stage/stage018_HIT.lz/stg.nsbmd";
/// Le modèle affiché de la même arène : sol, murets et caisses texturés.
pub const ARENA_MODEL: &str = "stage/stage018.lz/stg.nsbmd";

/// La hauteur visée d'un Robo au corps `body` : `[S + 0x324]`, qui sert aussi de hauteur
/// `[objet + 0x20]` à la bulle de collision. C'est la hauteur de repos de l'os `jnt_base` du
/// modèle, **sans** l'échelle du corps `[CRA][CONFIRMÉ EXP-025]` (relevé 2 : 7 corps, dont
/// `LR_01` à 2,3958 malgré son échelle de 1,5).
pub fn load_aim_height(rom: &Rom, body: &str) -> Result<Fx32, AssetError> {
    Ok(Fx32::from_raw(load_body_rig(rom, body)?.pelvis_rest_height))
}

/// Les réglages de déplacement de notre Robo (corps `body`, Standard Legs), calculés depuis
/// ses fiches (EXP-017, relevé 19) pour le sol plat de l'arène de test.
pub fn load_mover_params(rom: &Rom, body: &str) -> Result<MoverParams, AssetError> {
    load_mover_params_with_legs(rom, body, OUR_LEGS)
}

/// Les mêmes réglages avec d'autres jambes : `legs` = nom de fichier de leur fiche (`leg009`,
/// EXP-027 ; les 30 fiches donnent le bloc de réglages du jeu, relevé 1).
pub fn load_mover_params_with_legs(
    rom: &Rom,
    body: &str,
    legs: &str,
) -> Result<MoverParams, AssetError> {
    let sheet = body_sheet(body);
    let (tuning, common) = load_tuning(rom, &sheet, &format!("perform/leg/{legs}.bin"))?;
    Ok(tuning.mover_params(&common, FLOOR, load_body_traits(rom, &sheet)?))
}

/// La fiche d'un pistolet : `gun001` → `perform/gun/gun001.bin`.
pub fn gun_sheet(gun: &str) -> String {
    format!("perform/gun/{gun}.bin")
}

/// Les réglages du pistolet `gun` (nom de fichier de sa fiche : `gun001`) porté par le corps
/// `body`.
pub fn load_gun_params_of(rom: &Rom, body: &str, gun: &str) -> Result<GunParams, AssetError> {
    crate::load_gun_params(rom, &gun_sheet(gun), &body_sheet(body))
}

/// Le duel du lieu `venue`, lu dans la ROM : notre corps `body` contre l'adversaire, nos
/// pièces propres (saleté au niveau 1).
pub fn load_duel(rom: &Rom, venue: &Venue, body: &str) -> Result<Duel, AssetError> {
    duel_between(rom, &body_sheet(body), &body_sheet(&venue.foe_body))
}

/// Le duel du Robo de fiche `shooter` contre celui de fiche `target`, pièces propres.
fn duel_between(rom: &Rom, shooter: &str, target: &str) -> Result<Duel, AssetError> {
    use crate::{CLEAN, load_defense, load_gun_attack, load_hit_radius, load_push_radius};
    Ok(Duel {
        target_radius: load_hit_radius(rom, target)?,
        attack: load_gun_attack(rom, shooter, CLEAN)?,
        target_defense: load_defense(rom, target, CLEAN)?,
        push_radii: (
            load_push_radius(rom, shooter)?,
            load_push_radius(rom, target)?,
        ),
    })
}

/// Tous les réglages de notre Robo, lus dans ses fiches : déplacements, pistolet et duel ; et
/// ceux de l'adversaire simulé ([`Training::with_foe`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OurParams {
    pub mover: MoverParams,
    pub gun: GunParams,
    pub duel: Duel,
    pub foe: FoeParams,
    /// Notre réaction aux coups (`SP_07` propre).
    pub react: ReactParams,
    /// Les hauteurs visées : la nôtre, celle de l'adversaire ([`load_aim_height`]).
    pub heights: (Fx32, Fx32),
    /// Notre bombe (celle de l'équipement, [`crate::OUR_BOMB`] par défaut), notre attaque à la bombe,
    /// le rayon de notre sphère de touche.
    pub bomb: (BombParams, i32, Fx32),
    /// Notre pod (celui de l'équipement, [`crate::OUR_POD`] par défaut), notre attaque au pod, le
    /// rayon de notre sphère de touche.
    pub pod: (PodParams, i32, Fx32),
    /// L'attaque chargée de notre corps (X, EXP-031).
    pub charge: ChargeParams,
    /// L'attaque chargée en l'air (X en l'air), pour les corps à `body + 0x1FA` = 2 (`UG_05`,
    /// EXP-037) ; `None` pour les autres.
    pub air_charge: Option<ChargeParams>,
    /// La Fusion pure de notre Robo et la saleté de ses pièces (EXP-032).
    pub fusion: Fusion,
    /// Le handicap de l'adversaire, comme dans un combat de l'histoire (EXP-033) : aucun par
    /// défaut, `--handicap 25|50|75` dans le client.
    pub handicap: Handicap,
    /// Option d'essai (pas du jeu) : un Robo, ou les deux, partent avec 1 PV ([`OneHp`]).
    pub one_hp: OneHp,
    /// Le lieu du combat : l'arène et les places de départ (palier 0 de la sous-étape 5).
    pub venue: Venue,
    /// Notre caméra au premier pas du combat : [`START_CAMERA`] (relevée au garage), ou,
    /// dans un combat de rue, [`crate::venue::street_start_camera`].
    pub start_camera: Camera,
    /// La longueur de l'animation de chaque genre d'effet du Robo (EXP-046).
    pub effect_lengths: EffectLengths,
    /// La couleur de saleté maximale de nos cinq fiches ([`load_dirt_colors`], EXP-051).
    pub dirt_colors: [[u8; 3]; 5],
    /// Les repères de l'IA de l'arène ([`crate::load_waypoints`]).
    pub waypoints: Waypoints,
}

impl OurParams {
    /// L'arène au départ, notre Robo armé (pistolet, bombe, pod et attaque chargée).
    pub fn training(&self) -> Training {
        let (bomb, attack, radius) = self.bomb;
        let (pod, pod_attack, _) = self.pod;
        let mut training = Training::new(self.mover)
            .placed(self.venue.our_start, self.venue.foe_start)
            .with_gun(self.gun, self.duel)
            .with_bomb(bomb, attack, radius)
            .with_pod(pod, pod_attack, radius)
            .with_charge(self.charge)
            .with_air_charge(self.air_charge)
            .with_fusion(self.fusion)
            .with_dirt_colors(self.dirt_colors)
            .with_waypoints(self.waypoints.clone())
            .with_effect_lengths(self.effect_lengths)
            .with_heights(self.heights.0, self.heights.1);
        // La caméra de l'arène (EXP-036) : départ, bornes du lacet, vue REAR ou non.
        training.camera = self.start_camera;
        training.foe_camera = self.start_camera;
        training.camera_params = self.venue.camera_params();
        training.rear_view = !self.venue.street;
        if self.venue.start_airborne {
            training.mover.walker.flag = 2;
            training.mover.vertical.airborne = true;
        }
        training
    }

    /// Le combat complet (sous-étape 5, palier 3) : l'adversaire armé et piloté par l'IA
    /// factice, notre Robo touchable, le KO permis, les PV de départ selon le handicap. Sans
    /// arène : à compléter par [`Training::with_terrain`] (et [`Training::with_poser`]).
    ///
    /// Le handicap suit le chemin d'un **vrai** combat (PV de la fiche de match, EXP-033) ;
    /// le garage du jeu, lui, crée ses Robos avec leurs PV max (choix L2 : notre arène de test
    /// sert de combat complet).
    pub fn duel(&self) -> Training {
        let start = start_hp(self.handicap.story_factors(), None);
        let mut foe = Foe::fighter(self.foe.clone());
        // L'adversaire part aussi en l'air de son repère (même règle que nous ; vérifié : juge
        // `kiosk::the_kiosk_fights_follow_the_game`, les deux Robos identiques au jeu à chaque
        // tour des combats libres de `stage018`, arène sans lancement).
        if self.venue.start_airborne {
            foe.mover.walker.flag = 2;
            foe.mover.vertical.airborne = true;
        }
        self.training()
            .with_simulated(foe)
            .with_hits(self.react)
            .with_ko()
            .with_start_hp(start)
            .with_hp(self.one_hp.apply(start))
    }
}

/// Les réactions d'un Robo dans l'arène `venue` : ses réglages, avec les dégâts du coup de
/// lave que la fiche de l'arène impose (`+0x160`, recopiés par-dessus `cmn001 + 0x3A` à
/// l'ouverture du combat) `[CRA][CONFIRMÉ EXP-052]`.
fn arena_react(react: ReactParams, venue: &Venue) -> ReactParams {
    ReactParams {
        lava: LavaHit {
            damage: venue.lava_damage,
            ..react.lava
        },
        ..react
    }
}

/// Les réglages de notre Robo équipé de `loadout` (déplacements selon ses jambes, pistolet,
/// bombe, pod, duel) et ceux de l'adversaire du lieu `venue`, lus dans la ROM.
pub fn load_our_params(
    rom: &Rom,
    venue: &Venue,
    loadout: &Loadout,
) -> Result<OurParams, AssetError> {
    let body = loadout.body.as_str();
    // Les réglages des jambes servent deux fois : au déplacement, et comme base de la Fusion
    // pure (qui les recalcule à chaque pas). `MoverParams` est `Copy` : la seconde lecture
    // est une copie, pas un emprunt.
    let mover = load_mover_params_with_legs(rom, body, &loadout.legs)?;
    Ok(OurParams {
        mover: MoverParams {
            // La glace de l'arène (EXP-036).
            ice: venue.ice,
            // La saleté que nos pas ajoutent (vrai combat, EXP-062).
            soil: crate::load_soil_amounts(
                rom,
                &body_sheet(body),
                &format!("perform/leg/{}.bin", loadout.legs),
            )?,
            ..mover
        },
        gun: load_gun_params_of(rom, body, &loadout.gun)?,
        duel: load_duel(rom, venue, body)?,
        foe: load_foe_params(rom, venue, body)?,
        react: arena_react(
            crate::load_react_params(rom, &body_sheet(body), crate::CLEAN)?,
            venue,
        ),
        heights: (
            load_aim_height(rom, body)?,
            load_aim_height(rom, &venue.foe_body)?,
        ),
        bomb: (
            crate::load_bomb_params(rom, &format!("perform/bomb/{}.bin", loadout.bomb))?,
            crate::load_bomb_attack(rom, &body_sheet(body), crate::CLEAN)?,
            crate::load_hit_radius(rom, &body_sheet(body))?,
        ),
        pod: (
            crate::load_pod_params(rom, &format!("perform/pod/{}.bin", loadout.pod))?,
            crate::load_pod_attack(rom, &body_sheet(body), crate::CLEAN)?,
            crate::load_hit_radius(rom, &body_sheet(body))?,
        ),
        charge: crate::load_charge_params(rom, &body_sheet(body), crate::CLEAN)?,
        air_charge: crate::load_air_charge_params(rom, &body_sheet(body), crate::CLEAN)?,
        fusion: load_fusion(rom, body, &mover)?,
        handicap: Handicap::Off,
        one_hp: OneHp::default(),
        venue: venue.clone(),
        start_camera: start_camera(rom, venue)?,
        effect_lengths: crate::load_effect_lengths(rom),
        dirt_colors: load_dirt_colors(rom, loadout)?,
        waypoints: crate::load_waypoints(rom, &venue.name, &venue.model, &venue.collision)?,
    })
}

/// La couleur de saleté maximale (`c1` d'`ApplyPartTint`) des cinq fiches de `loadout` :
/// corps, pistolet, bombe, pod, jambes, trois octets chacune ([`hadron_sim::paint::DIRT_COLOR_AT`])
/// `[CRA][code lu, EXP-051]`.
pub fn load_dirt_colors(rom: &Rom, loadout: &Loadout) -> Result<[[u8; 3]; 5], AssetError> {
    let sheets = [
        body_sheet(&loadout.body),
        format!("perform/gun/{}.bin", loadout.gun),
        format!("perform/bomb/{}.bin", loadout.bomb),
        format!("perform/pod/{}.bin", loadout.pod),
        format!("perform/leg/{}.bin", loadout.legs),
    ];
    let mut colors = [hadron_sim::paint::START_COLOR; 5];
    for (k, sheet) in sheets.iter().enumerate() {
        let bytes = crate::plain_file(rom, sheet)?;
        let at = hadron_sim::paint::DIRT_COLOR_AT[k];
        colors[k] = bytes
            .get(at..at + 3)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| AssetError::Format {
                path: sheet.clone(),
                source: hadron_formats::FormatError::WrongSize {
                    expected: at + 3,
                    found: bytes.len(),
                },
            })?;
    }
    Ok(colors)
}

/// Notre caméra au premier pas du combat dans le lieu `venue` : celle relevée au garage
/// ([`START_CAMERA`]) ; dans un combat de rue, l'intro de l'arène rejouée
/// ([`crate::venue::street_start_camera`]). Avec le lancement, l'arbitre la remplace.
fn start_camera(rom: &Rom, venue: &Venue) -> Result<Camera, AssetError> {
    match (&venue.intro, venue.street) {
        (Some(intro), true) => Ok(crate::venue::street_start_camera(
            &venue.camera_params(),
            &crate::load_intro_path(rom, intro)?,
        )),
        _ => Ok(START_CAMERA),
    }
}

/// La Fusion pure du corps `body` pour le client : jauge **pleine et autorisée** au départ
/// (dans le jeu, c'est la préparation du combat qui le décide : histoire, Phase 12) ; saleté
/// active, pièces propres (en vrai combat, `[S + 0x32C]` = 1). La saleté réelle des pièces
/// vient de la sauvegarde `[CRA][CONFIRMÉ EXP-063, EXP-066]` : posée ensuite par
/// [`crate::StartDirt::apply`] (le client : `Setup::save`).
pub fn load_fusion(rom: &Rom, body: &str, mover: &MoverParams) -> Result<Fusion, AssetError> {
    let (rules, stats, factors, max, steady) = crate::load_fusion_rules(rom, &body_sheet(body))?;
    let clean = Dirt::clean(&rules);
    Ok(Fusion {
        soul: Soul::new(max, 1, 256),
        dirt: Some(clean),
        soiling: true,
        before: clean,
        rules,
        stats,
        factors,
        base: [
            mover.walk.max_speed,
            mover.airdash.double_jump_height,
            mover.airdash.dash_speed,
        ],
        steady,
        stage: None,
        scenes: 0,
        hud: true,
        shown: None,
        size: crate::load_body_size(rom, &body_sheet(body))?,
    })
}

/// Les fiches de jambes qui donnent à l'adversaire de l'arène de test ses réglages : il porte
/// des jambes factices (`LLG_DUMMY`, aucune fiche de jambes chargée), mais son bloc de
/// réglages est exactement celui des Standard Legs `[CRA][CONFIRMÉ EXP-022]` (relevé 1,
/// ligne `T`, les 17 champs).
pub const TARGET_LEG_SHEET: &str = "perform/leg/leg001.bin";

/// Les réglages de l'adversaire du lieu `venue` (`SP_05` au garage), lus dans la ROM, face à
/// notre Robo au corps `our_body`.
pub fn load_foe_params(rom: &Rom, venue: &Venue, our_body: &str) -> Result<FoeParams, AssetError> {
    let sheet = body_sheet(&venue.foe_body);
    // Ses pièces : celles de sa fiche si l'affiche les donne (`foe_gear`), sinon le Basic Gun
    // et les jambes de réglages de l'affiche, dessiné avec le pistolet de ses pièces dessinées.
    let gun = venue.foe_gun();
    let (legs, gun_model) = match &venue.foe_gear {
        Some(gear) => (
            format!("perform/leg/{}.bin", gear.legs),
            crate::gun_model_path(rom, &gear.gun)?,
        ),
        None => (venue.foe_legs.clone(), venue.foe_parts[1].1.clone()),
    };
    let (tuning, common) = load_tuning(rom, &sheet, &legs)?;
    let mover = MoverParams {
        ice: venue.ice,
        soil: crate::load_soil_amounts(rom, &sheet, &legs)?,
        ..tuning.mover_params(&common, FLOOR, load_body_traits(rom, &sheet)?)
    };
    Ok(FoeParams {
        mover,
        terrain: Arc::new(Terrain {
            world: crate::load_collision_world(rom, &venue.collision)?,
            // Sa hauteur `[objet + 0x20]` : 30 473 pour `SP_05`, comme la nôtre (relevé 1
            // d'EXP-022) ; celle de son corps en général (EXP-025).
            bubble: crate::load_bubble(rom, &sheet, load_aim_height(rom, &venue.foe_body)?)?,
        }),
        react: arena_react(crate::load_react_params(rom, &sheet, crate::CLEAN)?, venue),
        gun: crate::load_gun_params(rom, &gun_sheet(gun), &sheet)?,
        duel: duel_between(rom, &sheet, &body_sheet(our_body))?,
        poser: Arc::new(load_body_poser(rom, &venue.foe_body, &gun_model)?),
        start: venue.foe_start,
        // Son pod : celui de ses pièces (EXP-058), mené comme le nôtre (10.4, palier 3a).
        pod: Some((
            crate::load_pod_params(rom, &format!("perform/pod/{}.bin", venue.foe_loadout().pod))?,
            crate::load_pod_attack(rom, &sheet, crate::CLEAN)?,
            crate::load_hit_radius(rom, &sheet)?,
        )),
        // Sa bombe : celle de ses pièces (10.4, palier 3b).
        bomb: Some((
            crate::load_bomb_params(
                rom,
                &format!("perform/bomb/{}.bin", venue.foe_loadout().bomb),
            )?,
            crate::load_bomb_attack(rom, &sheet, crate::CLEAN)?,
            crate::load_hit_radius(rom, &sheet)?,
        )),
        // Sa Fusion pure (10.4, palier 3c) : jauge pleine et autorisée au départ, comme dans
        // le vrai combat de `stage001` (EXP-062 : l'IA de `cmd145` l'active en touchant
        // l'écran, ce qu'une jauge vide ou interdite refuse) ; sa jauge n'est pas au HUD.
        fusion: Some(Fusion {
            hud: false,
            ..load_fusion(rom, &venue.foe_body, &mover)?
        }),
        // Son attaque chargée, au sol et en l'air (clôture de la Phase 10), comme la nôtre.
        charge: Some(crate::load_charge_params(rom, &sheet, crate::CLEAN)?),
        air_charge: crate::load_air_charge_params(rom, &sheet, crate::CLEAN)?,
    })
}

/// Notre Robo (corps `body` + Basic Gun) prêt à être posé.
pub fn load_poser(rom: &Rom, body: &str) -> Result<Poser, AssetError> {
    load_body_poser(rom, body, OUR_PARTS[1].1)
}

/// Un Robo prêt à être posé : le corps `body` (`SP_07`…), son échelle (lue dans sa fiche) et
/// le modèle de son pistolet `gun_model`.
pub fn load_body_poser(rom: &Rom, body: &str, gun_model: &str) -> Result<Poser, AssetError> {
    Ok(Poser {
        rig: load_body_rig(rom, body)?,
        clips: load_body_clips(rom, body)?,
        alt_attack: crate::load_alt_attack_clip(rom, body)?,
        muzzle: load_gun_muzzle(rom, gun_model)?,
        body_scale: load_model_scale(rom, &body_sheet(body))?,
    })
}

/// L'arène des collisions du lieu `venue` (`stage018_HIT` au garage) et la bulle de notre
/// Robo (fiche du corps `body` ; hauteur `[objet + 0x20]` = [`load_aim_height`]).
pub fn load_terrain(rom: &Rom, venue: &Venue, body: &str) -> Result<Terrain, AssetError> {
    Ok(Terrain {
        world: crate::load_collision_world(rom, &venue.collision)?,
        bubble: crate::load_bubble(rom, &body_sheet(body), load_aim_height(rom, body)?)?,
    })
}
