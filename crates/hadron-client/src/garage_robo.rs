//! Le squelette articulé du Robo de garage (EXP-065, partie e2b) : la figurine de vitrine que
//! montrent la fiche du bas de la carte et, plus tard, le garage.
//!
//! Image : une figurine articulée. Vingt articulations (le bassin, le ventre, la poitrine, le
//! cou, la tête, les épaules, les coudes, les mains, le dos, les hanches, les genoux, les
//! talons). Chacune a sa place au repos, prise dans le modèle du corps, et une rotation réglée
//! à la main (le fichier de pose). On les enchaîne du bassin vers les bouts des membres : la
//! matrice d'une articulation est celle de son parent, déplacée à sa place, tournée, étirée.
//!
//! Ce que fait le jeu `[CRA][code lu ; CONFIRMÉ EXP-065]` :
//! 1. au chargement (`EndRoboCaptureRestPose`), le modèle du corps est passé sans animation ;
//!    chaque os `jnt_*` donne sa translation et son échelle de repos ; la matrice locale du
//!    nœud (`+0x4C`, `EndRoboJointsBuildLocalMtx`) = sa translation, et, si l'os compense
//!    l'échelle de son parent (règle Maya, bit 0 des drapeaux de l'os), la diagonale de
//!    l'inverse de l'échelle du parent ;
//! 2. la pose (`garage/pose000.bin`, section 4 de `GarageSnapshotApplySection`) : 20 fois une
//!    rotation 3 × 3 (fx32) et 4 nombres de 16 bits (non lus ici) ;
//! 3. à chaque tour (`EndRoboJointsUpdateDrawMtx`, `EndRoboJointChainDrawMtx`), 9 chaînes :
//!    la matrice de départ (placement pour la première, sinon celle du parent du premier
//!    nœud), puis pour chaque nœud : locale × courante, rotation × courante, échelle × courante
//!    (`MTX_Concat43`, `MTX_ScaleApply43`), rangée en `+0xB8` ;
//! 4. au dessin, des rappels d'os chargent ces matrices (`MTX_LOAD_4x3`) à la place de celle
//!    que le modèle aurait calculée.

use hadron_assets::{DirtLevels, Loadout, PartKind, VideoMemory};
use hadron_formats::Model;
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, pack_light_vector};
use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_fx::{Angle, Fx32, Vec3};
use hadron_raster::render::Renderer;
use hadron_rom::Rom;
use hadron_sim::collision::ray_pick_shape;

use crate::ending::{hi_look, load_dirty};
use crate::software::{BoneMove, DrawList, Drawable, Sender, paint_list, play_program_hooked};

pub use hadron_assets::rest_joints;
use hadron_sim::garage::skeleton::{IDENTITY, ONE, PARENTS, concat43, scale_rows};
pub use hadron_sim::garage::skeleton::{JOINTS, Joint, draw_matrices};

/// Le fichier de la pose par défaut (`RoboViewSceneInitDefaultPose`), et la taille d'une
/// entrée : rotation 3 × 3 (fx32) puis 4 nombres de 16 bits.
pub const POSE_FILE: &str = "garage/pose000.bin";
const POSE_ENTRY: usize = 44;

/// D'où viennent les rotations des 20 os.
#[derive(Clone, Copy)]
enum Pose<'a> {
    /// Un fichier de pose (`garage/pose000.bin`) ; le premier numéro de polygone du Robo quand
    /// la maquette a été changée après lui (elle prend alors les numéros suivants).
    File(&'a [u8], Option<u32>),
    /// La pose n° 12 de l'établi : le premier numéro de polygone du Robo, son décalage.
    Polish { first: u32, offset: [i32; 3] },
    /// La pose n° 14 (`EndPoseToMotionCase(0xE, nom)`) : la dernière image du mouvement nommé
    /// (`model_hi/body_motion/<nom>.nsbcalz`), le Robo montré des pages *Enemy* (EXP-070).
    Motion(&'a str),
}

/// La pose de l'établi pour le corps `body` (genre `body_type`, fiche `+0x20`) : les os au
/// repos, l'os de base déplacé par l'animation (la pose abaisse et avance le bassin), et les
/// rotations de la dernière image de `BRUSH_POSE` (`BRUSH_JM` au genre 2).
pub fn polish_pose(
    rom: &Rom,
    body: &Model,
    body_type: i16,
) -> anyhow::Result<([Joint; 20], [[i32; 9]; 20])> {
    motion_pose(rom, body, polish_motion(body_type))
}

/// Le mouvement de l'établi : `BRUSH_JM` au genre 2, `BRUSH_POSE` sinon.
fn polish_motion(body_type: i16) -> &'static str {
    if body_type == 2 {
        "BRUSH_JM"
    } else {
        "BRUSH_POSE"
    }
}

/// La levée du bassin du mouvement `name` (`EndDrawBase`, comme la scène de fin :
/// [`crate::ending::pelvis_lift`]) : la hauteur animée de `jnt_base` ramenée à la hauteur de
/// référence des poses « hi », si la piste le demande (`rescale_pelvis`) ; 0 sinon
/// `[CRA][code lu ; CONFIRMÉ EXP-070 : pages Enemy]`.
pub fn motion_lift(rom: &Rom, body: &Model, name: &str) -> anyhow::Result<i32> {
    let clip = motion_clip(rom, body, name)?;
    Ok(clip_lift(body, &clip, last_frame(&clip)))
}

/// Le mouvement `name` du corps `body` (`model_hi/body_motion/<nom>.nsbcalz`).
pub fn motion_clip(rom: &Rom, body: &Model, name: &str) -> anyhow::Result<hadron_sim::pose::Clip> {
    let bytes = hadron_assets::plain_file(rom, &format!("model_hi/body_motion/{name}.nsbcalz"))?;
    let anim = hadron_formats::read_animations(&bytes)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("{name} : aucune animation"))?;
    Ok(hadron_assets::clip_from(&anim, &bytes, &body.bones)?)
}

/// La dernière image d'un mouvement (20.12).
fn last_frame(clip: &hadron_sim::pose::Clip) -> i32 {
    (i32::from(clip.frame_count) - 1).max(0) << 12
}

/// La levée du bassin du mouvement `clip` à l'image `frame` (voir [`motion_lift`]).
pub fn clip_lift(body: &Model, clip: &hadron_sim::pose::Clip, frame: i32) -> i32 {
    let Some(b) = body.bones.iter().position(|b| b.name == "jnt_base") else {
        return 0;
    };
    if !clip.rescale_pelvis {
        return 0;
    }
    let y = clip.joint(b, frame).translation[1];
    let rest = body.bones[b].translation.map_or(0, |t| t[1]);
    crate::ending::pelvis_lift(y, rest)
}

/// La pose de la dernière image du mouvement `name` du corps `body` : les os au repos, l'os de
/// base déplacé par l'animation, les rotations de la dernière image (`EndPoseLoadBodyMotion`).
pub fn motion_pose(
    rom: &Rom,
    body: &Model,
    name: &str,
) -> anyhow::Result<([Joint; 20], [[i32; 9]; 20])> {
    let clip = motion_clip(rom, body, name)?;
    Ok(clip_pose(body, &clip, last_frame(&clip)))
}

/// La pose du mouvement `clip` du corps `body` à l'image `frame` (20.12) : les os au repos,
/// l'os de base déplacé par l'animation, les rotations de cette image.
pub fn clip_pose(
    body: &Model,
    clip: &hadron_sim::pose::Clip,
    frame: i32,
) -> ([Joint; 20], [[i32; 9]; 20]) {
    let bone = |k: usize| body.bones.iter().position(|b| b.name == JOINTS[k]);
    let rotations = std::array::from_fn(|k| {
        let identity = [ONE, 0, 0, 0, ONE, 0, 0, 0, ONE];
        let Some(b) = bone(k) else { return identity };
        let j = clip.joint(b, frame);
        if j.flags & hadron_sim::pose::ROTATION_ZERO != 0 {
            identity
        } else {
            j.rotation
        }
    });
    let mut joints = rest_joints(body);
    if let Some(b) = bone(0) {
        let j = clip.joint(b, frame);
        if j.flags & hadron_sim::pose::TRANSLATION_ZERO == 0 {
            joints[0].local[9..12].copy_from_slice(&j.translation);
        }
    }
    (joints, rotations)
}

/// Les 20 rotations d'un fichier de pose (identité au-delà de sa fin).
pub fn pose_rotations(pose: &[u8]) -> [[i32; 9]; 20] {
    std::array::from_fn(|k| {
        std::array::from_fn(|i| {
            let at = POSE_ENTRY * k + 4 * i;
            pose.get(at..at + 4)
                .map_or(if i % 4 == 0 { ONE } else { 0 }, |b| {
                    i32::from_le_bytes([b[0], b[1], b[2], b[3]])
                })
        })
    })
}

