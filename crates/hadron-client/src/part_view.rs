//! Le présentoir des pièces dessiné par la puce imitée (EXP-067, Battle Data, partie d2e1) : le
//! socle quadrillé (`DIO_PARTS`) et le Robo d'exposition, posés comme la simulation
//! `hadron_sim::part_view` le dit à chaque tour.
//!
//! Image : la vitrine du magasin de figurines. Le socle d'abord ; puis, s'il est prêt, le corps
//! dans sa pose (qui boucle), qui laisse des crochets à ses coudes, à son dos et à ses genoux ;
//! chaque pièce prête s'y accroche et joue sa propre animation.
//!
//! Ce que fait le jeu `[CRA][code lu]` (`HubSceneUpdate`, vue 3 ; fiche
//! `docs/re/systems/part-view.md`) :
//! 1. la caméra des menus (`ViewCamSetPerspectiveLookAt`) ;
//! 2. le socle (`MenuModelUpdateDraw`) : échelle 1, à l'origine, tourné de son lacet (nul) ;
//! 3. le Robo (`EndDrawRobot`), comme la scène de fin : le corps (si prêt) à sa place, levée du
//!    décalage du bassin, ses crochets rangés dans la pile de la puce ; puis le gun, la bombe,
//!    le pod et les jambes (si prêts), base identité, leurs os racines repris des crochets.

use hadron_assets::VideoMemory;
use hadron_formats::read_animations;
use hadron_fx::geometry::GeometryEngine;
use hadron_fx::light::Lamp;
use hadron_fx::view::{look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};
use hadron_raster::render::Renderer;
use hadron_rom::Rom;
use hadron_sim::part_view::{Part, PartView, held_frame, loop_frame};
use hadron_sim::pose::Clip;

use crate::ending::{BODY_HOOKS, PART_HOOKS, hi_look, hooks_of, pelvis_lift};
use crate::garage_robo::MENU_LENS;
use crate::item_view::lamps;
use crate::software::{
    BoneMove, DrawList, Drawable, Look, Sender, paint_list, play_program_hooked, with_lights_and_id,
};

/// Le socle des pièces : la fiche `perform/diorama/DIO_PARTS` (son modèle et sa lampe).
const FLOOR_SHEET: &str = "DIO_PARTS";

/// Les premiers numéros de polygone : le socle prend 1 et 2 (relevé), le Robo la suite
/// (la réserve `PolyIdPool` les donne dans l'ordre des chargements `[CRA][code lu ;
/// CONFIRMÉ EXP-067 G7]`, docs/re/systems/garage-customize.md).
const FLOOR_FIRST_ID: u32 = 1;

/// Une pièce « hi » prête à dessiner : son modèle, ses os accrochés, le premier numéro de
/// polygone de ses matériaux, son animation (et sa longueur, 20.12).
struct HiPart {
    drawable: Drawable,
    hooks: Vec<(u8, u8)>,
    first_id: u32,
    anim: Option<(Clip, i32)>,
}

/// Le Robo d'exposition et le socle, prêts à dessiner.
pub struct PartViewLook {
    floor: Drawable,
    body: Drawable,
    body_hooks: Vec<(u8, u8)>,
    body_first_id: u32,
    pelvis_bone: Option<u8>,
    pelvis_rest: i32,
    parts: Vec<HiPart>,
    /// Les poses de la fiche `body_motion_hi` du corps, par case (et leur longueur, 20.12).
    poses: Vec<Option<(Clip, i32)>>,
    lamps: [Lamp; 4],
    vram: VideoMemory,
    /// Le nom du socle et ceux des cinq pièces ; les numéros donnés par la réserve du Garage
    /// ([`crate::poly_ids`]), s'il y en a.
    names: (String, [String; 5]),
    poly_ids: Option<crate::poly_ids::PolyIds>,
}

/// Une animation « hi » d'un modèle : le premier clip du fichier `path`, et sa longueur.
fn clip_of(rom: &Rom, path: &str, model: &Drawable) -> Option<(Clip, i32)> {
    let bytes = hadron_assets::plain_file(rom, path).ok()?;
    let animation = read_animations(&bytes).ok()?.into_iter().next()?;
    let length = i32::from(animation.frame_count) << 12;
    let clip = hadron_assets::clip_from(&animation, &bytes, &model.model.bones).ok()?;
    Some((clip, length))
}

