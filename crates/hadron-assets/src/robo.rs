//! Un Robo « prêt à afficher » : sommets en pose de repos, images, mouvements des os.
//!
//! Image : on prépare les ingrédients une fois, et le moteur n'a plus qu'à « cuisiner ».
//! Tout vient de nos décodeurs (`hadron-formats`) ; rien n'est propre à un moteur ici.

use hadron_formats::{
    Affine, AnimationPlayer, BODY_SIZE, BOMB_SIZE, Body, Bomb, FormatError, GUN_SIZE, Gun,
    LEG_SIZE, Leg, Model, POD_SIZE, Pod, Skeleton, TextureFormat, decode_colors, decode_texture,
    fx_to_f32, read_animations, read_models, read_textures,
};
use hadron_rom::Rom;

use crate::tuning::read_sheet;
use crate::{AssetError, plain_file};

/// Fabrique l'erreur « décodeur refusé » pour le fichier `path` (à passer à `map_err`).
fn format_error(path: &str) -> impl Fn(FormatError) -> AssetError + '_ {
    move |source| AssetError::Format {
        path: path.to_owned(),
        source,
    }
}

/// Un Robo prêt à afficher.
#[derive(Debug, Clone)]
pub struct RoboScene {
    pub name: String,
    /// Un morceau par « dessine » du programme du modèle.
    pub parts: Vec<ScenePart>,
    pub textures: Vec<SceneTexture>,
    /// Nombre d'os, plus un : le dernier est une racine fixe (dessins sans os).
    pub joint_count: usize,
    /// Le nom de chaque os, dans l'ordre des os (le dernier « os », la racine ajoutée, n'en
    /// a pas) : pour retrouver une pièce mobile du décor (`msh_push1`…).
    pub joint_names: Vec<String>,
    /// Hauteur de l'os racine (l'os 0) au repos : 7,4397 pour `SP_07` (= `[Robo + 0x324]`).
    pub rest_root_height: f32,
    pub animations: Vec<SceneAnimation>,
}

/// Un morceau : ses sommets (déjà en pose de repos), ses triangles, sa peinture.
#[derive(Debug, Clone)]
pub struct ScenePart {
    pub vertices: Vec<SceneVertex>,
    /// Trois numéros de sommets par triangle.
    pub indices: Vec<u32>,
    /// Numéro dans `RoboScene::textures`, s'il y en a une.
    pub texture: Option<usize>,
    pub blend: Blend,
    /// Répétition de la texture sur s et t.
    pub wrap: [Wrap; 2],
    /// Dessiner aussi l'envers des faces.
    pub double_sided: bool,
    /// Le nom de l'os que ce morceau suit (`msh_area`, `msh_obj1`… dans une arène) ; vide
    /// pour un morceau sans os.
    pub bone: String,
}

/// Un sommet : position (pose de repos), coordonnée de texture (0 à 1), os qu'il suit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub joint: u32,
}

/// Comment un morceau se mélange à ce qui est derrière lui.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// Opaque.
    Opaque,
    /// Des trous nets (« couleur 0 transparente »).
    Mask,
    /// Transparence progressive (A3I5, ou matériau translucide).
    Blend,
}

/// Ce que fait la texture au-delà de ses bords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wrap {
    Clamp,
    Repeat,
    Mirror,
}

/// Une image RGBA, 4 octets par pixel, ligne par ligne.
#[derive(Debug, Clone)]
pub struct SceneTexture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Une animation : pour chaque image, une matrice par os.
///
/// La matrice de l'os `j` à l'image `f` emmène un sommet de sa **position de repos** à sa
/// **position animée** : `monde animé(j) × inverse(monde au repos(j))`. Un prototype n'a
/// donc qu'à calculer `matrice[joint] × position` pour chaque sommet.
#[derive(Debug, Clone)]
pub struct SceneAnimation {
    pub name: String,
    /// `frames[f][j]` : matrice 4×4, rangée **colonne par colonne** (l'ordre qu'attendent
    /// les cartes graphiques et glTF).
    pub frames: Vec<Vec<[f32; 16]>>,
    /// Hauteur de l'os racine (l'os 0, `jnt_base` des corps) à chaque image, dans le repère
    /// du modèle. Le jeu s'en sert pour adapter les animations communes au corps (H-036).
    pub root_heights: Vec<f32>,
    /// Le jeu corrige le bassin pour cette animation : bit 4 des drapeaux de la piste de
    /// l'os 1 (`[S + 0x50] & 4`, EXP-025) ; éteint pour les animations qui déplacent elles-mêmes
    /// `jnt_kosi` (transformations de `SP_03`).
    pub rescale_pelvis: bool,
}