// --- La caméra des menus ------------------------------------------------------------------

/// La caméra des menus : œil, point visé, haut (fx32).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuCamera {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
}

/// L'objectif des menus (`ViewCamInitDefault`) : champ (sinus `0x424`, cosinus `0xF74`), 4/3,
/// près 1,0, loin 500,0.
pub(crate) const MENU_LENS: Lens = Lens {
    sin: Fx32::from_raw(0x424),
    cos: Fx32::from_raw(0xF74),
    aspect: Fx32::from_raw(0x1555),
    near: Fx32::ONE,
    far: Fx32::from_int(500),
};

/// `(v × k + 0x800) >> 12` sur 64 bits signés.
fn times(v: i32, k: i32) -> i32 {
    ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32
}

/// L'œil d'une orbite (`ViewCamUpdateOrbit`) : à `distance` du point visé, tangage `pitch`,
/// lacet `yaw` (65 536 = un tour), chaque produit arrondi ; et le haut (roulis nul).
fn orbit(target: [i32; 3], distance: i32, pitch: u16, yaw: u16) -> ([i32; 3], [i32; 3]) {
    let (sp, cp) = (
        Angle::from_raw(pitch).sin().raw(),
        Angle::from_raw(pitch).cos().raw(),
    );
    let (sy, cy) = (
        Angle::from_raw(yaw).sin().raw(),
        Angle::from_raw(yaw).cos().raw(),
    );
    let (ex, ey, ez) = (
        times(cp, distance),
        times(sp, distance),
        times(cp, distance),
    );
    let eye = [
        target[0] + times(ex, sy),
        ey + target[1],
        target[2] + times(ez, cy),
    ];
    (eye, [0, ONE, 0])
}

/// La caméra de la fiche (`RoboViewSceneLoadHiRobo`) pour un corps de taille `size`
/// (`perform/body` `+0x24`) nommé `body` `[CRA][code lu ; CONFIRMÉ EXP-065]` :
/// 1. `ViewCamFramingEye` : une orbite de lacet `0xD000` à `taille × 0x590` (≈ 0,347) autour de
///    l'origine donne x et z ; y = la hauteur visée du cadrage de fin (`EndFraming` : la
///    moitié de la taille), la distance celle du cadrage de fin ;
/// 2. x changé de signe, puis x, y et la distance multipliés selon le corps ;
/// 3. le point visé est (x, y, z) ; l'œil, une orbite d'angles nuls à cette distance.
pub fn menu_camera(size: Fx32, body: &str) -> MenuCamera {
    let near = times(size.raw(), 0x590);
    let (side, _) = orbit([0; 3], near, 0, 0xD000);
    let framing = hadron_sim::ending::Framing::of(size);
    let (kx, ky, kd) = match body {
        "UG_05" => (0x1400, 0x1000, 0x1000),
        "SP_03" => (0x147B, 0xE66, 0x119A),
        "SV_01" | "SV_02" | "SV_03" | "UG_03" => (0x119A, 0x1000, 0x1000),
        _ => (0x1400, 0x119A, 0x1300),
    };
    let target = [
        times(-side[0], kx),
        times(framing.aim_height.raw(), ky),
        side[2],
    ];
    let (eye, up) = orbit(target, times(framing.distance.raw(), kd), 0, 0);
    MenuCamera {
        eye: Vec3::from_raw(eye),
        target: Vec3::from_raw(target),
        up: Vec3::from_raw(up),
    }
}

// --- Le dessin ------------------------------------------------------------------------------

/// Les os des pièces qui chargent la matrice d'un nœud (`End*JointLoadMtx`).
const PART_JOINTS: [(PartKind, &[(&str, usize)]); 4] = [
    (PartKind::Gun, &[("jnt_hijiR", 9)]),
    (PartKind::Bomb, &[("jnt_hijiL", 6)]),
    (PartKind::Pod, &[("jnt_senaka", 11)]),
    (
        PartKind::Legs,
        &[
            ("jnt_hizaL", 15),
            ("jnt_kakatoL", 16),
            ("jnt_hizaR", 18),
            ("jnt_kakatoR", 19),
        ],
    ),
];
/// Les nœuds dont le corps charge la matrice (`EndBodyJointLoadMtx`).
const BODY_LOADS: [usize; 8] = [0, 1, 2, 3, 5, 8, 14, 17];
/// Ceux de l'établi (`BrushBodyJointLoadMtx`, `0x020F8C20`) : le bassin (nœud 13) aussi, qui
/// pivote avec sa tache.
const POLISH_BODY_LOADS: [usize; 9] = [0, 1, 2, 13, 3, 5, 8, 14, 17];
/// Le cou (nœud 3) d'un corps de type 1 : sa matrice sans la rotation de la pose.
const NECK: usize = 3;

/// Un modèle posé : le modèle, ses os qui chargent une matrice (os du modèle, nœud du Robo),
/// le premier numéro de polygone de ses matériaux.
struct Posed {
    drawable: Drawable,
    loads: Vec<(u8, usize)>,
    first_id: u32,
    /// L'animation de la pièce (`<modèle>.nsbcalz`, longueur en fx32) et son lecteur.
    anim: Option<(hadron_sim::pose::Clip, i32)>,
    player: PartPlayer,
    /// Le Robo de fin : les os d'accroche du modèle et leur case de la pile (le corps les y
    /// range, chaque pièce reprend la sienne ; voir [`ShownRobo::end_pose`]).
    hooks: Vec<(u8, u8)>,
}

/// Le lecteur de l'animation d'une pièce (`EndPartAnims`, `AnimAdvanceClamp`)
/// `[CRA][code lu]` : jouée une fois, à l'endroit ou à l'envers, une image par dessin, bloquée
/// à la dernière image (longueur − 1/4096) ou à 0.
#[derive(Clone, Copy, Debug, Default)]
pub struct PartPlayer {
    pub frame: i32,
    pub speed: i32,
    pub playing: bool,
}

impl PartPlayer {
    /// Une demande (`EndRoboGunAnimRequest`…) : le sens `forward` ; arrêtée, l'animation
    /// repart de l'image 0 (`AnimRestart`) ; en cours, elle garde son image (`AnimResume`).
    pub fn request(&mut self, forward: bool) {
        self.speed = if forward { ONE } else { -ONE };
        if !self.playing {
            self.frame = 0;
            self.playing = true;
        }
    }

    /// Un dessin (`AnimAdvanceClamp`) d'une animation de `length` (fx32).
    pub fn advance(&mut self, length: i32) {
        if !self.playing {
            return;
        }
        self.frame += self.speed;
        if self.speed > 0 && self.frame >= length {
            self.frame = length - 1;
        } else if self.speed < 0 && self.frame < 0 {
            self.frame = 0;
        }
    }
}

/// Les matrices que chargent les 20 nœuds (`EndBodyJointLoadMtx`) depuis leurs matrices de
/// dessin `draw` : celle du nœud, sauf le cou d'un corps de type 1 (`neck_bare`), sans la
/// rotation de la pose (locale × parent, puis l'échelle).
/// L'établi (`offset`, `Robo + 0x2B88`) ajoute à chacune le décalage du Robo.
fn load_matrices(
    joints: &[Joint; 20],
    draw: &[[i32; 12]; 20],
    neck_bare: bool,
    offset: [i32; 3],
) -> [[i32; 12]; 20] {
    let mut out = *draw;
    if neck_bare {
        let parent = PARENTS[NECK].map_or(IDENTITY, |p| draw[p]);
        out[NECK] = scale_rows(&concat43(&joints[NECK].local, &parent), joints[NECK].scale);
    }
    for m in &mut out {
        for (t, d) in m[9..12].iter_mut().zip(offset) {
            *t += d;
        }
    }
    out
}

/// L'éclat du « All clean! » (`BrushGlossDraw`, `0x02054D04`) `[CRA][code lu ; CONFIRMÉ EXP-067
/// G5 d4]` : la base `GlbSetBaseTrans(pos)`, rotation `MTX_RotZ33(0x61F, 0xEC8)` (22,5°),
/// échelle (1/16 ; 10 ; 1) (`BrushGlossInit`), envoyée par `GlbFlushP` ; le modèle dessiné deux
/// fois en volume d'ombre (mode 3) : masque (dos seul, numéro 0), puis ombre (deux faces,
/// numéro 63), sans nouvelle base entre les deux ; l'alpha et le reste de l'attribut, ceux de
/// chaque matériau.
fn send_gloss(sender: &mut Sender, flush_p: &Matrix44, gloss: &Drawable, pos: [i32; 3]) {
    let (sin, cos) = (0x61F, 0xEC8);
    let base = [cos, sin, 0, -sin, cos, 0, 0, 0, ONE, pos[0], pos[1], pos[2]];
    // Le second dessin n'est pas précédé d'un `GlbFlushP` : il part de la matrice que le
    // premier a laissée (celle de la dernière barre).
    let mut ge = GeometryEngine::default();
    ge.set_mode(2);
    ge.load_4x3(&base);
    ge.scale([0x100, 0xA000, ONE]);
    for (faces, id) in [(1u32, 0u32), (3, 0x3F)] {
        play_program_hooked(
            &mut ge,
            &gloss.model,
            |_| BoneMove::Rest,
            |_, visible| visible,
            |_, _| true,
            |call| {
                let m = &gloss.model.materials[usize::from(call.material)];
                let attr = (m.polygon_attr & !0x3F00_00F0) | (id << 24) | (faces << 6) | 0x30;
                let look = crate::software::Look {
                    attr,
                    dif_amb: m.light.diffuse_ambient.0,
                    spe_emi: m.light.specular_emission.0,
                };
                sender.send(flush_p, gloss, call, look);
            },
        );
    }
}

