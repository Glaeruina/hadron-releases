//! Les animations des Robos en nombres pour la simulation (`hadron_sim::pose`, EXP-019).
//!
//! Image : on recopie la partition (le fichier `.nsbca`) dans un carnet simple, une valeur
//! par image et par os, pour que la simulation n'ait jamais à ouvrir un fichier. Ce qui est
//! « pris au modèle » est recopié depuis l'os du modèle : le carnet se suffit à lui-même.

use hadron_formats::{
    Animation, Axis, Bone, FormatError, Model, Part, RenderCommand, RotationAxis, RotationPick,
    read_animations, read_models,
};
use hadron_rom::Rom;
use hadron_sim::camera::IntroPath;
use hadron_sim::pose::{
    Attachment, BodyRig, BoneStep, Channel, Clip, JointTrack, PieceDraw, Rotation, RotationSample,
    rotation_blend,
};

use crate::{AssetError, body_model_path, body_motion_names, plain_file};

/// L'animation `animation` (lue dans `bytes`) pour un modèle dont les os sont `bones`.
///
/// Un os sans piste dans l'animation garde la pose de repos du modèle, comme une piste
/// « prise au modèle » `[HYPOTHÈSE, hors d'atteinte : toutes les animations relevées couvrent les 20 os]` (toutes les animations relevées couvrent les 20 os).
pub fn clip_from(animation: &Animation, bytes: &[u8], bones: &[Bone]) -> Result<Clip, FormatError> {
    let frames = animation.frame_count;
    // Une coordonnée : constante, ou une valeur par image (`raw_at` : l'échantillon de l'image).
    let channel = |axis: &Axis| match axis {
        Axis::Constant(v) => Channel::Constant(*v),
        Axis::Samples { .. } => Channel::Curve((0..frames).map(|f| axis.raw_at(f)).collect()),
    };
    // Trois coordonnées prises à l'os du modèle (`None` s'il n'en a pas).
    let from_model = |v: Option<[i32; 3]>| v.map(|v| v.map(Channel::Constant));
    let sample = |index: u16| -> Result<RotationSample, FormatError> {
        Ok(RotationSample {
            matrix: animation.rotation_raw(bytes, index)?,
            compressed: index & 0x8000 != 0,
        })
    };

    let mut joints = Vec::with_capacity(bones.len());
    for (index, bone) in bones.iter().enumerate() {
        let model_rotation = || {
            bone.rotation
                .as_ref()
                .and_then(|r| r.to_raw())
                .map(Rotation::Constant)
        };
        let Some(track) = animation.tracks.get(index) else {
            joints.push(JointTrack {
                translation: from_model(bone.translation),
                rotation: model_rotation(),
                scale: from_model(bone.scale),
                inverse_scale: from_model(bone.inverse_scale),
            });
            continue;
        };
        let translation = match &track.translation {
            Part::Identity => None,
            Part::FromModel => from_model(bone.translation),
            Part::Values(_) => animation
                .translation_axes(bytes, track)?
                .map(|axes| axes.each_ref().map(channel)),
        };
        let scale = match &track.scale {
            Part::Identity => None,
            Part::FromModel => from_model(bone.scale),
            Part::Values(_) => animation
                .scale_axes(bytes, track)?
                .map(|axes| axes.each_ref().map(channel)),
        };
        // Les inverses de l'échelle, rangés à côté d'elle (compensation Maya, EXP-053).
        let inverse_scale = match &track.scale {
            Part::Identity => None,
            Part::FromModel => from_model(bone.inverse_scale),
            Part::Values(_) => animation
                .scale_inverse_axes(bytes, track)?
                .map(|axes| axes.each_ref().map(channel)),
        };
        let rotation = match &track.rotation {
            Part::Identity => None,
            Part::FromModel => model_rotation(),
            Part::Values(_) => match animation.rotation_axis(bytes, track)? {
                None => None,
                Some(RotationAxis::Constant(i)) => {
                    Some(Rotation::Constant(animation.rotation_raw(bytes, i)?))
                }
                // Une rotation par image, mélangée comme le jeu au pas de 2 ou 4
                // (`RotationAxis::pick`, `rotation_blend`, EXP-047).
                Some(axis) => Some(Rotation::Curve(
                    (0..frames)
                        .map(|f| {
                            Ok(match axis.pick(f) {
                                RotationPick::One(i) => sample(i)?,
                                RotationPick::Half(a, b) => {
                                    rotation_blend(sample(a)?, sample(b)?, 1)
                                }
                                RotationPick::Quarter { near, far } => {
                                    rotation_blend(sample(near)?, sample(far)?, 3)
                                }
                            })
                        })
                        .collect::<Result<_, FormatError>>()?,
                )),
            },
        };
        joints.push(JointTrack {
            translation,
            rotation,
            scale,
            inverse_scale,
        });
    }
    Ok(Clip {
        // Bit 4 des drapeaux de la piste de l'os 1 (`[S + 0x50] & 4`, EXP-025).
        rescale_pelvis: animation.tracks.get(1).is_some_and(|t| t.flags & 4 != 0),
        // Bit 10 des mêmes drapeaux (`[S + 0x50] & 0x400`) : l'échelle de repos des os
        // d'accroche au dessin (EXP-053).
        rest_scales: animation
            .tracks
            .get(1)
            .is_some_and(|t| t.flags & 0x400 != 0),
        // Bit 0 des options de l'animation : interpoler (EXP-025, relevé 9).
        interpolate: animation.options & 1 != 0,
        frame_count: frames,
        joints,
    })
}

