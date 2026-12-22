//! Les animations (`BCA0`) de la vraie ROM USA, puis comparées au glTF animé d'apicula.
//!
//! Référence : `out/apicula-anim/BB_01/BB_01.glb`, produit par `apicula convert` sur
//! `extracted/apicula/BB_01.nsbmd` et les 42 fichiers `*_BB.nsbca`.
//! Sans ROM ou sans référence, chaque test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_formats::{
    Affine, AnimationPlayer, Axis, Channel, Part, ScaleChannel, fx_to_f32, read_animations,
    read_models,
};
use hadron_rom::{LZ10_MAGIC, NARC_MAGIC, Narc, decompress_lz10};
use serde_json::Value;

use crate::files::{repo_root, rom};

fn unwrap_lz10(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&LZ10_MAGIC)
        && let Ok(plain) = decompress_lz10(data)
    {
        return plain;
    }
    data.to_vec()
}

#[test]
fn every_animation_reads() {
    let Some(rom) = rom() else {
        return;
    };
    let (mut files, mut animations, mut tracks) = (0, 0, 0);
    let mut check = |path: &str, data: &[u8]| {
        let list = read_animations(data).unwrap_or_else(|e| panic!("{path} : {e}"));
        files += 1;
        for animation in &list {
            for (i, track) in animation.tracks.iter().enumerate() {
                // La piste n° i est celle de l'os n° i.
                assert_eq!(usize::from(track.bone), i, "{path} : piste {i}");
            }
            animations += 1;
            tracks += animation.tracks.len();
        }
    };
    for file in rom.files() {
        let data = unwrap_lz10(file.data);
        if data.starts_with(b"BCA0") {
            check(file.path, &data);
        } else if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data)
        {
            for inner in narc.files() {
                let inner_data = unwrap_lz10(inner.data);
                if inner_data.starts_with(b"BCA0") {
                    check(&format!("{}/{}", file.path, inner.path), &inner_data);
                }
            }
        }
    }
    eprintln!("{files} fichiers, {animations} animations, {tracks} pistes");
    assert!(animations > 900, "{animations} animations");
}

/// Le JSON et le bloc binaire d'un `.glb` [SOURCE spécification glTF 2.0].
fn glb(bytes: &[u8]) -> (Value, &[u8]) {
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
    (json, &bytes[20 + len + 8..])
}

/// Les valeurs d'un accesseur de `f32` regroupés par `N`.
fn floats<const N: usize>(json: &Value, bin: &[u8], index: usize) -> Vec<[f32; N]> {
    let accessor = &json["accessors"][index];
    let view = &json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
        + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"].as_u64().unwrap_or(4 * N as u64) as usize;
    (0..accessor["count"].as_u64().unwrap() as usize)
        .map(|i| {
            std::array::from_fn(|k| {
                let p = start + i * stride + 4 * k;
                f32::from_le_bytes(bin[p..p + 4].try_into().unwrap())
            })
        })
        .collect()
}

/// Les trois valeurs si elles sont toutes constantes, sinon `None` (une courbe : étape 3.2).
fn all_constant(values: [Option<f32>; 3]) -> Option<[f32; 3]> {
    Some([values[0]?, values[1]?, values[2]?])
}