/// La pose spéciale montrée : son mouvement, l'image, la place de la base (levée du bassin
/// comprise) et sa rotation.
struct SpecialDraw {
    clip: hadron_sim::pose::Clip,
    frame: i32,
    base: [i32; 3],
    turn: [i32; 9],
    split: bool,
}

/// La case de la pile où le corps range `jnt_base`.
const BASE_SLOT: u8 = 25;

/// Un modèle de touche de l'établi : le modèle, les nœuds qui chargent une matrice (ceux du
/// modèle visible), l'os de chaque forme.
struct HitModel {
    model: Model,
    loads: Vec<(u8, usize)>,
    shape_joint: Vec<Option<usize>>,
}

/// L'animation d'une pièce : `<modèle>.nsbcalz` à côté de son modèle, et sa longueur (fx32).
pub(crate) fn part_clip(
    rom: &Rom,
    path: &str,
    model: &Drawable,
) -> Option<(hadron_sim::pose::Clip, i32)> {
    let bytes = hadron_assets::plain_file(rom, &path.replace(".nsbmdlz", ".nsbcalz")).ok()?;
    let animation = hadron_formats::read_animations(&bytes)
        .ok()?
        .into_iter()
        .next()?;
    let length = i32::from(animation.frame_count) << 12;
    let clip = hadron_assets::clip_from(&animation, &bytes, &model.model.bones).ok()?;
    Some((clip, length))
}

/// Les quatre animations de la maquette (`MenuModelLoadDioramaAnims` : `dio.nsbca`, `nsbta`,
/// `nsbma`, `nsbva` de l'archive `diorama/<modèle>.lz`), jouées en boucle sur une même
/// horloge, chacune sur sa longueur `[CRA][code lu ; CONFIRMÉ EXP-067 G6 d3]`.
#[derive(Default)]
pub(crate) struct FloorAnims {
    clip: Option<(hadron_sim::pose::Clip, i32)>,
    visibility: Option<hadron_formats::Visibility>,
    textures: Option<hadron_formats::TexSrtAnimation>,
    materials: Option<hadron_formats::MatColorAnimation>,
}

impl FloorAnims {
    pub(crate) fn load(rom: &Rom, name: &str, floor: &Drawable) -> Self {
        let Ok(dio) = hadron_assets::plain_file(rom, &format!("perform/diorama/{name}.bin")) else {
            return Self::default();
        };
        let model: String = dio[..0x10]
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| b as char)
            .collect();
        let file = |ext: &str| {
            hadron_assets::plain_file(rom, &format!("diorama/{model}.lz/dio.{ext}")).ok()
        };
        let clip = file("nsbca").and_then(|bytes| {
            let animation = hadron_formats::read_animations(&bytes)
                .ok()?
                .into_iter()
                .next()?;
            let length = i32::from(animation.frame_count) << 12;
            let clip = hadron_assets::clip_from(&animation, &bytes, &floor.model.bones).ok()?;
            Some((clip, length))
        });
        Self {
            clip,
            visibility: file("nsbva").and_then(|b| {
                hadron_formats::read_visibilities(&b)
                    .ok()?
                    .into_iter()
                    .next()
            }),
            textures: file("nsbta").and_then(|b| {
                hadron_formats::read_tex_srt_animations(&b)
                    .ok()?
                    .into_iter()
                    .next()
            }),
            materials: file("nsbma").and_then(|b| {
                hadron_formats::read_mat_color_animations(&b)
                    .ok()?
                    .into_iter()
                    .next()
            }),
        }
    }
}

/// Où en est la maquette à un dessin : l'horloge de ses animations, son lacet, son mode
/// (*DIORAMA* : 0 montrée, 1 cachée, 2 transparente).
#[derive(Clone, Copy, Debug, Default)]
pub struct FloorPose {
    pub clock: i32,
    pub yaw: u16,
    pub mode: u8,
}

/// `MenuModelUpdateDraw` : la maquette `floor` (animations `a` sur une même horloge), tournée
/// de son lacet, envoyée à `sender` ; `look_of` donne l'apparence (numéro de polygone compris)
/// de chaque matériau.
pub(crate) fn send_floor(
    sender: &mut Sender,
    flush_p: &Matrix44,
    camera: &[i32; 12],
    floor: &Drawable,
    a: &FloorAnims,
    pose: FloorPose,
    look_of: impl Fn(u8) -> crate::software::Look,
) {
    let mut ge = GeometryEngine::default();
    ge.set_mode(2);
    ge.identity();
    if pose.yaw != 0 {
        // La rotation de base `RotY(lacet)`.
        let y = Angle::from_raw(pose.yaw);
        let rotation = hadron_fx::Matrix33::rot_y(y.sin(), y.cos()).0;
        ge = crate::projectiles::base(rotation, Vec3::ZERO, ONE);
    }
    let clock = pose.clock;
    let whole = |length: u16| {
        let frames = i32::from(length.max(1));
        ((clock >> 12) % frames) as u16
    };
    let clip = a
        .clip
        .as_ref()
        .map(|(c, length)| (c, hadron_sim::part_view::loop_frame(clock, *length)));
    let vis = a.visibility.as_ref().map(|v| (v, whole(v.frame_count)));
    crate::software::play_program_full(
        &mut ge,
        &floor.model,
        Some(camera),
        |b| match clip {
            Some((c, frame)) if usize::from(b) < c.joints.len() => {
                BoneMove::Animated(c.joint(usize::from(b), frame))
            }
            _ => BoneMove::Rest,
        },
        |b, visible| vis.map_or(visible, |(v, f)| v.is_visible(f, usize::from(b))),
        |_, _| true,
        |call| {
            let mut look = look_of(call.material);
            let material = &floor.model.materials[usize::from(call.material)];
            if let Some(animated) = a.materials.as_ref().and_then(|an| {
                let f = whole(an.frame_count);
                Some(an.materials.iter().find(|t| t.name == material.name)?.at(f))
            }) {
                let (light, attr) = animated.apply(material.light, look.attr);
                look.attr = attr;
                look.dif_amb = light.diffuse_ambient.0;
                look.spe_emi = light.specular_emission.0;
            }
            let alpha = look.attr & 0x1F_0000;
            if pose.mode == 2 && alpha != 0 {
                look.attr = (look.attr & !0x1F_0000) | ((alpha >> 17) << 16);
            }
            if look.attr & 0x1F_0000 == 0 {
                return;
            }
            let srt = a.textures.as_ref().and_then(|an| {
                let f = whole(an.frame_count);
                Some(an.materials.iter().find(|t| t.name == material.name)?.at(f))
            });
            sender.send_animated(flush_p, floor, call, look, srt);
        },
    );
}

/// La maquette d'un diorama seule (la vitrine de la boutique de dioramas) : son socle, ses
/// animations, ses lampes, dans sa mémoire vidéo ; numéros de polygone depuis 1.
pub struct FloorLook {
    pub name: String,
    floor: Drawable,
    anims: FloorAnims,
    lamps: [Lamp; 4],
    pub vram: VideoMemory,
}

impl FloorLook {
    /// Le diorama de la fiche `perform/diorama/<name>.bin`.
    pub fn load(rom: &Rom, name: &str) -> anyhow::Result<Self> {
        Self::load_over(rom, name, None)
    }

    /// Comme [`Self::load`], chargé à la place de la maquette d'avant, dont la mémoire vidéo
    /// était `under` ([`VideoMemory::leftover`]).
    pub fn load_over(rom: &Rom, name: &str, under: Option<&VideoMemory>) -> anyhow::Result<Self> {
        let mut vram = under.map_or_else(VideoMemory::new, VideoMemory::leftover);
        let (floor, lamps) = load_diorama(rom, name, &mut vram)?;
        let anims = FloorAnims::load(rom, name, &floor);
        Ok(Self {
            name: name.to_owned(),
            floor,
            anims,
            lamps: crate::item_view::lamps(&lamps),
            vram,
        })
    }

