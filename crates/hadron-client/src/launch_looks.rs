//! Le lancement dessiné avec les vrais modèles du jeu (Phase 9, EXP-053, pas 3b) : le canon, les
//! dés fermés et ouverts, la fumée du tir, la traînée des dés, l'ombre des dés.
//!
//! Image : trois marionnettes et leurs accessoires. Le canon (`cannonbotDS`) est tourné,
//! agrandi et posé comme la simulation le dit ([`CannonShow`]) ; pendant la visée et le tir,
//! ses bras suivent la visée et sa glissière recule. Chaque dé fermé (`ROBOCUBEforShot`, d'un
//! seul bloc) est posé, tourné et agrandi comme le dé de la simulation. Quand le Robo est dans
//! son dé ouvert, un autre modèle (`ROBOCUBE_01`, cinq morceaux) joue son animation
//! d'ouverture, à l'horloge du dé.
//!
//! En vrai `[CRA][code lu ; EXP-053]` : ordre d'envoi pendant le lancement, après l'arène
//! (`DrawArena`) : `CubesRefresh` (`0x020EE4C4` : le canon sauf à l'état 8, les deux dés fermés
//! par `DieRefresh`, sauf aux modes 1, 2, 8 et 9, puis les effets par `DrawCubeEffects`) ;
//! puis, Robo par Robo (phases 3 et 4) : l'ombre de son dé fermé (`DrawShadowVolume`) ou son
//! dé ouvert (`CubeOpenClock` / `DrawOpenDie`) ; puis le pas du combat dessine les Robos.

use hadron_assets::VideoMemory;
use hadron_formats::read_animations;
use hadron_fx::geometry::Matrix44;
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};
use hadron_rom::Rom;
use hadron_sim::die::Die;
use hadron_sim::launch::{AIM_START, Launcher, Puff, Stage};
use hadron_sim::pose::{Clip, JointResult, ROTATION_ZERO, SCALE_ONE, TRANSLATION_ZERO};

use crate::projectiles::{AnimatedModel, base_xyz};
use crate::software::{
    BoneMove, Drawable, Look, Sender, play_program, rest_joint, send_shadow, with_lights_and_id,
};

/// Le canon (`M + 0x46C`, `0x020EEA94`).
pub const CANNON_MODEL: &str = "model_lo/effect/cannonbotDS.nsbmdlz";
/// Le dé fermé (`dé + 0xF0`) et le dé qui s'ouvre (`dé + 0x168`) avec son animation
/// (`CreateDie`, `0x020F04E0`).
pub const CLOSED_DIE_MODEL: &str = "model_lo/effect/ROBOCUBEforShot.nsbmdlz";
pub const OPEN_DIE_MODEL: &str = "model_lo/effect/ROBOCUBE_01.nsbmdlz";
pub const OPEN_DIE_CLIP: &str = "model_lo/effect/ROBOCUBE_01.nsbcalz";
/// Les modèles des effets du lancement (`LoadCubeEffectModels`, `0x020ECBD4`).
const SMOKE_MODEL: &str = "GUN_KABE_HIT";
const TRAIL_MODEL: &str = "GUN_FIRE";

/// Les numéros de polygone posés à la création (`NnsModelSetPolygonId`) : le canon 0, le dé
/// fermé 1, le dé ouvert 0 `[CRA][code lu]`.
const CANNON_ID: u32 = 0;
const CLOSED_DIE_ID: u32 = 1;
const OPEN_DIE_ID: u32 = 0;

/// Les os que le rappel du canon touche (`CannonMuzzle`, `0x020ED308`), joueur 1 (côté droit),
/// puis joueur 2 (côté gauche).
const ARMS: [&str; 2] = ["msh_armR", "msh_armL"];
const CANONS: [&str; 2] = ["msh_canonR", "msh_canonL"];
const SLIDES: [&str; 2] = ["msh_slideR", "msh_slideL"];

/// Ce que fait le rappel du canon à un os.
#[derive(Clone, Copy, Debug)]
enum CannonBone {
    /// `msh_arm` du joueur : rotation X de la visée haut / bas.
    Arm(usize),
    /// `msh_canon` du joueur : rotation Z de la visée gauche / droite et écrasement.
    Canon(usize),
    /// `msh_slide` du joueur : translation y = le recul.
    Slide(usize),
}

/// Les modèles du lancement.
#[derive(Clone, Debug)]
pub(crate) struct LaunchLooks {
    cannon: Drawable,
    /// Pour chaque os du canon : ce qu'en fait le rappel.
    cannon_bones: Vec<Option<CannonBone>>,
    /// Le dé fermé et le dé ouvert de chaque joueur : `CreateDie` charge pour chaque dé son
    /// propre exemplaire des deux modèles (textures rangées à part en mémoire vidéo)
    /// `[CRA][code lu ; CONFIRMÉ EXP-053]` (deux adresses de texture relevées).
    closed: [Drawable; 2],
    open: [Drawable; 2],
    /// L'animation d'ouverture (100 images), si elle se lit.
    open_clip: Option<Clip>,
    smoke: AnimatedModel,
    trail: AnimatedModel,
}