#[test]
fn constant_values_match_apicula() {
    let dir = repo_root().join("extracted/apicula");
    let Ok(reference) = std::fs::read(repo_root().join("out/apicula-anim/BB_01/BB_01.glb")) else {
        eprintln!("référence apicula absente : test ignoré.");
        return;
    };
    let model = &read_models(&std::fs::read(dir.join("BB_01.nsbmd")).unwrap()).unwrap()[0];
    let (json, bin) = glb(&reference);
    let nodes: Vec<&str> = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap_or(""))
        .collect();
    let bone_of: HashMap<&str, usize> = model
        .bones
        .iter()
        .enumerate()
        .map(|(i, b)| (b.name.as_str(), i))
        .collect();

    let (mut animations, mut checked, mut curves) = (0, 0, 0);
    let mut differences = Vec::new();
    for gltf_animation in json["animations"].as_array().unwrap() {
        let name = gltf_animation["name"].as_str().unwrap();
        let bytes = std::fs::read(dir.join(format!("{name}.nsbca"))).unwrap();
        let animation = &read_animations(&bytes).unwrap()[0];
        animations += 1;
        for channel in gltf_animation["channels"].as_array().unwrap() {
            let node = nodes[channel["target"]["node"].as_u64().unwrap() as usize];
            let path = channel["target"]["path"].as_str().unwrap();
            let sampler_index = channel["sampler"].as_u64().unwrap() as usize;
            let output = gltf_animation["samplers"][sampler_index]["output"]
                .as_u64()
                .unwrap();
            let bone = bone_of[node];
            let track = &animation.tracks[bone];
            let model_bone = &model.bones[bone];

            // Ce que nous attendons à chaque image, quand la valeur ne varie pas.
            let expected = match path {
                "translation" => match &track.translation {
                    Part::Identity => Some([0.0; 3]),
                    Part::FromModel => {
                        Some(model_bone.translation.unwrap_or([0; 3]).map(fx_to_f32))
                    }
                    Part::Values(axes) => all_constant(axes.map(|c| match c {
                        Channel::Constant(v) => Some(fx_to_f32(v)),
                        Channel::Curve(_) => None,
                    })),
                },
                "scale" => match &track.scale {
                    Part::Identity => Some([1.0; 3]),
                    Part::FromModel => Some(model_bone.scale.unwrap_or([4096; 3]).map(fx_to_f32)),
                    Part::Values(axes) => all_constant(axes.map(|c| match c {
                        ScaleChannel::Constant { value, .. } => Some(fx_to_f32(value)),
                        ScaleChannel::Curve(_) => None,
                    })),
                },
                _ => None, // rotations : étape 3.3
            };
            let Some(expected) = expected else {
                curves += 1;
                continue;
            };
            let values = floats::<3>(&json, bin, output as usize);
            // apicula écrit 2e-6 à la place d'une échelle nulle (voir rom_models.rs).
            let same = |v: &[f32; 3]| {
                (0..3).all(|k| {
                    (v[k] - expected[k]).abs() < 1e-6 || (expected[k] == 0.0 && v[k] == 2e-6)
                })
            };
            if let Some(frame) = values.iter().position(|v| !same(v)) {
                differences.push(format!(
                    "{name} {node} {path} image {frame} : {:?} / attendu {expected:?} ({:#06x})",
                    values[frame], track.flags
                ));
            }
            checked += 1;
        }
    }
    eprintln!(
        "{animations} animations, {checked} canaux constants comparés, \
         {curves} canaux variables (étapes 3.2 et 3.3), {} écarts",
        differences.len()
    );
    assert!(
        differences.is_empty(),
        "écarts : {:#?}",
        &differences[..differences.len().min(8)]
    );
    assert!(checked > 50, "trop peu de canaux comparés : {checked}");
}