impl RoboScene {
    /// La boîte `(min, max)` qui contient le Robo dans **toutes ses poses** : le repos, et
    /// chaque image de chaque animation chargée. Sert à cadrer une caméra.
    ///
    /// Toutes les poses, car elles diffèrent beaucoup : sur `BB_01`, le repos flotte entre
    /// 4,3 et 15,6 de hauteur, alors qu'en pleine course le Robo descend vers 0 et se penche
    /// loin vers l'avant.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        let identity = column_major(&Affine::IDENTITY);
        // `None` : le repos (aucune matrice d'os) ; `Some(image)` : une image d'animation.
        let rest = std::iter::once(None);
        let frames = self.animations.iter().flat_map(|a| &a.frames).map(Some);
        for pose in rest.chain(frames) {
            for v in self.parts.iter().flat_map(|p| &p.vertices) {
                let m = pose.map_or(&identity, |matrices| &matrices[v.joint as usize]);
                let p = v.position;
                for r in 0..3 {
                    let c = m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r];
                    min[r] = min[r].min(c);
                    max[r] = max[r].max(c);
                }
            }
        }
        (min, max)
    }
}

/// Charge le Robo `model_path` de la ROM, avec les animations `animation_paths`.
///
/// Les chemins peuvent désigner un fichier rangé dans une archive NARC
/// (`diorama/DIO00_4.lz/dio.nsbmd`). Une animation dont le nombre de pistes ne correspond pas
/// au nombre d'os du modèle est sautée.
pub fn load_robo(
    rom: &Rom,
    model_path: &str,
    animation_paths: &[&str],
) -> Result<RoboScene, AssetError> {
    let loaded = load_model(rom, model_path)?;
    let mut scene = loaded.scene;
    for path in animation_paths {
        scene
            .animations
            .extend(load_animations(rom, path, &loaded.model, &loaded.skeleton)?);
    }
    Ok(scene)
}

/// Le type d'une pièce : c'est lui, et non le nom de ses os, qui choisit où le jeu l'accroche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    Legs,
    Gun,
    Bomb,
    Pod,
}

impl PartKind {
    /// L'os du corps qui porte toute la pièce, ou `None` pour les jambes (un os par genou).
    ///
    /// Le jeu range la matrice de ces os du corps dans des cases fixes de la pile (`0x020FA460` :
    /// `jnt_hijiL` → 30, `jnt_hijiR` → 29, `jnt_senaka` → 26), puis dessine chaque pièce depuis
    /// la case de son type (`0x020FA7E4` : bombe → 30, pistolet → 29, pod → 26) `[CRA]` (code
    /// lu, Phase 8). Le nom de la poignée de la pièce n'entre pas en jeu : 9 pistolets la
    /// nomment `msh_hijiR1`, une bombe `msh_hillL`, des pods `msh_senaka1` ou `polySurface1`
    /// (`hadron parts`).
    pub fn body_joint(self) -> Option<&'static str> {
        match self {
            PartKind::Legs => None,
            PartKind::Gun => Some("jnt_hijiR"),
            PartKind::Bomb => Some("jnt_hijiL"),
            PartKind::Pod => Some("jnt_senaka"),
        }
    }
}

/// Les genoux : pendant le dessin des jambes, l'os `msh_hizaL` (resp. `msh_hizaR`), trouvé
/// par son nom (`0x020FAA84`), prend la matrice de la case 28 (resp. 27), celle de `jnt_hizaL`
/// (resp. `jnt_hizaR`) du corps (rappel `0x020FA76C`) `[CRA]` (code lu, Phase 8).
const KNEES: [(&str, &str); 2] = [("msh_hizaL", "jnt_hizaL"), ("msh_hizaR", "jnt_hizaR")];