impl PartViewLook {
    /// Le Robo d'exposition fait des fiches `names` (corps, gun, bombe, pod, jambes ; textures
    /// propres : le mode 3 ne charge pas de saleté) et le socle.
    pub fn load(rom: &Rom, names: [&str; 5]) -> anyhow::Result<Self> {
        Self::load_with(rom, names, FLOOR_SHEET, None)
    }

    /// Le Robo de la vitrine du Garage (mode 7, EXP-067 G2 d5c) : les fiches `names`, salies
    /// selon `dirt` (le Robo habillé), sur le socle du diorama `diorama` (sa fiche
    /// `perform/diorama/<…>` et ses lampes : `DIO_PARTS` dans une liste, le diorama porté au
    /// menu) ; une pièce « ??? »
    /// (`dummy`) garde les textures de son modèle : le jeu ne lit pas son archive de salissure.
    pub fn load_garage(
        rom: &Rom,
        names: [&str; 5],
        dirt: &hadron_assets::DirtLevels,
        dummy: [bool; 5],
        diorama: &str,
    ) -> anyhow::Result<Self> {
        Self::load_with(rom, names, diorama, Some((dirt, dummy)))
    }

    fn load_with(
        rom: &Rom,
        names: [&str; 5],
        floor_sheet: &str,
        dirt: Option<(&hadron_assets::DirtLevels, [bool; 5])>,
    ) -> anyhow::Result<Self> {
        let mut vram = VideoMemory::new();
        let (floor, stage_lamps) = crate::garage_robo::load_diorama(rom, floor_sheet, &mut vram)?;
        // Un modèle aux textures propres, ou salies au niveau de sa pièce.
        let load = |k: usize, path: &str, kind, vram: &mut VideoMemory| match dirt {
            Some((dirt, dummy)) if !dummy[k] => {
                crate::ending::load_dirty(rom, path, kind, dirt, vram)
            }
            _ => Drawable::load(rom, path, vram),
        };
        let body_path = hadron_assets::hi_body_model_path(rom, names[0])?;
        let body = load(0, &body_path, None, &mut vram)?;
        let body_first_id = FLOOR_FIRST_ID + floor.model.materials.len() as u32;
        let mut next_id = body_first_id + body.model.materials.len() as u32;
        let mut parts = Vec::new();
        for (k, (kind, hooks)) in PART_HOOKS.iter().enumerate() {
            let path = hadron_assets::hi_part_model_path(rom, *kind, names[k + 1])?;
            let drawable = load(k + 1, &path, Some(*kind), &mut vram)?;
            let anim = clip_of(rom, &path.replace(".nsbmdlz", ".nsbcalz"), &drawable);
            let first_id = next_id;
            next_id += drawable.model.materials.len() as u32;
            parts.push(HiPart {
                hooks: hooks_of(&drawable.model, hooks),
                drawable,
                first_id,
                anim,
            });
        }
        let poses = hadron_assets::body_motion_hi_names(rom, names[0])?
            .iter()
            .map(|name| {
                (!name.is_empty())
                    .then(|| clip_of(rom, &format!("model_hi/body_motion/{name}.nsbcalz"), &body))
                    .flatten()
            })
            .collect();
        let pelvis_bone = body
            .model
            .bones
            .iter()
            .position(|b| b.name == "jnt_base")
            .and_then(|i| u8::try_from(i).ok());
        let pelvis_rest = pelvis_bone
            .and_then(|i| body.model.bones[usize::from(i)].translation)
            .map_or(0, |t| t[1]);
        // Les lampes de la fiche du socle (`DIO_PARTS` : une seule, blanche, selon (1, −1, −1)).
        let lamps = lamps(&stage_lamps);
        Ok(Self {
            floor,
            body_hooks: hooks_of(&body.model, &BODY_HOOKS),
            body_first_id,
            body,
            pelvis_bone,
            pelvis_rest,
            parts,
            poses,
            lamps,
            vram,
            names: (floor_sheet.to_owned(), names.map(str::to_owned)),
            poly_ids: None,
        })
    }

    /// Notre mémoire vidéo des textures.
    pub fn video_memory(&self) -> &VideoMemory {
        &self.vram
    }

    /// Le Robo sous d'autres lampes (l'annonce d'une pièce, sans socle : celles de la fiche de
    /// la carte restent posées).
    pub fn with_lamps(mut self, lamps: [Lamp; 4]) -> Self {
        self.lamps = lamps;
        self
    }