/// Compare, image par image, les déplacements et échelles **variables** d'un modèle animé par
/// apicula ; rend (canaux comparés, plus grand écart, description du plus grand écart).
fn compare_curves(model_name: &str, glb_path: &str) -> Option<(usize, f64, String)> {
    let dir = repo_root().join("extracted/apicula");
    let reference = std::fs::read(repo_root().join(glb_path)).ok()?;
    let model =
        &read_models(&std::fs::read(dir.join(format!("{model_name}.nsbmd"))).unwrap()).unwrap()[0];
    let (json, bin) = glb(&reference);
    let nodes: Vec<&str> = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap_or(""))
        .collect();
    let (mut channels, mut worst, mut worst_text) = (0, 0.0f64, String::new());
    for gltf_animation in json["animations"].as_array().unwrap() {
        let name = gltf_animation["name"].as_str().unwrap();
        let bytes = std::fs::read(dir.join(format!("{name}.nsbca"))).unwrap();
        let animation = &read_animations(&bytes).unwrap()[0];
        for channel in gltf_animation["channels"].as_array().unwrap() {
            let node = nodes[channel["target"]["node"].as_u64().unwrap() as usize];
            let path = channel["target"]["path"].as_str().unwrap();
            let Some(bone) = model.bones.iter().position(|b| b.name == node) else {
                continue;
            };
            let track = &animation.tracks[bone];
            let axes = match path {
                "translation" => animation.translation_axes(&bytes, track).unwrap(),
                "scale" => animation.scale_axes(&bytes, track).unwrap(),
                _ => None,
            };
            // Seulement les canaux qui ont au moins une courbe (les constants : test précédent).
            let Some(axes) = axes.filter(|a| a.iter().any(|x| matches!(x, Axis::Samples { .. })))
            else {
                continue;
            };
            let sampler =
                &gltf_animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
            let times = floats::<1>(&json, bin, sampler["input"].as_u64().unwrap() as usize);
            let values = floats::<3>(&json, bin, sampler["output"].as_u64().unwrap() as usize);
            for (time, value) in times.iter().zip(&values) {
                // apicula compte le temps en secondes, à 60 images par seconde.
                let frame = (f64::from(time[0]) * 60.0).round() as u16;
                for k in 0..3 {
                    let gap = (axes[k].at(frame) - f64::from(value[k])).abs();
                    if gap > worst {
                        worst = gap;
                        worst_text =
                            format!("{name} {node} {path} {} image {frame}", ["x", "y", "z"][k]);
                    }
                }
            }
            channels += 1;
        }
    }
    Some((channels, worst, worst_text))
}

#[test]
fn curves_match_apicula() {
    // Les animations de Robo : un échantillon par image ; on exige l'égalité.
    let Some((channels, worst, text)) = compare_curves("BB_01", "out/apicula-anim/BB_01/BB_01.glb")
    else {
        eprintln!("référence apicula absente : test ignoré.");
        return;
    };
    eprintln!("BB_01 : {channels} canaux variables, plus grand écart {worst:.2e} ({text})");
    assert!(worst < 1e-5, "écart {worst} : {text}");
    assert!(channels >= 60, "trop peu de canaux : {channels}");
}

/// La règle d'apicula pour les pas de 2 et 4 : les échantillons sont répartis uniformément de
/// l'image 0 à l'image « fin − 1 » (et non posés aux images 0, pas, 2 × pas… comme nous le
/// faisons). Elle reproduit ses valeurs ; laquelle est celle de la DS : H-025.
fn apicula_stretched(axis: &Axis, frame: u16) -> f64 {
    match axis {
        Axis::Samples {
            values,
            step,
            start,
            last_interpolated,
            ..
        } if *step > 1 && values.len() > 1 => {
            // Les échantillons de la courbe seulement (pas ceux que le jeu lit au-delà).
            let values = &values[..usize::from((last_interpolated - start) / step)];
            let end = values.len() as f64 * f64::from(*step);
            let position = f64::from(frame) * (values.len() as f64 - 1.0) / (end - 1.0);
            let (index, rest) = (position.floor() as usize, position.fract());
            let value = |i: usize| f64::from(values[i.min(values.len() - 1)]) / 4096.0;
            value(index) + (value(index + 1) - value(index)) * rest
        }
        _ => axis.at(frame),
    }
}