/// Les os d'accroche et leur case de la pile, repérés par leur nom comme le fait le jeu
/// (`0x020FAA84`, table `S + 0x3A2C`) `[CRA]` (code lu `0x020FA460`, relevé 11).
const ATTACHMENTS: [(&str, u8); 5] = [
    ("jnt_hijiL", 30),
    ("jnt_hijiR", 29),
    ("jnt_hizaL", 28),
    ("jnt_hizaR", 27),
    ("jnt_senaka", 26),
];

/// Le premier modèle d'un fichier.
fn first_model(rom: &Rom, path: &str) -> Result<Model, AssetError> {
    let bytes = plain_file(rom, path)?;
    read_models(&bytes)
        .map_err(|source| AssetError::Format {
            path: path.to_owned(),
            source,
        })?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(path.to_owned()))
}

/// Ce qu'il faut savoir d'un corps (`SP_07`…) pour poser ses os (`hadron_sim::pose`) : les
/// instructions d'os de son programme d'assemblage, ses os d'accroche (échelle de repos du
/// modèle, 1,0 s'il n'en a pas), la hauteur de repos de son bassin (os 0).
pub fn load_body_rig(rom: &Rom, body: &str) -> Result<BodyRig, AssetError> {
    let model = first_model(rom, &body_model_path(rom, body)?)?;
    // Les instructions d'os, et après lequel chaque morceau est dessiné (EXP-038).
    let mut steps: Vec<BoneStep> = Vec::new();
    let mut draws = Vec::new();
    // L'agrandissement en cours (`agrandit` … `réduit`), appliqué aux morceaux dessinés entre.
    let mut scale = None;
    for command in &model.render_commands {
        match *command {
            RenderCommand::Bone {
                bone,
                parent,
                flags,
                store,
                load,
            } => steps.push(BoneStep {
                joint: bone,
                restore: load,
                store,
                parent,
                flags,
            }),
            // Un « dessine » avant tout os n'a pas de matrice d'os : jamais vu dans un corps.
            RenderCommand::DrawPiece { piece } => {
                if let Some(after_step) = steps.len().checked_sub(1) {
                    draws.push(PieceDraw {
                        after_step,
                        piece,
                        scale,
                    });
                }
            }
            RenderCommand::ScaleUp => scale = Some(model.up_scale),
            RenderCommand::ScaleDown => scale = None,
            // Une reprise de case entre un os et un « dessine » changerait la matrice du
            // morceau : jamais vue dans un corps (`hadron model`), on la refuse.
            RenderCommand::LoadMatrix { .. } => {
                return Err(AssetError::UnsupportedRecipe(body.to_owned()));
            }
            _ => {}
        }
    }
    let attachments = ATTACHMENTS
        .iter()
        .filter_map(|&(name, slot)| {
            let joint = model.bones.iter().position(|b| b.name == name)?;
            Some(Attachment {
                joint: joint as u8,
                slot,
                rest_scale: model.bones[joint].scale.unwrap_or([4096; 3]),
            })
        })
        .collect();
    let pelvis_rest_height = model
        .bones
        .first()
        .and_then(|b| b.translation)
        .map_or(0, |t| t[1]);
    // Le point des yeux : la translation de repos de `jnt_kataR` (`S + 0x3A9C`, EXP-025).
    let eye_offset = model
        .bones
        .iter()
        .find(|b| b.name == "jnt_kataR")
        .and_then(|b| b.translation)
        .unwrap_or([0; 3]);
    Ok(BodyRig {
        steps,
        attachments,
        pelvis_rest_height,
        eye_offset,
        draws,
        // La règle d'échelle du modèle : 1 = Maya, compensation de l'échelle du parent
        // (EXP-053).
        maya: model.scaling_rule == 1,
    })
}