    /// L'image (256 × 192) de la maquette vue par `camera`, dans la pose `pose`.
    pub fn render_with(
        &self,
        renderer: &mut Renderer,
        camera: &hadron_sim::part_view::MenuCamera,
        pose: FloorPose,
    ) -> crate::hd::Painted {
        self.render(renderer, &self.draw_list(camera, pose))
    }

    /// Le dessin d'une liste de [`Self::draw_list`].
    pub fn render(&self, renderer: &mut Renderer, list: &DrawList) -> crate::hd::Painted {
        paint_list(renderer, &self.vram, list)
    }

    /// La liste des polygones de [`Self::render_with`].
    pub fn draw_list(
        &self,
        camera: &hadron_sim::part_view::MenuCamera,
        pose: FloorPose,
    ) -> DrawList {
        let flush_p = crate::part_view::camera_projection(camera);
        let view = look_at(
            Vec3::from_raw(camera.eye),
            Vec3::from_raw(camera.up),
            Vec3::from_raw(camera.target),
        );
        let mut sender = Sender::new(&self.lamps, "maquette");
        if pose.mode != 1 {
            let floor = &self.floor;
            send_floor(
                &mut sender,
                &flush_p,
                &view,
                floor,
                &self.anims,
                pose,
                |m| hi_look(floor, m, 1),
            );
        }
        sender.finish()
    }
}

/// Le nombre de matériaux du socle du diorama `name` (les numéros de polygone qu'il prend).
pub(crate) fn diorama_materials(rom: &Rom, name: &str) -> anyhow::Result<u32> {
    let dio = hadron_assets::plain_file(rom, &format!("perform/diorama/{name}.bin"))?;
    let model: String = dio[..0x10]
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    let path = format!("diorama/{model}.lz/dio.nsbmd");
    let models = hadron_formats::read_models(&hadron_assets::plain_file(rom, &path)?)?;
    Ok(models.first().map_or(0, |m| m.materials.len() as u32))
}

/// Les lampes de la fiche de la carte : une seule, blanche, dirigée selon (−1, −1, −1)
/// (`GlbSetLightVector` sans normaliser).
pub fn map_lamps() -> [Lamp; 4] {
    std::array::from_fn(|i| {
        let word = pack_light_vector(i as u8, [-ONE; 3]);
        let color = if i == 0 { [31; 3] } else { [0; 3] };
        Lamp::new(word, &Matrix44::IDENTITY, color)
    })
}

/// Le socle d'un diorama, chargé dans `vram`, et ses lampes : sa fiche
/// `perform/diorama/<name>.bin` nomme le modèle en `+0` (`diorama/<modèle>.lz/dio.nsbmd`) et
/// porte 4 lampes dès `+0x20`, pas `0x18` (`MenuModelApplyLights`) `[CRA][code lu]`.
pub(crate) fn load_diorama(
    rom: &Rom,
    name: &str,
    vram: &mut VideoMemory,
) -> anyhow::Result<(Drawable, [hadron_formats::StageLamp; 4])> {
    let dio = hadron_assets::plain_file(rom, &format!("perform/diorama/{name}.bin"))?;
    let w = |at: usize| i32::from_le_bytes([dio[at], dio[at + 1], dio[at + 2], dio[at + 3]]);
    let lamps = std::array::from_fn(|i| {
        let at = 0x20 + 0x18 * i;
        hadron_formats::StageLamp {
            direction: [w(at), w(at + 4), w(at + 8)],
            color: [w(at + 12), w(at + 16), w(at + 20)],
        }
    });
    let floor = Drawable::load(rom, &diorama_model_path(rom, name)?, vram)?;
    Ok((floor, lamps))
}

/// Le chemin du modèle du diorama `name`, nommé en `+0` de sa fiche.
fn diorama_model_path(rom: &Rom, name: &str) -> anyhow::Result<String> {
    let dio = hadron_assets::plain_file(rom, &format!("perform/diorama/{name}.bin"))?;
    let model: String = dio[..0x10]
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    Ok(format!("diorama/{model}.lz/dio.nsbmd"))
}

/// Le Robo montré par la fiche du bas (`RoboViewScene` en mode 1), prêt à dessiner.
pub struct ShownRobo {
    /// Le socle du diorama, dessiné avant le Robo (le Garage ; aucun pour la fiche de la carte).
    floor: Option<Drawable>,
    models: Vec<Posed>,
    /// Les nœuds au repos, le cou nu (corps de type 1), le décalage du Robo (l'établi) et les
    /// matrices chargées des 20 nœuds.
    joints: [Joint; 20],
    neck_bare: bool,
    offset: [i32; 3],
    loaded: [[i32; 12]; 20],
    /// Le premier numéro de polygone du socle ; une maquette changée après le Robo : les
    /// numéros 1 à `low` (ceux du socle d'entrée) pour ses premiers matériaux, puis la suite dès
    /// `floor_first` (après le Robo).
    floor_first: u32,
    floor_low: u32,
    /// Le nom du socle et ceux des cinq pièces ; les numéros donnés par la réserve du Garage
    /// ([`crate::poly_ids`]), s'il y en a (sinon ceux d'au-dessus).
    names: (String, [String; 5]),
    poly_ids: Option<crate::poly_ids::PolyIds>,
    /// L'établi : l'éclat du « All clean! » (`coat_gloss`) et sa place s'il est montré.
    gloss: Option<Drawable>,
    gloss_pos: Option<[i32; 3]>,
    /// L'établi : les cinq modèles de touche (corps, gun, bombe, pod, jambes).
    hits: Vec<HitModel>,
    lamps: [Lamp; 4],
    /// Les animations de la maquette et leur horloge (fx32).
    floor_anims: FloorAnims,
    floor_clock: i32,
    /// Le lacet de la maquette (`+0xE` : la liste des dioramas la fait tourner).
    floor_yaw: u16,
    /// Le mode de la maquette (`MenuModelSetMode`, *Diorama*) : 0 *ON*, 1 *OFF* (pas dessinée,
    /// lampes fixes `SetFixedLightB`), 2 transparent (l'alpha de ses matériaux divisé par 2,
    /// `MenuModelCbHalveAlpha`).
    floor_mode: u8,
    /// Les émissions posées par la lueur de *POSE* (`MatSetEmission`) : (modèle, matériau,
    /// couleur) ; elles restent dans le modèle (le lâcher la remet à 0).
    emissions: Vec<(usize, u8, u16)>,
    /// Le Robo prêt (`EndDrawRobot` ne dessine rien tant que ses pièces se chargent).
    robo_shown: bool,
    /// Le Robo de fin (`EndRobo…` du « Robo de fin » : les pages *Enemy*, une pose de
    /// mouvement) : sa pose et son image. Le corps n'y charge aucun nœud : son programme joue
    /// la pose sur une base relevée du bassin et range ses os d'accroche dans la pile (cases
    /// 30 à 25) ; chaque pièce reprend la case de son os racine (`EndLegsJointCallback`,
    /// `0x020F8D70`…), comme la scène de fin `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé
    /// menu_robo_nodes, polygones de la page Enemy]`.
    end_pose: Option<(hadron_sim::pose::Clip, i32)>,
    /// La pose spéciale montrée (*Pose Robo*), à la place des matrices de la pose.
    special: Option<SpecialDraw>,
    /// L'établi : le mouvement de la pose et sa dernière image (os du corps non chargés).
    polish_clip: Option<(hadron_sim::pose::Clip, i32)>,
    /// La place du Robo sur sa maquette (`EndRoboPlaceOnMenuModel` : son repère), ajoutée à
    /// la levée du bassin (voir [`ShownRobo::set_place`]).
    place: [i32; 3],
    /// La projection, caméra comprise (`GlbFlushP`), et la caméra seule (4 × 3, les panneaux
    /// de la maquette).
    flush_p: Matrix44,
    camera: [i32; 12],
    vram: VideoMemory,
    renderer: Renderer,
}

impl ShownRobo {
    /// Le Robo `loadout` en modèles « hi », sali selon `dirt`, posé par le fichier de pose
    /// `pose`, vu par la caméra des menus.
    pub fn load(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        pose: &[u8],
    ) -> anyhow::Result<Self> {
        Self::load_with(rom, loadout, dirt, pose, None)
    }