#[test]
fn stepped_curves_follow_apicula_stretched_rule() {
    let dir = repo_root().join("extracted/apicula");
    let Ok(reference) = std::fs::read(repo_root().join("out/apicula-anim/DIO07_2/DIO07_2.glb"))
    else {
        eprintln!("référence apicula absente : test ignoré.");
        return;
    };
    let model = &read_models(&std::fs::read(dir.join("DIO07_2.nsbmd")).unwrap()).unwrap()[0];
    let bytes = std::fs::read(dir.join("DIO07_2.nsbca")).unwrap();
    let animation = &read_animations(&bytes).unwrap()[0];
    let (json, bin) = glb(&reference);
    let gltf_animation = &json["animations"][0];
    let (mut channels, mut ours_worst, mut stretched_worst) = (0, 0.0f64, 0.0f64);
    for channel in gltf_animation["channels"].as_array().unwrap() {
        let node = json["nodes"][channel["target"]["node"].as_u64().unwrap() as usize]["name"]
            .as_str()
            .unwrap();
        let Some(bone) = model.bones.iter().position(|b| b.name == node) else {
            continue;
        };
        let track = &animation.tracks[bone];
        let axes = match channel["target"]["path"].as_str().unwrap() {
            "translation" => animation.translation_axes(&bytes, track).unwrap(),
            "scale" => animation.scale_axes(&bytes, track).unwrap(),
            _ => None,
        };
        let Some(axes) = axes else {
            continue;
        };
        let sampler = &gltf_animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
        let times = floats::<1>(&json, bin, sampler["input"].as_u64().unwrap() as usize);
        let values = floats::<3>(&json, bin, sampler["output"].as_u64().unwrap() as usize);
        for (time, value) in times.iter().zip(&values) {
            let frame = (f64::from(time[0]) * 60.0).round() as u16;
            for k in 0..3 {
                let theirs = f64::from(value[k]);
                ours_worst = ours_worst.max((axes[k].at(frame) - theirs).abs());
                stretched_worst =
                    stretched_worst.max((apicula_stretched(&axes[k], frame) - theirs).abs());
            }
        }
        channels += 1;
    }
    eprintln!(
        "DIO07_2 (pas de 2) : {channels} canaux ; écart avec notre règle {ours_worst:.2e}, avec la règle « étirée » d'apicula {stretched_worst:.2e}"
    );
    // L'écart est entièrement expliqué par la règle d'apicula.
    assert!(
        stretched_worst < 1e-5,
        "règle d'apicula : écart {stretched_worst}"
    );
    assert!(channels > 10);
}

/// Matrice de rotation d'un quaternion glTF `[x, y, z, w]` [SOURCE spécification glTF 2.0].
fn quaternion_matrix(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

#[test]
fn rotations_match_apicula() {
    let dir = repo_root().join("extracted/apicula");
    let Ok(reference) = std::fs::read(repo_root().join("out/apicula-anim/BB_01/BB_01.glb")) else {
        eprintln!("référence apicula absente : test ignoré.");
        return;
    };
    let model = &read_models(&std::fs::read(dir.join("BB_01.nsbmd")).unwrap()).unwrap()[0];
    let (json, bin) = glb(&reference);
    let nodes: Vec<&str> = json["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["name"].as_str().unwrap_or(""))
        .collect();
    let (mut samples, mut pivots, mut matrices, mut worst) = (0, 0, 0, 0.0f32);
    let mut differences = Vec::new();
    for gltf_animation in json["animations"].as_array().unwrap() {
        let name = gltf_animation["name"].as_str().unwrap();
        let bytes = std::fs::read(dir.join(format!("{name}.nsbca"))).unwrap();
        let animation = &read_animations(&bytes).unwrap()[0];
        for channel in gltf_animation["channels"].as_array().unwrap() {
            if channel["target"]["path"] != "rotation" {
                continue;
            }
            let node = nodes[channel["target"]["node"].as_u64().unwrap() as usize];
            let Some(bone) = model.bones.iter().position(|b| b.name == node) else {
                continue;
            };
            let Some(axis) = animation
                .rotation_axis(&bytes, &animation.tracks[bone])
                .unwrap()
            else {
                continue;
            };
            let sampler =
                &gltf_animation["samplers"][channel["sampler"].as_u64().unwrap() as usize];
            let times = floats::<1>(&json, bin, sampler["input"].as_u64().unwrap() as usize);
            let values = floats::<4>(&json, bin, sampler["output"].as_u64().unwrap() as usize);
            for (time, q) in times.iter().zip(&values) {
                let frame = (f64::from(time[0]) * 60.0).round() as u16;
                let index = axis.index_at(frame);
                let ours = animation.rotation_matrix(&bytes, index).unwrap();
                let theirs = quaternion_matrix(*q);
                // Tolérance : apicula tire un quaternion d'une matrice arrondie (voir rom_models.rs).
                let gap = (0..3)
                    .flat_map(|r| (0..3).map(move |c| (r, c)))
                    .map(|(r, c)| (ours[r][c] - theirs[r][c]).abs())
                    .fold(0.0, f32::max);
                worst = worst.max(gap);
                if gap > 2e-3 && differences.len() < 5 {
                    differences.push(format!("{name} {node} image {frame} : écart {gap}"));
                }
                samples += 1;
                if index & 0x8000 != 0 {
                    pivots += 1;
                } else {
                    matrices += 1;
                }
            }
        }
    }
    eprintln!(
        "{samples} rotations ({pivots} compressées, {matrices} matrices), plus grand écart {worst:.1e}"
    );
    assert!(differences.is_empty(), "écarts : {differences:#?}");
    assert!(
        pivots > 2_000 && matrices > 5_000,
        "trop peu de rotations comparées"
    );
}

/// Le plus grand écart entre deux listes de matrices (coefficients et déplacements).
fn matrices_gap(a: &[hadron_formats::Affine], b: &[hadron_formats::Affine]) -> f64 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| {
            let m = (0..3).flat_map(move |i| (0..3).map(move |j| (x.m[i][j] - y.m[i][j]).abs()));
            let t = (0..3).map(move |i| (x.t[i] - y.t[i]).abs());
            m.chain(t).collect::<Vec<_>>()
        })
        .fold(0.0, f64::max)
}