/// Un Robo **assemblé** : le corps `body_path`, et chaque pièce de `parts` (son type et son
/// fichier) accrochée à son squelette, avec les animations du corps.
///
/// La règle d'accrochage est celle du code `[CRA]` (H-035, Phase 8) :
/// - pistolet, bombe, pod : toute la pièce est dessinée dans le repère d'un os du corps choisi
///   par son type ([`PartKind::body_joint`]), par-dessus ses propres os (toutes les poignées de
///   la ROM sont neutres, `hadron parts`) ;
/// - jambes : chaque morceau qui suit `msh_hizaL` ou `msh_hizaR` est posé sur le genou du
///   corps **à la place** de son os (la matrice est remplacée, pas composée).
///
/// Chaque morceau suit ensuite cet os du corps : les animations du corps font bouger les
/// pièces avec lui.
pub fn load_assembled_robo(
    rom: &Rom,
    body_path: &str,
    parts: &[(PartKind, &str)],
    animation_paths: &[&str],
) -> Result<RoboScene, AssetError> {
    let body = load_model(rom, body_path)?;
    let joint_of = |name: &str| body.model.bones.iter().position(|b| b.name == name);
    let mut scene = body.scene;
    for &(kind, path) in parts {
        let part = load_model(rom, path)?;
        // Les images de la pièce rejoignent celles du corps : leurs numéros sont décalés.
        let texture_offset = scene.textures.len();
        scene.textures.extend(part.scene.textures);
        for (draw, mut piece) in part.scene.parts.into_iter().enumerate() {
            let bone = part.skeleton.draws[draw].0;
            let name = bone.map_or("(aucun os)", |b| part.model.bones[b].name.as_str());
            let missing = || AssetError::NoAttachment {
                path: path.to_owned(),
                bone: name.to_owned(),
            };
            // Du repère de la pièce au repère du corps.
            let (joint, to_body) = match kind.body_joint() {
                // Toute la pièce sur un os du corps : ses sommets (pose de repos de la pièce)
                // sont pris tels quels dans le repère de cet os.
                Some(joint_name) => {
                    let joint = joint_of(joint_name).ok_or_else(missing)?;
                    (joint, body.rest_world[joint])
                }
                // Un genou : l'os de la pièce est remplacé par celui du corps ; on retire
                // donc la place de repos de l'os de la pièce avant d'appliquer celle du genou.
                None => {
                    let (bone, joint) = bone
                        .and_then(|b| {
                            let (_, knee) = KNEES.iter().find(|(leg, _)| *leg == name)?;
                            Some((b, joint_of(knee)?))
                        })
                        .ok_or_else(missing)?;
                    let inverse = part.rest_world[bone].inverse().unwrap_or(Affine::IDENTITY);
                    (joint, body.rest_world[joint].mul(&inverse))
                }
            };
            for v in &mut piece.vertices {
                v.position = to_body.apply(v.position.map(f64::from)).map(|c| c as f32);
                v.joint = joint as u32;
            }
            piece.texture = piece.texture.map(|t| t + texture_offset);
            scene.parts.push(piece);
        }
    }
    for path in animation_paths {
        scene
            .animations
            .extend(load_animations(rom, path, &body.model, &body.skeleton)?);
    }
    Ok(scene)
}

/// Un modèle lu, sans animations, avec ce qu'il faut pour l'animer ou y accrocher des pièces.
struct LoadedModel {
    scene: RoboScene,
    model: Model,
    skeleton: Skeleton,
    /// Place de repos de chaque os dans le repère du modèle.
    rest_world: Vec<Affine>,
}