/// Le bout du canon d'un pistolet : la translation de l'os `nul_shot` de son modèle
/// (`model_lo/gun_parts/LGU_BASIC.nsbmdlz` : (0 ; −4,2581 ; 0,7188)).
pub fn load_gun_muzzle(rom: &Rom, model_path: &str) -> Result<[i32; 3], AssetError> {
    let model = first_model(rom, model_path)?;
    model
        .bones
        .iter()
        .find(|b| b.name == "nul_shot")
        .map(|b| b.translation.unwrap_or([0; 3]))
        .ok_or_else(|| AssetError::NoAttachment {
            path: model_path.to_owned(),
            bone: "nul_shot".to_owned(),
        })
}

/// Le modèle du canon du lancement (EXP-034, palier 3, pas 3b2).
pub const CANNON_MODEL: &str = "model_lo/effect/cannonbotDS.nsbmdlz";

/// Le squelette du canon ([`CANNON_MODEL`]) : la translation de repos de `msh_armR`,
/// `msh_canonR` (joueur 1) et de `msh_armL`, `msh_canonL` (joueur 2).
pub fn load_cannon_rig(rom: &Rom) -> Result<hadron_sim::launch::CannonRig, AssetError> {
    let model = first_model(rom, CANNON_MODEL)?;
    let bone = |name: &str| -> Result<[i32; 3], AssetError> {
        model
            .bones
            .iter()
            .find(|b| b.name == name)
            .map(|b| b.translation.unwrap_or([0; 3]))
            .ok_or_else(|| AssetError::NoAttachment {
                path: CANNON_MODEL.to_owned(),
                bone: name.to_owned(),
            })
    };
    Ok(hadron_sim::launch::CannonRig {
        arms: [bone("msh_armR")?, bone("msh_armL")?],
        canons: [bone("msh_canonR")?, bone("msh_canonL")?],
    })
}

/// L'os de la caméra de l'intro, cherché par son nom par le mode 1 d'`UpdateCamera`
/// (chaîne `0x02109728` de l'overlay 2).
pub const INTRO_CAMERA_BONE: &str = "msh_camera";

/// Le trajet de la caméra de l'intro `intro` (`stage001_BEG`, le nom que donne la fiche de
/// l'arène, [`crate::StageLayout::intro`] : il ne suit pas toujours le numéro de l'arène) :
/// le modèle `stage/<intro>.lz/stg.nsbmd` et son animation `stg.nsbca` (même archive). On
/// garde les instructions d'os du programme du modèle jusqu'à celle de [`INTRO_CAMERA_BONE`]
/// comprise.
pub fn load_intro_path(rom: &Rom, intro: &str) -> Result<IntroPath, AssetError> {
    bone_path(
        rom,
        format!("stage/{intro}.lz/stg.nsbmd"),
        format!("stage/{intro}.lz/stg.nsbca"),
    )
}

/// Le modèle de caméra des menus `name` (`CamModelLoad` : `model_hi/camera/<nom>.lz`, `cam.nsbmd`
/// et `cam.nsbca`, l'os `msh_camera`), le trajet de la caméra des pages *Enemy* (EXP-070).
pub fn load_camera_path(rom: &Rom, name: &str) -> Result<IntroPath, AssetError> {
    bone_path(
        rom,
        format!("model_hi/camera/{name}.lz/cam.nsbmd"),
        format!("model_hi/camera/{name}.lz/cam.nsbca"),
    )
}

/// Le trajet d'un os `msh_camera` : le modèle, son animation.
fn bone_path(
    rom: &Rom,
    model_path: String,
    animation_path: String,
) -> Result<IntroPath, AssetError> {
    let model = first_model(rom, &model_path)?;
    let camera = model
        .bones
        .iter()
        .position(|b| b.name == INTRO_CAMERA_BONE)
        .ok_or_else(|| AssetError::NoAttachment {
            path: model_path.clone(),
            bone: INTRO_CAMERA_BONE.to_owned(),
        })?;
    let mut steps = bone_steps(&model);
    if let Some(end) = steps.iter().position(|s| usize::from(s.joint) == camera) {
        steps.truncate(end + 1);
    }
    let bytes = plain_file(rom, &animation_path)?;
    let invalid = |source| AssetError::Format {
        path: animation_path.clone(),
        source,
    };
    let animation = read_animations(&bytes)
        .map_err(invalid)?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(animation_path.clone()))?;
    let clip = clip_from(&animation, &bytes, &model.bones).map_err(invalid)?;
    Ok(IntroPath { steps, clip })
}

