//! Le plan d'une arène : les fichiers que nomme sa fiche `perform/stage` et les repères de
//! ses collisions (Phase 8, sous-étape 6, palier 1 ; EXP-036).
//!
//! Image : la fiche est la page de l'annuaire (quels fichiers ouvrir), les repères sont les
//! croix peintes au sol (où chacun se place). Le client en tire l'affiche du combat.

use hadron_formats::{
    STAGE_SIZE, Stage, StageLamp, StageSlot, read_animations, read_mat_color_animations,
    read_models, read_tex_srt_animations, read_visibilities,
};
use hadron_sim::ai::waypoints::Waypoints;
use hadron_sim::arena::DecorCues;
use hadron_sim::arena::{ArenaMotion, DecorMotion, Visibility};
use hadron_sim::collision::CollisionWorld;

use crate::pose::clip_from;
use hadron_fx::{Fx32, Vec3};
use hadron_rom::Rom;

use crate::tuning::read_sheet;
use crate::{AssetError, plain_file};

/// Le plan d'une arène, tel que sa fiche le décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageLayout {
    /// Le nom de la fiche (`stage018`).
    pub name: String,
    /// Le modèle affiché (`stage/stage018.lz/stg.nsbmd`).
    pub model: String,
    /// Le modèle des collisions (`stage/stage018_HIT.lz/stg.nsbmd`) ; `None` : la fiche n'en
    /// nomme pas (`stage997` à `stage999`).
    pub collision: Option<String>,
    /// Le nom du fichier de la caméra de l'intro (`stage001_BEG` pour `stage018`) ; `None` :
    /// la fiche n'en nomme pas.
    pub intro: Option<String>,
    /// Les rails de la caméra de la scène de fin, nommés par la fiche : victoire
    /// (`stage001_WIN` ; `stage020` emprunte `stage014_WIN`) et défaite (`stageXXX_DOW`,
    /// le même partout) `[CRA][CONFIRMÉ EXP-041]` pour `stage001` (fichiers chargés).
    pub victory: Option<String>,
    pub down: Option<String>,
    /// Les repères des collisions : les os `nul_*` sauf la racine, avec leur place
    /// (`nul_1p`, `nul_2p`, `nul_cannon`, `nul_win`), dans l'ordre du modèle.
    pub markers: Vec<(String, Vec3)>,
    /// Vrai : le combat commence par le lancement depuis le cube (fiche + 0x178,
    /// `[CRA][CONFIRMÉ EXP-036]`, H-048) ; faux : les Robos partent de leurs repères.
    pub launch: bool,
    /// Les bornes du balancement du lacet de la caméra (fiche + 0x168, + 0x16A) ; (0, 0) : le
    /// lacet tourne sans fin.
    pub yaw_bounds: (u16, u16),
    /// Combat de rue (fiche + 0x17C) : caméra du combat en mode 6, pas de vue REAR.
    pub street: bool,
    /// Sur la glace : la fraction de l'écart d'élan rattrapée à chaque pas (fiche + 0x170 :
    /// 0,05 dans `stage013`) et la gravité de pente (fiche + 0x174 : 0 partout).
    pub ice: (Fx32, Fx32),
    /// La vitesse des tapis (fiche + 0x164).
    pub belt_speed: Fx32,
    /// La partition du son du décor (fiche + 0xA0, + 0x100 ; EXP-057).
    pub decor_cues: DecorCues,
    /// La musique du combat (fiche + 0x70 : `SEQ_BASIC`… ; `STOP` au garage), jouée au tir du
    /// canon (EXP-057).
    pub music: Option<String>,
    /// Les dégâts bruts d'un coup de lave (fiche + 0x160, ses 16 bits du bas) : remplacent
    /// ceux de `cmn001 + 0x3A` pendant le combat `[CRA][CONFIRMÉ EXP-052]`.
    pub lava_damage: i16,
    /// L'archive des débris d'une caisse cassée, nommée par la fiche (case `+0x60` :
    /// `stage/stageKIBAKO.lz`, ou `stage/stageICE.lz` dans `stage013` et `stage029`).
    pub debris: Option<String>,
}

impl StageLayout {
    /// La place du repère `name`, nom exact (casse comprise) ; `None` s'il manque.
    pub fn marker(&self, name: &str) -> Option<Vec3> {
        self.markers
            .iter()
            .find(|(bone, _)| bone == name)
            .map(|&(_, place)| place)
    }

    /// La place du repère `name` telle que le jeu la prend : un repère introuvable donne
    /// l'origine `[CRA][CONFIRMÉ EXP-036]` (relevé 13 : `stage028` écrit `nul_1P`, le jeu
    /// cherche `nul_1p` et lance le dé du joueur 1 depuis (0 ; 0 ; 0) ; H-047 réfutée).
    pub fn place(&self, name: &str) -> Vec3 {
        self.marker(name).unwrap_or(Vec3::ZERO)
    }
}