    /// La pose de la pose n° `pose` (`EndPoseToMotionCase` : 1 à 4 → cases 4 à 7).
    fn pose_clip(&self, pose: i32) -> Option<&(Clip, i32)> {
        let slot = usize::try_from(pose + 3).ok()?;
        self.poses.get(slot)?.as_ref()
    }

    /// Le décalage du bassin à l'image `frame` de la pose `clip` (comme la scène de fin).
    fn pelvis_lift(&self, clip: &Clip, frame: i32) -> i32 {
        let Some(pelvis) = self.pelvis_bone.filter(|_| clip.rescale_pelvis) else {
            return 0;
        };
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let mut y = 0;
        play_program_hooked(
            &mut ge,
            &self.body.model,
            |b| BoneMove::Animated(clip.joint(usize::from(b), frame)),
            |_, visible| visible,
            |bone, ge| {
                if bone == pelvis {
                    y = ge.position.to_4x3()[10];
                    return false;
                }
                true
            },
            |_| {},
        );
        pelvis_lift(y, self.pelvis_rest)
    }

    /// Le point visé du cadrage du gun, de la bombe ou du pod (`ViewCamFrameByKind`, 8 à 10)
    /// pendant la pose n° `pose` : la position de l'os visé du corps (`EndRoboJointRestPos` :
    /// le programme du corps joué à blanc, base vide, la pose à l'image 0 ; `teR`, `teL`,
    /// `senaka`), montée du décalage du bassin, puis décalée de côté (`ViewCamSideOffset` :
    /// (−x × 7,28 ; 0 ; 0) tourné du lacet du cadrage, x = `0x800` au gun et à la bombe, `0x400`
    /// au pod) `[CRA][code lu]`.
    pub fn joint_target(&self, part: Part, pose: i32) -> Option<[i32; 3]> {
        self.joint_target_at(part, pose, Some(0))
    }

    /// Le point visé à chaque image de la pose n° `pose` (une seule valeur sans animation) :
    /// la tâche de cadrage lit l'os à l'image où en est le corps `[CRA][CONFIRMÉ EXP-067 G3 e]`.
    pub fn joint_targets(&self, part: Part, pose: i32) -> Option<Vec<[i32; 3]>> {
        let frames = self
            .pose_clip(pose)
            .map_or(1, |(c, _)| i32::from(c.frame_count).max(1));
        (0..frames)
            .map(|k| self.joint_target_at(part, pose, Some(k << 12)))
            .collect()
    }

    /// Comme [`PartViewLook::joint_target`], la pose à l'image `frame` ; `None` : le corps sans
    /// animation (os au repos, sans décalage du bassin).
    pub fn joint_target_at(&self, part: Part, pose: i32, frame: Option<i32>) -> Option<[i32; 3]> {
        let (joint, side, yaw) = match part {
            Part::Gun => ("jnt_teR", 0x800, 0x1400u16),
            Part::Bomb => ("jnt_teL", 0x800, 0xFA00),
            Part::Pod => ("jnt_senaka", 0x400, 0xF200),
            _ => return None,
        };
        let bone = self.body.model.bones.iter().position(|b| b.name == joint)?;
        let bone = u8::try_from(bone).ok()?;
        let clip = frame.and(self.pose_clip(pose).map(|(c, _)| c));
        let frame = frame.unwrap_or(0);
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let mut at = None;
        play_program_hooked(
            &mut ge,
            &self.body.model,
            |b| match clip {
                Some(c) => BoneMove::Animated(c.joint(usize::from(b), frame)),
                None => BoneMove::Rest,
            },
            |_, visible| visible,
            |b, ge| {
                if b == bone {
                    let m = ge.position.to_4x3();
                    at = Some([m[9], m[10], m[11]]);
                    return false;
                }
                true
            },
            |_| {},
        );
        let mut at = at?;
        at[1] += clip.map_or(0, |c| self.pelvis_lift(c, frame));
        let x = -(((i64::from(side) * 0x747C + 0x800) >> 12) as i32);
        let yaw = hadron_fx::Angle::from_raw(yaw);
        // `MTX_MultVec33` : la somme des produits décalée de 12, sans arrondi.
        let times = |v: i32, k: i32| ((i64::from(v) * i64::from(k)) >> 12) as i32;
        Some([
            at[0] + times(x, yaw.cos().raw()),
            at[1],
            // La matrice de `MTX_RotY33` porte −sin en `_02` : le produit par −sin, arrondi
            // comme tel.
            at[2] + times(x, -yaw.sin().raw()),
        ])
    }