    /// Le Robo du menu du Garage (`GarageDraw3D`) `[CRA][code lu ; relevé EXP-067 G1 d]` : le
    /// socle du diorama porté d'abord (`MenuModelUpdateDraw` : sa fiche `perform/diorama/<…>`
    /// nomme le modèle en `+0`, `DIO00_2` → `DIO_PARTS` ; polygones dès 1), puis le Robo à
    /// l'origine (polygones à la suite), sous les lampes de la fiche (`MenuModelApplyLights`)
    /// et la caméra fixe des menus (œil `(0, 10, 37)`, visé `(0, 10, 7)`, relevée).
    pub fn load_garage(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        pose: &[u8],
        diorama: &str,
    ) -> anyhow::Result<Self> {
        Self::load_with(rom, loadout, dirt, pose, Some(diorama))
    }

    /// Le Robo montré des pages *Enemy* (`GarageViewOnlyRoboSetPose`, EXP-070) : dans la pose du
    /// mouvement `motion` (la fiche de l'adversaire, `+0x70`), sur le diorama `diorama`.
    pub fn load_motion(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        motion: &str,
        diorama: &str,
    ) -> anyhow::Result<Self> {
        Self::load_posed(rom, loadout, dirt, Pose::Motion(motion), Some(diorama))
    }

    /// La place de l'os de base dessiné (la case 25 de la pile, `jnt_base`).
    pub fn base_position(&self) -> [i32; 3] {
        let m = &self.loaded[0];
        [m[9], m[10], m[11]]
    }

    /// Le Robo du Garage après *Change Diorama* (EXP-067 G6 d3) `[CRA][CONFIRMÉ EXP-067 G6 d3]` :
    /// le Robo garde les numéros de polygone qu'il avait derrière le socle d'entrée
    /// `entry_diorama` ; la nouvelle maquette `diorama`, chargée après lui, prend les suivants.
    pub fn load_garage_changed(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        pose: &[u8],
        entry_diorama: &str,
        diorama: &str,
    ) -> anyhow::Result<Self> {
        if entry_diorama == diorama {
            return Self::load_garage(rom, loadout, dirt, pose, diorama);
        }
        let first = 1 + diorama_materials(rom, entry_diorama)?;
        Self::load_posed(
            rom,
            loadout,
            dirt,
            Pose::File(pose, Some(first)),
            Some(diorama),
        )
    }

    /// Le Robo de l'établi (*Polish Robo*, EXP-067 G5 d4) `[CRA][code lu ; CONFIRMÉ EXP-067 G5
    /// d4]` : dans la pose n° 12 (`EndPoseToMotionCase` : `BRUSH_POSE`, `BRUSH_JM` pour un
    /// corps de genre 2, tenue à sa dernière image), décalé de `offset` (`Robo + 0x2B88`), sous
    /// les lampes du socle `DIO_BRUSH`. Le Robo garde les numéros de polygone qu'il avait au
    /// Garage (après les matériaux du socle `garage_diorama` ; sans Garage, le concours de
    /// nettoyage : dès 1) ; `DIO_BRUSH`, chargé après lui, prend les suivants.
    pub fn load_polish(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        garage_diorama: Option<&str>,
        offset: [i32; 3],
    ) -> anyhow::Result<Self> {
        let first = 1 + garage_diorama.map_or(Ok(0), |d| diorama_materials(rom, d))?;
        let mut robo = Self::load_posed(
            rom,
            loadout,
            dirt,
            Pose::Polish { first, offset },
            Some("DIO_BRUSH"),
        )?;
        robo.gloss = Some(Drawable::load(
            rom,
            "model_hi/effect/coat/coat_gloss.nsbmdlz",
            &mut robo.vram,
        )?);
        robo.load_hits(rom, loadout, false)?;
        Ok(robo)
    }

    fn load_with(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        pose: &[u8],
        diorama: Option<&str>,
    ) -> anyhow::Result<Self> {
        Self::load_posed(rom, loadout, dirt, Pose::File(pose, None), diorama)
    }