#[test]
fn skeleton_reproduces_rest_pose_of_every_model() {
    let Some(rom) = rom() else {
        return;
    };
    let (mut models, mut refused, mut worst) = (0, Vec::new(), 0.0f64);
    let mut check = |path: &str, data: &[u8]| {
        for model in read_models(data).unwrap() {
            models += 1;
            let skeleton = match model.skeleton() {
                Ok(s) => s,
                Err(e) => {
                    refused.push(format!("{path} : {e}"));
                    continue;
                }
            };
            let locals: Vec<_> = model.bones.iter().map(Affine::from_bone).collect();
            let program: Vec<_> = model.draw_calls().iter().map(|d| d.matrix).collect();
            worst = worst.max(matrices_gap(&skeleton.draw_matrices(&locals), &program));
        }
    };
    for file in rom.files() {
        let data = unwrap_lz10(file.data);
        if data.starts_with(b"BMD0") {
            check(file.path, &data);
        } else if data.starts_with(NARC_MAGIC)
            && let Ok(narc) = Narc::from_bytes(data)
        {
            for inner in narc.files() {
                let inner_data = unwrap_lz10(inner.data);
                if inner_data.starts_with(b"BMD0") {
                    check(&format!("{}/{}", file.path, inner.path), &inner_data);
                }
            }
        }
    }
    eprintln!(
        "{models} modèles, {} refusés {refused:?}, plus grand écart {worst:.1e}",
        refused.len()
    );
    assert!(worst < 1e-9, "écart {worst}");
    assert!(models > 1_500);
}

#[test]
fn skeleton_reproduces_every_animated_frame() {
    let dir = repo_root().join("extracted/apicula");
    let Ok(model_bytes) = std::fs::read(dir.join("BB_01.nsbmd")) else {
        eprintln!("modèles d'apicula absents : test ignoré.");
        return;
    };
    let model = &read_models(&model_bytes).unwrap()[0];
    let skeleton = model.skeleton().unwrap();
    let (mut animations, mut frames, mut worst) = (0, 0, 0.0f64);
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with("_BB.nsbca") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let animation = &read_animations(&bytes).unwrap()[0];
        if animation.tracks.len() != model.bones.len() {
            continue; // les animations des corps « hi » (27 os)
        }
        let player = AnimationPlayer::new(animation, &bytes).unwrap();
        for frame in 0..player.frame_count() {
            let locals: Vec<_> = model
                .bones
                .iter()
                .enumerate()
                .map(|(i, bone)| player.bone_transform(i, bone, frame).unwrap())
                .collect();
            let program: Vec<_> = model
                .draw_calls_with(|i, _| locals[i])
                .iter()
                .map(|d| d.matrix)
                .collect();
            worst = worst.max(matrices_gap(&skeleton.draw_matrices(&locals), &program));
            frames += 1;
        }
        animations += 1;
    }
    eprintln!("BB_01 : {animations} animations, {frames} images, plus grand écart {worst:.1e}");
    assert!(worst < 1e-9, "écart {worst}");
    assert!(animations >= 39);
}