impl LaunchLooks {
    pub(crate) fn load(rom: &Rom, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        let cannon = Drawable::load(rom, CANNON_MODEL, vram)?;
        let cannon_bones = cannon
            .model
            .bones
            .iter()
            .map(|b| {
                let find = |names: [&str; 2]| names.iter().position(|n| *n == b.name);
                find(ARMS)
                    .map(CannonBone::Arm)
                    .or_else(|| find(CANONS).map(CannonBone::Canon))
                    .or_else(|| find(SLIDES).map(CannonBone::Slide))
            })
            .collect();
        // Dans l'ordre de `CreateDie`, joueur 1 puis joueur 2 : le dé fermé, puis l'ouvert.
        let mut dice = Vec::new();
        for _ in 0..2 {
            let closed = Drawable::load(rom, CLOSED_DIE_MODEL, vram)?;
            let open = Drawable::load(rom, OPEN_DIE_MODEL, vram)?;
            dice.push((closed, open));
        }
        let [(closed_1, open_1), (closed_2, open_2)]: [(Drawable, Drawable); 2] =
            dice.try_into().expect("deux dés");
        let open_clip = hadron_assets::plain_file(rom, OPEN_DIE_CLIP)
            .ok()
            .and_then(|bytes| {
                let animation = read_animations(&bytes).ok()?.into_iter().next()?;
                hadron_assets::clip_from(&animation, &bytes, &open_1.model.bones).ok()
            });
        Ok(Self {
            cannon,
            cannon_bones,
            closed: [closed_1, closed_2],
            open: [open_1, open_2],
            open_clip,
            smoke: AnimatedModel::load(rom, SMOKE_MODEL, vram)?,
            trail: AnimatedModel::load(rom, TRAIL_MODEL, vram)?,
        })
    }

    /// Ce que dessine `CubesRefresh` (`0x020EE4C4`), le gestionnaire `launcher` tel qu'il vient
    /// d'être rafraîchi : rien à l'état 8 ; sinon le canon, les deux dés fermés, les effets.
    pub(crate) fn draw_cubes(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        launcher: &Launcher,
    ) {
        if launcher.stage == Stage::Landed {
            return;
        }
        self.draw_cannon(sender, flush_p, launcher);
        for (die, look) in launcher.dice.iter().zip(&self.closed) {
            Self::draw_closed_die(sender, flush_p, die, look);
        }
        self.draw_effects(sender, flush_p, camera, launcher);
    }

    /// Le canon : rotation de base RotY(`M + 0x1A`), échelle `M + 0x20`, place `M + 0x00`
    /// (`GlbFlushP`) ; aux états 3 à 6, le rappel `CannonMuzzle` pose les os de chaque côté.
    /// (À l'état 1, `CannonIntroAlpha` force l'opacité de `mat_canobot` à 31 : celle du
    /// fichier, sans effet ici.)
    fn draw_cannon(&self, sender: &mut Sender, flush_p: &Matrix44, launcher: &Launcher) {
        let show = &launcher.show;
        let yaw = Angle::from_raw(show.rot_y);
        let rotation = Matrix33::rot_y(yaw.sin(), yaw.cos()).0;
        let mut ge = base_xyz(rotation, show.position, show.scale);
        let aiming = (3..=6).contains(&launcher.stage.code());
        let model = &self.cannon.model;
        play_program(
            &mut ge,
            model,
            |b| {
                let Some(bone) = model.bones.get(usize::from(b)) else {
                    return BoneMove::Rest;
                };
                match self.cannon_bones.get(usize::from(b)).copied().flatten() {
                    Some(what) if aiming => {
                        BoneMove::Animated(aimed(rest_joint(bone), what, launcher))
                    }
                    _ => BoneMove::Rest,
                }
            },
            |call| {
                if let Some(look) = file_look(&self.cannon, call.material, CANNON_ID) {
                    sender.send(flush_p, &self.cannon, call, look);
                }
            },
        );
    }

    /// Un dé fermé (`DieRefresh`, `0x020F0224`) : sauf aux modes 1, 2, 8 et 9 ; rotation de
    /// base = orientation `+0x7C`, échelle `+0x38`, place `+0x00`.
    fn draw_closed_die(sender: &mut Sender, flush_p: &Matrix44, die: &Die, closed: &Drawable) {
        if matches!(die.mode, 1 | 2 | 8 | 9) {
            return;
        }
        let mut ge = base_xyz(die.orientation.0, die.position, die.scale);
        play_program(
            &mut ge,
            &closed.model,
            |_| BoneMove::Rest,
            |call| {
                if let Some(look) = file_look(closed, call.material, CLOSED_DIE_ID) {
                    sender.send(flush_p, closed, call, look);
                }
            },
        );
    }