    /// Ce que la réserve des numéros du Garage voit de la vitrine : son socle et ses cinq pièces.
    pub fn id_keys(&self) -> ((&str, usize), [(&str, usize); 5]) {
        let (floor, parts) = &self.names;
        let count = |k: usize| match k {
            0 => self.body.model.materials.len(),
            _ => self
                .parts
                .get(k - 1)
                .map_or(0, |p| p.drawable.model.materials.len()),
        };
        (
            (floor, self.floor.model.materials.len()),
            std::array::from_fn(|k| (parts[k].as_str(), count(k))),
        )
    }

    /// Les numéros de polygone donnés par la réserve du Garage.
    pub fn set_poly_ids(&mut self, ids: crate::poly_ids::PolyIds) {
        self.poly_ids = Some(ids);
    }

    /// L'apparence d'un matériau du socle (`part` = `None`) ou d'une pièce (0 le corps) : son
    /// numéro pris dans la réserve, sinon `first` + son rang.
    fn look(
        &self,
        d: &Drawable,
        material: u8,
        part: Option<usize>,
        first: u32,
    ) -> crate::software::Look {
        let given = self
            .poly_ids
            .as_ref()
            .and_then(|(floor, parts)| match part {
                None => floor.get(usize::from(material)),
                Some(k) => parts[k].get(usize::from(material)),
            });
        match given {
            Some(&id) => crate::ending::hi_look_id(d, material, id),
            None => hi_look(d, material, first),
        }
    }

    /// Les polygones du présentoir au tour de `view`.
    pub fn draw_list(&self, view: &PartView) -> DrawList {
        let mut sender = Sender::new(&self.lamps, "socle");
        let flush_p = projection(view);

        // 1. Le socle (monté hors des arènes).
        if view.floor {
            let floor = &self.floor;
            let mut ge = GeometryEngine::default();
            ge.set_mode(2);
            ge.identity();
            play_program_hooked(
                &mut ge,
                &floor.model,
                |_| BoneMove::Rest,
                |_, visible| visible,
                |_, _| true,
                |call| {
                    let look = self.look(floor, call.material, None, FLOOR_FIRST_ID);
                    sender.send(&flush_p, floor, call, look);
                },
            );
        }

        // 2. Le corps, s'il est prêt.
        sender.who = "corps";
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let posed = self.pose_clip(view.pose).filter(|_| view.anim_on[0]);
        if view.states[0] & 4 != 0 {
            let frame = posed.map_or(0, |(_, length)| loop_frame(view.clocks[0], *length));
            let lift = posed.map_or(0, |(clip, _)| self.pelvis_lift(clip, frame));
            ge.mult_4x3(&[0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000, 0, lift, 0]);
            let body = &self.body;
            let hooks = &self.body_hooks;
            play_program_hooked(
                &mut ge,
                &body.model,
                |b| match posed {
                    Some((clip, _)) => BoneMove::Animated(clip.joint(usize::from(b), frame)),
                    None => BoneMove::Rest,
                },
                |_, visible| visible,
                |bone, ge| {
                    for &(b, slot) in hooks {
                        if b == bone {
                            ge.store(slot.into());
                        }
                    }
                    true
                },
                |call| {
                    let look = self.look(body, call.material, Some(0), self.body_first_id);
                    sender.send(&flush_p, body, call, look);
                },
            );
        }

        // 3. Les pièces prêtes.
        for (k, part) in self.parts.iter().enumerate() {
            if view.states[k + 1] & 4 == 0 {
                continue;
            }
            sender.who = ["gun", "bombe", "pod", "jambes"][k];
            let mut ge2 = GeometryEngine::default();
            ge2.set_mode(2);
            ge2.identity();
            ge2.position_stack = ge.position_stack;
            ge2.vector_stack = ge.vector_stack;
            let anim = part
                .anim
                .as_ref()
                .filter(|_| view.anim_on[k + 1] || view.dummy_playing[k + 1])
                .map(|(clip, length)| (clip, held_frame(view.clocks[k + 1], *length)));
            let drawable = &part.drawable;
            let hooks = &part.hooks;
            play_program_hooked(
                &mut ge2,
                &drawable.model,
                |bone| match (hooks.iter().find(|(b, _)| *b == bone), anim) {
                    (Some(&(_, slot)), _) => BoneMove::Slot(slot),
                    (None, Some((clip, frame))) if usize::from(bone) < clip.joints.len() => {
                        BoneMove::Animated(clip.joint(usize::from(bone), frame))
                    }
                    _ => BoneMove::Rest,
                },
                |_, visible| visible,
                |_, _| true,
                |call| {
                    let look = self.look(drawable, call.material, Some(k + 1), part.first_id);
                    sender.send(&flush_p, drawable, call, look);
                },
            );
        }
        sender.finish()
    }