/// Les instructions d'os du programme d'un modèle, dans l'ordre.
pub(crate) fn bone_steps(model: &Model) -> Vec<BoneStep> {
    model
        .render_commands
        .iter()
        .filter_map(|command| match *command {
            RenderCommand::Bone {
                bone,
                parent,
                flags,
                store,
                load,
            } => Some(BoneStep {
                joint: bone,
                restore: load,
                store,
                parent,
                flags,
            }),
            _ => None,
        })
        .collect()
}

/// Les animations d'un corps (`SP_07`…), une par case de sa table
/// (`perform/body_motion_lo/<corps>.bin`), pour le modèle nommé par sa fiche
/// ([`body_model_path`]) ; `None` pour une case vide.
pub fn load_body_clips(rom: &Rom, body: &str) -> Result<Vec<Option<Clip>>, AssetError> {
    let model = body_model(rom, body)?;
    body_motion_names(rom, body)?
        .iter()
        .map(|name| {
            if name.is_empty() {
                return Ok(None);
            }
            clip_named(rom, &model, name).map(Some)
        })
        .collect()
}

/// L'animation de l'**état 37** (l'attaque chargée de variante 2, l'attaque en l'air d'`UG_05`)
/// pour le corps `body` : elle n'est pas dans la table du corps (sa case 37 est `DICE_TOP_BS`,
/// qui sert à l'état 38) ; le jeu la charge à part, par le nom écrit en `cmn001 + 0x84`
/// (`ATK_UG05B`), dans la case de l'état 37 (`0x020FAD50`–`0x020FAD7C`)
/// `[CRA][CONFIRMÉ EXP-037]` (code lu ; film `body_UG_05`). `None` si ce fichier manque.
pub fn load_alt_attack_clip(rom: &Rom, body: &str) -> Result<Option<Clip>, AssetError> {
    match alt_attack_name(rom)? {
        Some(name) => clip_named(rom, &body_model(rom, body)?, &name).map(Some),
        None => Ok(None),
    }
}

/// Le nom de l'animation de l'état 37 (`cmn001 + 0x84` : `ATK_UG05B`), si son fichier
/// `model_lo/body_motion/<nom>.nsbcalz` existe (voir [`load_alt_attack_clip`]).
pub fn alt_attack_name(rom: &Rom) -> Result<Option<String>, AssetError> {
    let common: hadron_formats::Common =
        crate::tuning::read_sheet(rom, crate::COMMON_FILE, hadron_formats::COMMON_SIZE)?;
    let end = common
        .air_charge_name
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(common.air_charge_name.len());
    let name = String::from_utf8_lossy(&common.air_charge_name[..end]).into_owned();
    let exists = rom
        .file(&format!("model_lo/body_motion/{name}.nsbcalz"))
        .is_some();
    Ok((!name.is_empty() && exists).then_some(name))
}

/// Le modèle `model_lo` du corps `body` (celui que nomme sa fiche, [`body_model_path`]).
fn body_model(rom: &Rom, body: &str) -> Result<Model, AssetError> {
    let model_path = body_model_path(rom, body)?;
    let model_bytes = plain_file(rom, &model_path)?;
    read_models(&model_bytes)
        .map_err(|source| AssetError::Format {
            path: model_path.clone(),
            source,
        })?
        .into_iter()
        .next()
        .ok_or(AssetError::NoModel(model_path))
}

/// L'animation `model_lo/body_motion/<name>.nsbcalz`, pour les os de `model`.
fn clip_named(rom: &Rom, model: &Model, name: &str) -> Result<Clip, AssetError> {
    let path = format!("model_lo/body_motion/{name}.nsbcalz");
    let invalid = |source| AssetError::Format {
        path: path.clone(),
        source,
    };
    let bytes = plain_file(rom, &path)?;
    let animation = read_animations(&bytes)
        .map_err(invalid)?
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(path.clone()))?;
    clip_from(&animation, &bytes, &model.bones).map_err(invalid)
}
