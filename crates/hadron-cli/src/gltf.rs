//! `hadron gltf` : écrit un modèle NSBMD en glTF binaire (`.glb`), avec ses textures, et
//! sur demande son squelette et ses animations (`--anim`).
//!
//! Outil d'inspection (ouvrir le modèle dans Blender), pas encore le format d'assets du
//! client : ce choix est la décision D-03 (Phase 3, sous-étape 5).
//!
//! Un `.glb` [SOURCE spécification glTF 2.0] =
//! - un texte JSON qui décrit la scène (maillages, matériaux, textures…) ;
//! - un bloc d'octets (« buffer ») avec les données : positions, indices, images PNG.
//!
//! Le JSON désigne des morceaux du buffer en trois étages : un *bufferView* (une tranche
//! d'octets), un *accessor* (comment la lire : des `f32` par 3, des `u32`…), puis un usage
//! (« ces positions », « ces indices »).

use std::io::Cursor;
use std::path::Path;

use anyhow::Context;
use hadron_formats::{
    Affine, AnimationPlayer, Model, Skeleton, TextureFormat, TextureSet, decode_colors,
    decode_texture, fx_to_f32, read_animations, read_models, read_textures,
};
use hadron_rom::Rom;
use serde_json::{Value, json};

/// Constantes de glTF [SOURCE spécification glTF 2.0].
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;
const UNSIGNED_SHORT: u32 = 5123;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const NEAREST: u32 = 9728;
const CLAMP_TO_EDGE: u32 = 33071;
const REPEAT: u32 = 10497;
const MIRRORED_REPEAT: u32 = 33648;

/// Écrit le premier modèle du fichier `path` dans `out` (un `.glb`).
pub fn run(rom: &Rom, path: &str, out: &Path, animations: &[String]) -> anyhow::Result<()> {
    let bytes = crate::plain_file(rom, path)?;
    let models = read_models(&bytes).with_context(|| format!("{path} : modèle illisible"))?;
    let model = models.first().context("aucun modèle dans ce fichier")?;
    let textures =
        read_textures(&bytes).with_context(|| format!("{path} : textures illisibles"))?;

    let mut glb = GlbBuilder::default();
    let materials = glb.add_materials(model, &textures, &bytes)?;
    // Avec des animations : un squelette glTF (os en nœuds) et une « peau ».
    let skeleton = if animations.is_empty() {
        None
    } else {
        Some(
            model
                .skeleton()
                .context("squelette impossible pour ce modèle")?,
        )
    };
    let primitives = glb.add_geometry(model, &materials, skeleton.as_ref());
    let mut nodes = vec![json!({ "name": model.name, "mesh": 0 })];
    let mut scene_nodes = vec![0];
    let (mut skins, mut gltf_animations) = (Vec::new(), Vec::new());
    if let Some(skeleton) = &skeleton {
        let (bone_nodes, roots, skin) = glb.add_skeleton(model, skeleton);
        nodes[0]["skin"] = json!(0);
        nodes.extend(bone_nodes);
        scene_nodes.extend(roots);
        skins.push(skin);
        for animation_path in animations {
            gltf_animations.extend(glb.add_animations(rom, animation_path, model)?);
        }
    }

    let gltf = json!({
        "asset": { "version": "2.0", "generator": "hadron" },
        "extensionsUsed": ["KHR_materials_unlit"],
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "skins": skins,
        "animations": gltf_animations,
        "meshes": [{ "name": model.name, "primitives": primitives }],
        "materials": glb.materials,
        "textures": glb.textures,
        "images": glb.images,
        "samplers": glb.samplers,
        "accessors": glb.accessors,
        "bufferViews": glb.views,
        "buffers": [{ "byteLength": glb.buffer.len() }],
    });
    // glTF interdit les listes vides : on retire celles qui le sont.
    let mut gltf = gltf;
    if let Some(object) = gltf.as_object_mut() {
        object.retain(|_, v| !v.as_array().is_some_and(Vec::is_empty));
    }
    std::fs::write(out, glb.finish(&gltf)?)
        .with_context(|| format!("{} : écriture impossible", out.display()))?;
    println!(
        "{} : {} dessins, {} matériaux, {} images, {} animations → {}",
        model.name,
        primitives_count(&gltf),
        glb.materials.len(),
        glb.images.len(),
        gltf["animations"].as_array().map_or(0, Vec::len),
        out.display()
    );
    Ok(())
}