/// Les noms des fiches d'arène de la ROM (`stage001`…`stage999`), dans l'ordre.
pub fn stage_names(rom: &Rom) -> Vec<String> {
    crate::sheet_names(rom, "stage")
}

/// Les quatre lampes de l'arène `name` (fiche `perform/stage/<name>.bin`, `+0x184`), telles
/// que `ApplyStageLights` les lit `[CRA][CONFIRMÉ EXP-038]` ; les 47 fiches portent les mêmes.
pub fn load_stage_lamps(rom: &Rom, name: &str) -> Result<[StageLamp; 4], AssetError> {
    let sheet: Stage = read_sheet(rom, &format!("perform/stage/{name}.bin"), STAGE_SIZE)?;
    Ok(sheet.lamps)
}

/// Les repères de l'IA de l'arène `name` (fiche `perform/stage/<name>.bin`, `+0x1E4` à
/// `+0x387`) `[CRA][code lu ; CONFIRMÉ EXP-062]`. L'os qui porte un repère est un os du décor
/// dessiné (`model`) : il est relié par son nom à l'objet du même nom du monde des collisions
/// (`collision`), comme `CollisionLinkBonesByName` (`0x02030320`).
pub fn load_waypoints(
    rom: &Rom,
    name: &str,
    model: &str,
    collision: &str,
) -> Result<Waypoints, AssetError> {
    let sheet: Stage = read_sheet(rom, &format!("perform/stage/{name}.bin"), STAGE_SIZE)?;
    let count = sheet.waypoint_count.clamp(0, 32) as usize;
    let base = sheet.waypoints[..count]
        .iter()
        .map(|&p| Vec3::from_raw(p))
        .collect();
    let bones = &sheet.waypoint_bones[..count];
    let objects = if bones.iter().any(|&b| b >= 0) {
        let decor = read_models(&plain_file(rom, model)?)
            .map_err(|source| AssetError::Format {
                path: model.to_owned(),
                source,
            })?
            .into_iter()
            .next()
            .ok_or_else(|| AssetError::NoModel(model.to_owned()))?;
        let world = crate::load_collision_world(rom, collision)?;
        bones
            .iter()
            .map(|&b| {
                let bone = decor.bones.get(usize::try_from(b).ok()?)?;
                world.objects.iter().position(|o| o.name == bone.name)
            })
            .collect()
    } else {
        vec![None; count]
    };
    let allowed = sheet.waypoint_links.map(|row| row.map(|link| link != 0));
    // Le genre du décor qui coupe des liaisons, choisi par le nom de l'arène (`0x02026FF0`).
    let cuts = match name {
        "stage027" => hadron_sim::ai::waypoints::DECOR_CUTS_1,
        "stage035" => hadron_sim::ai::waypoints::DECOR_CUTS_2,
        _ => &[],
    };
    Ok(Waypoints::new(base, objects)
        .with_allowed(allowed)
        .with_decor_cuts(cuts))
}

/// Lit le plan de l'arène `name` : sa fiche `perform/stage/<name>.bin`, puis les repères de
/// ses collisions.
///
/// Place d'un repère = la translation-monde de son os (composée avec ses parents : la racine
/// `nul_base` est montée de 5 dans `stage028` et `stage044`), en 20.12 ; le facteur
/// d'agrandissement de l'en-tête ne touche que les sommets. `[CRA][CONFIRMÉ
/// EXP-036]` (relevé 1 : dans les arènes sans lancement, la position des Robos au premier
/// `UpdateRobo` est celle de `nul_1p` / `nul_2p`, au bit près ; aussi `stage001`, départs des
/// dés (∓60 ; 0 ; −10), EXP-034).
pub fn load_stage(rom: &Rom, name: &str) -> Result<StageLayout, AssetError> {
    let sheet: Stage = read_sheet(rom, &format!("perform/stage/{name}.bin"), STAGE_SIZE)?;
    // Une case vide donne `None` ; sinon, le nom tel quel.
    let named = |slot| Some(sheet.name(slot)).filter(|n| !n.is_empty());

    let collision = named(StageSlot::Collision).map(|hit| format!("stage/{hit}.lz/stg.nsbmd"));
    let mut markers = Vec::new();
    if let Some(path) = &collision {
        let invalid = |source| AssetError::Format {
            path: path.clone(),
            source,
        };
        let model = read_models(&plain_file(rom, path)?)
            .map_err(invalid)?
            .into_iter()
            .next()
            .ok_or_else(|| AssetError::NoModel(path.clone()))?;
        let skeleton = model.skeleton().map_err(invalid)?;
        let rest = crate::collision::rest_world(&model.bones, &skeleton.parents);
        for (bone, (_, place)) in model.bones.into_iter().zip(rest) {
            if bone.name.starts_with("nul_") && bone.name != "nul_base" {
                markers.push((bone.name, Vec3::from_raw(place)));
            }
        }
    }

    Ok(StageLayout {
        name: name.to_owned(),
        model: format!("stage/{}.lz/stg.nsbmd", sheet.name(StageSlot::Model)),
        collision,
        intro: named(StageSlot::Intro),
        victory: named(StageSlot::Victory),
        down: named(StageSlot::Down),
        markers,
        launch: sheet.launch != 0,
        yaw_bounds: (sheet.yaw_max, sheet.yaw_min),
        street: sheet.street != 0,
        ice: (
            Fx32::from_raw(sheet.ice_blend),
            Fx32::from_raw(sheet.ice_slope),
        ),
        belt_speed: Fx32::from_raw(sheet.belt_speed),
        music: named(StageSlot::Music),
        decor_cues: DecorCues {
            starts: sheet.decor_sound_starts,
            stops: sheet.decor_sound_stops,
        },
        // `strh` : seuls les 16 bits du bas sont recopiés.
        lava_damage: sheet.lava_damage as i16,
        debris: named(StageSlot::Crate).map(|c| format!("stage/{c}.lz")),
    })
}