/// Lit le premier modèle du fichier `model_path` : morceaux en pose de repos, images.
fn load_model(rom: &Rom, model_path: &str) -> Result<LoadedModel, AssetError> {
    let invalid = format_error(model_path);
    let bytes = plain_file(rom, model_path)?;
    let models = read_models(&bytes).map_err(&invalid)?;
    let model = models
        .into_iter()
        .next()
        .ok_or_else(|| AssetError::NoModel(model_path.to_owned()))?;
    let set = read_textures(&bytes).map_err(&invalid)?;
    let skeleton = model.skeleton().map_err(&invalid)?;

    // Une image par texture qui a une palette.
    let mut textures = Vec::new();
    let mut texture_index = vec![None; set.textures.len()];
    for (i, texture) in set.textures.iter().enumerate() {
        let Some(palette) = texture.palette.map(|p| &set.palettes[p]) else {
            continue;
        };
        let out_of_bounds = |what| invalid(FormatError::OutOfBounds(what));
        let palette_bytes = set.palette_bytes(&bytes, palette);
        let colors = decode_colors(palette_bytes.ok_or_else(|| out_of_bounds("palette"))?);
        let pixels = set
            .texture_bytes(&bytes, texture)
            .ok_or_else(|| out_of_bounds("pixels"))?;
        let rgba = decode_texture(texture, pixels, &colors).map_err(&invalid)?;
        texture_index[i] = Some(textures.len());
        textures.push(SceneTexture {
            name: texture.name.clone(),
            width: texture.width,
            height: texture.height,
            rgba: rgba.concat(),
        });
    }

    // Un morceau par dessin, sommets en pose de repos (comme l'export glTF).
    let root_joint = model.bones.len();
    let mut parts = Vec::new();
    for (draw_index, draw) in model.draw_calls().into_iter().enumerate() {
        let material = draw.material.and_then(|m| model.materials.get(m));
        let texture = draw.material.and_then(|m| {
            set.textures
                .iter()
                .position(|t| t.materials.contains(&(m as u8)))
        });
        let joint = skeleton.draws[draw_index].0.unwrap_or(root_joint) as u32;
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for primitive in &model.pieces[draw.piece].primitives {
            let first = vertices.len() as u32;
            for v in &primitive.vertices {
                let p = draw
                    .matrix
                    .apply(v.position.map(|c| f64::from(fx_to_f32(c))));
                let uv = match (material, texture) {
                    (Some(m), Some(t)) => {
                        let t = &set.textures[t];
                        m.uv(v.texcoord.unwrap_or([0, 0]), t.width, t.height)
                    }
                    _ => [0.0, 0.0],
                };
                vertices.push(SceneVertex {
                    position: p.map(|c| c as f32),
                    uv,
                    joint,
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
        let info = texture.map(|t| &set.textures[t]);
        let alpha = material.map_or(31, |m| m.alpha());
        let blend = match info {
            Some(t) if t.format == TextureFormat::A3I5 => Blend::Blend,
            _ if alpha < 31 => Blend::Blend,
            Some(t) if t.color0_transparent => Blend::Mask,
            _ => Blend::Opaque,
        };
        let wrap = |axis: usize| match material.map(|m| (m.repeat()[axis], m.mirror()[axis])) {
            Some((true, true)) => Wrap::Mirror,
            Some((true, false)) => Wrap::Repeat,
            _ => Wrap::Clamp,
        };
        parts.push(ScenePart {
            vertices,
            indices,
            texture: texture.and_then(|t| texture_index[t]),
            blend,
            wrap: [wrap(0), wrap(1)],
            double_sided: material.is_some_and(|m| m.polygon_attr >> 6 & 1 == 1),
            bone: model
                .bones
                .get(joint as usize)
                .map(|b| b.name.clone())
                .unwrap_or_default(),
        });
    }

    let rest_locals: Vec<Affine> = model.bones.iter().map(Affine::from_bone).collect();
    let rest_world = skeleton.world_matrices(&rest_locals);
    Ok(LoadedModel {
        scene: RoboScene {
            name: model.name.clone(),
            parts,
            textures,
            joint_count: model.bones.len() + 1,
            joint_names: model.bones.iter().map(|b| b.name.clone()).collect(),
            rest_root_height: rest_world.first().map_or(0.0, |w| w.t[1] as f32),
            animations: Vec::new(),
        },
        model,
        skeleton,
        rest_world,
    })
}

/// Les animations d'un fichier, converties en matrices « repos → animé » par os et par image.
fn load_animations(
    rom: &Rom,
    path: &str,
    model: &Model,
    skeleton: &Skeleton,
) -> Result<Vec<SceneAnimation>, AssetError> {
    let invalid = format_error(path);
    let bytes = plain_file(rom, path)?;
    let rest_locals: Vec<Affine> = model.bones.iter().map(Affine::from_bone).collect();
    // Inverse de la place de repos de chaque os (l'identité si elle écrase un axe).
    let rest_inverse: Vec<Affine> = skeleton
        .world_matrices(&rest_locals)
        .iter()
        .map(|w| w.inverse().unwrap_or(Affine::IDENTITY))
        .collect();

    let mut out = Vec::new();
    for animation in read_animations(&bytes).map_err(&invalid)? {
        if animation.tracks.len() != model.bones.len() {
            continue;
        }
        let player = AnimationPlayer::new(&animation, &bytes).map_err(&invalid)?;
        let (mut frames, mut root_heights) = (Vec::new(), Vec::new());
        for frame in 0..player.frame_count() {
            let locals = model
                .bones
                .iter()
                .enumerate()
                .map(|(i, bone)| player.bone_transform(i, bone, frame))
                .collect::<Result<Vec<_>, _>>()
                .map_err(&invalid)?;
            let world = skeleton.world_matrices(&locals);
            root_heights.push(world.first().map_or(0.0, |w| w.t[1] as f32));
            let mut matrices: Vec<[f32; 16]> = world
                .iter()
                .zip(&rest_inverse)
                .map(|(w, inverse)| column_major(&w.mul(inverse)))
                .collect();
            matrices.push(column_major(&Affine::IDENTITY)); // la racine fixe
            frames.push(matrices);
        }
        out.push(SceneAnimation {
            name: animation.name.clone(),
            frames,
            root_heights,
            rescale_pelvis: animation.tracks.get(1).is_some_and(|t| t.flags & 4 != 0),
        });
    }
    Ok(out)
}

/// Une transformation affine en matrice 4×4, colonne par colonne.
pub fn column_major(a: &Affine) -> [f32; 16] {
    let m = &a.m;
    [
        m[0][0], m[1][0], m[2][0], 0.0, m[0][1], m[1][1], m[2][1], 0.0, m[0][2], m[1][2], m[2][2],
        0.0, a.t[0], a.t[1], a.t[2], 1.0,
    ]
    .map(|v| v as f32)
}

/// Les animations « du même corps » que le modèle, au même étage (`model_lo` ou `model_hi`) :
/// pour `model_lo/body_parts/BB_01.nsbmdlz`, tous les `model_lo/body_motion/*_BB.nsbcalz`.
/// C'est une commodité tirée des noms de fichiers observés, pas une règle connue du jeu.
pub fn body_animations(rom: &Rom, model: &str) -> Vec<String> {
    let tier = model.split('/').next().unwrap_or_default();
    let file = model.rsplit('/').next().unwrap_or_default();
    let body = file.split('_').next().unwrap_or_default();
    let (prefix, suffix) = (format!("{tier}/body_motion/"), format!("_{body}.nsbcalz"));
    let mut paths: Vec<String> = rom
        .files()
        .filter(|f| f.path.starts_with(&prefix) && f.path.ends_with(&suffix))
        .map(|f| f.path.to_owned())
        .collect();
    paths.sort();
    paths
}

/// La table des animations d'un corps : `perform/body_motion_lo/<corps>.bin` (pour
/// `model_lo`), une case de 20 octets par **rôle** (garde, marche, course, saut…), avec le
/// nom du fichier d'animation de `model_lo/body_motion/` (ou une case vide).
///
/// Le combat lit cette fiche juste avant le modèle du corps, puis charge chaque animation
/// nommée, dans l'ordre (`tools/bizhawk-lua/load_trace.lua`) `[CRA]`. Le rôle de chaque case
/// est déduit de son nom (vérifié : juge `anim_film`, l'état, la case jouée et l'horloge
/// d'animation identiques au jeu sur tout le film ; les cases jamais jouées restent déduites
/// de leur nom).
pub fn body_motion_names(rom: &Rom, body: &str) -> Result<Vec<String>, AssetError> {
    let bytes = plain_file(rom, &format!("perform/body_motion_lo/{body}.bin"))?;
    Ok(bytes
        .as_chunks::<20>()
        .0
        .iter()
        .map(|slot| {
            let end = slot.iter().position(|&c| c == 0).unwrap_or(slot.len());
            String::from_utf8_lossy(&slot[..end]).into_owned()
        })
        .collect())
}

/// Le modèle `model_lo` d'un corps (`SP_07`…) : le nom écrit en tête de sa fiche
/// `perform/body/<corps>.bin`, sans le `_H` final, et non le nom du fichier
/// (`SP_12` → `SP_11_H` → `model_lo/body_parts/SP_11.nsbmdlz`) `[CONFIRMÉ EXP-025]` : les 62
/// fiches désignent ainsi un modèle qui existe (`hadron bodies`) ; le chargement par le jeu
/// n'est relevé que pour `SP_07` et `SP_05`, où les deux noms coïncident.
pub fn body_model_path(rom: &Rom, body: &str) -> Result<String, AssetError> {
    let sheet: Body = read_sheet(rom, &format!("perform/body/{body}.bin"), BODY_SIZE)?;
    let head = sheet.model_name();
    let model = head.strip_suffix("_H").unwrap_or(&head);
    Ok(format!("model_lo/body_parts/{model}.nsbmdlz"))
}

/// Le modèle `model_lo` d'un pistolet (`gun005`…) : le second nom de sa fiche
/// `perform/gun/<pistolet>.bin` (`GU_3WAY` → `LGU_3WAY` → `model_lo/gun_parts/LGU_3WAY.nsbmdlz`)
/// `[CRA][CONFIRMÉ EXP-026]` pour `gun002` et `gun999` (relevé 1) ; les 74 fiches désignent un
/// modèle qui existe (`hadron guns`).
pub fn gun_model_path(rom: &Rom, gun: &str) -> Result<String, AssetError> {
    let sheet: Gun = read_sheet(rom, &format!("perform/gun/{gun}.bin"), GUN_SIZE)?;
    Ok(format!("model_lo/gun_parts/{}.nsbmdlz", sheet.model_name()))
}

/// Le modèle `model_lo` des jambes `legs` (`leg001`…) : le second nom de leur fiche, en `0x20`
/// (`LLG_STANDARD` → `model_lo/leg_parts/LLG_STANDARD.nsbmdlz`). Le chargement par le jeu
/// n'est relevé que pour `leg001` (`load_trace.lua`) ; les 30 fiches désignent un modèle qui
/// existe (test `part_models`) ; règle vérifiée pour les 28 fiches de jambes par EXP-037 (juge
/// du balayage, 274 fiches sur 274 identiques au jeu).
pub fn leg_model_path(rom: &Rom, legs: &str) -> Result<String, AssetError> {
    let sheet: Leg = read_sheet(rom, &format!("perform/leg/{legs}.bin"), LEG_SIZE)?;
    Ok(format!("model_lo/leg_parts/{}.nsbmdlz", sheet.model_name()))
}

/// Le modèle `model_lo` de la bombe `bomb` (`bomb001`…) : le second nom de sa fiche
/// (`LBM_STANDARD`), même règle que les pistolets ; chargement relevé pour `bomb001` seul, règle
/// vérifiée pour les 56 fiches par le balayage d'EXP-037 (274 fiches sur 274 identiques au jeu).
pub fn bomb_model_path(rom: &Rom, bomb: &str) -> Result<String, AssetError> {
    let sheet: Bomb = read_sheet(rom, &format!("perform/bomb/{bomb}.bin"), BOMB_SIZE)?;
    Ok(format!(
        "model_lo/bomb_parts/{}.nsbmdlz",
        sheet.model_name()
    ))
}

/// Le modèle `model_lo` du pod `pod` (`pod001`…), porté sur le dos : le second nom de sa fiche
/// (`LPO_STANDARD`) ; chargement relevé pour `pod001` seul, règle vérifiée pour les 56 fiches
/// par le balayage d'EXP-037 (274 fiches sur 274 identiques au jeu).
pub fn pod_model_path(rom: &Rom, pod: &str) -> Result<String, AssetError> {
    let sheet: Pod = read_sheet(rom, &format!("perform/pod/{pod}.bin"), POD_SIZE)?;
    Ok(format!("model_lo/pod_parts/{}.nsbmdlz", sheet.model_name()))
}