    /// L'image de `list` (256 × 192).
    pub fn render(&self, renderer: &mut Renderer, list: &DrawList) -> crate::hd::Painted {
        paint_list(renderer, &self.vram, list)
    }
}

/// Le premier numéro de polygone de l'arène du plateau (`PolyIdPoolAssignModel`) : 1, la
/// réserve rendue par le socle et le Robo démontés `[CRA][CONFIRMÉ EXP-067]`.
const TABLE_FIRST_ID: u32 = 1;

/// L'échelle de l'arène sur le plateau (`TurntableDraw` : `0x199`, 0,1).
const TABLE_SCALE: i32 = 0x199;

/// Une arène posée sur le plateau tournant (`TurntableDraw`), prête à dessiner : son modèle de
/// combat (`stage/<nom>.lz/stg.nsbmd`) et ses 4 animations (os, visibilité, textures,
/// matériaux), jouées en boucle à l'horloge du plateau.
pub struct TableLook {
    drawable: Drawable,
    clip: Option<(Clip, i32)>,
    visibility: Option<hadron_formats::Visibility>,
    textures: Option<hadron_formats::TexSrtAnimation>,
    materials: Option<hadron_formats::MatColorAnimation>,
    lamps: [Lamp; 4],
    vram: VideoMemory,
}

impl TableLook {
    /// L'arène de la fiche `perform/stage/<stage>.bin`.
    pub fn load(rom: &Rom, stage: &str) -> anyhow::Result<Self> {
        let layout = hadron_assets::load_stage(rom, stage)?;
        let mut vram = VideoMemory::new();
        let drawable = Drawable::load(rom, &layout.model, &mut vram)?;
        let file = |ext: &str| {
            hadron_assets::plain_file(rom, &layout.model.replace("stg.nsbmd", ext)).ok()
        };
        let clip = clip_of(
            rom,
            &layout.model.replace("stg.nsbmd", "stg.nsbca"),
            &drawable,
        );
        let visibility = file("stg.nsbva").and_then(|b| {
            hadron_formats::read_visibilities(&b)
                .ok()?
                .into_iter()
                .next()
        });
        let textures = file("stg.nsbta").and_then(|b| {
            hadron_formats::read_tex_srt_animations(&b)
                .ok()?
                .into_iter()
                .next()
        });
        let materials = file("stg.nsbma").and_then(|b| {
            hadron_formats::read_mat_color_animations(&b)
                .ok()?
                .into_iter()
                .next()
        });
        // Matériaux sans lampe (comme en combat) : les lampes ne comptent pas.
        let lamps =
            std::array::from_fn(|_| Lamp::new(0, &hadron_fx::geometry::Matrix44::IDENTITY, [0; 3]));
        Ok(Self {
            drawable,
            clip,
            visibility,
            textures,
            materials,
            lamps,
            vram,
        })
    }

    /// Notre mémoire vidéo des textures.
    pub fn video_memory(&self) -> &VideoMemory {
        &self.vram
    }