fn primitives_count(gltf: &Value) -> usize {
    gltf["meshes"][0]["primitives"]
        .as_array()
        .map_or(0, Vec::len)
}

/// Ce qu'on accumule en écrivant : le buffer, et les listes du JSON qui pointent dedans.
#[derive(Default)]
struct GlbBuilder {
    buffer: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    samplers: Vec<Value>,
    textures: Vec<Value>,
    materials: Vec<Value>,
}

/// Pour chaque matériau du modèle : son numéro glTF, et la taille de sa texture (pour
/// convertir les coordonnées de texture, données en texels par la DS).
struct MaterialInfo {
    gltf_index: usize,
    texture_size: Option<(f32, f32)>,
}

impl GlbBuilder {
    /// Ajoute une tranche d'octets au buffer (alignée sur 4 octets) ; rend son numéro.
    fn add_view(&mut self, data: &[u8], target: Option<u32>) -> usize {
        while !self.buffer.len().is_multiple_of(4) {
            self.buffer.push(0);
        }
        let mut view =
            json!({ "buffer": 0, "byteOffset": self.buffer.len(), "byteLength": data.len() });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.buffer.extend_from_slice(data);
        self.views.push(view);
        self.views.len() - 1
    }

    /// Ajoute une liste de `f32` regroupés par `N` (positions : 3, coordonnées : 2).
    fn add_floats<const N: usize>(
        &mut self,
        values: &[[f32; N]],
        kind: &str,
        bounds: bool,
    ) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let view = self.add_view(&bytes, Some(ARRAY_BUFFER));
        let mut accessor = json!({
            "bufferView": view, "componentType": FLOAT, "count": values.len(), "type": kind,
        });
        // Les positions doivent annoncer leurs bornes (exigé par glTF).
        if bounds {
            let min: Vec<f32> = (0..N)
                .map(|k| values.iter().map(|v| v[k]).fold(f32::INFINITY, f32::min))
                .collect();
            let max: Vec<f32> = (0..N)
                .map(|k| {
                    values
                        .iter()
                        .map(|v| v[k])
                        .fold(f32::NEG_INFINITY, f32::max)
                })
                .collect();
            accessor["min"] = json!(min);
            accessor["max"] = json!(max);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// Ajoute une liste d'indices de sommets (`u32`).
    fn add_indices(&mut self, indices: &[u32]) -> usize {
        let bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let view = self.add_view(&bytes, Some(ELEMENT_ARRAY_BUFFER));
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_INT, "count": indices.len(), "type": "SCALAR",
        }));
        self.accessors.len() - 1
    }

    /// Un matériau glTF par matériau du modèle, avec sa texture en PNG dans le buffer.
    fn add_materials(
        &mut self,
        model: &Model,
        set: &TextureSet,
        bytes: &[u8],
    ) -> anyhow::Result<Vec<MaterialInfo>> {
        let mut image_of_texture = vec![None; set.textures.len()];
        let mut infos = Vec::new();
        for (index, material) in model.materials.iter().enumerate() {
            // La texture de ce matériau : celle dont la liste de matériaux le contient.
            let texture = set
                .textures
                .iter()
                .position(|t| t.materials.contains(&(index as u8)));
            let mut gltf_material = json!({
                "name": material.name,
                "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 1.0,
                    "baseColorFactor": [1.0, 1.0, 1.0, f32::from(material.alpha()) / 31.0] },
                "extensions": { "KHR_materials_unlit": {} },
                // Bit 6 : la DS dessine aussi l'envers des faces [DS][SOURCE GBATEK].
                "doubleSided": material.polygon_attr >> 6 & 1 == 1,
            });
            let mut texture_size = None;
            if let Some(t) = texture {
                let info = &set.textures[t];
                // Une image par texture (partagée si plusieurs matériaux l'emploient).
                let image = match image_of_texture[t] {
                    Some(image) => image,
                    None => {
                        let png = texture_png(set, bytes, t)?;
                        let view = self.add_view(&png, None);
                        self.images.push(json!({ "name": info.name, "mimeType": "image/png", "bufferView": view }));
                        image_of_texture[t] = Some(self.images.len() - 1);
                        self.images.len() - 1
                    }
                };
                // Un « sampler » par matériau : la répétition est réglée dans le matériau.
                let wrap = |axis: usize| match (material.repeat()[axis], material.mirror()[axis]) {
                    (false, _) => CLAMP_TO_EDGE,
                    (true, false) => REPEAT,
                    (true, true) => MIRRORED_REPEAT,
                };
                self.samplers.push(json!({
                    "magFilter": NEAREST, "minFilter": NEAREST, "wrapS": wrap(0), "wrapT": wrap(1),
                }));
                self.textures
                    .push(json!({ "source": image, "sampler": self.samplers.len() - 1 }));
                gltf_material["pbrMetallicRoughness"]["baseColorTexture"] =
                    json!({ "index": self.textures.len() - 1 });
                // Transparence : A3I5 a une opacité par pixel ; « couleur 0 transparente »
                // ne fait que des trous (tout ou rien).
                if info.format == TextureFormat::A3I5 || material.alpha() < 31 {
                    gltf_material["alphaMode"] = json!("BLEND");
                } else if info.color0_transparent {
                    gltf_material["alphaMode"] = json!("MASK");
                }
                texture_size = Some((info.width as f32, info.height as f32));
            } else if material.alpha() < 31 {
                gltf_material["alphaMode"] = json!("BLEND");
            }
            self.materials.push(gltf_material);
            infos.push(MaterialInfo {
                gltf_index: self.materials.len() - 1,
                texture_size,
            });
        }
        Ok(infos)
    }

    /// Une primitive glTF par « dessine » du programme : sommets placés, triangles, coordonnées.
    fn add_geometry(
        &mut self,
        model: &Model,
        materials: &[MaterialInfo],
        skeleton: Option<&Skeleton>,
    ) -> Vec<Value> {
        let mut primitives = Vec::new();
        for (draw_index, draw) in model.draw_calls().into_iter().enumerate() {
            let material = draw.material.and_then(|m| materials.get(m));
            let material_of_draw = draw.material.and_then(|m| model.materials.get(m));
            // Coordonnées de texture : la DS les donne en texels (12.4 : 16 = 1 texel) ;
            // glTF les veut entre 0 et 1 sur toute l'image.
            let (width, height) = material.and_then(|m| m.texture_size).unwrap_or((1.0, 1.0));

            let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
            for primitive in &model.pieces[draw.piece].primitives {
                let first = positions.len() as u32;
                for v in &primitive.vertices {
                    let p = draw
                        .matrix
                        .apply(v.position.map(|c| f64::from(fx_to_f32(c))));
                    positions.push(p.map(|c| c as f32));
                    let texcoord = v.texcoord.unwrap_or([0, 0]);
                    uvs.push(match material_of_draw {
                        Some(m) => m.uv(texcoord, width as u32, height as u32),
                        None => [0.0, 0.0],
                    });
                }
                indices.extend(
                    primitive
                        .triangles()
                        .iter()
                        .flatten()
                        .map(|&i| first + i as u32),
                );
            }
            let mut gltf_primitive = json!({
                "attributes": {
                    "POSITION": self.add_floats(&positions, "VEC3", true),
                    "TEXCOORD_0": self.add_floats(&uvs, "VEC2", false),
                },
                "indices": self.add_indices(&indices),
            });
            if let Some(material) = material {
                gltf_primitive["material"] = json!(material.gltf_index);
            }
            // Chaque sommet suit à 100 % l'os de son dessin (pas de « skinning » dans CRA) ;
            // un dessin sans os suit la racine fixe (numéro `bones.len()`).
            if let Some(skeleton) = skeleton {
                let joint = skeleton.draws[draw_index].0.unwrap_or(model.bones.len()) as u16;
                let joints = vec![[joint, 0, 0, 0]; positions.len()];
                let weights = vec![[1.0f32, 0.0, 0.0, 0.0]; positions.len()];
                gltf_primitive["attributes"]["JOINTS_0"] = json!(self.add_joints(&joints));
                gltf_primitive["attributes"]["WEIGHTS_0"] =
                    json!(self.add_floats(&weights, "VEC4", false));
            }
            primitives.push(gltf_primitive);
        }
        primitives
    }

    /// Assemble le `.glb` : en-tête de 12 octets, bloc JSON, bloc binaire, chacun complété
    /// à un multiple de 4 octets (espaces pour le JSON, zéros pour le binaire).
    fn finish(&self, gltf: &Value) -> anyhow::Result<Vec<u8>> {
        let mut json_bytes = serde_json::to_vec(gltf)?;
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let mut bin = self.buffer.clone();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes()); // version 2
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json_bytes);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        Ok(out)
    }
}