    fn load_posed(
        rom: &Rom,
        loadout: &Loadout,
        dirt: &DirtLevels,
        pose: Pose<'_>,
        diorama: Option<&str>,
    ) -> anyhow::Result<Self> {
        let sheet = hadron_assets::plain_file(rom, &format!("perform/body/{}.bin", loadout.body))?;
        let word = |at: usize| {
            i32::from_le_bytes([sheet[at], sheet[at + 1], sheet[at + 2], sheet[at + 3]])
        };
        let (body_type, size) = (i16::from_le_bytes([sheet[0x20], sheet[0x21]]), word(0x24));

        let mut vram = VideoMemory::new();
        // Le diorama, chargé avant le Robo.
        let mut stage_lamps = None;
        let mut floor_anims = FloorAnims::default();
        let floor = match diorama {
            Some(name) => {
                let (floor, lamps) = load_diorama(rom, name, &mut vram)?;
                stage_lamps = Some(lamps);
                floor_anims = FloorAnims::load(rom, name, &floor);
                Some(floor)
            }
            None => None,
        };
        let floor_materials = floor.as_ref().map_or(0, |f| f.model.materials.len() as u32);
        let first = match pose {
            Pose::Polish { first, .. } => first,
            Pose::File(_, Some(first)) => first,
            Pose::File(_, None) | Pose::Motion(_) => 1 + floor_materials,
        };
        let body_path = hadron_assets::hi_body_model_path(rom, &loadout.body)?;
        let body = load_dirty(rom, &body_path, None, dirt, &mut vram)?;
        let ((joints, rotations), offset, body_nodes) = match pose {
            Pose::File(bytes, _) => (
                (rest_joints(&body.model), pose_rotations(bytes)),
                [0; 3],
                &BODY_LOADS[..],
            ),
            Pose::Polish { offset, .. } => (
                polish_pose(rom, &body.model, body_type)?,
                offset,
                &POLISH_BODY_LOADS[..],
            ),
            Pose::Motion(name) => (
                motion_pose(rom, &body.model, name)?,
                [0, motion_lift(rom, &body.model, name)?, 0],
                &BODY_LOADS[..],
            ),
        };
        let draw = draw_matrices(&joints, &rotations, &IDENTITY);
        // L'établi ne traite pas le cou à part.
        let neck_bare = body_type == 1 && matches!(pose, Pose::File(..));
        let loaded = load_matrices(&joints, &draw, neck_bare, offset);
        let bone_of = |model: &Model, name: &str| {
            model
                .bones
                .iter()
                .position(|b| b.name == name)
                .and_then(|i| u8::try_from(i).ok())
        };
        let body_loads = body_nodes
            .iter()
            .filter_map(|&k| Some((bone_of(&body.model, JOINTS[k])?, k)))
            .collect();
        let mut next_id = first + body.model.materials.len() as u32;
        let body_hooks = crate::ending::hooks_of(&body.model, &crate::ending::BODY_HOOKS);
        // Le Robo de fin (une pose de mouvement) : la pose jouée par le programme du corps.
        let end_pose = match pose {
            Pose::Motion(name) => {
                let clip = motion_clip(rom, &body.model, name)?;
                let frame = last_frame(&clip);
                Some((clip, frame))
            }
            _ => None,
        };
        // L'établi : les os du corps sans matrice chargée (les `msh_*`) prennent la valeur du
        // mouvement de la pose à sa dernière image (une rotation identité, là où le modèle
        // range une petite rotation de repos : `SV_01`) `[CRA][CONFIRMÉ EXP-073 B4 : relevés
        // de la puce du concours]`.
        let polish_clip = match pose {
            Pose::Polish { .. } => {
                let clip = motion_clip(rom, &body.model, polish_motion(body_type))?;
                let frame = last_frame(&clip);
                Some((clip, frame))
            }
            _ => None,
        };
        let mut models = vec![Posed {
            drawable: body,
            loads: body_loads,
            first_id: first,
            anim: None,
            player: PartPlayer::default(),
            hooks: body_hooks,
        }];
        for (kind, bones) in PART_JOINTS {
            let sheet = match kind {
                PartKind::Gun => &loadout.gun,
                PartKind::Bomb => &loadout.bomb,
                PartKind::Pod => &loadout.pod,
                PartKind::Legs => &loadout.legs,
            };
            let path = hadron_assets::hi_part_model_path(rom, kind, sheet)?;
            // Une pièce factice (`*998`, `*999`) ne lit aucune archive de salissure : les
            // textures de son modèle (`HiRobo + 0x2BD8`…).
            let drawable = if sheet.ends_with("998") || sheet.ends_with("999") {
                Drawable::load(rom, &path, &mut vram)?
            } else {
                load_dirty(rom, &path, Some(kind), dirt, &mut vram)?
            };
            let loads = bones
                .iter()
                .filter_map(|&(name, k)| Some((bone_of(&drawable.model, name)?, k)))
                .collect();
            let first_id = next_id;
            next_id += drawable.model.materials.len() as u32;
            let anim = part_clip(rom, &path, &drawable);
            let hooks = crate::ending::PART_HOOKS
                .iter()
                .find(|(k, _)| *k == kind)
                .map_or_else(Vec::new, |(_, h)| {
                    crate::ending::hooks_of(&drawable.model, h)
                });
            models.push(Posed {
                drawable,
                loads,
                first_id,
                anim,
                player: PartPlayer::default(),
                hooks,
            });
        }

        // La fiche de la carte : [`map_lamps`] ; le Garage : celles de la fiche du diorama.
        let lamps = stage_lamps
            .as_ref()
            .map_or_else(map_lamps, crate::item_view::lamps);
        let camera = if floor.is_some() {
            MenuCamera {
                eye: Vec3::from_raw([0, 10 << 12, 37 << 12]),
                target: Vec3::from_raw([0, 10 << 12, 7 << 12]),
                up: Vec3::from_raw([0, ONE, 0]),
            }
        } else {
            menu_camera(Fx32::from_raw(size), &loadout.body)
        };
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&perspective_w(&MENU_LENS, Fx32::from_int(2)));
        view.mult_4x3(&look_at(camera.eye, camera.up, camera.target));
        let (floor_first, floor_low) = match pose {
            Pose::Polish { .. } => (next_id, 0),
            // `PolyIdPoolAssignModel` : chaque matériau prend le plus petit numéro libre ; ceux
            // du socle d'entrée (1 à `first − 1`) sont rendus avant le chargement.
            Pose::File(_, Some(first)) => (next_id, first - 1),
            Pose::File(_, None) | Pose::Motion(_) => (1, 0),
        };
        Ok(Self {
            floor,
            models,
            joints,
            neck_bare,
            offset,
            loaded,
            floor_first,
            floor_low,
            names: (
                diorama.unwrap_or_default().to_owned(),
                [
                    loadout.body.clone(),
                    loadout.gun.clone(),
                    loadout.bomb.clone(),
                    loadout.pod.clone(),
                    loadout.legs.clone(),
                ],
            ),
            poly_ids: None,
            gloss: None,
            gloss_pos: None,
            hits: Vec::new(),
            lamps,
            floor_mode: 0,
            floor_anims,
            floor_clock: 0,
            floor_yaw: 0,
            emissions: Vec::new(),
            robo_shown: true,
            end_pose,
            special: None,
            polish_clip,
            place: [0; 3],
            flush_p: view.projection,
            camera: look_at(camera.eye, camera.up, camera.target),
            vram,
            renderer: Renderer::new(),
        })
    }

    /// Ce que la réserve des numéros du Garage voit de ce Robo : son socle et ses cinq pièces,
    /// chacun avec son nombre de matériaux.
    pub fn id_keys(&self) -> ((&str, usize), [(&str, usize); 5]) {
        let floor = self.floor.as_ref().map_or(0, |f| f.model.materials.len());
        let (floor_name, parts) = &self.names;
        let count = |k: usize| {
            self.models
                .get(k)
                .map_or(0, |m| m.drawable.model.materials.len())
        };
        (
            (floor_name, floor),
            std::array::from_fn(|k| (parts[k].as_str(), count(k))),
        )
    }

    /// Les numéros de polygone donnés par la réserve du Garage.
    pub fn set_poly_ids(&mut self, ids: crate::poly_ids::PolyIds) {
        self.poly_ids = Some(ids);
    }

    /// Les polygones du Robo (`EndDrawRobot`) : chaque modèle joué au repos depuis l'identité,
    /// ses os accrochés remplacés par la matrice de leur nœud (`MTX_LOAD_4x3`, au moment C).
    pub fn draw_list(&self) -> DrawList {
        // `SetFixedLightB` : la lampe 0 seule, blanche, selon (1, −1, −1) sans normaliser.
        let fixed: [Lamp; 4] = std::array::from_fn(|i| {
            let word = pack_light_vector(i as u8, [0xFFF, -ONE, -ONE]);
            let color = if i == 0 { [31; 3] } else { [0; 3] };
            Lamp::new(word, &Matrix44::IDENTITY, color)
        });
        let lamps = if self.floor_mode == 1 {
            &fixed
        } else {
            &self.lamps
        };
        let mut sender = Sender::new(lamps, "nous");
        if let Some(floor) = self.floor.as_ref().filter(|_| self.floor_mode != 1) {
            let look_of = |material: u8| {
                let m = u32::from(material);
                let first = if m < self.floor_low {
                    1
                } else {
                    self.floor_first - self.floor_low
                };
                match &self.poly_ids {
                    Some((ids, _)) => crate::ending::hi_look_id(
                        floor,
                        material,
                        ids.get(m as usize).copied().unwrap_or(first + m),
                    ),
                    None => hi_look(floor, material, first),
                }
            };
            let pose = FloorPose {
                clock: self.floor_clock,
                yaw: self.floor_yaw,
                mode: self.floor_mode,
            };
            send_floor(
                &mut sender,
                &self.flush_p,
                &self.camera,
                floor,
                &self.floor_anims,
                pose,
                look_of,
            );
        }
        // La pile des matrices, gardée d'un modèle au suivant (le Robo de fin : les cases que
        // le corps range).
        let mut stacks: Option<([Matrix44; 32], [Matrix44; 32])> = None;
        let special = self.special.as_ref();
        let end = special
            .map(|s| (&s.clip, s.frame))
            .or(self.end_pose.as_ref().map(|(c, f)| (c, *f)));
        let base = special.map_or(self.offset, |s| s.base);
        let polish = self.polish_clip.as_ref();
        for (m, posed) in self.models.iter().enumerate().filter(|_| self.robo_shown) {
            let end = end.filter(|_| m == 0 || !special.is_some_and(|s| s.split));
            let mut ge = GeometryEngine::default();
            ge.set_mode(2);
            ge.identity();
            if let Some((p, v)) = stacks {
                (ge.position_stack, ge.vector_stack) = (p, v);
            }
            // Le corps du Robo de fin : base relevée du bassin, rotation identité, échelle 1.
            if m == 0 && end.is_some() {
                let [x, y, z] = base;
                ge.mult_4x3(&[ONE, 0, 0, 0, ONE, 0, 0, 0, ONE, x, y, z]);
            }
            let drawable = &posed.drawable;
            let anim = posed.anim.as_ref().filter(|_| posed.player.playing);
            let frame = anim.map_or(0, |(_, length)| {
                hadron_sim::part_view::held_frame(posed.player.frame, *length)
            });
            play_program_hooked(
                &mut ge,
                &drawable.model,
                |b| match (end, anim) {
                    (Some((clip, f)), _) if m == 0 => {
                        BoneMove::Animated(clip.joint(usize::from(b), f))
                    }
                    (Some(_), _) if posed.hooks.iter().any(|&(h, _)| h == b) => {
                        let slot = posed
                            .hooks
                            .iter()
                            .find(|&&(h, _)| h == b)
                            .map_or(0, |h| h.1);
                        BoneMove::Slot(slot)
                    }
                    (_, Some((clip, _))) if usize::from(b) < clip.joints.len() => {
                        BoneMove::Animated(clip.joint(usize::from(b), frame))
                    }
                    _ => match polish {
                        Some((clip, f))
                            if m == 0 && !posed.loads.iter().any(|&(lb, _)| lb == b) =>
                        {
                            BoneMove::Animated(clip.joint(usize::from(b), *f))
                        }
                        _ => BoneMove::Rest,
                    },
                },
                |_, visible| visible,
                |bone, ge| {
                    if end.is_some() {
                        if m == 0
                            && let Some(&(_, slot)) = posed.hooks.iter().find(|(b, _)| *b == bone)
                        {
                            // `EndBodyJointCallback`, poses 9 à 11 : la base garde le tour que
                            // *TURN* lui a donné (`MTX_MULT_3x3`).
                            if slot == BASE_SLOT
                                && let Some(s) = special
                            {
                                ge.mult_3x3(&s.turn);
                            }
                            ge.store(slot.into());
                        }
                    } else if let Some(&(_, k)) = posed.loads.iter().find(|(b, _)| *b == bone) {
                        ge.load_4x3(&self.loaded[k]);
                    }
                    true
                },
                |call| {
                    let mut look = match self.poly_ids.as_ref().and_then(|(_, p)| p.get(m)) {
                        Some(ids) => crate::ending::hi_look_id(
                            drawable,
                            call.material,
                            ids.get(usize::from(call.material))
                                .copied()
                                .unwrap_or(posed.first_id + u32::from(call.material)),
                        ),
                        None => hi_look(drawable, call.material, posed.first_id),
                    };
                    if let Some(&(_, _, color)) = self
                        .emissions
                        .iter()
                        .find(|e| e.0 == m && e.1 == call.material)
                    {
                        look.spe_emi = (look.spe_emi & 0xFFFF) | (u32::from(color) << 16);
                    }
                    sender.send(&self.flush_p, drawable, call, look);
                },
            );
            stacks = Some((ge.position_stack, ge.vector_stack));
        }
        if let (Some(gloss), Some(pos)) = (&self.gloss, self.gloss_pos) {
            send_gloss(&mut sender, &self.flush_p, gloss, pos);
        }
        sender.finish()
    }

    /// Le rayon du stylet de l'établi (`BrushScreenDrawAndPickPart`) `[CRA][code lu ; CONFIRMÉ
    /// EXP-067 G5 d4]` : le point `(x, y)` de l'écran devient un segment
    /// (`HubViewTouchRay`) ; les cinq modèles de touche, posés par les matrices de dessin
    /// `draw`, sont rejoués dans l'ordre corps, gun, bombe, jambes, pod ; chaque forme
    /// (`RayPickShapeCallback`) ramène le segment dans son repère, teste ses triangles et garde
    /// l'impact le plus proche du point proche ; la pièce la plus proche l'emporte (à égalité,
    /// la première). Rend l'os de la forme touchée (`PartHitShapeToBone`). Tout en fx32
    /// (`hadron_fx::ray::touch_ray`, `hadron_sim::collision::ray_pick_shape`).
    pub fn pick(
        &self,
        camera: &hadron_sim::part_view::MenuCamera,
        draw: &[[i32; 12]; 20],
        x: i32,
        y: i32,
    ) -> Option<usize> {
        self.pick_hit(camera, draw, x, y, &[0, 1, 2, 4, 3])
            .map(|(j, _)| j)
    }

    /// Le rayon du stylet de *POSE* (`GarageTouchPickRoboPart`, `0x020EAF04`) `[CRA][code lu]` :
    /// comme [`Self::pick`], mais sans le pod (corps, gun, bombe, jambes : masques 2, 4, 8,
    /// 0x10), et le point touché (`RayPickResult`, dans le monde, fx32), d'où part le geste.
    /// Les modèles de touche sont ceux de *POSE* (`load_hits` avec `pose`).
    pub fn pick_pose(
        &self,
        camera: &hadron_sim::part_view::MenuCamera,
        draw: &[[i32; 12]; 20],
        x: i32,
        y: i32,
    ) -> Option<(usize, [i32; 3])> {
        self.pick_hit(camera, draw, x, y, &[0, 1, 2, 4])
    }

    /// Le rayon contre les modèles de touche `parts` (dans l'ordre du jeu) : l'os de la forme
    /// touchée la plus proche et le point touché (monde, fx32) ; rien hors de la fenêtre.
    fn pick_hit(
        &self,
        camera: &hadron_sim::part_view::MenuCamera,
        draw: &[[i32; 12]; 20],
        x: i32,
        y: i32,
        parts: &[usize],
    ) -> Option<(usize, [i32; 3])> {
        let (near, far, _) = hadron_fx::ray::touch_ray(x, y, camera.eye, camera.up, camera.target)?;
        let (near, far) = (Vec3::from_raw(near), Vec3::from_raw(far));
        // Les rappels du dessin (l'établi ne traite pas le cou à part : `neck_bare` faux).
        let loaded = load_matrices(&self.joints, draw, self.neck_bare, self.offset);
        let mut best: Option<(i32, usize, Vec3)> = None;
        for &k in parts {
            let Some(hit) = self.hits.get(k) else {
                continue;
            };
            // `RayPickBegin` : la plus grande distance 0xFFFF000.
            let mut part: Option<(i32, usize, Vec3)> = None;
            let mut ge = GeometryEngine::default();
            ge.set_mode(2);
            ge.identity();
            play_program_hooked(
                &mut ge,
                &hit.model,
                |_| BoneMove::Rest,
                |_, visible| visible,
                |bone, ge| {
                    if let Some(&(_, j)) = hit.loads.iter().find(|(b, _)| *b == bone) {
                        ge.load_4x3(&loaded[j]);
                    }
                    true
                },
                |call| {
                    let Some(piece) = hit.model.pieces.get(usize::from(call.piece)) else {
                        return;
                    };
                    // La matrice courante (`ReadCurrentMatrix`) : les 4 lignes, 3 colonnes.
                    let m: [i32; 12] =
                        std::array::from_fn(|i| call.position.0[4 * (i / 3) + i % 3]);
                    let triangles = hadron_assets::shape_triangles(piece);
                    if let Some((p, d, _)) = ray_pick_shape(&m, &triangles, near, far)
                        && d.raw() < part.map_or(0xFFF_F000, |(b, ..)| b)
                    {
                        part = Some((d.raw(), usize::from(call.piece), p));
                    }
                },
            );
            if let Some((d, shape, p)) = part
                && best.is_none_or(|(b, ..)| d < b)
                && let Some(joint) = hit.shape_joint.get(shape).copied().flatten()
            {
                best = Some((d, joint, p));
            }
        }
        best.map(|(_, j, p)| (j, p.raw()))
    }

    /// Les modèles de touche des pièces `loadout`, pour le rayon du stylet : ceux de l'établi
    /// (`0x020FBDA4`, `X_HB`) ou de *POSE* (`pose`, `0x020FBE38`, `X_HP`). Chacun rejoué avec
    /// les rappels du modèle visible (même squelette) : `Brush*JointLoadMtx` pour l'établi,
    /// `End*JointLoadMtx` pour *POSE* (le bassin non chargé, le cou à part), ceux que le Robo
    /// montré a déjà.
    pub fn load_hits(&mut self, rom: &Rom, loadout: &Loadout, pose: bool) -> anyhow::Result<()> {
        self.hits.clear();
        let paths = [
            hadron_assets::hi_body_model_path(rom, &loadout.body)?,
            hadron_assets::hi_part_model_path(rom, PartKind::Gun, &loadout.gun)?,
            hadron_assets::hi_part_model_path(rom, PartKind::Bomb, &loadout.bomb)?,
            hadron_assets::hi_part_model_path(rom, PartKind::Pod, &loadout.pod)?,
            hadron_assets::hi_part_model_path(rom, PartKind::Legs, &loadout.legs)?,
        ];
        for (k, path) in paths.iter().enumerate() {
            let model = crate::garage_polish_view::hit_model(rom, path, k == 0, pose)?;
            let visible = &self.models[k].drawable.model;
            // L'os de chaque forme : la table du rang de `polygonN` dans le modèle visible.
            let shape_joint = (0..model.pieces.len())
                .map(|i| {
                    let n: usize = visible
                        .pieces
                        .get(i)?
                        .name
                        .strip_prefix("polygon")?
                        .parse()
                        .ok()?;
                    crate::garage_polish_view::SHAPE_JOINTS[k]
                        .iter()
                        .find(|(p, _)| *p == n)
                        .map(|&(_, j)| j)
                })
                .collect();
            self.hits.push(HitModel {
                model,
                loads: self.models[k].loads.clone(),
                shape_joint,
            });
        }
        Ok(())
    }

    /// Les animations des pièces (gun, bombe, pod, jambes : `EndRoboPartAnimsRequest`) : chaque
    /// pièce demandée dans le sens `forward[k]`.
    pub fn request_parts(&mut self, forward: [bool; 4]) {
        for (posed, f) in self.models[1..].iter_mut().zip(forward) {
            posed.player.request(f);
        }
    }

    /// Une demande pour la pièce `k` (0 gun, 1 bombe, 2 pod, 3 jambes).
    pub fn request_part(&mut self, k: usize, forward: bool) {
        if let Some(posed) = self.models.get_mut(k + 1) {
            posed.player.request(forward);
        }
    }

    /// Le lecteur de chaque pièce (gun, bombe, pod, jambes).
    pub fn part_players(&self) -> [PartPlayer; 4] {
        std::array::from_fn(|k| {
            self.models
                .get(k + 1)
                .map_or_else(PartPlayer::default, |p| p.player)
        })
    }

    /// Les lecteurs des pièces repris tels quels.
    pub fn set_part_players(&mut self, players: [PartPlayer; 4]) {
        for (posed, p) in self.models[1..].iter_mut().zip(players) {
            posed.player = p;
        }
    }

    /// Un dessin du Robo (`EndDrawRobot`) : les animations des pièces avancent.
    pub fn advance_parts(&mut self) {
        for posed in &mut self.models[1..] {
            if let Some((_, length)) = &posed.anim {
                posed.player.advance(*length);
            }
        }
    }

    /// La lueur de *POSE* (`PoseJointGlowStep`, `0x020EAD14`) : l'émission grise `level` (0 à
    /// 31) du matériau `mat_<os>` de l'os `joint` (`HiRobo + 0x2A04`), dans le modèle de la
    /// pièce qui le porte ; elle reste posée jusqu'à la suivante.
    pub fn set_glow(&mut self, joint: usize, level: i32) {
        let part = usize::from(hadron_sim::garage::pose_edit::glow_part(joint));
        let name = format!("mat_{}", JOINTS[joint].trim_start_matches("jnt_"));
        let Some(material) = self.models.get(part).and_then(|p| {
            p.drawable
                .model
                .materials
                .iter()
                .position(|m| m.name == name)
                .and_then(|i| u8::try_from(i).ok())
        }) else {
            return;
        };
        let level = level.clamp(0, 31) as u16;
        let color = level | level << 5 | level << 10;
        self.emissions.retain(|e| (e.0, e.1) != (part, material));
        self.emissions.push((part, material, color));
    }

    /// Le Robo dessiné ou non (ses pièces en cours de chargement).
    pub fn set_robo_shown(&mut self, shown: bool) {
        self.robo_shown = shown;
    }

    /// Les émissions posées par la lueur, à reprendre telles quelles.
    pub fn emissions(&self) -> Vec<(usize, u8, u16)> {
        self.emissions.clone()
    }

    pub fn set_emissions(&mut self, emissions: Vec<(usize, u8, u16)>) {
        self.emissions = emissions;
    }

    /// `MenuModelCalcNulPositions` (`MenuModelCbReadNulPos`) : la place des nœuds `nul_pos1` à
    /// `nul_pos3` de la maquette dans son dessin (la rotation de base, ses animations à
    /// l'horloge du moment ; la caméra est dans la projection) `[CRA][code lu]`. Un nœud absent
    /// reste à 0.
    pub fn floor_nul_positions(&self) -> [[i32; 3]; 3] {
        let mut out = [[0; 3]; 3];
        let Some(floor) = self.floor.as_ref() else {
            return out;
        };
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        if self.floor_yaw != 0 {
            let y = Angle::from_raw(self.floor_yaw);
            let rotation = hadron_fx::Matrix33::rot_y(y.sin(), y.cos()).0;
            ge = crate::projectiles::base(rotation, Vec3::ZERO, ONE);
        }
        let clip = self.floor_anims.clip.as_ref().map(|(c, length)| {
            (
                c,
                hadron_sim::part_view::loop_frame(self.floor_clock, *length),
            )
        });
        let nul: Vec<Option<usize>> = floor
            .model
            .bones
            .iter()
            .map(|b| match b.name.as_str() {
                "nul_pos1" => Some(0),
                "nul_pos2" => Some(1),
                "nul_pos3" => Some(2),
                _ => None,
            })
            .collect();
        play_program_hooked(
            &mut ge,
            &floor.model,
            |b| match clip {
                Some((c, frame)) if usize::from(b) < c.joints.len() => {
                    BoneMove::Animated(c.joint(usize::from(b), frame))
                }
                _ => BoneMove::Rest,
            },
            |_, visible| visible,
            |bone, ge| {
                if let Some(Some(k)) = nul.get(usize::from(bone)) {
                    let m = ge.position.to_4x3();
                    out[*k] = [m[9], m[10], m[11]];
                }
                true
            },
            |_| {},
        );
        out
    }

    /// L'horloge des animations de la maquette (`PartView::model`, fx32) et son lacet.
    pub fn set_floor_clock(&mut self, clock: i32, yaw: u16) {
        self.floor_clock = clock;
        self.floor_yaw = yaw;
    }

    /// Le Robo posé à `place` sur sa maquette (`EndRoboPlaceOnMenuModel` : le repère
    /// `nul_pos1` de son diorama, à l'origine pour `DIO_PARTS`, à (0 ; −19 ; 0) pour
    /// `DIO00_6`) `[CRA][CONFIRMÉ EXP-073 : polygones de la page Enemy de cmd002]`.
    pub fn set_place(&mut self, place: [i32; 3]) {
        let delta: [i32; 3] = std::array::from_fn(|k| place[k] - self.place[k]);
        self.place = place;
        for (o, d) in self.offset.iter_mut().zip(delta) {
            *o += d;
        }
        for m in &mut self.loaded {
            for (t, d) in m[9..12].iter_mut().zip(delta) {
                *t += d;
            }
        }
    }

    /// Le mode de la maquette (*Diorama* : 0 *ON*, 1 *OFF*, 2 transparent).
    pub fn set_floor_mode(&mut self, mode: u8) {
        self.floor_mode = mode;
    }

    /// L'éclat du « All clean! » montré à `pos` (la place de base), ou caché.
    pub fn set_gloss(&mut self, pos: Option<[i32; 3]>) {
        self.gloss_pos = pos;
    }

    /// Le Robo reposé : les matrices de dessin `draw` des 20 nœuds (l'établi : les pivots).
    /// Le modèle du corps.
    pub fn body_model(&self) -> &Model {
        &self.models[0].drawable.model
    }

    /// Le Robo dans le mouvement `clip` à l'image `frame` (20.12) : la pose d'une fiche des
    /// pages *Enemy* (`PartViewJob…Pose` sur le Robo montré, EXP-070), ou la dernière image de
    /// sa pose de vue seule ; la levée du bassin comprise.
    pub fn set_clip_frame(&mut self, clip: &hadron_sim::pose::Clip, frame: i32) {
        let body = &self.models[0].drawable.model;
        let (joints, rotations) = clip_pose(body, clip, frame);
        let [x, y, z] = self.place;
        self.offset = [x, y + clip_lift(body, clip, frame), z];
        if self.end_pose.is_some() {
            self.end_pose = Some((clip.clone(), frame));
        }
        self.joints = joints;
        let draw = draw_matrices(&self.joints, &rotations, &IDENTITY);
        self.loaded = load_matrices(&self.joints, &draw, self.neck_bare, self.offset);
    }

    pub fn set_draw_matrices(&mut self, draw: &[[i32; 12]; 20]) {
        self.loaded = load_matrices(&self.joints, draw, self.neck_bare, self.offset);
    }

    /// La pose spéciale à montrer (`clip` à l'image `frame`, le Robo en `place`, sa base tournée de
    /// `turn`), ou la pose réglée à la main `[CRA][code lu ; CONFIRMÉ EXP-074 : special]`.
    pub fn set_special(&mut self, special: Option<&crate::garage_dio_view::SpecialFrame>) {
        self.special = special.map(|s| {
            let [x, y, z] = s.place;
            SpecialDraw {
                base: [x, y + clip_lift(self.body_model(), &s.clip, s.frame), z],
                clip: s.clip.clone(),
                frame: s.frame,
                turn: s.turn,
                split: s.split,
            }
        });
    }

    /// Vu désormais par la caméra des menus `c` : sa projection et la caméra des panneaux.
    pub fn set_camera(&mut self, c: &hadron_sim::part_view::MenuCamera) {
        self.flush_p = crate::part_view::camera_projection(c);
        self.camera = look_at(
            Vec3::from_raw(c.eye),
            Vec3::from_raw(c.up),
            Vec3::from_raw(c.target),
        );
    }

    /// Vu désormais par la projection `flush_p` (`GlbFlushP`, caméra comprise).
    pub fn set_projection(&mut self, flush_p: Matrix44) {
        self.flush_p = flush_p;
    }

    /// Notre mémoire vidéo des textures.
    pub fn video_memory(&self) -> &VideoMemory {
        &self.vram
    }

    /// L'image du Robo (256 × 192).
    pub fn render(&mut self) -> crate::hd::Painted {
        let list = self.draw_list();
        self.render_list(&list)
    }

    /// L'image d'une liste de [`Self::draw_list`].
    pub fn render_list(&mut self, list: &DrawList) -> crate::hd::Painted {
        paint_list(&mut self.renderer, &self.vram, list)
    }

    /// L'image du Robo vu par une autre caméra (projection `flush_p`, `GlbFlushP`) : celle de
    /// la vitrine du Garage, avant le retour de la caméra du menu.
    pub fn render_from(&mut self, flush_p: Matrix44) -> crate::hd::Painted {
        let fixed = std::mem::replace(&mut self.flush_p, flush_p);
        let image = self.render();
        self.flush_p = fixed;
        image
    }

    /// La liste de [`ShownRobo::render_from`].
    pub fn draw_list_from(&mut self, flush_p: Matrix44) -> DrawList {
        let fixed = std::mem::replace(&mut self.flush_p, flush_p);
        let list = self.draw_list();
        self.flush_p = fixed;
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_turns_then_moves_its_children() {
        // Un quart de tour autour de z au nœud 1 : le nœud 2, à (1, 0, 0) de lui, part en y.
        let mut joints = [Joint {
            local: IDENTITY,
            scale: [ONE; 3],
        }; 20];
        joints[2].local[9] = ONE;
        let mut rotations = [[ONE, 0, 0, 0, ONE, 0, 0, 0, ONE]; 20];
        rotations[1] = [0, ONE, 0, -ONE, 0, 0, 0, 0, ONE];
        let m = draw_matrices(&joints, &rotations, &IDENTITY);
        assert_eq!(&m[2][9..12], &[0, ONE, 0]);
    }
}