    /// Les effets (`DrawCubeEffects`, `0x020EC7D4`), du plus récent au plus ancien : base sans
    /// rotation, échelle × 5,0 (arrondie), à leur place ; le modèle de leur genre à leur image ;
    /// la fumée à l'opacité partagée (`MdlSetAlpha`).
    fn draw_effects(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        launcher: &Launcher,
    ) {
        let effects = &launcher.effects;
        for effect in effects.iter() {
            let scale = (Fx32::from_raw(effect.scale) * Fx32::from_int(5)).raw();
            let mut ge = base_xyz(Matrix33::IDENTITY.0, effect.position, [scale; 3]);
            let (look, alpha) = match effect.kind {
                Puff::Smoke => (&self.smoke, Some(effects.smoke_alpha.max(0) as u32)),
                Puff::Trail => (&self.trail, None),
            };
            look.draw_with_alpha(sender, flush_p, camera, &mut ge, effect.frame, alpha);
        }
    }

    /// L'ombre d'un dé fermé, pendant les phases 3 et 4 (`DrawShadowVolume`, `0x020E870C`) :
    /// le modèle `shadow`, à la place du dé, tournée comme le Robo (`S + 0x104`), à l'échelle
    /// de la taille du corps (`body + 0x248`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_die_shadow(
        &self,
        sender: &mut Sender,
        projection: &Matrix44,
        camera: &[i32; 12],
        shadow: &Drawable,
        die: &Die,
        rotation: Matrix33,
        size: Fx32,
    ) {
        send_shadow(
            sender,
            projection,
            camera,
            shadow,
            rotation.0,
            die.position.raw(),
            size.raw(),
        );
    }

    /// Le dé ouvert (`DrawOpenDie`, `0x020EF050`) : rotation de base = orientation du dé,
    /// échelle du dé, au centre du Robo `center` (`S + 0x308`), y relevé à au moins
    /// `floor + échelle y` (`floor` : la hauteur du Robo, `S + 0x74`) ; l'animation à
    /// l'horloge du dé.
    pub(crate) fn draw_open_die(
        &self,
        sender: &mut Sender,
        flush_p: &Matrix44,
        player: usize,
        die: &Die,
        center: Vec3,
        floor: Fx32,
    ) {
        let mut place = center;
        let lift = Fx32::from_raw(die.scale[1]);
        if (center.y - floor) < lift {
            place.y = floor + lift;
        }
        let mut ge = base_xyz(die.orientation.0, place, die.scale);
        let open = &self.open[player];
        let model = &open.model;
        let clip = self.open_clip.as_ref();
        play_program(
            &mut ge,
            model,
            |b| match clip {
                Some(c) if usize::from(b) < c.joints.len() => {
                    BoneMove::Animated(c.joint(usize::from(b), die.open_clock))
                }
                _ => BoneMove::Rest,
            },
            |call| {
                if let Some(look) = file_look(open, call.material, OPEN_DIE_ID) {
                    sender.send(flush_p, open, call, look);
                }
            },
        );
    }
}

/// Le matériau `material` de `drawable`, lampes 0 et 1 allumées (le fichier n'allume que la 0 :
/// comme les pièces des Robos et les objets lancés), numéro de polygone `id`
/// `[CRA][CONFIRMÉ EXP-053]` (attributs relevés, `cube_frames.rs`).
fn file_look(drawable: &Drawable, material: u8, id: u32) -> Option<Look> {
    let m = drawable.model.materials.get(usize::from(material))?;
    Some(Look {
        attr: with_lights_and_id(m.polygon_attr, 0b0011, id),
        dif_amb: m.light.diffuse_ambient.0,
        spe_emi: m.light.specular_emission.0,
    })
}

/// L'os du canon `what` posé par le rappel `CannonMuzzle` à partir de sa pose de repos
/// `rest` : la rotation X (bras) ou Z (canon, avec l'écrasement) d'angle `visée − 8000`,
/// ou la translation y de la glissière = troncature du recul `[CRA][code lu]`.
fn aimed(mut rest: JointResult, what: CannonBone, launcher: &Launcher) -> JointResult {
    let angle = |aim: u16| Angle::from_raw(aim.wrapping_sub(AIM_START));
    match what {
        CannonBone::Arm(p) => {
            let a = angle(launcher.barrels[p].pitch);
            rest.rotation = Matrix33::rot_x(a.sin(), a.cos()).0;
            rest.flags &= !ROTATION_ZERO;
        }
        CannonBone::Canon(p) => {
            let a = angle(launcher.barrels[p].yaw);
            rest.rotation = Matrix33::rot_z(a.sin(), a.cos()).0;
            rest.scale = launcher.barrels[p].squash;
            rest.flags &= !(ROTATION_ZERO | SCALE_ONE);
        }
        CannonBone::Slide(p) => {
            rest.translation[1] = launcher.slide(p);
            rest.flags &= !TRANSLATION_ZERO;
        }
    }
    rest
}