/// Une texture décodée, encodée en PNG en mémoire.
fn texture_png(set: &TextureSet, bytes: &[u8], index: usize) -> anyhow::Result<Vec<u8>> {
    let texture = &set.textures[index];
    let palette = texture
        .palette
        .map(|p| &set.palettes[p])
        .with_context(|| format!("{} : aucune palette", texture.name))?;
    let colors = decode_colors(
        set.palette_bytes(bytes, palette)
            .context("palette hors du fichier")?,
    );
    let pixels = set
        .texture_bytes(bytes, texture)
        .context("pixels hors du fichier")?;
    let rgba = decode_texture(texture, pixels, &colors)?;
    let image = image::RgbaImage::from_raw(texture.width, texture.height, rgba.concat())
        .context("taille d'image incohérente")?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

/// Un quaternion `[x, y, z, w]` (la forme des rotations dans glTF) à partir d'une matrice de
/// rotation `m[ligne][colonne]` (méthode classique de Shepperd : on part du plus grand des
/// quatre termes pour éviter de diviser par un nombre presque nul) [SOURCE mathématiques].
fn quaternion(m: [[f64; 3]; 3]) -> [f32; 4] {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        ]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        ]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        ]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        ]
    };
    let norm = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| (v / norm) as f32)
}

/// Rotation et échelle en forme glTF. Une « rotation » de déterminant négatif est en fait un
/// miroir, qu'un quaternion ne sait pas représenter : on retourne alors l'axe x de la
/// rotation et on met le signe dans l'échelle (`R × S` reste le même).
fn rotation_and_scale(mut r: [[f64; 3]; 3], mut s: [f64; 3]) -> ([f32; 4], [f32; 3]) {
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    if det < 0.0 {
        for row in &mut r {
            row[0] = -row[0];
        }
        s[0] = -s[0];
    }
    (quaternion(r), s.map(|v| v as f32))
}