    /// Les polygones du plateau au tour de `view` (vide s'il n'est pas actif).
    pub fn draw_list(&self, view: &PartView) -> DrawList {
        let mut sender = Sender::new(&self.lamps, "arène");
        if view.table.flags & 4 == 0 {
            return sender.finish();
        }
        let flush_p = projection(view);
        let yaw = hadron_fx::Angle::from_raw(view.table.angle as u16);
        let rotation = hadron_fx::Matrix33::rot_y(yaw.sin(), yaw.cos()).0;
        let mut ge = crate::projectiles::base(rotation, Vec3::ZERO, TABLE_SCALE);
        let clock = view.table.clock;
        let drawable = &self.drawable;
        let clip = self
            .clip
            .as_ref()
            .map(|(c, length)| (c, loop_frame(clock, *length)));
        let whole = |length: u16| {
            let frames = i32::from(length.max(1));
            ((clock >> 12) % frames) as u16
        };
        let vis = self.visibility.as_ref().map(|v| (v, whole(v.frame_count)));
        let srt = self.textures.as_ref();
        let mat = self.materials.as_ref();
        // La caméra du bloc global, pour les panneaux du modèle (le « ? » de `stage999`, la
        // case *Random Select* de la borne, fait face à l'écran pendant que sa grille tourne
        // `[CRA][CONFIRMÉ EXP-073 : captures de free_quit]`).
        let c = &view.camera;
        let camera = hadron_fx::view::look_at(
            Vec3::from_raw(c.eye),
            Vec3::from_raw(c.up),
            Vec3::from_raw(c.target),
        );
        crate::software::play_program_full(
            &mut ge,
            &drawable.model,
            Some(&camera),
            |b| match clip {
                Some((c, frame)) if usize::from(b) < c.joints.len() => {
                    BoneMove::Animated(c.joint(usize::from(b), frame))
                }
                _ => BoneMove::Rest,
            },
            |b, visible| vis.map_or(visible, |(v, f)| v.is_visible(f, usize::from(b))),
            |_, _| true,
            |call| {
                let m = &drawable.model.materials[usize::from(call.material)];
                let attr = with_lights_and_id(
                    m.polygon_attr,
                    0,
                    TABLE_FIRST_ID + u32::from(call.material),
                );
                let (light, attr) = match mat.and_then(|a| {
                    let f = whole(a.frame_count);
                    Some(a.materials.iter().find(|t| t.name == m.name)?.at(f))
                }) {
                    Some(animated) => animated.apply(m.light, attr),
                    None => (m.light, attr),
                };
                if (attr >> 16) & 0x1F == 0 {
                    return;
                }
                let look = Look {
                    attr,
                    dif_amb: light.diffuse_ambient.0,
                    spe_emi: light.specular_emission.0,
                };
                let frame_srt = srt.and_then(|a| {
                    let f = whole(a.frame_count);
                    Some(a.materials.iter().find(|t| t.name == m.name)?.at(f))
                });
                sender.send_animated(&flush_p, drawable, call, look, frame_srt);
            },
        );
        sender.finish()
    }

    /// L'image de `list` (256 × 192).
    pub fn render(&self, renderer: &mut Renderer, list: &DrawList) -> crate::hd::Painted {
        paint_list(renderer, &self.vram, list)
    }
}

/// La projection et la caméra du tour (`ViewCamSetPerspectiveLookAt`, puis `GlbFlushP`) : le
/// champ de la caméra (celui des arènes diffère).
pub fn projection(view: &PartView) -> hadron_fx::geometry::Matrix44 {
    camera_projection(&view.camera)
}

/// La projection de la caméra des menus `c` (`ViewCamSetPerspectiveLookAt`, `GlbFlushP`).
pub fn camera_projection(c: &hadron_sim::part_view::MenuCamera) -> hadron_fx::geometry::Matrix44 {
    let lens = hadron_fx::view::Lens {
        sin: Fx32::from_raw(c.lens[0]),
        cos: Fx32::from_raw(c.lens[1]),
        near: Fx32::from_raw(c.lens[2]),
        far: Fx32::from_raw(c.lens[3]),
        ..MENU_LENS
    };
    let mut cam = GeometryEngine::default();
    cam.set_mode(0);
    cam.load_4x4(&perspective_w(&lens, Fx32::from_int(2)));
    cam.mult_4x3(&look_at(
        Vec3::from_raw(c.eye),
        Vec3::from_raw(c.up),
        Vec3::from_raw(c.target),
    ));
    cam.projection
}

/// Les fiches du Robo d'exposition de l'écran de la pièce `shown` (`PartViewLoad*Sheets`) :
/// la pièce montrée (`sheet`) sur `SP_05` et les pièces vides `*999`, ou le corps montré avec
/// les pièces vides.
pub fn robo_names(shown: Part, sheet: &str) -> [String; 5] {
    let mut names = ["SP_05", "gun999", "bomb999", "pod999", "leg999"].map(str::to_owned);
    names[shown as usize] = sheet.to_owned();
    names
}