/// La longueur de l'animation des débris de caisse de l'archive `archive`
/// (`stage/stageKIBAKO.lz`) : celle de son squelette (`stg.nsbca`, 30 images), que lit
/// `ArenaAnimStep` pour les éteindre `[CRA][code lu ; EXP-047]` ; 0 si le fichier manque.
pub fn load_debris_length(rom: &Rom, archive: &str) -> u16 {
    plain_file(rom, &format!("{archive}/stg.nsbca"))
        .ok()
        .and_then(|bytes| Some(read_animations(&bytes).ok()?.first()?.frame_count))
        .unwrap_or(0)
}

/// Ce qui bouge dans l'arène dont le décor est `model` (`stage/stage015.lz/stg.nsbmd`) et le
/// monde des collisions `world` : ses blocs (`msh_push`), les objets que l'animation du décor
/// (`stg.nsbca`, même archive) fait bouger, et ses tapis (vitesse `belt_speed`) (EXP-036,
/// palier 3).
pub fn load_arena_motion(
    rom: &Rom,
    model: &str,
    belt_speed: Fx32,
    world: &CollisionWorld,
) -> Result<ArenaMotion, AssetError> {
    // Les horloges des textures et des matériaux du décor (`stg.nsbta`, `stg.nsbma`) : la
    // simulation n'en garde que la longueur, le dessin lit les animations (EXP-047).
    let textures = plain_file(rom, &model.replace("stg.nsbmd", "stg.nsbta"))
        .ok()
        .and_then(|bytes| Some(read_tex_srt_animations(&bytes).ok()?.first()?.frame_count));
    let materials = plain_file(rom, &model.replace("stg.nsbmd", "stg.nsbma"))
        .ok()
        .and_then(|bytes| Some(read_mat_color_animations(&bytes).ok()?.first()?.frame_count));
    let motion = ArenaMotion::new(world)
        .with_belts(belt_speed)
        .with_drawn_clocks(textures, materials);
    let animation_path = model.replace("stg.nsbmd", "stg.nsbca");
    // Un décor sans animation d'os : rien de plus.
    let Ok(bytes) = plain_file(rom, &animation_path) else {
        return Ok(motion);
    };
    let invalid = |path: &str| {
        let path = path.to_owned();
        move |source| AssetError::Format { path, source }
    };
    let decor = read_models(&plain_file(rom, model)?)
        .map_err(invalid(model))?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(model.to_owned()))?;
    let Some(animation) = read_animations(&bytes)
        .map_err(invalid(&animation_path))?
        .into_iter()
        .next()
    else {
        return Ok(motion);
    };
    let clip = clip_from(&animation, &bytes, &decor.bones).map_err(invalid(&animation_path))?;
    let names: Vec<String> = decor.bones.iter().map(|b| b.name.clone()).collect();
    // La translation-monde de repos de chaque os du décor (pour le dessin).
    let skeleton = decor.skeleton().map_err(invalid(model))?;
    let rest = crate::collision::rest_world(&decor.bones, &skeleton.parents);
    let rests: Vec<Vec3> = rest.iter().map(|r| Vec3::from_raw(r.1)).collect();
    let steps = crate::pose::bone_steps(&decor);
    let mut decor = DecorMotion::new(clip, steps, &names, &skeleton.parents, &rests, world);
    // L'animation de visibilité (`stg.nsbva`, même archive ; `stage027`, `stage033`) : les
    // pièces qui s'éteignent, à l'écran et pour les collisions (EXP-036, pas 3e).
    let visibility_path = model.replace("stg.nsbmd", "stg.nsbva");
    if let Ok(bytes) = plain_file(rom, &visibility_path)
        && let Some(v) = read_visibilities(&bytes)
            .map_err(invalid(&visibility_path))?
            .into_iter()
            .next()
    {
        let visibility = Visibility {
            frame_count: v.frame_count,
            bone_count: v.bone_count,
            words: v.words,
        };
        decor = decor.with_visibility(visibility, &names, world);
    }
    Ok(motion.with_decor(decor))
}