/// Une matrice affine en `MAT4` glTF : 16 nombres, **colonne par colonne**.
fn mat4(a: &Affine) -> [f32; 16] {
    let m = &a.m;
    [
        m[0][0], m[1][0], m[2][0], 0.0, m[0][1], m[1][1], m[2][1], 0.0, m[0][2], m[1][2], m[2][2],
        0.0, a.t[0], a.t[1], a.t[2], 1.0,
    ]
    .map(|v| v as f32)
}

impl GlbBuilder {
    /// Ajoute une liste de `u16` regroupés par 4 (les numéros d'os des sommets).
    fn add_joints(&mut self, values: &[[u16; 4]]) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.add_view(&bytes, Some(ARRAY_BUFFER));
        self.accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_SHORT, "count": values.len(), "type": "VEC4",
        }));
        self.accessors.len() - 1
    }

    /// Les os en nœuds glTF (nœud `1 + numéro`, plus un nœud « racine » fixe pour les dessins
    /// qui ne suivent aucun os), et la « peau » qui y accroche les sommets.
    ///
    /// Rend (nœuds, nœuds sans parent, peau).
    fn add_skeleton(
        &mut self,
        model: &Model,
        skeleton: &Skeleton,
    ) -> (Vec<Value>, Vec<usize>, Value) {
        let n = model.bones.len();
        let mut children = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (bone, parent) in skeleton.parents.iter().enumerate() {
            match parent {
                Some(p) if *p != bone => children[*p].push(1 + bone),
                _ => roots.push(1 + bone),
            }
        }
        roots.push(1 + n); // la racine fixe

        let fx = |v: i32| f64::from(fx_to_f32(v));
        let mut nodes = Vec::new();
        for (bone, b) in model.bones.iter().enumerate() {
            let t = b.translation.map_or([0.0; 3], |v| v.map(fx));
            let r = b
                .rotation
                .as_ref()
                .and_then(|r| r.to_matrix())
                .map_or(Affine::IDENTITY.m, |m| m.map(|row| row.map(f64::from)));
            let s = b.scale.map_or([1.0; 3], |v| v.map(fx));
            let (rotation, scale) = rotation_and_scale(r, s);
            let mut node = json!({
                "name": b.name,
                "translation": t.map(|v| v as f32),
                "rotation": rotation,
                "scale": scale,
            });
            if !children[bone].is_empty() {
                node["children"] = json!(children[bone]);
            }
            nodes.push(node);
        }
        nodes.push(json!({ "name": "racine_hadron" }));

        // Matrices « de liaison inverses » : défont la place de repos de chaque os, pour que
        // les sommets (écrits déjà placés) suivent ensuite l'os animé.
        let locals: Vec<Affine> = model.bones.iter().map(Affine::from_bone).collect();
        let world = skeleton.world_matrices(&locals);
        let mut inverse: Vec<[f32; 16]> = world
            .iter()
            .map(|w| mat4(&w.inverse().unwrap_or(Affine::IDENTITY)))
            .collect();
        inverse.push(mat4(&Affine::IDENTITY));
        let bytes: Vec<u8> = inverse
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let view = self.add_view(&bytes, None);
        self.accessors.push(json!({
            "bufferView": view, "componentType": FLOAT, "count": inverse.len(), "type": "MAT4",
        }));
        let skin = json!({
            "joints": (1..=n + 1).collect::<Vec<_>>(),
            "inverseBindMatrices": self.accessors.len() - 1,
        });
        (nodes, roots, skin)
    }

    /// Les animations d'un fichier `BCA0` de la ROM, en animations glTF : pour chaque os,
    /// déplacement, rotation et échelle à **chaque image** (60 images par seconde).
    fn add_animations(
        &mut self,
        rom: &Rom,
        path: &str,
        model: &Model,
    ) -> anyhow::Result<Vec<Value>> {
        let bytes = crate::plain_file(rom, path)?;
        let mut out = Vec::new();
        for animation in
            read_animations(&bytes).with_context(|| format!("{path} : animation illisible"))?
        {
            if animation.tracks.len() != model.bones.len() {
                eprintln!(
                    "{} : {} pistes pour {} os, animation sautée",
                    animation.name,
                    animation.tracks.len(),
                    model.bones.len()
                );
                continue;
            }
            let player = AnimationPlayer::new(&animation, &bytes)?;
            let frames = player.frame_count();
            let times: Vec<[f32; 1]> = (0..frames).map(|f| [f32::from(f) / 60.0]).collect();
            let input = self.add_floats(&times, "SCALAR", true);
            let (mut samplers, mut channels) = (Vec::new(), Vec::new());
            for (index, bone) in model.bones.iter().enumerate() {
                let (mut t, mut r, mut s) = (Vec::new(), Vec::new(), Vec::new());
                for frame in 0..frames {
                    let parts = player.bone_parts(index, bone, frame)?;
                    let (rotation, scale) = rotation_and_scale(parts.rotation, parts.scale);
                    t.push(parts.translation.map(|v| v as f32));
                    r.push(rotation);
                    s.push(scale);
                }
                for (path, output) in [
                    ("translation", self.add_floats(&t, "VEC3", false)),
                    ("rotation", self.add_floats(&r, "VEC4", false)),
                    ("scale", self.add_floats(&s, "VEC3", false)),
                ] {
                    samplers.push(
                        json!({ "input": input, "output": output, "interpolation": "LINEAR" }),
                    );
                    channels.push(json!({
                        "sampler": samplers.len() - 1,
                        "target": { "node": 1 + index, "path": path },
                    }));
                }
            }
            out.push(json!({ "name": animation.name, "samplers": samplers, "channels": channels }));
        }
        Ok(out)
    }
}
