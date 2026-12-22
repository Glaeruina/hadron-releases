//! La scène entière dessinée par la puce 3D imitée en logiciel (Phase 9, EXP-038, pas 3g ;
//! [ADR-0012]).
//!
//! Image : un chef d'orchestre qui fait jouer, dans l'ordre exact du jeu, chaque musicien
//! devant le même micro. Le micro, c'est la puce 3D : `hadron_raster::assembly` reçoit les
//! sommets un par un (comme `BEGIN_VTXS`, `VTX_…`), forme les polygones, les coupe, les range ;
//! puis `hadron_raster::render` remplit l'image de 256 × 192. Ce module fait ce que fait le
//! jeu entre les deux : pour chaque modèle (arène, Robos, pièces, ombres), il joue sa recette
//! (les os, les cases de la pile de matrices), choisit le matériau, calcule la couleur de
//! chaque sommet (lumière ou couleur fixe) et envoie les sommets.
//!
//! L'ordre d'envoi d'une étape de combat (rapport de la liste de dessin, EXP-038 pas 3g ;
//! `[CRA][CONFIRMÉ EXP-038]` sur 171 relevés, code lu `0x020E5CAC`) :
//! 1. l'arène (`0x02025DF4`) : sol, murets, caisses, dans l'ordre de son programme ;
//! 2. pour chaque Robo, le nôtre puis l'adversaire (`UpdateRobo`, `0x020F4CC0` puis
//!    `0x020FA7E4`) : corps, bombe (case 30), pistolet (case 29), pod (case 26), jambes (un
//!    modèle à deux morceaux, cases 28 et 27), réacteurs pendant l'airdash (cases 28 et 27),
//!    puis son ombre en deux passes (`0x02024D94` : masque, puis ombre) ; puis ses balles et
//!    leurs traînées (`UpdateGun`, [`crate::projectiles`], `[CRA][CONFIRMÉ EXP-046]`).
//!
//! Puis, après les Robos, le choix du décor qui s'effacera au dessin suivant (le muret entre
//! la caméra et notre Robo : [`SoftwareScene::fade`]).
//!
//! Vérifié contre le jeu (`tests/software_frames.rs`, film des jambes Standard) : hors
//! réacteurs et `KABE_HIT`, 142 relevés sur 142 identiques polygone pour polygone, et aucun
//! écart de la 3D à l'écran `[CRA][CONFIRMÉ EXP-038]`. Dans d'autres arènes
//! (`tests/arena_frames.rs`, palier 4) : rue `stage030`, lave `stage009`, glace `stage013`,
//! aucun écart de la 3D hors réacteurs et `KABE_HIT` ; décor animé et matrice de texture
//! (échelle) vérifiés sur `stage015` et `stage013`.
//!
//! Pas encore fait (signalé, voir les tests `software_frames` et `arena_frames`) :
//! - `KABE_HIT` (effet contre la limite de l'arène) et les autres effets du Robo (étoile du
//!   canon, éclat de la touche), bombe et pod lancés : non dessinés ;
//! - la luminosité des fondus de la scène de la Fusion pure (sa 3D, la dorure et le théâtre, sont faites : [`hadron_sim::paint`],
//!   `draw_theatre`, EXP-051) ;
//! - les textures qui défilent (`stg.nsbta`, tapis de `stage015`), la rotation et le
//!   déplacement des matrices de texture, les blocs `msh_push` (`stage014`) déplacés au dessin,
//!   les caisses détruites.
//!
//! [ADR-0012]: ../../../docs/decisions/ADR-0012-rasteriseur-logiciel.md

use std::ops::Range;

use anyhow::Context;
use hadron_assets::{
    BACKGROUND_CONTROL, BACKGROUND_MAP_AT, BACKGROUND_TILES_AT, PartKind, TextureBinding,
    VideoMemory, background_scroll, plain_file, read_sheet,
};
use hadron_formats::{
    BODY_SIZE, Body, CellBank, LEG_SIZE, Leg, MatColorAnimation, Model, PrimitiveKind,
    RenderCommand, TexSrtAnimation, TexSrtFrame, read_animations, read_mat_color_animations,
    read_models, read_tex_srt_animations, read_textures,
};
use hadron_fx::billboard::{self, Billboard};
use hadron_fx::geometry::{Command, GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, Paint, Rgb5, aimed_light_vector, unpack_bgr555, vertex_color};
use hadron_fx::texture_matrix::{TexSrt, texture_matrix, transform_texcoord};
use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};
use hadron_raster::assembly::{Assembled, Assembler, Mode, Sent};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_raster::polygon::Polygon;
use hadron_raster::render::{Image, Renderer, Scene, sort_for_drawing};
use hadron_raster::screen::Viewport;
use hadron_raster::texture::TextureMemory;
use hadron_rom::Rom;
use hadron_sim::animation::Animator;
use hadron_sim::arena::Lift;
use hadron_sim::collision::CollisionWorld;
use hadron_sim::gun::ShotKind;
use hadron_sim::pause::PauseMenu;
use hadron_sim::pose::{
    Clip, Compensation, JointResult, ROTATION_ZERO, SCALE_ONE, TRANSLATION_ZERO,
    push_joint_compensated,
};
use hadron_sim::react::Reaction;
use hadron_sim::walk::Mover;

use crate::banner::{Banners, Cue};
use crate::hud2d::{self, Blink, Counter, Gauge, Label, Lower, Oam, Shake};
use crate::launch_looks::LaunchLooks;
use crate::pause_menu;
use crate::projectiles::{
    BombLook, DebrisLook, EffectLooks, GunLook, PodLook, Prop, SceneLooks, ThrowMarks,
};
use crate::view::COMBAT_LENS;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::body_sheet;
use hadron_sim::bout::Phase as BoutPhase;
use hadron_sim::combo::Combo;
use hadron_sim::kickoff::{Announce, DieDraw, Phase};
use hadron_sim::paint::Paint as RoboPaint;
use hadron_sim::rider::DICE_FIRST_SLOT;
use hadron_sim::training::launch::Launch;
use hadron_sim::training::{Poser, Training};

thread_local! {
    /// Le recul de la caméra en combat (13.5, amélioration PC), en pour cent de la distance de
    /// l'œil au point visé : 100, le jeu. Posé par l'aventure à chaque tour ; propre à chaque fil
    /// (les juges rejouent leurs films au réglage du jeu, en parallèle).
    static CAMERA_PULL: std::cell::Cell<u16> = const { std::cell::Cell::new(100) };
}

thread_local! {
    /// La taille des étiquettes P1/P2 en combat (13.5), en pour cent : sous 100, l'écran du
    /// haut ne les colle plus et les dessine seules pour la feuille du HUD, qui les réduit.
    /// Posée par l'aventure à chaque tour (100 hors des combats qui ont un HUD).
    static LABEL_SIZE: std::cell::Cell<u16> = const { std::cell::Cell::new(100) };
}

thread_local! {
    /// Le HUD masqué en combat (13.5) : ni étiquettes, ni compteur, ni pendule, ni « START
    /// Back », ni « YOU> » dans l'écran du haut (les annonces et le menu de pause restent) ; la
    /// feuille du HUD ne dessine rien et la fenêtre montre le haut seul. Posé par l'aventure.
    static HUD_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// « START Back » et la pendule sortent de l'écran du jeu pour la feuille du HUD
    /// ([`set_wide_corner`]).
    static WIDE_CORNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// De combien descend le compteur des coups ([`set_counter_drop`]).
    static COUNTER_DROP: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// Masque ou montre l'interface du combat (sur ce fil).
pub fn set_hud_hidden(hidden: bool) {
    HUD_HIDDEN.set(hidden);
}

fn hud_hidden() -> bool {
    HUD_HIDDEN.get()
}

/// « START Back » et la pendule au coin de l'image large, par la feuille du HUD (sur ce fil).
pub fn set_wide_corner(corner: bool) {
    WIDE_CORNER.set(corner);
}

/// Descend le compteur des coups de `pixels` (sur ce fil) : la plaque de la survie est au-dessus.
pub fn set_counter_drop(pixels: i32) {
    COUNTER_DROP.set(pixels);
}

/// Pose la taille des étiquettes P1/P2 (sur ce fil), en pour cent.
pub fn set_label_size(percent: u16) {
    LABEL_SIZE.set(percent);
}

fn label_size() -> u16 {
    LABEL_SIZE.get()
}

/// Pose le recul de la caméra en combat (sur ce fil), en pour cent.
pub fn set_camera_pull(percent: u16) {
    CAMERA_PULL.set(percent);
}

/// L'œil de la caméra du dessin, reculé sur sa ligne de visée selon [`set_camera_pull`] : la
/// direction reste (la croix et le jeu ne changent pas), la distance aux Robos grandit. Le
/// point visé du jeu est à une unité devant l'œil (`cam + 0x20`, `hadron_sim::camera`) : le
/// recul se mesure sur `distance` (l'œil au milieu des deux Robos, `cam + 0x6C`), l'œil reculé
/// de `distance × (recul − 1)`. À 100, l'œil du jeu tel quel (le dessin au bit près).
///
/// Image : on recule de quelques pas en gardant les yeux sur la même chose.
fn pulled_eye(camera: &hadron_sim::camera::Camera) -> Vec3 {
    let percent = CAMERA_PULL.get();
    if percent == 100 {
        return camera.eye;
    }
    let back = camera.distance * Fx32::from_raw((i32::from(percent) - 100) * 4096 / 100);
    let forward = (camera.target - camera.eye).normalize_or_up();
    camera.eye - forward.scale(back)
}

/// L'écran large (13.5, EXP-077) : le fond de l'arène (BG1) que dessine `engine`, seul sur toute la
/// largeur large (RGBA, [`crate::hd::BACK_WIDTH`] × 192, sans la luminosité). Le panorama de 512
/// pixels boucle (EXP-040) : le moteur le dessine deux fois, son défilement décalé de la bande de
/// gauche, puis de 256 pixels de plus.
pub(crate) fn panorama(engine: Engine<'_>) -> Vec<u8> {
    use crate::hd::{BACK_BAND, BACK_WIDTH};
    let mut only_bg1 = Registers {
        master_bright: 0,
        ..engine.registers
    };
    // Les couches éteintes, sauf BG1 s'il est montré (le théâtre de la Fusion pure le cache).
    only_bg1.dispcnt = (only_bg1.dispcnt & !0x1F00) | (only_bg1.dispcnt & (1 << 9));
    let base = only_bg1.hofs[1];
    let draw = |shift: u16| {
        let mut registers = only_bg1;
        registers.hofs[1] = base.wrapping_add(shift) & 0x1FF;
        Engine {
            registers,
            layer3d: None,
            ..engine
        }
        .draw()
        .to_rgba8()
    };
    let band = BACK_BAND as u16;
    let (left, right) = (draw(band.wrapping_neg()), draw(256 - band));
    let rest = (BACK_WIDTH - 256) as usize * 4;
    let mut out = Vec::with_capacity(BACK_WIDTH as usize * 192 * 4);
    for y in 0..192 {
        out.extend_from_slice(&left[y * 1024..(y + 1) * 1024]);
        out.extend_from_slice(&right[y * 1024..y * 1024 + rest]);
    }
    out
}

/// Les registres du dessin de CRA, relevés en combat (`raster_probe.lua`, 5 images,
/// `[CRA][CONFIRMÉ EXP-038]`) : `DISP3DCNT` = `0x19` (textures, mélange alpha,
/// anticrénelage), `CLEAR_COLOR` = 0 (noir, alpha 0, numéro 0), `CLEAR_DEPTH` = `0x7FFF`,
/// `ALPHA_TEST_REF`, table toon, contours et brouillard à 0.
pub const DISP3DCNT: u32 = 0x19;
const CLEAR_COLOR: u32 = 0;
const CLEAR_DEPTH: u32 = 0x7FFF;
/// `SWAP_BUFFERS` = 3 en combat `[CRA][CONFIRMÉ EXP-038]` : bit 0, les translucides gardent
/// l'ordre d'envoi (pas de tri) ; bit 1, tampon W (`FlushAttributes` = 3). Le directeur de
/// l'aventure écrit 2 (voir [`DrawList::auto_translucent_sort`]).
const W_BUFFER: bool = true;

/// Le haut de la caméra du combat (0, 1, 0) `[CRA][CONFIRMÉ EXP-038]` (`matrix_probe.lua`).
const UP: Vec3 = Vec3::from_raw([0, 4096, 0]);

/// La place des deux étiquettes pendant la scène de la Fusion pure (`FusionScene`,
/// `0x020E551C`) `[CRA][code lu ; CONFIRMÉ EXP-051, relevé 2]`.
const SCENE_LABEL_PLACE: (i32, i32) = (0, 190);

/// La place d'une étiquette tant que son Robo est dans son dé (`HudInit` ; non mise à jour
/// avant sa sortie) `[CRA][CONFIRMÉ EXP-042]`.
const LABEL_START: (i32, i32) = (250, 200);
/// La place des étiquettes cachées (drapeau `0x1000` du match : `0x020E9638`).
const HIDDEN_LABEL_PLACE: (i32, i32) = (0, 192);
/// Le mode de jeu du rêve de l'histoire (`Match.mode`, EXP-073).
const DREAM_MODE: u8 = 6;

/// Le modèle de l'ombre ronde des Robos (`0x020EC4C8`, rangé en `+0xA4` d'un bloc de
/// ressources) `[CRA][CONFIRMÉ EXP-038]` (code lu ; sommets relevés).
pub const SHADOW_MODEL: &str = "model_lo/effect/SHADOW.nsbmdlz";

/// Les pièces que porte l'adversaire `SP_05` de l'arène de test, telles que le jeu les
/// dessine : toutes factices (rapport de la liste de dessin, textures retrouvées dans la ROM ;
/// bombe, pistolet et pod ont les mêmes texels : leur ordre vient du code)
/// `[CRA][CONFIRMÉ EXP-038]` pour les jambes et le corps, pour l'ordre des trois autres : vérifié, le même code
/// dessine les pièces des adversaires aux textures distinctes des combats d'histoire (juges
/// `day1_fight_frames` et `mission_frames`, images identiques au jeu). Le client montre d'autres pièces sur lui ([`TARGET_PARTS`]) : celles dont il
/// prend les réglages.
pub const GARAGE_FOE_MODELS: FoeModels = FoeModels {
    gun: "model_lo/gun_parts/LGU_DUMMY.nsbmdlz",
    bomb: "model_lo/bomb_parts/LBM_DUMMY.nsbmdlz",
    pod: "model_lo/pod_parts/LPO_DUMMY.nsbmdlz",
    legs: "model_lo/leg_parts/LLG_DUMMY.nsbmdlz",
};

/// Les quatre modèles de pièces d'un Robo, par chemin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoeModels {
    pub gun: &'static str,
    pub bomb: &'static str,
    pub pod: &'static str,
    pub legs: &'static str,
}

impl FoeModels {
    /// Les quatre chemins, dans l'ordre de [`RoboModels::load`] : pistolet, bombe, pod, jambes.
    fn paths(self) -> [&'static str; 4] {
        [self.gun, self.bomb, self.pod, self.legs]
    }
}

// --- Les modèles et leurs textures ---------------------------------------------------------

/// Un modèle prêt à envoyer : ses morceaux, ses matériaux, son programme, et les deux mots de
/// texture de chaque matériau dans notre mémoire vidéo.
#[derive(Clone, Debug)]
pub(crate) struct Drawable {
    /// Le chemin, pour les messages et les noms de blocs.
    pub(crate) name: String,
    pub(crate) model: Model,
    pub(crate) bindings: Vec<TextureBinding>,
}

impl Drawable {
    /// Lit le modèle `path` et range ses textures dans `vram`.
    pub(crate) fn load(rom: &Rom, path: &str, vram: &mut VideoMemory) -> anyhow::Result<Self> {
        Self::load_with(rom, path, vram, |_, _| None)
    }

    /// Comme [`Drawable::load`], les texels de certaines textures remplacés : `swap(rang,
    /// nom)` (voir `VideoMemory::upload_model_with` ; la saleté du Robo « hi »).
    pub(crate) fn load_with(
        rom: &Rom,
        path: &str,
        vram: &mut VideoMemory,
        swap: impl Fn(usize, &str) -> Option<hadron_assets::DirtTexture>,
    ) -> anyhow::Result<Self> {
        let file = plain_file(rom, path)?;
        let model = read_models(&file)
            .with_context(|| format!("{path} : modèle illisible"))?
            .into_iter()
            .next()
            .with_context(|| format!("{path} : aucun modèle"))?;
        let set = read_textures(&file).with_context(|| format!("{path} : textures illisibles"))?;
        let bindings = vram
            .upload_model_with(&file, &set, &model.materials, swap)
            .with_context(|| format!("{path} : mémoire vidéo"))?;
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".nsbmdlz")
            .to_owned();
        Ok(Self {
            name,
            model,
            bindings,
        })
    }
}

/// Les modèles d'un Robo.
#[derive(Clone, Debug)]
struct RoboModels {
    body: Drawable,
    bomb: Drawable,
    gun: Drawable,
    pod: Drawable,
    legs: Drawable,
    jet: Drawable,
    /// L'animation du réacteur (`JET_*.nsbcalz`), si elle se lit.
    jet_clip: Option<Clip>,
    /// L'échelle de l'ombre : `[fiche du corps] + 0x240` (5,0 pour `SP_07` et `SP_05`)
    /// `[CRA][CONFIRMÉ EXP-038]` (code lu `0x020F9C20`, rayon de l'anneau mesuré).
    shadow_scale: i32,
    /// Ses modèles du Garage, s'ils sont chargés ([`SoftwareScene::load_detail`]) et montrés.
    detail: Option<DetailedRobo>,
}

/// Les modèles du Garage (`model_hi`) d'un Robo de combat (13.7, amélioration PC) : plus de faces,
/// des textures de 64 × 64 au lieu d'une de 32 × 32.
///
/// Image : une figurine en sept morceaux rigides (tête, torse, bassin, épaules, cuisses). Les deux
/// tailles ont les mêmes morceaux, accrochés aux mêmes os ; on pose chaque morceau détaillé à la
/// place du petit, avec sa matrice. Les animations du combat n'ont pas à les connaître.
#[derive(Clone, Debug)]
struct DetailedRobo {
    body: Drawable,
    /// Pour chaque morceau du corps `model_lo` : celui de même nom du corps `model_hi` et son
    /// matériau.
    pieces: Vec<(u8, u8)>,
    /// L'échelle qui passe des positions du petit corps à celles du grand (1,0 le plus souvent).
    scale: i32,
    /// Pistolet, bombe, pod, jambes : l'ordre de `DETAIL_HOOKS`. Chacune avec la pose de ses os,
    /// déployée : la dernière image de son animation du Garage (les modèles du combat sont figés
    /// ainsi) ; vide : sa pose de repos.
    parts: [(Drawable, Vec<JointResult>); 4],
    /// Le dos du grand corps moins celui du petit (`jnt_senaka`, repos) : ajouté à la case 26, il
    /// pose le pod là où le Garage le pose. Nul pour la plupart des corps ; 1,3 unité pour `FV_*`.
    back_shift: [i32; 3],
}

/// Les pièces détaillées, et l'os de chacune qui reprend une case du corps de combat (celles de
/// `draw_robo` : coudes 29 et 30, dos 26, genoux 28 et 27).
const DETAIL_HOOKS: [(PartKind, &[(&str, u8)]); 4] = [
    (PartKind::Gun, &[("jnt_hijiR", 29)]),
    (PartKind::Bomb, &[("jnt_hijiL", 30)]),
    (PartKind::Pod, &[("jnt_senaka", 26)]),
    (PartKind::Legs, &[("jnt_hizaL", 28), ("jnt_hizaR", 27)]),
];

/// Les morceaux que dessine le programme de `model` : (nom de l'os, morceau, matériau).
fn drawn_pieces(model: &Model) -> Vec<(&str, u8, u8)> {
    let (mut name, mut material, mut out) = ("", 0, Vec::new());
    for command in &model.render_commands {
        match *command {
            RenderCommand::Bone { bone, .. } => {
                name = (model.bones.get(usize::from(bone))).map_or("", |b| b.name.as_str());
            }
            RenderCommand::BindMaterial { material: m, .. } => material = m,
            RenderCommand::DrawPiece { piece } => out.push((name, piece, material)),
            _ => {}
        }
    }
    out
}

impl DetailedRobo {
    /// Les modèles du Garage de `loadout`, propres, pour le corps de combat `body` ; une erreur si un
    /// morceau n'a pas son pareil.
    fn load(
        rom: &Rom,
        loadout: &Loadout,
        body: &Model,
        vram: &mut VideoMemory,
    ) -> anyhow::Result<Self> {
        let clean = hadron_assets::DirtLevels::CLEAN;
        let mut load =
            |path: String, part| crate::ending::load_dirty(rom, &path, part, &clean, vram);
        let detailed = load(hadron_assets::hi_body_model_path(rom, &loadout.body)?, None)?;
        let theirs = drawn_pieces(&detailed.model);
        let ours = drawn_pieces(body);
        anyhow::ensure!(ours.len() == theirs.len(), "pas les mêmes morceaux");
        let mut pieces = vec![(0, 0); body.pieces.len()];
        for (rank, &(name, piece, _)) in ours.iter().enumerate() {
            // Au même rang à défaut du même nom : trois corps ont un nom mal écrit d'un côté
            // (`BB_02`, `SP_09`, `SP_15`).
            let &(_, p, m) = (theirs.iter().find(|(n, ..)| *n == name)).unwrap_or(&theirs[rank]);
            *(pieces.get_mut(usize::from(piece))).context("morceau hors du modèle")? = (p, m);
        }
        let sheets = [&loadout.gun, &loadout.bomb, &loadout.pod, &loadout.legs];
        let mut parts = Vec::with_capacity(4);
        for ((kind, _), sheet) in DETAIL_HOOKS.into_iter().zip(sheets) {
            let path = hadron_assets::hi_part_model_path(rom, kind, sheet)?;
            let part = load(path.clone(), Some(kind))?;
            let bones = part.model.bones.len();
            // (Les jambes du combat ont leurs volets fermés : leur pose de repos.)
            let open = crate::garage_robo::part_clip(rom, &path, &part)
                .filter(|_| kind != PartKind::Legs)
                .map(|(clip, length)| {
                    let last = (length - 0x1000).max(0);
                    (0..bones).map(|b| clip.joint(b, last)).collect()
                })
                .unwrap_or_default();
            parts.push((part, open));
        }
        let scale = i64::from(detailed.model.up_scale) * i64::from(body.down_scale);
        let back = |model: &Model| {
            let bone = model.bones.iter().find(|b| b.name == "jnt_senaka");
            bone.and_then(|b| b.translation).unwrap_or([0; 3])
        };
        let (theirs, ours) = (back(&detailed.model), back(body));
        Ok(Self {
            back_shift: [0, 1, 2].map(|i| theirs[i] - ours[i]),
            scale: (scale >> 12) as i32,
            body: detailed,
            pieces,
            parts: (parts.try_into()).map_err(|_| anyhow::anyhow!("quatre pièces"))?,
        })
    }
}

impl RoboModels {
    /// Les modèles du corps `body` (nom de sa fiche), des pièces `[pistolet, bombe, pod,
    /// jambes]` (chemins des modèles) et du réacteur nommé par la fiche de jambes `leg_sheet`
    /// (chemin dans `perform/leg/`, son nom en `0x60` : `JET_STANDARD`).
    fn load(
        rom: &Rom,
        body: &str,
        [gun, bomb, pod, legs]: [&str; 4],
        leg_sheet: &str,
        vram: &mut VideoMemory,
    ) -> anyhow::Result<Self> {
        let sheet: Body = read_sheet(rom, &body_sheet(body), BODY_SIZE)?;
        let leg: Leg = read_sheet(rom, leg_sheet, LEG_SIZE)?;
        let jet_name = leg.effect_name();
        let jet = Drawable::load(rom, &format!("model_lo/leg_parts/{jet_name}.nsbmdlz"), vram)?;
        let jet_clip = load_jet_clip(rom, &jet_name, &jet.model);
        Ok(Self {
            body: Drawable::load(rom, &hadron_assets::body_model_path(rom, body)?, vram)?,
            bomb: Drawable::load(rom, bomb, vram)?,
            gun: Drawable::load(rom, gun, vram)?,
            pod: Drawable::load(rom, pod, vram)?,
            legs: Drawable::load(rom, legs, vram)?,
            jet,
            jet_clip,
            shadow_scale: sheet.value_240,
            detail: None,
        })
    }
}

/// L'animation `model_lo/leg_parts/<jet>.nsbcalz` pour les os du réacteur (`None` si elle
/// manque ou ne se lit pas : le réacteur garde alors sa pose de repos).
fn load_jet_clip(rom: &Rom, jet: &str, model: &Model) -> Option<Clip> {
    let bytes = plain_file(rom, &format!("model_lo/leg_parts/{jet}.nsbcalz")).ok()?;
    let animation = read_animations(&bytes).ok()?.into_iter().next()?;
    hadron_assets::clip_from(&animation, &bytes, &model.bones).ok()
}

// --- La recette d'un modèle, jouée sur la puce géométrique ---------------------------------

/// Ce que l'on fait d'un os du programme d'un modèle.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BoneMove {
    /// Sa pose de repos (modèle sans animation).
    Rest,
    /// Remplacé par la reprise d'une case de la pile (rappel du jeu : les genoux des jambes).
    Slot(u8),
    /// Un résultat d'animation (réacteurs).
    Animated(JointResult),
}

/// Le résultat d'« animation » d'un os au repos : ses trois transformations du modèle, chacune
/// absente si le fichier n'en a pas (drapeaux de la NitroSystem) `[DS][COMMUNAUTÉ apicula]`.
pub(crate) fn rest_joint(bone: &hadron_formats::Bone) -> JointResult {
    let mut r = JointResult {
        // L'inverse de l'échelle, lu dans le fichier (compensation Maya, EXP-053).
        inverse_scale: bone.inverse_scale.unwrap_or([0x1000; 3]),
        ..JointResult::default()
    };
    match bone.translation {
        Some(t) => r.translation = t,
        None => r.flags |= TRANSLATION_ZERO,
    }
    match bone.rotation.as_ref().and_then(|m| m.to_raw()) {
        Some(m) => r.rotation = m,
        None => r.flags |= ROTATION_ZERO,
    }
    match bone.scale {
        Some(s) => r.scale = s,
        None => r.flags |= SCALE_ONE,
    }
    r
}

/// Les pièces mobiles de l'arène vues par le dessin du décor : caisses (`msh_wbox`) et blocs
/// (`msh_push`).
///
/// Image : chaque pièce est une figurine posée sur son étagère (son os). Une balle qui frappe
/// une caisse laisse un mot « pousse-la de 2 » ; au dessin suivant, le jeu la pose avec ce
/// décalage, puis jette le mot. Une caisse sans PV, il ne la pose plus. Un bloc en route est
/// posé à sa hauteur du moment (tremblement, descente, remontée).
///
/// Détail : `DrawArenaModel` (`0x0202EDA0`) pose deux rappels sur le **modèle dessiné** de
/// l'arène (`SetArenaCallbacks`, `0x0202ED78`), appelés pour chaque os, l'objet de collision
/// de l'os étant tiré d'une table du monde des collisions (`[monde + 0x2C][os]`) :
/// - `PushPieceStep` (`0x0202EB8C`), au moment B (résultat de l'animation calculé, matrice
///   pas encore faite) : la bousculade `objet + 0x20` est ajoutée à la translation du
///   résultat (`+0x4C`), le drapeau « translation nulle » (bit 2) effacé, puis la bousculade
///   remise à 0 `[CRA][code lu ; CONFIRMÉ EXP-046]` ; puis, pour un bloc en route (`+0x38`
///   = 1, compteur `+0x3C` ≥ 0) : drapeau effacé, pas du bloc ([`hadron_sim::arena::Lift`],
///   déjà fait par `ArenaMotion::advance`), et son décalage (0 ; `+0x44` ; 0) **ajouté** à la
///   translation (`0x0202ED4C`, `VEC_Add`) `[CRA][code lu ; EXP-047]` ;
/// - `ArenaBoneCallback` (`0x0202EAD4`) : visibilité forcée à 0 pour une caisse sans PV
///   `[CRA][code lu]` (le même passage éteint ses collisions, `[CONFIRMÉ EXP-036]`).
///
/// L'os dessiné et l'objet de collision sont reliés par leur nom (`msh_wbox1`… dans les deux
/// modèles) (vérifié : code lu, `CollisionLinkBonesByName` à 0x02030320, qui relie par nom chaque os
/// du modèle dessiné à l'objet de collision ; noms identiques dans `stage018`).
struct ArenaPieces<'a> {
    /// Pour chaque os du modèle dessiné : l'objet de collision (caisse ou bloc) du même nom.
    objects: Vec<Option<usize>>,
    world: Option<&'a CollisionWorld>,
    /// Les bousculades de ce passage du décor (`ArenaMotion::kicks`).
    kicks: &'a [(usize, Vec3)],
    /// Les blocs (`ArenaMotion::lifts`), après leur pas de ce tour.
    lifts: &'a [Lift],
}

impl<'a> ArenaPieces<'a> {
    fn new(
        model: &Model,
        world: Option<&'a CollisionWorld>,
        kicks: &'a [(usize, Vec3)],
        lifts: &'a [Lift],
    ) -> Self {
        let objects = model
            .bones
            .iter()
            .map(|bone| {
                world?
                    .objects
                    .iter()
                    .position(|o| (o.is_wbox() || o.is_push()) && o.name == bone.name)
            })
            .collect();
        Self {
            objects,
            world,
            kicks,
            lifts,
        }
    }

    fn object(&self, b: u8) -> Option<usize> {
        self.objects.get(usize::from(b)).copied().flatten()
    }

    /// L'os `b` posé par `joint`, plus la bousculade de sa caisse ou le décalage de son bloc
    /// s'il en a un.
    fn moved(&self, model: &Model, b: u8, joint: BoneMove) -> BoneMove {
        let Some(object) = self.object(b) else {
            return joint;
        };
        let kick = self
            .kicks
            .iter()
            .find(|&&(o, _)| o == object)
            .map(|&(_, k)| k);
        let lift = self
            .lifts
            .iter()
            .find(|l| l.object == object && l.armed && l.counter >= 0)
            .map(|l| Vec3::new(Fx32::ZERO, l.offset, Fx32::ZERO));
        // Un objet est une caisse ou un bloc, jamais les deux.
        let Some(shift) = kick.or(lift) else {
            return joint;
        };
        let mut result = match joint {
            BoneMove::Animated(result) => result,
            BoneMove::Rest => match model.bones.get(usize::from(b)) {
                Some(bone) => rest_joint(bone),
                None => return joint,
            },
            // Une reprise de case n'est jamais un os du décor.
            BoneMove::Slot(_) => return joint,
        };
        // `VEC_Add` : composante par composante, sans arrondi (un os « sans translation » a ici
        // une translation nulle, `rest_joint`).
        let [kx, ky, kz] = shift.raw();
        let [tx, ty, tz] = result.translation;
        result.translation = [
            tx.wrapping_add(kx),
            ty.wrapping_add(ky),
            tz.wrapping_add(kz),
        ];
        result.flags &= !TRANSLATION_ZERO;
        BoneMove::Animated(result)
    }

    /// La caisse de l'os `b` n'a plus de PV : le décor ne la dessine plus.
    fn is_broken(&self, b: u8) -> bool {
        self.object(b)
            .zip(self.world)
            .is_some_and(|(object, world)| {
                world.objects[object].is_wbox() && world.objects[object].hp <= 0
            })
    }
}

/// Un « dessine » de la recette : le morceau, le matériau, et les matrices courantes de la
/// puce à cet instant (position, directions).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PieceCall {
    pub(crate) piece: u8,
    pub(crate) material: u8,
    pub(crate) position: Matrix44,
    pub(crate) vector: Matrix44,
}

impl PieceCall {
    /// Le morceau `piece` avec le matériau `material`, aux matrices courantes de `ge`.
    fn at(ge: &GeometryEngine, piece: u8, material: u8) -> Self {
        Self {
            piece,
            material,
            position: ge.position,
            vector: ge.vector,
        }
    }
}

/// Joue le programme du modèle `model` (`NNS_G3dDraw`) sur la puce `ge`, en partant de sa
/// matrice courante : chaque os selon `bone` (reprise de case avant, rangement après, comme
/// les codes `0x26`, `0x46`, `0x66`), `0x0B` / `0x2B` (agrandit ou réduit par l'échelle des
/// positions de l'en-tête, `MTX_SCALE`), les reprises de case, le matériau, la visibilité ;
/// chaque « dessine » d'un os visible appelle `draw` `[DS][COMMUNAUTÉ apicula]` pour les
/// codes ; envoi des os : [`push_joint`] `[CRA][CONFIRMÉ EXP-019]`.
pub(crate) fn play_program(
    ge: &mut GeometryEngine,
    model: &Model,
    bone: impl Fn(u8) -> BoneMove,
    draw: impl FnMut(PieceCall),
) {
    play_program_shown(ge, model, bone, |_, visible| visible, draw);
}

/// [`play_program`], la visibilité de chaque os décidée par `shown(os, visibilité du
/// fichier)` : celle d'une animation de visibilité (`stg.nsbva` du décor) remplace celle du
/// fichier `[DS][COMMUNAUTÉ apicula]`.
fn play_program_shown(
    ge: &mut GeometryEngine,
    model: &Model,
    bone: impl Fn(u8) -> BoneMove,
    shown: impl Fn(u8, bool) -> bool,
    draw: impl FnMut(PieceCall),
) {
    play_program_hooked(ge, model, bone, shown, |_, _| true, draw);
}

/// [`play_program_shown`] avec un crochet après chaque os : `after(os, puce)` est appelé une
/// fois l'os appliqué, avant son rangement (comme un rappel de la NitroSystem sur `NODEDESC`
/// au moment C : `MTX_STORE` d'une case d'accroche, lecture de la matrice) ; s'il rend
/// `false`, le programme s'arrête là (le dessin « à blanc » du bassin, `0x02032D68`).
///
/// Sans caméra, les panneaux (`0x07`, `0x08`) sont sautés : aucun modèle dessiné par ce
/// chemin n'en a (Robos, pièces, arènes, pods) ; les effets passent par
/// [`play_program_facing`].
pub(crate) fn play_program_hooked(
    ge: &mut GeometryEngine,
    model: &Model,
    bone: impl Fn(u8) -> BoneMove,
    shown: impl Fn(u8, bool) -> bool,
    after: impl FnMut(u8, &mut GeometryEngine) -> bool,
    draw: impl FnMut(PieceCall),
) {
    play_program_full(ge, model, None, bone, shown, after, draw);
}

/// [`play_program`] pour un modèle qui contient des panneaux (`0x07`, `0x08` : cibles des
/// bombes, effets) : `camera` est la caméra du bloc global (`g_nnsGlbCamera`, 4 × 3), déjà
/// multipliée dans la projection par `GlbFlushP` ; chaque panneau est joué par
/// [`hadron_fx::billboard::face_camera`] `[CRA][code lu : SbcBillboard, SbcBillboardY]`.
pub(crate) fn play_program_facing(
    ge: &mut GeometryEngine,
    model: &Model,
    camera: &[i32; 12],
    bone: impl Fn(u8) -> BoneMove,
    draw: impl FnMut(PieceCall),
) {
    play_program_full(
        ge,
        model,
        Some(camera),
        bone,
        |_, visible| visible,
        |_, _| true,
        draw,
    );
}

/// Le cœur commun : [`play_program_hooked`], plus la caméra des panneaux (`None` : sautés).
pub(crate) fn play_program_full(
    ge: &mut GeometryEngine,
    model: &Model,
    camera: Option<&[i32; 12]>,
    bone: impl Fn(u8) -> BoneMove,
    shown: impl Fn(u8, bool) -> bool,
    mut after: impl FnMut(u8, &mut GeometryEngine) -> bool,
    mut draw: impl FnMut(PieceCall),
) {
    let mut material = 0;
    let mut visible = true;
    // La compensation d'échelle Maya, si le modèle suit cette règle (EXP-053).
    let mut compensation = Compensation::new(model.scaling_rule == 1);
    for command in &model.render_commands {
        match *command {
            RenderCommand::Bone {
                bone: b,
                parent,
                flags,
                store,
                load,
            } => {
                if let Some(slot) = load {
                    ge.restore(slot.into());
                }
                let mut commands = Vec::new();
                let mut send = |result: JointResult| {
                    let inverse = compensation.read(b, parent, flags, &result);
                    push_joint_compensated(&mut commands, &result, inverse);
                };
                match bone(b) {
                    BoneMove::Rest => {
                        if let Some(rest) = model.bones.get(usize::from(b)) {
                            send(rest_joint(rest));
                        }
                    }
                    BoneMove::Slot(slot) => commands.push(Command::Restore(slot.into())),
                    BoneMove::Animated(result) => send(result),
                }
                for c in &commands {
                    ge.execute(c);
                }
                if !after(b, ge) {
                    return;
                }
                if let Some(slot) = store {
                    ge.store(slot.into());
                }
            }
            RenderCommand::LoadMatrix { slot } => ge.restore(slot.into()),
            RenderCommand::Visibility {
                bone: b,
                visible: v,
            } => visible = shown(b, v),
            RenderCommand::BindMaterial { material: m, .. } => material = m,
            RenderCommand::ScaleUp => ge.scale([model.up_scale; 3]),
            RenderCommand::ScaleDown => ge.scale([model.down_scale; 3]),
            RenderCommand::DrawPiece { piece } if visible => {
                draw(PieceCall::at(ge, piece, material));
            }
            // Les panneaux : la matrice courante perd sa rotation et regarde l'écran (tout
            // entière pour `0x07`, autour de l'axe Y du modèle pour `0x08`).
            RenderCommand::Billboard { .. } => {
                if let Some(camera) = camera {
                    billboard::face_camera(ge, Billboard::Full, camera);
                }
            }
            RenderCommand::BillboardY { .. } => {
                if let Some(camera) = camera {
                    billboard::face_camera(ge, Billboard::YAxis, camera);
                }
            }
            _ => {}
        }
    }
}

/// « Un matériau, un morceau » (`0x020A613C(modèle, 0, 0, 1)`) : le morceau 0 avec le matériau
/// 0, sans jouer le programme ; l'échelle des positions de l'en-tête appliquée autour
/// (`MTX_SCALE`, puis son inverse) `[CRA][CONFIRMÉ EXP-038]` (rayon de l'ombre : 5,0 avec
/// elle, 2,5 sans).
pub(crate) fn play_one_shape(
    ge: &mut GeometryEngine,
    model: &Model,
    mut draw: impl FnMut(PieceCall),
) {
    ge.scale([model.up_scale; 3]);
    draw(PieceCall::at(ge, 0, 0));
    ge.scale([model.down_scale; 3]);
}

// --- L'envoi des sommets ------------------------------------------------------------------

/// L'apparence imposée à un matériau au moment de l'envoi : le `POLYGON_ATTR` et la peinture
/// (`DIF_AMB`, `SPE_EMI`) réellement envoyés.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    pub(crate) attr: u32,
    pub(crate) dif_amb: u32,
    pub(crate) spe_emi: u32,
}

/// Remplace dans `attr` les lampes (bits 0 à 3) et le numéro du polygone (bits 24 à 29).
pub(crate) fn with_lights_and_id(attr: u32, lights: u32, id: u32) -> u32 {
    (attr & !(0x3F00_0000 | 0xF)) | (id << 24) | lights
}

/// Remplace dans `attr` l'alpha (bits 16 à 20).
pub(crate) fn with_alpha(attr: u32, alpha: u32) -> u32 {
    (attr & !0x001F_0000) | (alpha << 16)
}

/// L'envoyeur : l'assembleur de la puce et les registres que le jeu laisse d'un dessin à
/// l'autre (couleur et coordonnées de texture du dernier sommet), plus la liste des blocs.
pub(crate) struct Sender<'a> {
    pub(crate) chip: Assembler,
    /// La couleur courante des sommets (5 bits) : posée par le matériau (bit 15 de
    /// `DIF_AMB`), par `COLOR` ou par `NORMAL` ; un sommet sans commande la reprend.
    color: Rgb5,
    /// Les dernières coordonnées de texture (`TEXCOORD`) : un modèle sans texture (l'ombre)
    /// garde celles du modèle d'avant.
    tex: [i16; 2],
    lamps: &'a [Lamp; 4],
    pub(crate) blocks: Vec<Block>,
    /// À qui sont les morceaux envoyés (« arène », « nous », « adversaire ») : pour les noms
    /// des blocs.
    pub(crate) who: &'static str,
    /// Le masque de `TEXIMAGE_PARAM` des matériaux envoyés : tout (`u32::MAX`), ou
    /// [`hadron_sim::paint::DETACHED_TEXTURE_MASK`] pour un Robo aux textures détachées (Fusion
    /// pure, EXP-051).
    pub(crate) texture_mask: u32,
}

/// La table `SHININESS` du jeu : nulle (`0x0206C4E4`) et jamais employée
/// `[CRA][CONFIRMÉ EXP-038]`.
const NO_SHININESS: [u8; 128] = [0; 128];

impl<'a> Sender<'a> {
    /// Un envoyeur neuf pour une image : la puce vide (tout l'écran, tampon W), éclairée par
    /// `lamps`.
    pub(crate) fn new(lamps: &'a [Lamp; 4], who: &'static str) -> Self {
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = W_BUFFER;
        Self {
            chip,
            color: [0; 3],
            tex: [0; 2],
            lamps,
            blocks: Vec::new(),
            who,
            texture_mask: u32::MAX,
        }
    }

    /// Un sommet envoyé à la main, hors modèle (`COLOR`, puis `VTX_…`) : `clip` est déjà passé
    /// par la matrice de découpe. La couleur devient la couleur courante ; les coordonnées de
    /// texture restent celles du dernier `TEXCOORD` (la puce les note sur chaque sommet, même
    /// sans texture).
    pub(crate) fn colored_vertex(&mut self, clip: [i32; 4], color: Rgb5) {
        self.color = color;
        self.chip.vertex(clip, color, self.tex);
    }

    /// Les polygones rangés par la puce, prêts à rendre ([`render_list`]).
    pub(crate) fn finish(self) -> DrawList {
        let overflowed = self.chip.overflowed();
        DrawList {
            polygons: self.chip.polygons().to_vec(),
            blocks: self.blocks,
            overflowed,
            auto_translucent_sort: false,
            stream: self.chip.stream().to_vec(),
            view: None,
        }
    }

    /// Envoie le morceau `call.piece` du modèle `drawable` avec la matrice de projection
    /// `projection` (déjà multipliée par la caméra, ou non : voir l'appelant) et l'apparence
    /// `look`. Le bloc est noté sous le nom « modèle morceau matériau ».
    pub(crate) fn send(
        &mut self,
        projection: &Matrix44,
        drawable: &Drawable,
        call: PieceCall,
        look: Look,
    ) {
        self.send_animated(projection, drawable, call, look, None);
    }

    /// Comme [`Sender::send`], le matériau animé par une animation de texture (`.nsbta`) à
    /// l'image `srt` (`None` : pas d'animation). L'animation impose la matrice de texture :
    /// le mode « TexCoord » (bits 30 et 31 de `TEXIMAGE_PARAM` = 1), même si le matériau du
    /// fichier n'en a pas (`TexSrtAnimCalc` lève le drapeau 8 : `mat_gunfire`)
    /// `[CRA][code lu, EXP-046]`.
    pub(crate) fn send_animated(
        &mut self,
        projection: &Matrix44,
        drawable: &Drawable,
        call: PieceCall,
        look: Look,
        srt: Option<TexSrtFrame>,
    ) {
        let Some(piece) = drawable.model.pieces.get(usize::from(call.piece)) else {
            return;
        };
        // Le matériau envoyé : attributs (pris au prochain `BEGIN_VTXS`), texture, palette
        // (pris au rangement de chaque polygone), peinture.
        let binding = drawable
            .bindings
            .get(usize::from(call.material))
            .copied()
            .unwrap_or_default();
        // Une texture détachée (Fusion pure) : le format tombe à 0, sans texture (EXP-051).
        let bound = binding.tex_param & self.texture_mask;
        let tex_param = if srt.is_some() {
            (bound & !0xC000_0000) | 0x4000_0000
        } else {
            bound
        };
        self.chip.polygon_attr = look.attr;
        self.chip.tex_param = tex_param;
        self.chip.tex_palette = binding.palette_base;
        let paint = Paint::from_words(look.dif_amb, look.spe_emi);
        if look.dif_amb & 0x8000 != 0 {
            // Bit 15 de `DIF_AMB` : la diffuse devient la couleur des sommets `[DS][SOURCE
            // GBATEK]`.
            self.color = paint.diffuse;
        }
        let lights = (look.attr & 0xF) as u8;
        // La matrice de texture (mode 1 de `TEXIMAGE_PARAM`, bits 30 et 31 : « TexCoord ») :
        // chaque `TEXCOORD` passe par elle au moment de la commande `[DS][SOURCE GBATEK,
        // melonDS]` : s' = (s × m0 + t × m4 + m8 + m12) >> 12, t' de même avec m1, m5, m9, m13.
        // Le jeu la construit en mode « Maya » (`TexMtxMayaSend`, `hadron_fx::texture_matrix`)
        // depuis l'échelle, la rotation et le déplacement du matériau du fichier, ou de
        // l'animation de texture quand il y en a une ; taille = celle de la texture
        // `[CRA][code lu, EXP-046]`. (Avant EXP-046 : l'échelle seule, `[CRA][CONFIRMÉ
        // EXP-038]` sur les tapis de `stage015` et le fond de `stage013`.)
        let tex_matrix = (tex_param >> 30 == 1).then(|| {
            let size = [
                8u16 << ((tex_param >> 20) & 7),
                8u16 << ((tex_param >> 23) & 7),
            ];
            let mut t = TexSrt::identity(size);
            match srt {
                Some(f) => {
                    t.scale = Some(f.scale);
                    t.rotation = Some([f.rotation.sin, f.rotation.cos]);
                    t.translation = Some(f.translation);
                }
                None => {
                    if let Some(m) = drawable.model.materials.get(usize::from(call.material)) {
                        t.scale = m.texture_scale;
                        t.rotation = m.texture_rotation;
                        t.translation = m.texture_translation;
                    }
                }
            }
            texture_matrix(&t)
        });

        // La matrice de découpe : position × projection (ce que fait la puce).
        let mut clip = *projection;
        clip.mult_4x4(&call.position.0);
        let vector = &call.vector;

        let (start, sent) = (self.chip.polygons().len(), self.chip.sent_vertices());
        for primitive in &piece.primitives {
            self.chip.begin(mode(primitive.kind));
            for v in &primitive.vertices {
                // La couleur du sommet : `NORMAL` (la lumière) ou `COLOR`. Nos listes
                // d'affichage décodées ne gardent pas l'ordre des deux commandes ; aucun modèle
                // dessiné ici n'emploie les deux (vérifié sur les 14 modèles de la scène) :
                // `NORMAL` l'emporterait.
                self.color = match (v.normal, v.color) {
                    (Some(n), _) => vertex_color(
                        n.map(i32::from),
                        vector,
                        lights,
                        self.lamps,
                        &paint,
                        &NO_SHININESS,
                    ),
                    (None, Some(c)) => unpack_bgr555(c),
                    (None, None) => self.color,
                };
                if let Some(st) = v.texcoord {
                    // Coordonnées gardées sur 16 bits par la puce (elles bouclent).
                    self.tex = match &tex_matrix {
                        Some(m) => transform_texcoord(m, st),
                        None => st,
                    };
                }
                self.chip
                    .vertex(clip.transform(v.position), self.color, self.tex);
            }
        }
        let end = self.chip.polygons().len();
        // Le matériau envoyé avec le morceau, par son nom (vide s'il manque).
        let material = drawable
            .model
            .materials
            .get(usize::from(call.material))
            .map_or("", |m| m.name.as_str());
        let label = format!("{} : {} {} {material}", self.who, drawable.name, piece.name);
        self.blocks.push(Block {
            label,
            range: start..end,
            sent: sent..self.chip.sent_vertices(),
        });
    }
}

/// Le mode de `BEGIN_VTXS` d'une suite de sommets du modèle.
fn mode(kind: PrimitiveKind) -> Mode {
    match kind {
        PrimitiveKind::Triangles => Mode::Triangles,
        PrimitiveKind::Quads => Mode::Quads,
        PrimitiveKind::TriangleStrip => Mode::TriangleStrip,
        PrimitiveKind::QuadStrip => Mode::QuadStrip,
    }
}

// --- La scène -----------------------------------------------------------------------------

/// Un morceau envoyé : son nom (à qui, modèle, morceau, matériau : `arène : stg.nsbmd polygon1
/// mat_dmg1`), la place de ses polygones rangés dans [`DrawList::polygons`], et celle de ses
/// sommets dans le flux reçu par la puce, avant les faces jetées et la découpe (EXP-075).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub label: String,
    pub range: Range<usize>,
    pub sent: Range<usize>,
}

/// Les deux images d'un tour (chacune : haut, bas), RGBA.
pub type TourScreens = [(Vec<u8>, Vec<u8>); 2];

/// Les polygones d'une image, rangés par la puce dans l'ordre d'envoi.
#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub polygons: Vec<Assembled>,
    pub blocks: Vec<Block>,
    /// La mémoire des polygones ou des sommets a débordé (bit 13 de `DISP3DCNT`).
    pub overflowed: bool,
    /// Les translucides triés par la puce (bit 0 de `SWAP_BUFFERS` à 0) : la 3D de l'aventure,
    /// dont la fin d'image (`AdvDirectorFrameDraw`) écrit `SWAP_BUFFERS` = 2 `[CRA][code lu ;
    /// CONFIRMÉ M6-c0 : ordre de dessin relevé du second diorama du président]` ; sinon (le
    /// combat, le Garage, les boutiques : 3) l'ordre d'envoi.
    pub auto_translucent_sort: bool,
    /// Le carnet des ordres reçus par la puce (EXP-075) : de quoi refaire la liste, glissée vers
    /// une autre ([`DrawList::between`]).
    pub stream: Vec<Sent>,
    /// La caméra de l'image (projection × caméra : du monde aux coordonnées de découpe), quand
    /// tout ce qui est envoyé passe par elle (le combat) : les images intermédiaires glissent
    /// alors dans le monde ([`DrawList::between`]).
    pub view: Option<Matrix44>,
}

/// Les coordonnées de texture glissent si elles ont bougé d'au plus 16 texels (12.4) : au-delà,
/// c'est un saut (une autre case d'une planche), pas un défilement.
const TEX_SLIDE: i16 = 16 << 4;

impl DrawList {
    /// L'image intermédiaire (13.5) au moment `t` (0 : `self`, 1 : `next`).
    ///
    /// Image : deux photos d'un même ballet ; chaque danseur reconnu sur les deux (même bloc,
    /// même nombre de sommets) est posé entre ses deux places. La liste la plus proche de `t`
    /// sert de base : ce qui n'existe que dans l'autre (une balle qui naît ou s'éteint) suit
    /// l'image la plus proche. Le carnet glissé est rejoué dans une puce neuve, qui refait les
    /// faces jetées et la découpe.
    ///
    /// Détail : les blocs sont appariés par leur étiquette et leur rang parmi ceux de même
    /// étiquette, seulement si les deux listes en ont autant (sinon deux balles pourraient
    /// s'échanger) ; position de découpe et couleur glissent, les coordonnées de texture aussi
    /// sauf saut ([`TEX_SLIDE`]) ; réglages et texture sont ceux de la base.
    pub fn between(&self, next: &DrawList, t: f32) -> DrawList {
        let (base, other) = if t < 0.5 { (self, next) } else { (next, self) };
        let vertices = |list: &DrawList| -> Vec<Sent> {
            (list.stream.iter())
                .filter(|s| matches!(s, Sent::Vertex { .. }))
                .copied()
                .collect()
        };
        let (ours, theirs) = (vertices(base), vertices(other));
        // Le sommet de l'autre liste apparié à chaque sommet de la base.
        let mut partner: Vec<Option<usize>> = vec![None; ours.len()];
        fn by_label(list: &DrawList) -> std::collections::HashMap<&str, Vec<Range<usize>>> {
            let mut map: std::collections::HashMap<&str, Vec<Range<usize>>> = Default::default();
            for b in &list.blocks {
                map.entry(b.label.as_str())
                    .or_default()
                    .push(b.sent.clone());
            }
            map
        }
        let others = by_label(other);
        for (label, mine) in by_label(base) {
            let Some(found) = others.get(label).filter(|t| t.len() == mine.len()) else {
                continue;
            };
            for (a, b) in mine.iter().zip(found).filter(|(a, b)| a.len() == b.len()) {
                for (i, j) in a.clone().zip(b.clone()) {
                    partner[i] = Some(j);
                }
            }
        }
        // `from` → `to` au moment `t`, quel que soit le côté de la base.
        let mix = |ours: f64, theirs: f64| -> f64 {
            let (from, to) = if t < 0.5 {
                (ours, theirs)
            } else {
                (theirs, ours)
            };
            from + (to - from) * f64::from(t)
        };
        let mix4 =
            |a: &[f64; 4], b: &[f64; 4]| -> [f64; 4] { std::array::from_fn(|k| mix(a[k], b[k])) };
        // Glisser dans le monde, si les deux images disent leur caméra : chaque coin y est ramené
        // par l'inverse de la caméra de son image, glissé, puis reprojeté par la caméra glissée
        // (glissés après la caméra, deux objets qui bougent ne gardent pas leur place l'un
        // contre l'autre quand elle tourne).
        let world = match (base.view, other.view) {
            (Some(a), Some(b)) => {
                let (a, b) = (rows(&a), rows(&b));
                match (invert(&a), invert(&b)) {
                    (Some(back_a), Some(back_b)) => {
                        let mid: [f64; 16] = std::array::from_fn(|k| mix(a[k], b[k]));
                        Some((back_a, back_b, mid))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        let clip_of = |s: &Sent| match s {
            Sent::Vertex { clip, .. } => *clip,
            Sent::Begin { .. } => [0; 4],
        };
        let place = |clip: [i32; 4], back: Option<&[f64; 16]>| match back {
            Some(back) => apply(&f64_4(&clip), back),
            None => f64_4(&clip),
        };
        let here: Vec<[f64; 4]> = (ours.iter())
            .map(|s| place(clip_of(s), world.as_ref().map(|w| &w.0)))
            .collect();
        let there: Vec<Option<[f64; 4]>> = (partner.iter())
            .map(|j| j.map(|j| place(clip_of(&theirs[j]), world.as_ref().map(|w| &w.1))))
            .collect();
        // Les grosses rotations : un groupe (un modèle d'un Robo, son ombre…) dont la forme glissée
        // rétrécit nettement a tourné d'un coup (un demi-tour en un tour) ; ses coins, glissés
        // en ligne droite, se croiseraient au centre (le Robo et son ombre réduits à un point).
        // Il garde alors la forme de la base, déplacée de ce dont son centre a glissé.
        let mut names: Vec<&str> = Vec::new();
        let mut group: Vec<Option<usize>> = vec![None; ours.len()];
        for b in &base.blocks {
            // Le groupe : à qui et quel modèle (« nous : SHADOW ») ; l'ombre reste ainsi à part du
            // Robo, qui saute sans elle.
            let who = b.label.rsplitn(3, ' ').last().unwrap_or("");
            let id = names.iter().position(|&n| n == who).unwrap_or_else(|| {
                names.push(who);
                names.len() - 1
            });
            for i in b.sent.clone() {
                group[i] = Some(id);
            }
        }
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
        for (i, g) in group.iter().enumerate() {
            if let (Some(g), Some(_)) = (g, there[i]) {
                members[*g].push(i);
            }
        }
        // Les centres (ici, au milieu) de sommets appariés, et si leur forme glissée rétrécit
        // sous `limit` fois la plus petite des deux.
        let shape = |m: &[usize], limit: f64| -> ([f64; 4], [f64; 4], bool) {
            let ends: Vec<[f64; 4]> = m.iter().map(|&i| there[i].expect("apparié")).collect();
            let starts: Vec<[f64; 4]> = m.iter().map(|&i| here[i]).collect();
            let mid: Vec<[f64; 4]> = starts.iter().zip(&ends).map(|(a, b)| mix4(a, b)).collect();
            let [(c_here, s_here), (_, s_there), (c_mid, s_mid)] =
                [&starts, &ends, &mid].map(|p| centre_and_spread(p));
            // Sur un axe (un demi-tour écrase x et z d'un volume haut et mince) ou en tout (un
            // quart de tour).
            let total = |s: [f64; 3]| s.iter().sum::<f64>();
            let shrunk = (0..3).any(|k| s_mid[k] < limit * s_here[k].min(s_there[k]))
                || total(s_mid) < limit * total(s_here).min(total(s_there));
            (c_here, c_mid, shrunk)
        };
        // Un bloc qui s'effondre (l'ombre qui tourne seule) suffit : tout son groupe garde sa
        // forme, pour ne pas déchirer un Robo.
        let mut collapsed = vec![false; names.len()];
        for b in &base.blocks {
            let m: Vec<usize> = b.sent.clone().filter(|&i| there[i].is_some()).collect();
            // La taille d'abord : un bloc vide en fin de liste a `sent.start` hors du flux.
            if m.len() >= 3
                && let Some(g) = group[b.sent.start]
            {
                collapsed[g] |= shape(&m, 0.8).2;
            }
        }
        let moves: Vec<Option<[f64; 4]>> = (members.iter().zip(&collapsed))
            .map(|(m, &collapsed)| {
                let (c_here, c_mid, shrunk) = shape(m, 0.9);
                (shrunk || collapsed).then(|| std::array::from_fn(|k| c_mid[k] - c_here[k]))
            })
            .collect();
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = W_BUFFER;
        // (Une liste entière se refait entière : plus large, elle peut en ranger davantage.)
        chip.unlimited = !base.overflowed;
        // Le nombre de polygones rangés avant chaque sommet : les blocs de la liste refaite.
        let mut before = Vec::with_capacity(partner.len() + 1);
        let mut v = 0;
        for sent in &base.stream {
            let mut sent = *sent;
            if let Sent::Vertex {
                clip, color, tex, ..
            } = &mut sent
            {
                before.push(chip.polygons().len());
                let theirs = partner[v].map(|j| theirs[j]);
                let shift = group[v].and_then(|g| moves[g]);
                let p = match (there[v], shift) {
                    (Some(_), Some(d)) => std::array::from_fn(|k| here[v][k] + d[k]),
                    (Some(p2), None) => mix4(&here[v], &p2),
                    (None, _) => here[v],
                };
                let p = match &world {
                    Some((_, _, mid)) => apply(&p, mid),
                    None => p,
                };
                *clip = p.map(|x| x.round() as i32);
                if let Some(Sent::Vertex {
                    color: k2, tex: t2, ..
                }) = theirs
                {
                    for (a, b) in color.iter_mut().zip(k2) {
                        *a = mix(f64::from(*a), f64::from(b)).round() as u8;
                    }
                    for (a, b) in tex.iter_mut().zip(t2) {
                        let step = b.wrapping_sub(*a);
                        if step.abs() <= TEX_SLIDE {
                            // Le glissement compté depuis notre valeur (elles bouclent sur 16 bits).
                            let ours = mix(0.0, f64::from(step)).round() as i16;
                            *a = a.wrapping_add(ours);
                        }
                    }
                }
                v += 1;
            }
            chip.replay(&sent);
        }
        before.push(chip.polygons().len());
        let blocks = (base.blocks.iter())
            .map(|b| Block {
                label: b.label.clone(),
                range: before[b.sent.start]..before[b.sent.end],
                sent: b.sent.clone(),
            })
            .collect();
        DrawList {
            polygons: chip.polygons().to_vec(),
            blocks,
            overflowed: chip.overflowed(),
            auto_translucent_sort: base.auto_translucent_sort,
            stream: chip.stream().to_vec(),
            view: world.map(|(_, _, mid)| Matrix44(mid.map(|x| (x * 4096.0).round() as i32))),
        }
    }

    /// La même image recadrée (13.6, la liste du Garage au large) : le carnet de la puce rejoué,
    /// chaque coin envoyé avec son `x` et son `y` de découpe multipliés par `zoom` (un objectif
    /// plus large : la caméra qui recule, la perspective gardée) et l'image décalée de `shift`
    /// pixels DS vers la droite et vers le bas (l'objectif qui glisse : `dx / 128 · w`,
    /// `−dy / 96 · w`). La liste rendue garde son carnet :
    /// [`Self::widened`] l'élargit ensuite comme les autres.
    pub fn reframed(&self, zoom: f64, (dx, dy): (f64, f64)) -> DrawList {
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = W_BUFFER;
        chip.unlimited = !self.overflowed;
        let mut before = Vec::new();
        for sent in &self.stream {
            let mut sent = *sent;
            if let Sent::Vertex { clip, .. } = &mut sent {
                before.push(chip.polygons().len());
                let w = f64::from(clip[3]);
                clip[0] = (f64::from(clip[0]) * zoom + dx / 128.0 * w).round() as i32;
                clip[1] = (f64::from(clip[1]) * zoom - dy / 96.0 * w).round() as i32;
            }
            chip.replay(&sent);
        }
        before.push(chip.polygons().len());
        let blocks = (self.blocks.iter())
            .map(|b| Block {
                label: b.label.clone(),
                range: before[b.sent.start]..before[b.sent.end],
                sent: b.sent.clone(),
            })
            .collect();
        DrawList {
            polygons: chip.polygons().to_vec(),
            blocks,
            overflowed: chip.overflowed(),
            auto_translucent_sort: self.auto_translucent_sort,
            stream: chip.stream().to_vec(),
            view: None,
        }
    }

    /// La même image vue plus large (13.5, l'écran large, EXP-077) : le carnet de la puce rejoué,
    /// chaque coin envoyé avec son `x` de découpe multiplié par `factor` (256 / 342 pour le
    /// 16:9), puis faces et découpe refaites. Une projection plus large ne diffère de celle du jeu
    /// que par cette échelle horizontale (`perspective_w` : `cot / format`) : la liste est celle
    /// qu'aurait rangée la puce avec elle, sans redessiner la scène (ses horloges ne bougent pas).
    pub fn widened(&self, factor: f64) -> DrawList {
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = W_BUFFER;
        chip.unlimited = !self.overflowed;
        // Le nombre de polygones rangés avant chaque sommet : les blocs de la liste refaite.
        let mut before = Vec::new();
        for sent in &self.stream {
            let mut sent = *sent;
            if let Sent::Vertex { clip, .. } = &mut sent {
                before.push(chip.polygons().len());
                clip[0] = (f64::from(clip[0]) * factor).round() as i32;
            }
            chip.replay(&sent);
        }
        before.push(chip.polygons().len());
        let blocks = (self.blocks.iter())
            .map(|b| Block {
                label: b.label.clone(),
                range: before[b.sent.start]..before[b.sent.end],
                sent: b.sent.clone(),
            })
            .collect();
        DrawList {
            polygons: chip.polygons().to_vec(),
            blocks,
            overflowed: chip.overflowed(),
            auto_translucent_sort: self.auto_translucent_sort,
            stream: chip.stream().to_vec(),
            view: None,
        }
    }
}

/// Le centre de `points` et leur écart moyen à lui sur chaque axe (x, y, z).
fn centre_and_spread(points: &[[f64; 4]]) -> ([f64; 4], [f64; 3]) {
    let n = points.len().max(1) as f64;
    let mut c = [0.0; 4];
    for p in points {
        (0..4).for_each(|k| c[k] += p[k] / n);
    }
    let spread =
        std::array::from_fn(|k| points.iter().map(|p| (p[k] - c[k]).abs()).sum::<f64>() / n);
    (c, spread)
}

/// Une matrice de la puce (12 bits de fraction) en nombres à virgule : `clip = p · M` pour
/// la ligne `p = (x, y, z, 1)` ([`Matrix44::transform`]).
fn rows(m: &Matrix44) -> [f64; 16] {
    m.0.map(|x| f64::from(x) / 4096.0)
}

fn f64_4(v: &[i32; 4]) -> [f64; 4] {
    v.map(f64::from)
}

/// La ligne `p` multipliée par la matrice `m` (`p · m`).
fn apply(p: &[f64; 4], m: &[f64; 16]) -> [f64; 4] {
    std::array::from_fn(|j| (0..4).map(|i| p[i] * m[4 * i + j]).sum())
}

/// L'inverse de `m` par le pivot de Gauss (`None` si elle n'en a pas).
fn invert(m: &[f64; 16]) -> Option<[f64; 16]> {
    let (mut a, mut inv) = (*m, [0.0; 16]);
    for k in 0..4 {
        inv[5 * k] = 1.0;
    }
    for col in 0..4 {
        let pivot =
            (col..4).max_by(|&x, &y| a[4 * x + col].abs().total_cmp(&a[4 * y + col].abs()))?;
        if a[4 * pivot + col].abs() < 1e-12 {
            return None;
        }
        for j in 0..4 {
            a.swap(4 * col + j, 4 * pivot + j);
            inv.swap(4 * col + j, 4 * pivot + j);
        }
        let d = a[4 * col + col];
        for j in 0..4 {
            a[4 * col + j] /= d;
            inv[4 * col + j] /= d;
        }
        for r in (0..4).filter(|&r| r != col) {
            let f = a[4 * r + col];
            for j in 0..4 {
                a[4 * r + j] -= f * a[4 * col + j];
                inv[4 * r + j] -= f * inv[4 * col + j];
            }
        }
    }
    Some(inv)
}

/// Un Robo tel qu'on le dessine à une étape : de quoi poser son corps, sa place et son regard.
struct RoboPose<'a> {
    poser: &'a Poser,
    animator: &'a Animator,
    mover: &'a Mover,
    /// Tenu par l'arbitre dans son dé ouvert : la case de la table de son animation
    /// (`DICE_*`), jouée telle quelle ([`Poser::draw_engine_table`]).
    table_slot: Option<usize>,
}

/// La pose d'un Robo à dessiner : `held` dit si l'arbitre du lancement le tient (`None` :
/// non, celle du combat, `animator` et `mover` ; `Some(None)` : caché ; `Some(Some(…))` :
/// celle de l'arbitre). Tout emprunte pour la même durée `'a`.
fn robo_pose<'a>(
    held: &'a Option<Option<(Mover, Animator, usize)>>,
    poser: &'a Poser,
    animator: &'a Animator,
    mover: &'a Mover,
) -> Option<RoboPose<'a>> {
    match held {
        None => Some(RoboPose {
            poser,
            animator,
            mover,
            table_slot: None,
        }),
        Some(None) => None,
        Some(Some((mover, animator, slot))) => Some(RoboPose {
            poser,
            animator,
            mover,
            table_slot: Some(*slot),
        }),
    }
}

/// La scène du combat, prête à dessiner à chaque pas par la puce imitée.
#[derive(Clone)]
pub struct SoftwareScene {
    arena: Drawable,
    /// L'animation de texture du décor (`stg.nsbta` : tapis, lave, eau…), s'il en a une ; jouée
    /// à l'horloge `ArenaMotion::textures` (EXP-047).
    arena_textures: Option<TexSrtAnimation>,
    /// L'animation de matériau du décor (`stg.nsbma` : l'opacité d'un matériau de `stage017`
    /// et de `stage022`), à l'horloge `ArenaMotion::materials` (EXP-047).
    arena_materials: Option<MatColorAnimation>,
    /// Les débris de caisse de l'arène (`Venue::debris`), s'il y en a (EXP-047, palier 4).
    debris: Option<DebrisLook>,
    robos: [RoboModels; 2],
    shadow: Drawable,
    vram: VideoMemory,
    /// Les quatre lampes de la fiche de l'arène, réglées sous la matrice des directions
    /// identité (`GlbFlushP`) `[CRA][CONFIRMÉ EXP-038]`.
    lamps: [Lamp; 4],
    /// La projection du combat (`perspective_w`, objectif relevé, échelle W = 1).
    projection: [i32; 16],
    /// L'alpha courant de chaque matériau de l'arène (31 au départ).
    arena_alpha: Vec<u32>,
    /// Le matériau de l'arène qui s'efface (`A + 0x1CB8`) au prochain dessin ; `None` : aucun.
    /// Choisi à la fin de chaque [`SoftwareScene::draw_list`] (voir
    /// [`SoftwareScene::choose_fade`]).
    pub fade: Option<usize>,
    /// Pour chaque objet du monde des collisions, le matériau de l'arène affichée qui porte son
    /// nom (`msh_obj2` → `mat_obj2`).
    fade_by_object: Vec<Option<usize>>,
    /// Le mot `+0x180` de la fiche de l'arène vaut 1 (47 fiches sur 49) : le décor entre la
    /// caméra et notre Robo s'efface `[CRA][code lu]`.
    fades_scenery: bool,
    /// Le dessin des balles du pistolet de chaque Robo (EXP-046) : le nôtre, celui de
    /// l'adversaire (celui de sa simulation, `Venue::foe_gun`).
    guns: [GunLook; 2],
    /// Le dessin de la bombe et du pod de chaque Robo (EXP-046, palier 2) : les nôtres, ceux
    /// de l'adversaire (ses pièces, `Venue::foe_loadout`, comme sa simulation ; son pod avec
    /// le modèle du joueur 2), et ce qu'ils partagent (cibles de visée, ombres).
    bombs: [BombLook; 2],
    pods: [PodLook; 2],
    marks: ThrowMarks,
    /// Les modèles des effets du Robo (EXP-046).
    effect_looks: EffectLooks,
    /// Les trois objets de la scène de la Fusion pure (EXP-051).
    scene_looks: SceneLooks,
    /// Le canon, les dés et les effets du lancement (EXP-053).
    launch_looks: LaunchLooks,
    renderer: Renderer,
    /// Le moteur 2D de l'écran du haut (fond de l'arène derrière la 3D, HUD, EXP-040) ;
    /// `None` : la 3D seule (fond introuvable).
    top: Option<TopScreen>,
    /// Les PV de départ des deux Robos (`rec + 4`), notés au premier dessin.
    start_hp: Option<[i32; 2]>,
    /// Le moteur 2D de l'écran du bas (HUD, EXP-040) ; `None` : introuvable.
    bottom: Option<BottomScreen>,
    /// La taille du seau d'usure de notre corps (`body + 0x184`), quand `Training::react`
    /// ne la donne pas (films : notre Robo n'y est pas touchable).
    our_endurance: i16,
}

/// La mémoire du moteur 2D du haut, telle que le jeu la remplit en combat (EXP-040) : le fond
/// de l'arène (BG1) et les sprites du HUD (`battle/2d_up.lz`).
#[derive(Clone)]
struct TopScreen {
    bg_vram: Vec<u8>,
    obj_vram: Vec<u8>,
    /// Palettes des fonds (512 octets) puis des sprites (512 octets).
    palette: Vec<u8>,
    /// Les cellules du HUD du haut.
    cells: CellBank,
    /// L'OAM du haut, recollée à chaque tour (`hud2d::top_oam`).
    oam: Oam,
    /// « START Back » clignote (partie d'entraînement du garage, mode 2) ; `None` : pas affiché.
    start_back: Option<Blink>,
    /// Le compteur des coups portés (son drapeau `H + 0x98` d'un tour à l'autre).
    counter: Counter,
    /// Les grands textes animés (READY, le compte, LAUNCH!, KO), et le KO (cellules, tuiles).
    banners: Banners,
    ko: hadron_assets::KoSprites,
    /// La mémoire des sprites telle qu'au chargement (tuiles de READY comprises), pour la
    /// remettre à chaque nouveau combat (le KO écrit par-dessus).
    obj_vram_start: Vec<u8>,
    /// Le menu de pause (EXP-064) : ses cellules, son texte ; `None` : introuvable.
    pause_art: Option<hadron_assets::PauseArt>,
    /// Le fond BG3 du menu, gardé d'un tour à l'autre.
    bg3: pause_menu::Bg3,
    /// Le tableau était ouvert au tour d'avant (les copies de tuiles se font aux changements).
    menu_open: bool,
    /// Sa page était écrite au tour d'avant.
    menu_shown: bool,
    /// Les étiquettes P1/P2 réduites (13.5, réglage `label_size`) : ôtées de l'OAM et dessinées
    /// seules, pour la feuille du HUD « un seul écran » ; vide à 100 %.
    hud_labels: Vec<crate::hud_wide::LabelImage>,
    /// La couleur du fond de ces dessins seuls (BGR555), absente des palettes des sprites.
    label_key: u16,
    /// La luminosité de l'écran au dernier assemblage (`MASTER_BRIGHT`) : les étiquettes
    /// redessinées suivent les fondus.
    last_bright: std::cell::Cell<u16>,
}

/// Les registres du moteur du haut en combat, relevés (`probe2d.lua`, identiques dans les
/// trois arènes) `[CRA][CONFIRMÉ EXP-040]` : mode 1, BG0 = 3D, BG1 + sprites affichés, sprites
/// 1D par blocs de 32 octets ; BG0CNT, BG1CNT ; mélange alpha, seconde cible BG1.
const TOP_DISPCNT: u32 = 0x0001_1319;
const TOP_BG0CNT: u16 = 0x3882;
/// BG2CNT, le cadre REAR : priorité 1, devant la 3D ; 256 couleurs ; bit du calque dans DISPCNT.
const TOP_BG2CNT: u16 = 0x2581;
const REAR_LAYER: u32 = 1 << 10;
const TOP_BLDCNT: u16 = 0x0240;
const TOP_BLDALPHA: u16 = 0x011E;

/// Le moteur 2D du bas en combat (EXP-040) : la mémoire chargée une fois (`battle/2d_down.lz`),
/// puis, à chaque tour, l'OAM, la fenêtre de la jauge de vitesse et la secousse. Public pour
/// les tests, qui lui donnent l'état relevé du HUD du jeu (EXP-043).
#[derive(Clone)]
pub struct BottomScreen {
    memory: hadron_assets::LowerScreen,
    /// Palettes des fonds (512 octets, nulles : les fonds lisent les palettes étendues) puis
    /// des sprites (512 octets).
    palette: Vec<u8>,
    oam: Oam,
    /// La secousse (`None` : créée au premier dessin, PV vus = nos PV de départ).
    pub shake: Option<Shake>,
    /// L'horloge commune des lecteurs 0 (« DANGER ») et 1 (« Tap for Soulboost », silhouette
    /// de la fusion) du bas, partis ensemble (EXP-045) ; son départ : `[INCONNU]`, ici le
    /// chargement.
    pub clock: Blink,
    /// La pulsation des palettes à jauge de fusion pleine (`H + 0x320`).
    pub pulse: hud2d::Pulse,
    /// `BG0CNT` du bas, réécrit directement par le dessin quand la jauge de fusion est montrée.
    pub bg0cnt: u16,
    /// Notre Robo part en l'air : la jauge de la bombe compte les obus du lancer en l'air
    /// (`H + 0xC0`, lu une fois au départ du combat, `0x020E5B8C`).
    air_start: bool,
    /// La vitesse du bout de la jauge (`H + 0xE8`), calculée une fois au départ du combat
    /// (`HudInit`) : figée au premier dessin, quoi que la saleté et la Fusion fassent ensuite
    /// des réglages des jambes `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron_lv4, après la
    /// Fusion]`. `None` : pas encore dessiné.
    pub top_speed: Option<i32>,
    /// Les registres du dernier dessin.
    registers: Registers,
    /// Le dernier écran dessiné.
    image: Option<Vec<u8>>,
    /// L'icône « Touch to Start!! » des démos et son lecteur d'animation
    /// ([`BottomScreen::show_to_start`]) ; `None` : pas d'icône.
    to_start: Option<(hadron_assets::ToStartArt, crate::cell_anim::CellAnimation)>,
    /// Les images du prochain tour (`FramesSinceLastTick`), dont avance l'icône : 2 dans le
    /// client ; les juges y mettent celles des carnets du jeu (tours lents).
    pub tour_frames: i32,
    /// Le panneau des touches du mode de jeu 6 (le rêve), montré à la place du tableau des
    /// pièces (`HudInit` → `DownloadPanelInit`, EXP-073).
    panel: Option<crate::key_panel::KeyPanelScreen>,
    /// Le panneau du mode de match 5 (un combat de survie), montré à la place du tableau des
    /// pièces (`HudInit` → `HudSurvivePanelCreate`, EXP-073).
    survive: Option<crate::survive_panel::SurvivePanelScreen>,
    /// Les chiffres du tableau des pièces au dernier dessin, pour le HUD « un seul écran »
    /// (13.5), ou ce qui le remplace (la série de la survie, les touches du rêve).
    hud: Option<crate::hud_wide::HudValues>,
}

/// Les registres du moteur du bas en combat, relevés (`probe2d.lua`, identiques dans les 15
/// relevés, hors WIN0H) `[CRA][CONFIRMÉ EXP-040]` : mode 0, quatre fonds texte de 256 couleurs
/// à palettes étendues (cartes aux blocs 8, 11, 12, 13), sprites 1D par 128 octets, deux
/// fenêtres ; mélange alpha 8/8 des panneaux (BG1) sur le reste.
const BOTTOM_DISPCNT: u32 = 0x4021_7F10;
const BOTTOM_BGCNT: [u16; 4] = [0x0888, 0x0B89, 0x0C8A, 0x0D8B];
const BOTTOM_WIN0V: u16 = 0x1EBF;
const BOTTOM_WININ: u16 = 0x2F3F;
const BOTTOM_WINOUT: u16 = 0x003B;
const BOTTOM_BLDCNT: u16 = 0x1D42;
const BOTTOM_BLDALPHA: u16 = 0x0808;

impl BottomScreen {
    /// La mémoire du bas chargée ; `air_start` : notre Robo part en l'air.
    pub fn load(rom: &Rom, air_start: bool) -> anyhow::Result<Self> {
        let memory = hadron_assets::load_lower_screen(rom)?;
        let mut palette = vec![0u8; 0x400];
        for (i, c) in memory.sprites.palette.iter().take(256).enumerate() {
            palette[0x200 + 2 * i..0x200 + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        Ok(Self {
            memory,
            palette,
            oam: Oam::default(),
            shake: None,
            clock: Blink::default(),
            pulse: hud2d::Pulse::default(),
            bg0cnt: BOTTOM_BGCNT[0],
            air_start,
            top_speed: None,
            registers: Registers::default(),
            image: None,
            to_start: None,
            tour_frames: 2,
            panel: None,
            survive: None,
            hud: None,
        })
    }

    /// Pose l'icône « Touch to Start!! » (`ToStartIconCreate`, puis `ToStartIconSetShown(1)`) :
    /// ses tuiles en `0x4000` de la mémoire des sprites, ses couleurs dans la palette 11, son
    /// lecteur sur la page 0 de sa séquence, allumé `[CRA][code lu ; CONFIRMÉ EXP-068]`.
    pub fn show_to_start(&mut self, art: hadron_assets::ToStartArt) {
        let tiles = &mut self.memory.sprites.tiles;
        let end = hadron_assets::TO_START_TILES_AT + art.tiles.len();
        if tiles.len() < end {
            tiles.resize(end, 0);
        }
        tiles[hadron_assets::TO_START_TILES_AT..end].copy_from_slice(&art.tiles);
        let at = 0x200 + 32 * hadron_assets::TO_START_PALETTE;
        for (k, c) in art.palette.iter().enumerate() {
            self.palette[at + 2 * k..at + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        let mut player = crate::cell_anim::CellAnimation::new(&art.sequence);
        player.start(0x1000);
        // Le premier dessin compte toutes les images écoulées depuis `HudInit` (la fin du
        // chargement du combat) : 17 de plus qu'un tour `[CRA][mesuré EXP-068]` (le
        // clignotement des deux démos, 45 images par page : toutes les bascules de la démo 1
        // justes, les tours lents comptés par le juge).
        // décision : la durée du chargement, mesurée et non calculée (minutage de la console).
        player.step(17 << 12);
        self.to_start = Some((art, player));
    }

    /// L'image du dernier dessin (RGBA de 256 × 192).
    pub fn image(&self) -> Option<&[u8]> {
        self.image.as_deref()
    }

    /// L'OAM collée au dernier dessin.
    pub fn oam(&self) -> &Oam {
        &self.oam
    }

    /// Les palettes du bas après le dernier dessin : fonds (512 octets), puis sprites.
    pub fn palette(&self) -> &[u8] {
        &self.palette
    }

    /// Un tour : secousse, OAM, puis l'écran (RGBA 256 × 192).
    pub fn draw(&mut self, lower: &Lower, master_bright: u16) {
        // Le mode 6 : le panneau des touches, fixe ; seule la luminosité change (EXP-073).
        // Ce que le HUD au large suit de cette lumière (le rêve et les démos, 13.6).
        let light = 1.0 - f32::from((master_bright & 0x1F).min(16)) / 16.0;
        self.hud = None;
        if let Some(panel) = &self.panel {
            self.image = Some(panel.draw(master_bright));
            self.hud = Some(crate::hud_wide::HudValues {
                keys: panel.actions().to_vec(),
                light,
                ..crate::hud_wide::HudValues::labels_only(Vec::new())
            });
            return;
        }
        // Le mode 5 : le panneau de la survie ; sa jauge suit celle du combat (`HudDraw` : le
        // taux `jauge << 8 / maximum`).
        if let Some(panel) = &mut self.survive {
            let f = &lower.fusion;
            let rate = if f.max > 0 { (f.gauge << 8) / f.max } else { 0 };
            self.image = Some(panel.draw(rate, self.tour_frames, master_bright));
            // Au large (13.6) : le HUD des autres combats, avec la série de la survie.
            self.hud = Some(crate::hud_wide::HudValues {
                survive: Some(panel.score()),
                ..crate::hud_wide::HudValues::of(lower)
            });
            return;
        }
        self.hud = Some(crate::hud_wide::HudValues::of(lower));
        let shake = self.shake.get_or_insert(Shake::new(lower.max_hp));
        let scroll = shake.tick(lower.hp);
        // L'icône des démos : son animation avance des images du tour (`CellSpriteAnimAdvance`),
        // puis la cellule de la page est collée en tête de l'OAM du bas (`ToStartIconDraw`,
        // appelée par `HudDraw` avant `HudDrawLower`).
        // décision : deux images par tour (`FramesSinceLastTick`) ; un tour lent de la console
        // n'est pas imité.
        let to_start = self.to_start.as_mut().and_then(|(art, player)| {
            player.step(self.tour_frames << 12);
            let p = player.placement;
            if let Some(hud) = &mut self.hud {
                hud.to_start = p.cell == 0;
                hud.light = light;
            }
            let cell = art.cells.cells.get(usize::from(p.cell))?;
            Some((cell, 128 + i32::from(p.x), 96 + i32::from(p.y)))
        });
        hud2d::bottom_oam(
            &mut self.oam,
            &self.memory.sprites.cells,
            lower,
            self.clock,
            scroll,
            to_start,
        );
        // La Fusion pure : la pulsation (jauge montrée et vivante), copiée au VBlank comme
        // l'OAM ; la silhouette, écrite dans le registre (page du lecteur 1 avant son pas).
        let fusion = &lower.fusion;
        // (`&&` s'arrête au premier faux : la pulsation n'avance que si la jauge est vivante.)
        if fusion.shown
            && fusion.active
            && let Some(color) = self.pulse.step(fusion.full())
        {
            for index in hud2d::PULSE_COLORS {
                let at = 0x200 + 2 * index;
                self.palette[at..at + 2].copy_from_slice(&color.to_le_bytes());
            }
        }
        if let Some(bg0cnt) = hud2d::silhouette_bg0cnt(fusion, self.clock) {
            self.bg0cnt = bg0cnt;
        }
        self.clock.tick();
        // Les fenêtres : WIN0 = la jauge de vitesse (bornes fixes sauf la droite) ; WIN1 suit
        // la secousse (`0x0203BF6C`).
        let (ox, oy) = (-i32::from(scroll.0), -i32::from(scroll.1));
        let byte = |v: i32| (v as u16) & 0xFF;
        let right = hud2d::speed_window_right(lower.speed, lower.top_speed);
        let registers = Registers {
            dispcnt: BOTTOM_DISPCNT,
            bgcnt: [
                self.bg0cnt,
                BOTTOM_BGCNT[1],
                BOTTOM_BGCNT[2],
                BOTTOM_BGCNT[3],
            ],
            hofs: [scroll.0 as u16; 4],
            vofs: [scroll.1 as u16; 4],
            win_h: [(13 << 8) | byte(right), byte(8 + ox)],
            win_v: [BOTTOM_WIN0V, (byte(0x34 + oy) << 8) | byte(0x70 + oy)],
            winin: BOTTOM_WININ,
            winout: BOTTOM_WINOUT,
            bldcnt: BOTTOM_BLDCNT,
            bldalpha: BOTTOM_BLDALPHA,
            master_bright,
            ..Registers::default()
        };
        self.registers = registers;
        self.image = Some(self.render(registers));
    }

    /// Le dernier dessin refait avec un autre `BG0CNT` (le registre que le dessin suivant
    /// écrit directement, au milieu du balayage de l'écran : EXP-045). Pour les tests.
    pub fn image_with_bg0cnt(&self, bg0cnt: u16) -> Vec<u8> {
        let mut registers = self.registers;
        registers.bgcnt[0] = bg0cnt;
        self.render(registers)
    }

    fn render(&self, registers: Registers) -> Vec<u8> {
        let oam = self.oam.to_bytes();
        Engine {
            unit: Unit::B,
            enabled: true,
            registers,
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.memory.bg_vram,
                obj_vram: &self.memory.sprites.tiles,
                bg_ext_palettes: &self.memory.bg_ext_palettes,
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }
}

impl TopScreen {
    fn load(rom: &Rom, stage: &str, start_back: bool) -> anyhow::Result<Self> {
        let bg = hadron_assets::load_stage_background(rom, stage)?;
        let sprites = hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP)?;
        let ko = hadron_assets::load_ko_sprites(rom)?;
        let banners = Banners::new(&sprites.animations, &ko.animations);
        let mut bg_vram = vec![0u8; 0x10000];
        bg_vram[BACKGROUND_TILES_AT..BACKGROUND_TILES_AT + bg.tiles.len()]
            .copy_from_slice(&bg.tiles);
        bg_vram[BACKGROUND_MAP_AT..BACKGROUND_MAP_AT + bg.map.len()].copy_from_slice(&bg.map);
        let mut palette = vec![0u8; 0x400];
        // Les couleurs des fonds, puis celles des sprites (palettes 0 à 15 de `plt.NCLR` ; les
        // 14 et 15 du jeu viennent d'ailleurs `[INCONNU]`, le HUD du combat ne s'en sert pas).
        let colors = bg.palette.iter().chain(sprites.palette.iter().take(256));
        for (i, c) in colors.enumerate() {
            palette[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        // Les tuiles des sprites à l'octet 0 de leur mémoire (une banque de 16 Kio, rien
        // au-delà : `TOP_OBJ_VRAM_SIZE`, EXP-042).
        let mut obj_vram = vec![0u8; hadron_assets::TOP_OBJ_VRAM_SIZE];
        let n = sprites.tiles.len().min(obj_vram.len());
        obj_vram[..n].copy_from_slice(&sprites.tiles[..n]);
        // Le menu de pause, rangé dès la création du HUD (EXP-064) : ses tuiles et ses cartes
        // dans la mémoire des fonds, ses couleurs dans les 128 dernières des fonds, celles du
        // texte dans la palette des sprites n° 14.
        let pause_art = hadron_assets::load_pause_art(rom).ok();
        if let Some(art) = &pause_art {
            bg_vram[..art.bg_tiles.len()].copy_from_slice(&art.bg_tiles);
            for (map, &at) in art.maps.iter().zip(&hadron_assets::PAUSE_MAPS_AT) {
                bg_vram[at..at + map.len()].copy_from_slice(map);
            }
            let at = hadron_assets::REAR_FRAME_AT;
            bg_vram[at..at + art.rear_frame.len()].copy_from_slice(&art.rear_frame);
            for (i, c) in art.bg_colors.iter().enumerate().skip(128) {
                palette[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
            for (i, c) in art.text_colors.iter().enumerate() {
                let at = 0x200 + 2 * (14 * 16 + i);
                palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        Ok(Self {
            bg_vram,
            palette,
            cells: sprites.cells,
            oam: Oam::default(),
            start_back: start_back.then(Blink::default),
            counter: Counter {
                training: start_back,
                ..Counter::default()
            },
            banners,
            ko,
            obj_vram_start: obj_vram.clone(),
            obj_vram,
            pause_art,
            bg3: pause_menu::Bg3::default(),
            menu_open: false,
            menu_shown: false,
            hud_labels: Vec::new(),
            label_key: (1..0x8000)
                .find(|c| sprites.palette.iter().all(|p| p & 0x7FFF != *c))
                .unwrap_or(0x7C1F),
            last_bright: std::cell::Cell::new(0),
        })
    }

    /// Le menu de pause d'une mission (mise en page 2 du HUD) : le texte de l'objectif, pour la
    /// page *View Objective?*, et le tableau à trois lignes au bloc 3 (`HudLoadScreenCells`).
    fn set_mission_pause(&mut self, objective: &str) {
        if let Some(art) = &mut self.pause_art {
            art.objective = objective.to_owned();
        }
        self.set_pause_layout(2);
    }

    /// Le tableau du menu de pause de la mise en page `layout` du HUD, au bloc 3
    /// (`HudLoadScreenCells` : deux lignes pour les mises en page 0, 1, 4 et 5 ; trois pour la
    /// 2 ; quatre, avec le titre « PAUSE », pour la 3, celle du combat libre de la borne
    /// `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de free_fight]`).
    fn set_pause_layout(&mut self, layout: u8) {
        if let Some(art) = &self.pause_art {
            let at = hadron_assets::PAUSE_MAPS_AT[0];
            let map = &art.maps[match layout {
                2 => 1,
                3 => 2,
                _ => 0,
            }];
            self.bg_vram[at..at + map.len()].copy_from_slice(map);
        }
    }

    /// Le menu de pause du tour (`menu`, `time` : le compteur de boucle du tour) : les copies
    /// de tuiles quand il s'ouvre ou se ferme, le texte et ses sprites (OAM 0 à 39), le fond
    /// BG3 ; rend les cellules à coller après le HUD.
    fn pause_step(&mut self, menu: &PauseMenu, time: u32) -> Vec<(usize, i32, i32)> {
        let Some(art) = &self.pause_art else {
            return Vec::new();
        };
        let at = hadron_assets::PAUSE_TILES_AT;
        if menu.open && !self.menu_open {
            // L'ouverture copie les tuiles du menu par-dessus celles du HUD.
            let end = (at + art.tiles.len()).min(self.obj_vram.len());
            self.obj_vram[at..end].copy_from_slice(&art.tiles[..end - at]);
        } else if !menu.open && self.menu_open {
            // La fermeture remet celles du HUD avant 0x1980 et à partir de 0x1D80, pas entre
            // les deux (`0x020FE5A8` ; EXP-064 ; le début ne se voit qu'après la page de
            // l'objectif, dont le texte déborde sur les tuiles du HUD : EXP-073).
            let from = hadron_assets::PAUSE_RESTORE_AT;
            let end = self.obj_vram_start.len().min(self.obj_vram.len());
            self.obj_vram[from..end].copy_from_slice(&self.obj_vram_start[from..end]);
            self.obj_vram[..at].copy_from_slice(&self.obj_vram_start[..at]);
        }
        self.menu_open = menu.open;
        self.bg3.after(menu);
        let shown = pause_menu::shown(menu);
        // Une page à liste qui vient d'être écrite (`HudPauseMenuBuild`) recopie les tuiles du
        // menu : le texte de l'objectif (tuiles `0xDC` et suivantes) les avait recouvertes
        // `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de mis_pause]`.
        if shown && !self.menu_shown && menu.layout != hadron_sim::pause::LAYOUT_OBJECTIVE {
            let end = (at + art.tiles.len()).min(self.obj_vram.len());
            self.obj_vram[at..end].copy_from_slice(&art.tiles[..end - at]);
        }
        self.menu_shown = shown;
        let text = if shown {
            pause_menu::write_text(art, menu, &mut self.obj_vram)
        } else {
            Vec::new()
        };
        for (i, entry) in self.oam.entries[..hud2d::TOP_FIRST].iter_mut().enumerate() {
            match text.get(i) {
                Some(attributes) => entry[..3].copy_from_slice(attributes),
                None => entry[0] = hud2d::HIDDEN,
            }
        }
        if shown {
            pause_menu::cells(art, menu, time)
        } else {
            Vec::new()
        }
    }

    /// Recolle l'OAM du tour avec les étiquettes `labels`, l'objet combo de l'adversaire
    /// `foe_combo`, le grand texte lancé ce tour `cue` (`HudStartAnim`, avant le dessin) et
    /// « YOU> » ; puis avance les lecteurs des textes et l'horloge du clignotement (fin de
    /// `HudDraw`).
    fn place_sprites(
        &mut self,
        labels: &[Option<Label>; 2],
        foe_combo: Option<&Combo>,
        cue: Option<Cue>,
        you: Option<(i32, i32)>,
        clock: Option<(i32, i32)>,
        pause: (&PauseMenu, u32, bool),
    ) {
        let (menu, time, paused) = pause;
        let pause_cells = self.pause_step(menu, time);
        if let Some(cue) = cue {
            self.banners.start(cue);
            // Le KO met en file la copie de ses tuiles sur celles de READY (faite au VBlank,
            // avant qu'il ne se montre : sa première page reste 45 tours hors de l'écran).
            if cue == Cue::Ko {
                hadron_assets::copy_ko_tiles(&mut self.obj_vram, &self.ko);
            }
        }
        // Les données du compteur, prises à chaque tour (`0x020E5A54`–`0x020E5AF4`) ; le
        // drapeau du combo retombe au dessin quand la traînée est nulle (`0x020FFB5C`).
        if let Some(combo) = foe_combo {
            self.counter.hits = combo.counts;
            if combo.shown != 0 {
                self.counter.latched = true;
            }
        }
        self.counter.damage = labels[1].map_or(0, |l| l.trail);
        if self.counter.damage == 0 {
            self.counter.latched = false;
        }
        // Les étiquettes réduites (13.5) : ôtées de l'OAM, dessinées seules pour le HUD.
        // Le HUD masqué (13.5) : rien de l'interface permanente ; les annonces et la pause
        // restent. (Un compteur sans dégâts ne dessine rien.)
        let hidden = hud_hidden();
        let apart = !hidden && label_size() != 100;
        let corner = WIDE_CORNER.get();
        let hud = hud2d::TopHud {
            start_back: self.start_back.filter(|_| !hidden && !corner),
            banners: Some((&self.banners, &self.ko.cells)),
            labels: if apart || hidden { [None; 2] } else { *labels },
            counter: hud2d::Counter {
                damage: if hidden { 0 } else { self.counter.damage },
                drop: COUNTER_DROP.get(),
                ..self.counter
            },
            clock: clock.filter(|_| !hidden && !corner),
            you: you.filter(|_| !hidden),
            pause: self.pause_art.as_ref().map(|art| {
                (
                    &art.cells,
                    pause_cells.as_slice(),
                    pause_menu::CELL_TILE_OFFSET,
                )
            }),
        };
        hud2d::top_oam(&mut self.oam, &self.cells, &hud);
        self.hud_labels = if apart {
            self.label_images(labels)
        } else {
            Vec::new()
        };
        use crate::hud_wide::{LabelImage, Place};
        if let Some(blink) = self.start_back.filter(|_| !hidden && corner) {
            let image = self.lone_image(|oam| hud2d::draw_start_back(oam, &self.cells, blink));
            let place = Place::StartBack;
            self.hud_labels
                .extend(image.map(|image| LabelImage { place, ..image }));
        }
        if let Some((time, y)) = clock.filter(|_| !hidden && corner) {
            let image = self.lone_image(|oam| hud2d::draw_clock(oam, &self.cells, time, y));
            let place = Place::Clock;
            self.hud_labels
                .extend(image.map(|image| LabelImage { place, ..image }));
        }
        // Les grands textes et « START Back » ne bougent pas pendant la pause (`HudDraw` : pas
        // d'avance des animations du haut en phases 0x12 et 0x13).
        if !paused {
            self.banners.tick();
            if let Some(blink) = &mut self.start_back {
                blink.tick();
            }
        }
    }

    /// Chaque étiquette dessinée seule ([`Self::lone_image`]).
    fn label_images(&self, labels: &[Option<Label>; 2]) -> Vec<crate::hud_wide::LabelImage> {
        let images = labels.iter().enumerate().filter_map(|(who, label)| {
            let label = label.as_ref()?;
            let image = self.lone_image(|oam| hud2d::draw_label(oam, &self.cells, who, label))?;
            Some(crate::hud_wide::LabelImage {
                anchor: (label.x, label.y),
                ..image
            })
        });
        images.collect()
    }

    /// Ce que `draw` colle, dessiné seul par le moteur du haut (ses sprites seuls, sur un fond de
    /// la couleur [`Self::label_key`], sans luminosité), recadré : ce que la feuille du HUD
    /// repose, réduit, à sa place ; `None` : rien de dessiné.
    fn lone_image(&self, draw: impl FnOnce(&mut Oam)) -> Option<crate::hud_wide::LabelImage> {
        let mut palette = self.palette.clone();
        palette[..2].copy_from_slice(&self.label_key.to_le_bytes());
        let registers = Registers {
            // Les sprites seuls (la même mise en page de leurs tuiles).
            dispcnt: (TOP_DISPCNT & !0x1F00) | (1 << 12),
            ..Registers::default()
        };
        let mut oam = Oam::default();
        oam.begin(0, 128);
        draw(&mut oam);
        oam.finish();
        let oam = oam.to_bytes();
        let image = Engine {
            unit: Unit::A,
            enabled: true,
            registers,
            memory: Memory {
                palette: &palette,
                oam: &oam,
                bg_vram: &self.bg_vram,
                obj_vram: &self.obj_vram,
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8();
        // La couleur du fond, lue au pixel (0, 0) : une étiquette commence à y = 40 au plus
        // haut (`label_place` : y ≥ 32, puis + 8) ; « START Back » est à droite.
        let key = [image[0], image[1], image[2]];
        let lit = |x: usize, y: usize| image[4 * (y * 256 + x)..][..3] != key;
        let rows: Vec<usize> = (0..192).filter(|&y| (0..256).any(|x| lit(x, y))).collect();
        let cols: Vec<usize> = (0..256).filter(|&x| (0..192).any(|y| lit(x, y))).collect();
        let (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) =
            (rows.first(), rows.last(), cols.first(), cols.last())
        else {
            return None;
        };
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        let px = (y0..=y1)
            .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
            .map(|(x, y)| {
                lit(x, y).then(|| {
                    let p = &image[4 * (y * 256 + x)..];
                    [p[0], p[1], p[2]]
                })
            })
            .collect();
        Some(crate::hud_wide::LabelImage {
            anchor: (0, 0),
            left: x0 as i32,
            top: y0 as i32,
            w,
            h,
            px,
            bright: 0,
            place: crate::hud_wide::Place::Robo,
        })
    }

    /// L'écran du haut : la 3D `image` sur le fond défilé selon l'angle de la caméra.
    fn compose(
        &self,
        image: &Image,
        camera_angle: u16,
        master_bright: u16,
        hide_bg1: bool,
        rear: bool,
    ) -> Vec<u8> {
        let oam = self.oam.to_bytes();
        self.last_bright.set(master_bright);
        let registers = self.compose_registers(camera_angle, master_bright, hide_bg1, rear);
        self.engine(image, &oam, registers).draw().to_rgba8()
    }

    /// Comme [`Self::compose`], avec la recette haute définition de l'écran (sa photo comprise :
    /// [`crate::hd::recipe`]) ; `scene` : la 3D de `image`, de quoi la redessiner.
    fn compose_recipe(
        &self,
        image: &Image,
        (camera_angle, master_bright, hide_bg1, rear): (u16, u16, bool, bool),
        scene: std::sync::Arc<crate::hd::Hd3d>,
    ) -> crate::hd::HdRecipe {
        let oam = self.oam.to_bytes();
        self.last_bright.set(master_bright);
        let registers = self.compose_registers(camera_angle, master_bright, hide_bg1, rear);
        let mut recipe = crate::hd::recipe(self.engine(image, &oam, registers), scene);
        if crate::hd::wide() {
            recipe.back_wide = Some(panorama(self.engine(image, &oam, registers)));
        }
        recipe
    }

    /// Les registres d'un dessin de l'écran du haut (le calque de la vue arrière en plus).
    fn compose_registers(
        &self,
        camera_angle: u16,
        master_bright: u16,
        hide_bg1: bool,
        rear: bool,
    ) -> Registers {
        let mut registers = self.registers(camera_angle, master_bright, hide_bg1);
        if rear {
            registers.dispcnt |= REAR_LAYER;
        }
        registers
    }

    /// Le moteur 2D du haut, prêt à poser la 3D `image`.
    fn engine<'a>(&'a self, image: &'a Image, oam: &'a [u8], registers: Registers) -> Engine<'a> {
        Engine {
            unit: Unit::A,
            enabled: true,
            registers,
            memory: Memory {
                palette: &self.palette,
                oam,
                bg_vram: &self.bg_vram,
                obj_vram: &self.obj_vram,
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            },
            layer3d: Some(image),
        }
    }

    /// Les registres du moteur du haut pour ce dessin.
    fn registers(&self, camera_angle: u16, master_bright: u16, hide_bg1: bool) -> Registers {
        // Le fond de l'arène (BG1) caché sur le théâtre de la Fusion pure (EXP-051).
        let dispcnt = if hide_bg1 {
            TOP_DISPCNT & !(1 << 9)
        } else {
            TOP_DISPCNT
        };
        let mut registers = Registers {
            dispcnt,
            bldcnt: TOP_BLDCNT,
            bldalpha: TOP_BLDALPHA,
            ..Registers::default()
        };
        registers.bgcnt[0] = TOP_BG0CNT;
        registers.bgcnt[1] = BACKGROUND_CONTROL;
        registers.bgcnt[2] = TOP_BG2CNT;
        // Le tableau du menu de pause (EXP-064).
        registers.bgcnt[3] = self.bg3.bgcnt;
        registers.affine[1] = self.bg3.affine;
        if self.bg3.visible {
            registers.dispcnt |= 1 << 11;
        }
        registers.hofs[1] = background_scroll(camera_angle);
        registers.master_bright = master_bright;
        registers
    }
}

impl SoftwareScene {
    /// Charge tout ce que la scène du lieu `venue` dessine, notre Robo équipé de `loadout` :
    /// modèle de l'arène, corps et pièces des deux Robos, réacteurs, ombre ; leurs textures
    /// rangées dans notre mémoire vidéo.
    /// La partie d'entraînement du garage, même dans une autre arène : « START Back » et le
    /// compteur des coups (`Counter::training`). Pour les relevés pris **depuis le garage**, le
    /// nom de l'arène réécrit au vol (`arena_shots.lua`, `probe2d.lua`) : le jeu y reste en
    /// partie d'entraînement, alors qu'un vrai combat dans cette arène ne l'est pas
    /// ([`Venue::is_training`]).
    pub fn set_training(&mut self) {
        if let Some(top) = &mut self.top {
            top.start_back.get_or_insert_with(Blink::default);
            top.counter.training = true;
        }
    }

    /// L'inverse de [`SoftwareScene::set_training`] : un vrai combat dans l'arène de test (le
    /// combat libre de la borne dans *Basic Arena*), sans « START Back » ni compteur
    /// d'entraînement `[CRA][CONFIRMÉ EXP-073 : captures de free_custom]`.
    pub fn set_real_fight(&mut self) {
        if let Some(top) = &mut self.top {
            top.start_back = None;
            top.counter.training = false;
        }
    }

    pub fn load(rom: &Rom, venue: &Venue, loadout: &Loadout) -> anyhow::Result<Self> {
        let mut vram = VideoMemory::new();
        let arena = Drawable::load(rom, &venue.model, &mut vram)?;
        let arena_textures = plain_file(rom, &venue.model.replace("stg.nsbmd", "stg.nsbta"))
            .ok()
            .and_then(|bytes| read_tex_srt_animations(&bytes).ok()?.into_iter().next());
        let arena_materials = plain_file(rom, &venue.model.replace("stg.nsbmd", "stg.nsbma"))
            .ok()
            .and_then(|bytes| read_mat_color_animations(&bytes).ok()?.into_iter().next());
        let debris = venue
            .debris
            .as_deref()
            .map(|archive| DebrisLook::load(rom, archive, &mut vram))
            .transpose()?;
        // Nos pièces, nommées par les fiches de l'équipement (`Loadout::part_models`).
        let parts = loadout.part_models(rom)?;
        let ours_path = |kind: PartKind| {
            parts
                .iter()
                .find(|(k, _)| *k == kind)
                .map_or("", |(_, p)| p.as_str())
        };
        let ours = RoboModels::load(
            rom,
            &loadout.body,
            [PartKind::Gun, PartKind::Bomb, PartKind::Pod, PartKind::Legs].map(ours_path),
            &format!("perform/leg/{}.bin", loadout.legs),
            &mut vram,
        )?;
        // L'adversaire `SP_05` du garage porte les pièces factices ; ailleurs, celles du lieu.
        let foe_parts = if venue.foe_has_target_parts() {
            GARAGE_FOE_MODELS.paths()
        } else {
            [PartKind::Gun, PartKind::Bomb, PartKind::Pod, PartKind::Legs].map(|kind| {
                venue
                    .foe_parts
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .map_or("", |(_, p)| p.as_str())
            })
        };
        let foe = RoboModels::load(rom, &venue.foe_body, foe_parts, &venue.foe_legs, &mut vram)?;
        let shadow = Drawable::load(rom, SHADOW_MODEL, &mut vram)?;
        let guns = [
            GunLook::load(rom, &loadout.gun, &mut vram)?,
            GunLook::load(rom, venue.foe_gun(), &mut vram)?,
        ];
        let our_bomb = BombLook::load(rom, &loadout.bomb, &mut vram)?;
        let our_pod = PodLook::load(rom, &loadout.pod, 0, &mut vram)?;
        let marks = ThrowMarks::load(rom, &mut vram)?;
        let effect_looks = EffectLooks::load(rom, &mut vram)?;
        let launch_looks = LaunchLooks::load(rom, &mut vram)?;
        let scene_looks = SceneLooks::load(rom, &mut vram)?;
        // La bombe et le pod de l'adversaire, rangés après tout le reste : ce qui était déjà en
        // mémoire vidéo ne bouge pas.
        let foe_loadout = venue.foe_loadout();
        let bombs = [our_bomb, BombLook::load(rom, &foe_loadout.bomb, &mut vram)?];
        let pods = [our_pod, PodLook::load(rom, &foe_loadout.pod, 1, &mut vram)?];

        let stage_lamps = hadron_assets::load_stage_lamps(rom, &venue.name)?;
        let lamps = std::array::from_fn(|i| {
            let l = stage_lamps[i];
            let word = aimed_light_vector(i as u8, Vec3::from_raw(l.direction));
            Lamp::new(
                word,
                &Matrix44::IDENTITY,
                l.color.map(|c| c.clamp(0, 31) as u8),
            )
        });
        let lens = Lens {
            sin: COMBAT_LENS.fov_sin,
            cos: COMBAT_LENS.fov_cos,
            aspect: COMBAT_LENS.aspect,
            near: COMBAT_LENS.near,
            far: COMBAT_LENS.far,
        };
        let arena_alpha = arena
            .model
            .materials
            .iter()
            .map(|m| u32::from(m.alpha()))
            .collect();
        // Le décor qui s'efface : les objets des collisions et les matériaux de l'arène, par
        // leur nom (`msh_X` ↔ `mat_X`) `[CRA][vérifiée : muret de `stage018`]`.
        let world = hadron_assets::load_collision_world(rom, &venue.collision)?;
        let fade_by_object = world
            .objects
            .iter()
            .map(|o| {
                let name = format!("mat_{}", o.name.strip_prefix("msh_")?);
                arena.model.materials.iter().position(|m| m.name == name)
            })
            .collect();
        let sheet = plain_file(rom, &format!("perform/stage/{}.bin", venue.name))?;
        let fades_scenery = sheet
            .get(0x180..0x184)
            .is_some_and(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) == 1);
        let mut scene = Self {
            arena,
            arena_textures,
            arena_materials,
            debris,
            robos: [ours, foe],
            shadow,
            vram,
            lamps,
            projection: perspective_w(&lens, Fx32::ONE),
            arena_alpha,
            fade: None,
            fade_by_object,
            fades_scenery,
            guns,
            bombs,
            pods,
            marks,
            effect_looks,
            launch_looks,
            scene_looks,
            renderer: Renderer::new(),
            // Un fond introuvable n'empêche pas la 3D : on le dit, et la 3D reste seule.
            // « START Back » : seulement dans la partie d'entraînement du garage (mode 2).
            top: TopScreen::load(rom, &venue.name, venue.is_training())
                .inspect_err(|error| {
                    eprintln!("fond 2D de {} indisponible ({error:#})", venue.name)
                })
                .ok(),
            start_hp: None,
            bottom: BottomScreen::load(rom, venue.start_airborne)
                .inspect_err(|error| eprintln!("écran du bas indisponible ({error:#})"))
                .ok(),
            our_endurance: hadron_assets::load_react_params(rom, &body_sheet(&loadout.body), 0)?
                .endurance,
        };
        // (Chargés dès que la haute définition l'est : l'option se bascule en plein combat.)
        if crate::hd::wanted() {
            scene.load_detail(rom, venue, loadout);
        }
        Ok(scene)
    }

    /// Charge les modèles du Garage des deux Robos (13.7, amélioration PC), montrés quand le réglage
    /// `detailed_robos` le demande ([`crate::hd::detailed`]), rangés après tout le
    /// reste : ce qui était en mémoire vidéo ne bouge pas. Un Robo dont un modèle manque, ou pour
    /// lequel il n'y a plus de place, garde les siens.
    pub fn load_detail(&mut self, rom: &Rom, venue: &Venue, loadout: &Loadout) {
        for (robo, loadout) in self.robos.iter_mut().zip([loadout, &venue.foe_loadout()]) {
            let mut vram = self.vram.clone();
            match DetailedRobo::load(rom, loadout, &robo.body.model, &mut vram) {
                Ok(detail) => (robo.detail, self.vram) = (Some(detail), vram),
                Err(error) => eprintln!("{} : modèles du combat gardés ({error:#})", loadout.body),
            }
        }
    }

    /// Le format de l'image (13.5, l'écran large) : la projection du combat refaite avec ce
    /// format au lieu du 4/3 du jeu (le champ vertical ne change pas ; plus large, il montre plus
    /// sur les côtés).
    pub fn set_aspect(&mut self, aspect: Fx32) {
        let lens = Lens {
            sin: COMBAT_LENS.fov_sin,
            cos: COMBAT_LENS.fov_cos,
            aspect,
            near: COMBAT_LENS.near,
            far: COMBAT_LENS.far,
        };
        self.projection = perspective_w(&lens, Fx32::ONE);
    }

    /// Les polygones de l'image de `training` (à appeler une fois par pas, après le pas),
    /// rangés par la puce dans l'ordre d'envoi du jeu.
    pub fn draw_list(&mut self, training: &Training) -> DrawList {
        self.draw_list_with(training, None)
    }

    /// Un tour de la chronologie de la scène de la Fusion pure (`FusionScene`, `0x020E5384`,
    /// EXP-051) `[CRA][code lu]` : la caméra de la scène (mode 8) ; notre Robo sur le théâtre
    /// (`DrawRobo` seul : ni ombre ni réacteurs), à la place, à l'image et à l'angle du dernier
    /// dessin (`Stage::shown`), peint selon le tour ([`hadron_sim::paint::scene_paint`]) ; puis
    /// les objets de la scène (`DrawPropAt`) :
    /// - tours 0 à 30 : l'éclat `SB_SHINE` à la place du Robo, hauteur du bassin du dessin
    ///   ajoutée (`S + 0x318`), échelle 1,0 ;
    /// - tous les tours : le fond `SB_BG` en (0 ; 0 ; −16), échelle 2,0 ;
    /// - tours 32 à 45 : les anneaux `SB_RING` à la place de l'éclat, échelle 2,0.
    fn draw_theatre(
        &self,
        sender: &mut Sender,
        training: &Training,
        stage: &hadron_sim::soul::Stage,
    ) {
        let Some((place, frame)) = stage.shown else {
            return;
        };
        let turn = stage.shown_turn;
        let view = training.camera.scene();
        let camera = look_at(view.eye, UP, view.target);
        let mut ge = GeometryEngine::default();
        ge.set_mode(0);
        ge.load_4x4(&self.projection);
        ge.mult_4x3(&camera);
        let flush_p = ge.projection;
        let projection = Matrix44(self.projection);

        // Le Robo qui fusionne (`Stage::robo` : le nôtre, ou l'adversaire en Fusion
        // automatique, `hadron18`) : l'objet de la case 34 (`SB_M`…) à l'image du dessin,
        // orienté par `MTX_RotY33` à l'angle du théâtre, à sa place ; alpha 31 (`RoboAlphaFull`).
        let k = stage.robo.min(1);
        let foe = training.foe.as_ref().filter(|_| k == 1);
        let (poser, robo_animator, robo_mover, colors, fusion) = match foe {
            Some(f) => (
                Some(&*f.params.poser),
                f.animator,
                f.mover,
                f.after_draw,
                f.fusion.as_ref(),
            ),
            None => (
                training.poser.as_deref(),
                training.animator,
                training.mover,
                training.colors_after_draw(),
                training.fusion.as_ref(),
            ),
        };
        let mut pelvis = 0;
        if let Some(poser) = poser {
            let angle = stage.angle();
            let (s, c) = (angle.sin().raw(), angle.cos().raw());
            let mut animator = robo_animator;
            animator.state = hadron_sim::soul::STAGE_STATE as i32;
            // L'horloge s'arrête à la longueur de l'animation (`AnimAdvanceNoLoop`) : à cette
            // image-là, le jeu dessine la dernière (vérifié : EXP-051, relevés 4543 à 4555
            // identiques au jeu).
            let last = poser
                .clip(animator.state)
                .map_or(frame, |c| (i32::from(c.frame_count) - 1) << 12);
            let frame = frame.min(last);
            animator.clock = frame;
            animator.restarted = false;
            animator.rotation = [c, 0, -s, 0, 4096, 0, s, 0, c];
            let mut mover = robo_mover;
            mover.walker.position = place;
            mover.airdash = None;
            let paint = hadron_sim::paint::scene_paint(turn, colors, training.paint[k].lights);
            sender.who = if k == 0 { "nous" } else { "adversaire" };
            draw_robo(
                sender,
                &flush_p,
                &self.robos[k],
                &RoboPose {
                    poser,
                    animator: &animator,
                    mover: &mover,
                    table_slot: None,
                },
                None,
                None,
                &projection,
                &camera,
                false,
                None,
                &paint,
            );
            if let Some(clip) = poser.clip(animator.state) {
                pelvis = hadron_sim::pose::pelvis_height(&poser.rig, clip, frame, poser.body_scale);
            }
        }

        // Les objets de la scène, à leurs images (voir [`scene_prop_frames`]).
        sender.who = "scène";
        let scenes = fusion.map_or(0, |f| f.scenes);
        let looks = &self.scene_looks;
        let frames = |prop| scene_prop_frames(prop, looks.lengths(prop), turn, scenes);
        let [x, y, z] = place.raw();
        let at = Vec3::from_raw([x, y.wrapping_add(pelvis), z]);
        let wall = Vec3::from_raw([0, 0, -0x10000]);
        if turn <= SHINE_LAST_TURN {
            let f = frames(Prop::Shine);
            looks.draw(sender, &flush_p, &camera, Prop::Shine, (at, 0x1000), f);
        }
        let f = frames(Prop::Backdrop);
        looks.draw(sender, &flush_p, &camera, Prop::Backdrop, (wall, 0x2000), f);
        if RING_TURNS.contains(&turn) {
            let f = frames(Prop::Ring);
            looks.draw(sender, &flush_p, &camera, Prop::Ring, (at, 0x2000), f);
        }
    }

    /// L'arène (`DrawArena`) : le décor, base identité (échelle, rotation, translation de la
    /// fiche de l'arène : matrice identité mesurée, `[CRA][CONFIRMÉ EXP-038]`), matériaux sans
    /// lampe, numéro 2 (`021F0080` relevé ; le fichier dit 0), puis les débris de la dernière
    /// caisse cassée ; `ahead` : les horloges du décor un cran devant les nôtres (tour sans pas).
    fn send_arena(
        &self,
        sender: &mut Sender<'_>,
        training: &Training,
        flush_p: &Matrix44,
        camera: &[i32; 12],
        ahead: bool,
    ) {
        sender.who = "arène";
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let arena = &self.arena;
        let alphas = &self.arena_alpha;
        let textures = self.arena_textures.as_ref();
        let drawn = |clock: Option<hadron_sim::arena::AnimClock>| {
            clock.map(|mut c| {
                if ahead {
                    c.step();
                }
                c.frame
            })
        };
        let texture_frame = drawn(training.arena.textures);
        let materials = self.arena_materials.as_ref();
        let material_frame = drawn(training.arena.materials);
        // Le décor animé (`stg.nsbca`, `stg.nsbva`), à l'image où en sont les collisions
        // (`ArenaMotion`, une image par tour compté) : chaque os prend sa pose de l'animation,
        // chaque morceau sa visibilité `[CRA][vérifiée : `stage015`, juge `arena_frames`]` (même objet
        // d'animation pour le dessin et les collisions). Sans décor animé : le repos. Un tour
        // dessiné sans pas montre le cran suivant, comme les textures ; celui du fondu de sortie
        // (`drawn_ahead`) n'est pas rangé dans la pose, qui sert aussi aux collisions.
        let decor = training.arena.decor.as_ref();
        let decor_frame = decor.map_or(0, |d| d.drawn_frame(ahead || training.arena.drawn_ahead));
        let frame = i32::from(decor_frame) << 12;
        // Les caisses (`msh_wbox`) et les blocs (`msh_push`) : bousculade, PV, décalage (voir
        // [`ArenaPieces`]).
        let crates = ArenaPieces::new(
            &arena.model,
            training.terrain.as_deref().map(|t| &t.world),
            &training.arena.kicks,
            &training.arena.lifts,
        );
        play_program_shown(
            &mut ge,
            &arena.model,
            |b| {
                let joint = match decor {
                    Some(d) if usize::from(b) < d.clip.joints.len() => {
                        BoneMove::Animated(d.clip.joint(usize::from(b), frame))
                    }
                    _ => BoneMove::Rest,
                };
                crates.moved(&arena.model, b, joint)
            },
            |b, visible| {
                let visible = decor.map_or(visible, |d| {
                    visible && d.is_visible_at(decor_frame, usize::from(b))
                });
                visible && !crates.is_broken(b)
            },
            |call| {
                let material = &arena.model.materials[usize::from(call.material)];
                let attr = with_lights_and_id(material.polygon_attr, 0, 2);
                let alpha = alphas
                    .get(usize::from(call.material))
                    .copied()
                    .unwrap_or(31);
                // Le matériau animé (`stg.nsbma`, cherché par son nom), à l'horloge du décor :
                // `MatColorAnimCalc` réécrit les cinq pistes, l'opacité comprise, **après** le
                // fondu du décor (qui n'écrit que le matériau du fichier) ; une opacité de 0 :
                // le morceau n'est pas envoyé `[CRA][code lu ; EXP-047]`.
                let attr = with_alpha(attr, alpha);
                let (light, attr) = match materials.zip(material_frame).and_then(|(a, f)| {
                    Some(a.materials.iter().find(|t| t.name == material.name)?.at(f))
                }) {
                    Some(animated) => animated.apply(material.light, attr),
                    None => (material.light, attr),
                };
                if (attr >> 16) & 0x1F == 0 {
                    return;
                }
                let look = Look {
                    attr,
                    dif_amb: light.diffuse_ambient.0,
                    spe_emi: light.specular_emission.0,
                };
                // La texture animée du matériau (`stg.nsbta`, cherchée par son nom), à
                // l'horloge du décor (EXP-047).
                let srt = textures.zip(texture_frame).and_then(|(a, f)| {
                    Some(a.materials.iter().find(|t| t.name == material.name)?.at(f))
                });
                sender.send_animated(flush_p, arena, call, look, srt);
            },
        );

        // 1b. Les débris de la dernière caisse cassée, juste après le décor (`DrawArena`,
        //     EXP-047).
        // (Au tour d'affichage seul du KO, l'image suivante, comme les textures du décor ;
        // au-delà de la dernière, plus de débris `[CRA][CONFIRMÉ EXP-073]` : le rêve entier,
        // polygones relevés aux images 4241 et 4242.)
        let debris = training.arena.debris.and_then(|mut d| {
            if ahead {
                d.frame += 1;
            }
            (d.frame < training.arena.debris_length).then_some(d)
        });
        if let (Some(look), Some(debris)) = (&self.debris, &debris) {
            // `cam + 0x70` (tangage) et `cam + 0x72` (direction œil − cible), pas le lacet
            // du balancement `cam + 0x76` (relevé `debris_probe.lua`).
            let angles = (training.camera.pitch, training.camera.angle);
            look.draw(sender, flush_p, camera, angles, debris);
        }
    }

    /// Comme [`SoftwareScene::draw_list`], pendant le lancement `launch` (s'il y en a un).
    pub fn draw_list_with(&mut self, training: &Training, launch: Option<&Launch>) -> DrawList {
        let mut chip = Assembler::new(Viewport::full());
        chip.w_buffer = W_BUFFER;
        // Les modèles du Garage ajoutent ≈ 540 polygones : dans une arène chargée, la mémoire de la
        // puce ne les tiendrait pas tous.
        chip.unlimited = crate::hd::detailed();
        // Les lampes de la fiche, la lampe 2 dirigée à ce tour de l'œil vers notre Robo
        // (`SetLightToward`, EXP-038, H-053 ; la matrice des directions est l'identité,
        // `GlbFlushP`).
        let mut lamps = self.lamps;
        if let Some(v) = training.lamp_two {
            lamps[2] = Lamp::new(
                aimed_light_vector(2, v),
                &Matrix44::IDENTITY,
                lamps[2].color,
            );
        }
        let mut sender = Sender {
            chip,
            color: [0; 3],
            tex: [0; 2],
            lamps: &lamps,
            blocks: Vec::new(),
            who: "arène",
            texture_mask: u32::MAX,
        };

        // La scène de la Fusion pure (`FusionScene`, EXP-051) : sur le théâtre, ni arène ni
        // adversaire ; pendant son fondu d'entrée, l'arène seule (plus bas). C'est le tour
        // joué qui le dit (`Training::theatre`, `Training::scene_fading`) : le pas qui lance
        // la scène est encore un pas de combat, son dernier tour est encore le théâtre.
        if let Some(stage) = training.theatre {
            self.draw_theatre(&mut sender, training, &stage);
            let overflowed = sender.chip.overflowed();
            return DrawList {
                polygons: sender.chip.polygons().to_vec(),
                overflowed,
                auto_translucent_sort: false,
                stream: sender.chip.stream().to_vec(),
                view: None,
                blocks: sender.blocks,
            };
        }

        // La caméra du pas (`CameraToGlb`, `0x02024304`) ; `GlbFlushP` : projection chargée,
        // caméra multipliée dedans par la puce `[CRA][CONFIRMÉ EXP-038]`.
        let camera = look_at(pulled_eye(&training.camera), UP, training.camera.target);
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&self.projection);
        view.mult_4x3(&camera);
        let flush_p = view.projection;

        // 1. L'arène, base identité (échelle, rotation, translation de la fiche de l'arène :
        //    matrice identité mesurée, `[CRA][CONFIRMÉ EXP-038]`), matériaux sans lampe, numéro
        //    2 (`021F0080` relevé ; le fichier dit 0).
        step_alphas(&mut self.arena_alpha, &self.arena.model, self.fade);
        // Nos horloges du décor ont un cran de retard sur celles du jeu, qui dessine l'arène
        // avant de les avancer (`DrawArena`, puis `ArenaAnimStep` après le pas) ; un tour
        // d'affichage seul du ralenti du KO (`KoPhase`, compteur impair) dessine sans avancer :
        // avec l'horloge courante du jeu, notre cran suivant `[CRA][code lu ; CONFIRMÉ EXP-073]`
        // (le rêve, `stage040` : la lave, polygones relevés aux images 2958, 2959 et 3047).
        // De même la pause et la scène de la Fusion pure (`FusionScene` dessine l'arène sans
        // `ArenaAnimStep`) ; le fondu de sortie a déjà pris ce cran (`draw_without_step`).
        let ahead = (training.draw_only || training.scene_draw) && !training.arena.drawn_ahead;
        // Pendant la pause, l'arène vient après les Robos (`PhasePause` : `CombatDrawOnly`, puis
        // `DrawArena`) ; ailleurs, avant `[CRA][code lu ; CONFIRMÉ M6-c0 : relevé mis_pause, les
        // listes de la puce : le translucide du décor envoyé après les ombres]`.
        if !training.pause_draw {
            self.send_arena(&mut sender, training, &flush_p, &camera, ahead);
        }

        // Le fondu d'entrée de la scène de la Fusion pure : la caméra du combat et l'arène
        // seule (`FusionScene` : `UpdateCameras`, `DrawArena`) `[CRA][code lu]`.
        if training.scene_fading {
            let overflowed = sender.chip.overflowed();
            return DrawList {
                polygons: sender.chip.polygons().to_vec(),
                overflowed,
                auto_translucent_sort: false,
                stream: sender.chip.stream().to_vec(),
                view: None,
                blocks: sender.blocks,
            };
        }

        // 1c. Pendant le lancement (EXP-053) : ce que dessine `CubesRefresh` (le canon, les dés
        //     fermés, les effets), puis, Robo par Robo pendant les phases 3 et 4, l'ombre de son
        //     dé fermé (y compris au tour où il s'ouvre) ou son dé ouvert, avant le pas du
        //     combat qui dessine les Robos `[CRA][code lu]`.
        if let Some(launch) = launch {
            sender.who = "lancement";
            let launcher = &launch.kickoff.launcher;
            self.launch_looks
                .draw_cubes(&mut sender, &flush_p, &camera, launcher);
            let projection = Matrix44(self.projection);
            for (i, drawn) in launch.kickoff.die_draws.iter().enumerate() {
                let die = &launcher.dice[i];
                match *drawn {
                    DieDraw::Shadow { rotation } => self.launch_looks.draw_die_shadow(
                        &mut sender,
                        &projection,
                        &camera,
                        &self.shadow,
                        die,
                        rotation,
                        launch.body_size(i),
                    ),
                    DieDraw::Open { center, floor } => self.launch_looks.draw_open_die(
                        &mut sender,
                        &flush_p,
                        i,
                        die,
                        center,
                        floor,
                    ),
                    DieDraw::Nothing => {}
                }
            }
        }

        // 2. Les Robos : le nôtre (n° 0), puis l'adversaire (n° 1). Pendant le lancement, un
        //    Robo pas encore sorti est tenu par l'arbitre : caché dans son dé fermé, et dans son
        //    dé ouvert, posé par l'animation de la face (`DICE_*`, case 37 + face − 1) à son
        //    horloge, tourné comme le dé (comme le dessin provisoire de la carte graphique).
        let held: [Option<Option<(Mover, Animator, usize)>>; 2] = std::array::from_fn(|i| {
            let launch = launch.filter(|l| !l.released(i))?;
            Some(launch.visible(i).then(|| {
                let rider = launch.rider(i);
                let mut animator = rider.animator();
                let slot = DICE_FIRST_SLOT + rider.dice_animation;
                animator.state = slot;
                // La pose de son pas : à l'horloge de la fin du pas d'avant (EXP-053).
                animator.clock = launch.kickoff.pose_clocks[i];
                (rider.mover(), animator, usize::try_from(slot).unwrap_or(0))
            }))
        });
        // Chaque Robo est dessiné pendant sa propre mise à jour (`UpdateRobo`), donc **avant**
        // que `PushRobos` écarte deux Robos collés : à sa place d'avant la poussée du pas
        // (`Training::drawn_mover`) `[CRA][code lu ; CONFIRMÉ EXP-046 : bomb007, bomb036]`.
        // Pendant une copie figée (élan d'un airdash, phases figées de l'attaque chargée), à la
        // place et à l'image de la copie (`Training::drawn_animator`, EXP-025, EXP-031, EXP-068).
        let our_mover = training.drawn_mover(0).unwrap_or(training.mover);
        let foe_mover = training.drawn_mover(1);
        let our_animator = training.drawn_animator(0).unwrap_or(training.animator);
        let foe_animator = training.drawn_animator(1);
        // Sans lancement, le premier tour d'ouverture (`PhaseIntro`) ne dessine que l'arène :
        // aucun Robo `[CRA][CONFIRMÉ EXP-068]` (ouverture des deux démos).
        let intro_only = training.opening == 1;
        let poses = [
            training
                .poser
                .as_deref()
                .filter(|_| !intro_only)
                .and_then(|poser| robo_pose(&held[0], poser, &our_animator, &our_mover)),
            training
                .foe
                .as_ref()
                .filter(|_| !intro_only)
                .and_then(|foe| {
                    let mover = foe_mover.as_ref().unwrap_or(&foe.mover);
                    let animator = foe_animator.as_ref().unwrap_or(&foe.animator);
                    robo_pose(&held[1], &foe.params.poser, animator, mover)
                }),
        ];
        let projection = Matrix44(self.projection);
        // 2b. Les bombes, puis les pods, de chaque Robo, le nôtre puis l'adversaire : seconde
        //     boucle de l'arène, après les deux Robos (`DrawBombs`, `DrawPods`, en `0x020E4740`
        //     : une boucle sur les deux Robos, en l'air = `S + 1` = 2)
        //     `[CRA][code lu ; mesuré EXP-046]`.
        let draw_arms = |sender: &mut Sender, only: Option<usize>| {
            let ours = training
                .armament
                .as_ref()
                .map(|arm| (arm.bomb.as_ref(), arm.pod.as_ref(), &training.mover));
            let theirs = training
                .foe
                .as_ref()
                .map(|foe| (foe.bomb.as_ref(), foe.pod.as_ref(), &foe.mover));
            for (owner, (who, arms)) in [("nous", ours), ("adversaire", theirs)]
                .into_iter()
                .enumerate()
                .filter(|(owner, _)| only.is_none_or(|k| k == *owner))
            {
                let Some((bomb, pod, mover)) = arms else {
                    continue;
                };
                sender.who = who;
                if let Some(bomb) = bomb {
                    self.bombs[owner].draw(
                        sender,
                        &flush_p,
                        &projection,
                        &camera,
                        &self.marks,
                        owner,
                        &bomb.bomb,
                        mover.walker.flag == 2,
                    );
                }
                if let Some(pod) = pod {
                    self.pods[owner].draw(
                        sender,
                        &flush_p,
                        &projection,
                        &camera,
                        &self.marks,
                        owner,
                        &pod.pod,
                    );
                }
            }
        };
        // Un tour d'affichage seul du ralenti du KO : `CombatDrawOnly` (`0x020E9B48`), appelé
        // pour chaque Robo, dessine ses balles (`GunTrailDraw`), ses bombes et ses pods, ses
        // effets (`DrawRoboEffects`), puis seulement le Robo et son ombre `[CRA][code lu ;
        // CONFIRMÉ EXP-071 : polygones relevés]`.
        let draw_only = training.draw_only;
        for (k, pose) in poses.iter().enumerate() {
            sender.who = if k == 0 { "nous" } else { "adversaire" };
            if draw_only {
                let gun = if k == 0 {
                    training.armament.as_ref().map(|a| &a.gun)
                } else {
                    training.foe.as_ref().and_then(|foe| foe.gun.as_ref())
                };
                if let Some(gun) = gun {
                    self.guns[k].draw(&mut sender, &flush_p, gun);
                }
                draw_arms(&mut sender, Some(k));
                sender.who = if k == 0 { "nous" } else { "adversaire" };
                if pose.is_some() {
                    self.effect_looks
                        .draw(&mut sender, &flush_p, &camera, &training.effects[k]);
                }
            }
            // Les halos de charge de ce Robo à ce tour (les deux mènent les leurs).
            let glows = if k == 0 {
                training.glows
            } else {
                training
                    .foe
                    .as_ref()
                    .map(|foe| foe.glows)
                    .unwrap_or_default()
            };
            if let Some(pose) = pose {
                // Leurs réacteurs : l'image de la simulation (EXP-050), s'ils sont dessinés.
                let jet = if k == 0 {
                    training.jets.drawn()
                } else {
                    training.foe.as_ref().and_then(|foe| foe.jets.drawn())
                };
                // Le dessin figé se fait sans ombre `[CRA][code lu ; CONFIRMÉ EXP-068]` (démo 1,
                // attaque chargée de `SF_01`).
                let frozen = match k {
                    0 => training.drawn_frozen.is_some(),
                    _ => training
                        .foe
                        .as_ref()
                        .is_some_and(|foe| foe.drawn_frozen.is_some()),
                };
                let pod_point = draw_robo(
                    &mut sender,
                    &flush_p,
                    &self.robos[k],
                    pose,
                    jet,
                    (!frozen).then_some(&self.shadow),
                    &projection,
                    &camera,
                    training.translucent[k],
                    if k == 0 {
                        training.glowing
                    } else {
                        training.foe.as_ref().and_then(|foe| foe.glowing)
                    },
                    &training.paint[k],
                );
                // Ses effets (`DrawRoboEffects`, `0x020F9C84`) : juste après son ombre, dans
                // son `UpdateRobo` `[CRA][code lu ; place mesurée EXP-046]`.
                if !draw_only {
                    self.effect_looks
                        .draw(&mut sender, &flush_p, &camera, &training.effects[k]);
                }
                // Puis le halo de son pod qui charge, à la place du pod.
                if let (Some(glow), Some(point)) = (glows.pod, pod_point) {
                    self.effect_looks
                        .draw_charge(&mut sender, &flush_p, &camera, point, glow);
                }
            }
            // Ses balles (`UpdateGun`, appelée après `UpdateRobo`) : après le Robo et son
            // ombre, avant l'autre Robo `[CRA][CONFIRMÉ EXP-046]`.
            let gun = if k == 0 {
                training.armament.as_ref().map(|a| &a.gun)
            } else {
                training.foe.as_ref().and_then(|foe| foe.gun.as_ref())
            };
            if let Some(gun) = gun.filter(|_| !draw_only) {
                self.guns[k].draw(&mut sender, &flush_p, gun);
            }
            // Puis le halo de sa bombe qui charge (`UpdateBomb`, après `UpdateGun`), à son
            // point de départ.
            if let Some((point, glow)) = glows.bomb {
                self.effect_looks
                    .draw_charge(&mut sender, &flush_p, &camera, point, glow);
            }
        }

        if !draw_only {
            draw_arms(&mut sender, None);
        }
        if training.pause_draw {
            self.send_arena(&mut sender, training, &flush_p, &camera, ahead);
        }
        let overflowed = sender.chip.overflowed();
        // Le décor à effacer est choisi par le pas du combat (`0x020E9638`), qui ne tourne pas
        // pendant l'intro et le canon (phases 0 et 1) : le choix d'avant reste (aucun au
        // départ) `[CRA][code lu ; CONFIRMÉ EXP-042 : S + 0x88 nul en phases 0 et 1]` ; ni pendant
        // les deux tours d'ouverture d'un combat sans lancement `[CRA][CONFIRMÉ EXP-074 :
        // notes_movies, cmb002]`.
        let no_step = match launch {
            Some(l) => matches!(l.kickoff.phase, Phase::Intro | Phase::Cannon),
            None => training.steps == 0,
        };
        // Un tour qui ne fait que dessiner (`CombatDrawOnly` : la pause, les fondus de départ)
        // garde le choix d'avant `[CRA][code lu ; CONFIRMÉ EXP-074 : mis_options]`.
        if !no_step && !training.draw_only {
            // Le bout du rayon, `S + 0x88` de notre Robo : dans son dé (phases 3 et 4), la place
            // que l'arbitre lui donne (relevé : `S + 0x88` = `S + 0x70`, en l'air pendant le
            // vol) ; sorti, celle du combat.
            let ours = match launch {
                Some(l) if !l.released(0) => l.rider(0).position,
                _ => training
                    .drawn_mover(0)
                    .map_or(training.mover.walker.position, |m| m.walker.position),
            };
            self.fade = self.choose_fade(training, ours);
        }
        DrawList {
            polygons: sender.chip.polygons().to_vec(),
            overflowed,
            auto_translucent_sort: false,
            stream: sender.chip.stream().to_vec(),
            view: Some(flush_p),
            blocks: sender.blocks,
        }
    }

    /// Le décor à effacer au prochain dessin, choisi après le dessin des Robos
    /// (`0x020E9AA0`–`0x020E9B0C`) : si la fiche le permet, le segment de l'œil de notre caméra
    /// à notre Robo est lancé contre le monde des collisions (`0x0202F650`, notre
    /// `CollisionWorld::cast_ray`) ; s'il touche (réponse 2), l'objet touché (`[collisions +
    /// 0x8824]`) s'efface, sinon rien `[CRA][code lu]`. Le bout du segment est la copie de
    /// dessin `S + 0x88` (la place d'avant la poussée : [`Training::drawn_mover`]), pas la place
    /// poussée `[CRA][CONFIRMÉ EXP-068]` (démo 1 : 62 captures du haut de plus identiques, deux
    /// retours du décor un tour plus tard) ; la correspondance objet → matériau est vérifiée
    /// par le film des jambes (`software_frames`).
    fn choose_fade(&self, training: &Training, ours: Vec3) -> Option<usize> {
        if !self.fades_scenery {
            return None;
        }
        let terrain = training.terrain.as_ref()?;
        let hit = terrain.world.cast_ray(pulled_eye(&training.camera), ours)?;
        self.fade_by_object.get(hit.object).copied().flatten()
    }

    /// Remplit l'image de `list` : tri de la liste dessinée (opaques par leur clé, translucides
    /// dans l'ordre d'envoi), puis le rastériseur avec les registres de CRA.
    pub fn render(&mut self, list: &DrawList) -> Image {
        render_list(&mut self.renderer, &self.vram, list)
    }

    /// La mémoire vidéo de la 3D (textures, palettes) : ce que lit aussi le dessinateur haute
    /// définition ([`crate::hd`]).
    pub fn vram(&self) -> &VideoMemory {
        &self.vram
    }

    /// L'écran du haut de `training`, en RGBA de 256 × 192 (8 bits par canal, comme une
    /// capture de BizHawk) : la 3D composée sur le fond de l'arène par le moteur 2D (EXP-040) ;
    /// sans fond, la 3D seule (alpha 0 où rien n'est dessiné).
    pub fn frame(&mut self, training: &Training) -> Vec<u8> {
        self.frame_with(training, None)
    }

    /// Comme [`SoftwareScene::frame`], pendant le lancement depuis le cube `launch` (s'il y en
    /// a un) : les Robos encore dans leur dé tels que l'arbitre les tient, les dés et la base
    /// du canon (provisoires), et le HUD du lancement (READY, le compte, « YOU> »).
    pub fn frame_with(&mut self, training: &Training, launch: Option<&Launch>) -> Vec<u8> {
        let list = self.draw_list_with(training, launch);
        self.screen_of(training, launch, &list)
    }

    /// L'écran du haut de `training` composé depuis la liste `list` déjà dessinée pour ce tour
    /// ([`SoftwareScene::draw_list_with`]) : la 3D rendue, le HUD du tour, le fond, la
    /// luminosité. Pour les tests qui gardent la liste (la dessiner deux fois ferait avancer
    /// deux fois le fondu du décor).
    pub fn screen_of(
        &mut self,
        training: &Training,
        launch: Option<&Launch>,
        list: &DrawList,
    ) -> Vec<u8> {
        self.update_hud_with(training, launch);
        self.screen_with_held_hud(training, list)
    }

    /// L'écran du haut composé depuis la liste `list`, avec le HUD tel que le dernier
    /// [`SoftwareScene::update_hud`] l'a laissé (sans le faire avancer), et le fond, la
    /// luminosité et les calques de `training`. Sert à montrer la 3D d'un tour avec la 2D du
    /// tour d'avant : la 2D arrive à l'écran une image après la 3D (EXP-051).
    pub fn screen_with_held_hud(&mut self, training: &Training, list: &DrawList) -> Vec<u8> {
        let image = self.render(list);
        self.compose_top(training, &image)
    }

    /// Les deux images d'un pas, chacune (écran du haut, écran du bas) en RGBA : la 3D de
    /// `training` (pendant le lancement `launch`) avec la 2D du pas d'avant `before` (HUD tel
    /// que le dernier pas l'a laissé, fond, luminosité, calques), puis avec la 2D de ce pas.
    /// La 2D d'un pas arrive à l'écran une image après sa 3D : la première image DS du pas
    /// montre la première, la seconde la seconde `[CRA][CONFIRMÉ EXP-051]`. La 3D est rendue
    /// une seule fois.
    pub fn two_screens(
        &mut self,
        before: &Training,
        training: &Training,
        launch: Option<&Launch>,
    ) -> [(Vec<u8>, Vec<u8>); 2] {
        let list = self.draw_list_with(training, launch);
        self.two_screens_of(&list, before, training, launch)
    }

    /// Comme [`Self::two_screens`], la liste de polygones du tour déjà rangée.
    pub fn two_screens_of(
        &mut self,
        list: &DrawList,
        before: &Training,
        training: &Training,
        launch: Option<&Launch>,
    ) -> [(Vec<u8>, Vec<u8>); 2] {
        let image = self.render(list);
        let bottom = |s: &Self| s.bottom_image().map(<[u8]>::to_vec).unwrap_or_default();
        // Le bas en retard (le 2D du dessin d'avant) porte déjà le `BG0CNT` de ce tour : la
        // silhouette de la fusion est écrite directement dans le registre pendant le calcul du
        // tour, pas au VBlank (voir [`Self::bottom_before_next`]) `[CRA][CONFIRMÉ EXP-074 :
        // hadron_lv4, les pages de la silhouette toutes les 40 images]`.
        let late_bottom = self
            .bottom_before_next(training)
            .unwrap_or_else(|| bottom(self));
        let late = (self.compose_top(before, &image), late_bottom);
        self.update_hud_with(training, launch);
        let same = (self.compose_top(training, &image), bottom(self));
        [late, same]
    }

    /// Comme [`Self::two_screens_of`] (la liste déjà rangée `list`), avec les recettes haute
    /// définition des écrans du haut si le travail du dessin haute définition est allumé
    /// ([`crate::hd::wanted`]) ; sinon aucune, et le chemin de la DS tel quel.
    pub fn two_screens_shots(
        &mut self,
        list: &DrawList,
        before: &Training,
        training: &Training,
        launch: Option<&Launch>,
    ) -> (TourScreens, crate::hd::Recipes) {
        if crate::hd::wanted() {
            self.two_screens_hd(list, before, training, launch)
        } else {
            let screens = self.two_screens_of(list, before, training, launch);
            (screens, [None, None])
        }
    }

    /// Comme [`Self::two_screens_of`], avec la recette haute définition de chaque écran du haut
    /// (13.5, [`crate::hd`]) ; sans moteur 2D du haut, aucune recette.
    pub fn two_screens_hd(
        &mut self,
        list: &DrawList,
        before: &Training,
        training: &Training,
        launch: Option<&Launch>,
    ) -> (TourScreens, crate::hd::Recipes) {
        let image = self.render(list);
        let scene = std::sync::Arc::new(crate::hd::Hd3d {
            list: list.clone(),
            vram: std::sync::Arc::new(self.vram.clone()),
            disp3dcnt: DISP3DCNT,
        });
        let bottom = |s: &Self| s.bottom_image().map(<[u8]>::to_vec).unwrap_or_default();
        let late_bottom = self
            .bottom_before_next(training)
            .unwrap_or_else(|| bottom(self));
        let late = self.top_recipe(before, &image, &scene);
        self.update_hud_with(training, launch);
        let same = self.top_recipe(training, &image, &scene);
        let photo = |s: &Self, r: &Option<crate::hd::HdRecipe>, t: &Training| {
            r.as_ref()
                .map_or_else(|| s.compose_top(t, &image), |r| r.composite.clone())
        };
        let screens = [
            (photo(self, &late, before), late_bottom),
            (photo(self, &same, training), bottom(self)),
        ];
        (
            screens,
            [late.map(std::sync::Arc::new), same.map(std::sync::Arc::new)],
        )
    }

    /// La recette de l'écran du haut de `training` (sa 3D `image`, de quoi la redessiner
    /// `scene`) ; sans moteur 2D du haut, aucune.
    fn top_recipe(
        &self,
        training: &Training,
        image: &Image,
        scene: &std::sync::Arc<crate::hd::Hd3d>,
    ) -> Option<crate::hd::HdRecipe> {
        let top = self.top.as_ref()?;
        let look = (
            training.camera.angle.raw(),
            hud2d::master_brightness(training.shown_fade()),
            training.on_theatre(),
            training.shows_rear_frame(),
        );
        Some(top.compose_recipe(image, look, scene.clone()))
    }

    /// L'écran du haut : la 3D `image` posée par le moteur 2D avec le HUD en place, le fond, la
    /// luminosité et les calques de `training` ; sans moteur 2D, la 3D seule.
    fn compose_top(&self, training: &Training, image: &Image) -> Vec<u8> {
        // Le fond suit la caméra du pas dessiné `[CRA][CONFIRMÉ EXP-040]` (`top_screen.rs` : 4
        // captures sur 5 ; la 5ᵉ, un défilement que le jeu n'a pas réécrit à temps).
        match &self.top {
            Some(top) => top.compose(
                image,
                training.camera.angle.raw(),
                hud2d::master_brightness(training.shown_fade()),
                training.on_theatre(),
                training.shows_rear_frame(),
            ),
            None => image.to_rgba8(),
        }
    }

    /// Le HUD d'un tour (`HudDraw`, une fois par tour, après le pas) : étiquettes et
    /// « START Back » dans l'OAM du haut, puis l'écran du bas entier ([`Self::bottom_image`]).
    /// [`SoftwareScene::frame`] l'appelle ; à n'appeler soi-même qu'en dessinant la 3D à part.
    pub fn update_hud(&mut self, training: &Training) {
        self.update_hud_with(training, None);
    }

    /// Comme [`SoftwareScene::update_hud`], pendant le lancement `launch` : l'étiquette d'un
    /// Robo pas encore sorti reste à sa place de départ (250, 200), sous l'écran, avec les PV
    /// que `CombatPrep` y a posés (sa place et ses PV ne sont recopiés qu'une fois sorti,
    /// `S + 2 > 2`, dès le tour de la sortie, `CombatUpperLoop` `[CRA][code lu ; CONFIRMÉ
    /// EXP-070]` : « DANGER » des PV à 1 ne paraît qu'à la sortie de notre Robo) ; le grand
    /// texte que l'arbitre demande
    /// part ([`Kickoff::announce`](hadron_sim::kickoff::Kickoff)) ; « YOU> » est projeté par la
    /// caméra du tour `[CRA][CONFIRMÉ EXP-042]` (`banner_launch.rs`, `kickoff_trace.rs`).
    pub fn update_hud_with(&mut self, training: &Training, launch: Option<&Launch>) {
        // Un Robo sorti de son dé au tour même (`S + 2` = 3), pas encore rendu au combat : son
        // étiquette suit les pieds que tient l'arbitre (`S + 0x88`) `[CRA][CONFIRMÉ EXP-070]`.
        let held_feet = std::array::from_fn(|i| {
            launch
                .filter(|l| !l.released(i) && l.rider(i).aboard == 3)
                .map(|l| l.rider(i).previous)
        });
        let mut labels = self.labels(training, held_feet);
        let start = self.start_hp.unwrap_or_default();
        // « KO » : au tour du coup fatal, le seul où l'arbitre est en phase 6 avec un compteur
        // nul (`HudStartAnim(4)`, `0x020E69F4`, dans le tour du passage en phase 6)
        // `[CRA][code lu ; CONFIRMÉ EXP-042]`.
        // Sauf en mode 6 (le rêve) : `HudStartAnim(4)` y est sauté `[CRA][code lu ; CONFIRMÉ
        // EXP-073]`.
        let mut cue = (matches!(training.bout.phase, BoutPhase::Ko { ticks: 0 })
            && training.game_mode != DREAM_MODE)
            .then_some(Cue::Ko);
        // « TIME UP » : de même, au tour du passage en phase 7 (`HudStartAnim(5)`)
        // `[CRA][CONFIRMÉ EXP-073 : captures de mis_time_up]`.
        if matches!(training.bout.phase, BoutPhase::TimeUp { ticks: 0 }) {
            cue = Some(Cue::TimeUp);
        }
        let mut you = None;
        // Sans lancement, au premier tour d'ouverture (`PhaseIntro`), les Robos ne sont pas
        // encore sortis (`S + 2` = 3 n'est posé qu'au tour de `PhaseDirectStart`) : comme pendant
        // le lancement, leurs étiquettes restent à leur place de départ, sous l'écran
        // `[CRA][code lu ; CONFIRMÉ EXP-068]` (ouverture des deux démos).
        if training.opening == 1 {
            for (i, label) in labels.iter_mut().enumerate() {
                if let Some(label) = label {
                    (label.x, label.y, label.hp) = (LABEL_START.0, LABEL_START.1, start[i]);
                }
            }
        }
        if let Some(launch) = launch {
            for (i, label) in labels.iter_mut().enumerate() {
                if let Some(label) = label
                    && launch.rider(i).aboard < 3
                {
                    (label.x, label.y, label.hp) = (LABEL_START.0, LABEL_START.1, start[i]);
                }
                // Tenu par l'arbitre (dans son dé, ou sorti à ce tour), son seau d'usure est
                // celui de l'arbitre (`S + 0x28` : plein moins 1 dans le dé, gardé s'il en sort
                // par un coup) : `Training` ne le reçoit qu'au tour suivant `[CRA][CONFIRMÉ
                // EXP-071 : OAM relevée, Amy sortie de son dé au tour de son KO]`.
                if let Some(label) = label
                    && !launch.released(i)
                {
                    label.steadiness =
                        hud2d::steadiness(launch.rider(i).marker, label.endurance as i16, false);
                }
            }
            // L'annonce de l'arbitre ; sans elle, le KO déclaré pendant le lancement garde son
            // grand texte (le guetteur des phases 3 et 4, EXP-071).
            if let Some(a) = launch.kickoff.announce {
                cue = Some(match a {
                    Announce::Ready => Cue::Ready,
                    Announce::Countdown => Cue::Countdown,
                });
            }
            let camera = look_at(pulled_eye(&training.camera), UP, training.camera.target);
            you = launch
                .kickoff
                .you
                .map(|feet| hud2d::you_place(feet, &camera, &self.projection));
        }
        if let Some(ours) = labels[0] {
            let mut lower = self.lower(training, &ours);
            if let Some(bottom) = &mut self.bottom {
                lower.top_speed = *bottom.top_speed.get_or_insert(lower.top_speed);
                bottom.draw(
                    &lower,
                    hud2d::master_brightness(training.shown_fade_bottom()),
                );
            }
        }
        if let Some(top) = &mut self.top {
            let foe_combo = training.foe.as_ref().map(|f| &f.health.combo);
            let paused = training.bout.phase == BoutPhase::Pause;
            // Le compteur de boucle du tour qui vient d'être joué (le dessin du jeu le lit
            // avant sa fin, `end_tick` l'a déjà avancé).
            let time = training.bout.loop_ticks.wrapping_sub(1);
            // La pendule des combats chronométrés, lue après le pas ; seules les démos (mode 9)
            // en ont aujourd'hui.
            // Cachée pendant la scène de la Fusion pure, comme les étiquettes `[CRA][CONFIRMÉ
            // EXP-068]` (démo 1, images 3 211 à 3 316).
            // Le mode 6 (le rêve) : `MatchStart` pose `show_clock` (`H + 0x84`) à 0, la pendule
            // tourne sans être dessinée `[CRA][code lu ; CONFIRMÉ EXP-073]`.
            let clock = (training.time_limit > 0
                && training.game_mode != DREAM_MODE
                && !training.in_fusion_scene())
            .then(|| (training.hud_clock(), hud2d::clock_y(9)));
            top.place_sprites(
                &labels,
                foe_combo,
                cue,
                you,
                clock,
                (&training.pause, time, paused),
            );
        }
    }

    /// Un nouveau combat dans la même scène : le bout de la jauge de vitesse sera recalculé
    /// au premier dessin, comme à la création du HUD (`HudInit`).
    pub fn forget_top_speed(&mut self) {
        if let Some(bottom) = &mut self.bottom {
            bottom.top_speed = None;
        }
    }

    /// Un nouveau combat dans la même scène (Entrée) : les grands textes reviennent à leur
    /// départ, comme à la création du HUD (`HudInit`), et aucun décor n'est effacé.
    pub fn rewind_hud(&mut self) {
        self.forget_top_speed();
        if let Some(top) = &mut self.top {
            top.banners.rewind();
            top.obj_vram.clone_from(&top.obj_vram_start);
        }
        self.fade = None;
    }

    /// Cale l'horloge de « START Back » : `frames` images écoulées au prochain dessin (son
    /// départ dans le jeu n'est pas connu au tour près `[INCONNU]` ; les tests le calent sur
    /// les relevés). Sans effet hors du garage.
    pub fn set_start_back_clock(&mut self, frames: u32) {
        if let Some(blink) = self.top.as_mut().and_then(|t| t.start_back.as_mut()) {
            blink.frames = frames;
        }
    }

    /// Pose l'icône « Touch to Start!! » sur l'écran du bas (les démos, EXP-068) : voir
    /// L'écran du bas du dernier dessin tel que la console le montre à la seconde image du
    /// tour : le tour suivant `next`, calculé pendant cette image, y a déjà écrit `BG0CNT`
    /// (la silhouette de la fusion), directement dans le registre, sans attendre le VBlank
    /// `[CRA][code lu ; CONFIRMÉ EXP-045, EXP-068]` (démo 1 : la silhouette qui passe à l'or,
    /// et sa page qui change toutes les 40 images, une image plus tôt que la copie 2D). Sans
    /// écriture (jauge cachée), l'écran du dernier dessin.
    pub fn bottom_before_next(&self, next: &Training) -> Option<Vec<u8>> {
        let bottom = self.bottom.as_ref()?;
        // Le panneau de la survie : pas de silhouette ; le gris de sa jauge arrive avec le reste
        // de son dessin `[CRA][CONFIRMÉ EXP-073 : captures de surv_lost, surv_win]`.
        if bottom.survive.is_some() {
            return bottom.image().map(<[u8]>::to_vec);
        }
        match hud2d::silhouette_bg0cnt(&fusion_lower(next), bottom.clock) {
            Some(bg0cnt) => Some(bottom.image_with_bg0cnt(bg0cnt)),
            None => bottom.image().map(<[u8]>::to_vec),
        }
    }

    /// Le panneau des touches du mode de jeu 6 à la place du tableau des pièces (le rêve de
    /// l'histoire, EXP-073). Sans moteur 2D du bas, rien.
    pub fn show_key_panel(&mut self, panel: crate::key_panel::KeyPanelScreen) {
        if let Some(bottom) = &mut self.bottom {
            bottom.panel = Some(panel);
        }
    }

    /// Le panneau de la survie du mode de match 5 à la place du tableau des pièces (EXP-073).
    /// Sans moteur 2D du bas, rien.
    pub fn show_survive_panel(&mut self, panel: crate::survive_panel::SurvivePanelScreen) {
        if let Some(bottom) = &mut self.bottom {
            bottom.survive = Some(panel);
        }
    }

    /// Le menu de pause d'une mission : le texte de son objectif (`HudInit` :
    /// `SubjectGoalTextFormat`) et son tableau à trois lignes. Sans moteur 2D du haut, rien.
    pub fn set_mission_pause(&mut self, objective: &str) {
        if let Some(top) = &mut self.top {
            top.set_mission_pause(objective);
        }
    }

    /// Le tableau du menu de pause de la mise en page `layout` du HUD
    /// (`hadron_sim::pause::layout_of_mode`). Sans moteur 2D du haut, rien.
    pub fn set_pause_layout(&mut self, layout: u8) {
        if let Some(top) = &mut self.top {
            top.set_pause_layout(layout);
        }
    }

    /// [`BottomScreen::show_to_start`]. Sans moteur 2D du bas, rien.
    pub fn show_to_start(&mut self, art: hadron_assets::ToStartArt) {
        if let Some(bottom) = &mut self.bottom {
            bottom.show_to_start(art);
        }
    }

    /// Les images que dure le prochain tour, pour l'icône des démos (2 par défaut) : les juges
    /// y mettent celles du carnet du jeu.
    pub fn set_tour_frames(&mut self, frames: i32) {
        if let Some(bottom) = &mut self.bottom {
            bottom.tour_frames = frames;
        }
    }

    /// L'écran du bas dessiné au dernier [`SoftwareScene::frame`] (RGBA de 256 × 192) ;
    /// `None` : pas de moteur 2D du bas.
    pub fn bottom_image(&self) -> Option<&[u8]> {
        self.bottom.as_ref()?.image.as_deref()
    }

    /// Les chiffres du HUD « un seul écran » au dernier [`SoftwareScene::frame`] (13.5) ;
    /// `None` : pas de moteur 2D du bas, ou un panneau à la place du tableau des pièces.
    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        // Les étiquettes réduites, avec la luminosité de l'écran du dernier assemblage.
        let labels: Vec<_> = (self.top.as_ref())
            .map(|top| {
                let bright = top.last_bright.get();
                (top.hud_labels.iter())
                    .map(|l| crate::hud_wide::LabelImage {
                        bright,
                        ..l.clone()
                    })
                    .collect()
            })
            .unwrap_or_default();
        match self.bottom.as_ref().and_then(|b| b.hud.clone()) {
            Some(values) => Some(crate::hud_wide::HudValues { labels, ..values }),
            // Pas encore de dessin : les étiquettes seules ; le HUD masqué, une feuille vide (le
            // haut seul).
            None if !labels.is_empty() || hud_hidden() => {
                Some(crate::hud_wide::HudValues::labels_only(labels))
            }
            None => None,
        }
    }

    /// L'OAM du bas collée au dernier [`SoftwareScene::frame`].
    pub fn bottom_oam(&self) -> Option<&Oam> {
        self.bottom.as_ref().map(|b| &b.oam)
    }

    /// Ce que l'écran du bas affiche à ce pas (`0x020E5974`), d'après notre Robo et son
    /// étiquette `ours` (PV affichés, PV de départ).
    fn lower(&self, training: &Training, ours: &Label) -> Lower {
        let mover = &training.mover;
        let walker = &mover.walker;
        let params = &training.params;
        let speed = hud2d::shown_speed(
            walker.flag == 2 || mover.charging.is_some(),
            walker.velocity,
            walker.speed.raw(),
        );
        let top_speed = hud2d::top_speed(
            params.air.accel.raw(),
            params.airdash.dash_speed.raw(),
            params.airdash.body_type.0 == 1,
            params.walk.max_speed.raw(),
        );
        let arm = training.armament.as_ref();
        let none = Gauge {
            total: 0,
            left: 0,
            waiting: false,
        };
        // Le tir dont on compte les balles : en l'air si le tir en cours l'est (`S + 0xD28`
        // = 2 : en l'air, même sens que le genre du tir `pistolet + 4` ; vérifié : code lu à
        // 0x020E5974, `HudLowerData`, qui choisit la table de tir de 0xA4 octets d'après cette valeur).
        let gun = arm.map_or(none, |a| {
            let shot = if a.gun.kind == Some(ShotKind::Air) {
                &a.params.air
            } else {
                &a.params.ground
            };
            Gauge::gun(
                i32::from(shot.volleys) * i32::from(shot.per_volley),
                a.gun.fired,
                a.gun.recovery,
                i32::from(a.gun.timer),
            )
        });
        let air_start = self.bottom.as_ref().is_some_and(|b| b.air_start);
        let bomb = arm.and_then(|a| a.bomb.as_ref()).map_or(none, |b| {
            let throw = if air_start {
                &b.params.air
            } else {
                &b.params.ground
            };
            Gauge::bomb(
                throw.shells_per_volley,
                i32::from(b.bomb.fired),
                b.bomb.last_cooldown,
                i32::from(b.bomb.cooldown),
            )
        });
        let pods = arm.and_then(|a| a.pod.as_ref()).map_or((0, 0), |p| {
            let max = i32::from(p.params.max_in_flight);
            (max, max - i32::from(p.pod.in_flight))
        });
        Lower {
            speed,
            top_speed,
            gun,
            bomb,
            pods,
            hp: ours.hp,
            max_hp: ours.max_hp,
            fusion: fusion_lower(training),
        }
    }

    /// L'OAM du haut collée au dernier [`SoftwareScene::frame`] (`None` : pas de moteur 2D).
    pub fn top_oam(&self) -> Option<&Oam> {
        self.top.as_ref().map(|top| &top.oam)
    }

    /// La mémoire du moteur du haut (pour les tests) : palettes (fonds puis sprites), mémoire
    /// des fonds, mémoire des sprites.
    pub fn top_memory(&self) -> Option<(&[u8], &[u8], &[u8])> {
        self.top.as_ref().map(|t| {
            (
                t.palette.as_slice(),
                t.bg_vram.as_slice(),
                t.obj_vram.as_slice(),
            )
        })
    }

    /// Les registres du moteur du haut pour le dessin de `training` (pour les tests).
    pub fn top_registers(&self, training: &Training) -> Option<Registers> {
        self.top.as_ref().map(|t| {
            t.registers(
                training.camera.angle.raw(),
                hud2d::master_brightness(training.shown_fade()),
                training.on_theatre(),
            )
        })
    }

    /// Les étiquettes des deux Robos à ce pas (remplies pendant le pas, `0x020E9874`) : leurs
    /// pieds d'après le pas, vus par la caméra qui dessine la 3D de ce pas
    /// `[CRA][CONFIRMÉ EXP-040]` (`top_screen.rs` : 10 étiquettes sur 10) ; leurs PV, leur
    /// seau d'usure. Notre Robo est P1, l'adversaire P2 (entraînement et combat solo).
    /// `held_feet` : les pieds d'un Robo encore tenu par l'arbitre du lancement (`S + 0x88`).
    pub fn labels(
        &mut self,
        training: &Training,
        held_feet: [Option<Vec3>; 2],
    ) -> [Option<Label>; 2] {
        let camera = training.camera;
        let (eye, target) = (pulled_eye(&camera), camera.target);
        let matrix = look_at(eye, UP, target);
        let foe = training.foe.as_ref();
        let start = *self.start_hp.get_or_insert(
            training
                .start_hp
                .unwrap_or([training.health.hp, foe.map_or(0, |f| f.health.hp)]),
        );
        let our_endurance = training
            .react
            .as_ref()
            .map_or(self.our_endurance, |r| r.endurance);
        let robos = [
            Some((&training.mover, &training.health, our_endurance)),
            foe.map(|f| (&f.mover, &f.health, f.params.react.endurance)),
        ];
        std::array::from_fn(|i| {
            let (mover, health, endurance) = robos[i]?;
            // Pendant la scène de la Fusion pure, hors de l'écran (EXP-051).
            // Les pieds de la copie de dessin (`S + 0x88`) : la place d'avant la poussée du tour
            // (`PushRobos`, après la copie) `[CRA][CONFIRMÉ EXP-068]` (démo 1 : deux Robos qui
            // se chevauchent, l'étiquette à 2 pixels près sinon).
            let feet = held_feet[i].unwrap_or_else(|| {
                training
                    .drawn_mover(i)
                    .map_or(mover.walker.position, |m| m.walker.position)
            });
            let (x, y) = if training.in_fusion_scene() {
                SCENE_LABEL_PLACE
            } else if training.game_mode == DREAM_MODE {
                // Le drapeau `0x1000` du match (`[[combat + 0x9420] + 0xC0]`, `0x020E9638`) :
                // les étiquettes cachées en (0, 192). Levé dans le rêve (drapeaux `0x08081000`,
                // relevé `MM`) `[CRA][CONFIRMÉ EXP-073]` ; seul mode de jeu qui le lève ici.
                HIDDEN_LABEL_PLACE
            } else {
                hud2d::label_place(feet, &matrix, &self.projection, eye, target)
            };
            let down = matches!(mover.reaction, Some(Reaction::Down(_)));
            Some(Label {
                x,
                y,
                hp: health.hp.max(0),
                max_hp: start[i],
                trail: health.combo.damage,
                mark: health.combo.mark,
                steadiness: hud2d::steadiness(health.wear, endurance, down),
                endurance: i32::from(endurance),
            })
        })
    }
}

/// Ce que l'écran du bas montre de la Fusion pure de notre Robo (EXP-045). Les trois réglages
/// du HUD (`H + 0xA8`, `+0xB0`, `+0xB4`) viennent de la préparation du combat : le jeu les passe à
/// `HudInit` (0x020E5CAC) comme `soul_gauge_shown` du match, `soulboost_allowed != 0` et
/// `soulboost_allowed != 2` `[CRA][code lu ; CONFIRMÉ EXP-074]` ([`hadron_sim::training::Fusion::shown`] ; sans
/// préparation, montrée quand la fusion est permise). La jauge, son maximum et la fusion en
/// cours sont recopiés de la jauge (`0x020E5AF8`–`0x020E5B18`) `[CRA][code lu]`.
fn fusion_lower(training: &Training) -> hud2d::FusionLower {
    let Some(fusion) = training.fusion.as_ref() else {
        return hud2d::FusionLower::default();
    };
    let soul = &fusion.soul;
    let shown = fusion.hud && fusion.shown.unwrap_or(soul.allowed);
    hud2d::FusionLower {
        shown,
        active: shown && soul.allowed,
        tap: shown && soul.allowed && !soul.automatic,
        gauge: soul.gauge,
        max: soul.max,
        boosted: soul.state == hadron_sim::soul::SoulState::Boosted,
    }
}

/// L'alpha de chaque matériau de l'arène avance de ±1 par dessin vers sa cible : sa valeur du
/// matériau, ou ses 3/5 pour le matériau qui s'efface (`0x02025DF4` : cibles `A + 0x1C38`,
/// `0x020A7070` puis `0x020A71C0`) `[CRA][CONFIRMÉ EXP-038]` (code lu ; relevés : 30 → 18,
/// puis retour à 31).
fn step_alphas(alphas: &mut [u32], model: &Model, fade: Option<usize>) {
    for (i, alpha) in alphas.iter_mut().enumerate() {
        let base = model.materials.get(i).map_or(31, |m| u32::from(m.alpha()));
        let target = if fade == Some(i) { base * 3 / 5 } else { base };
        if *alpha < target {
            *alpha += 1;
        } else if *alpha > target {
            *alpha -= 1;
        }
    }
}

/// Le dernier tour de la scène où l'éclat `SB_SHINE` est dessiné et avancé.
const SHINE_LAST_TURN: i32 = 30;
/// Les tours de la scène où les anneaux `SB_RING` sont dessinés (puis avancés de 1,0).
const RING_TURNS: std::ops::RangeInclusive<i32> = 32..=45;

/// Une horloge d'objet de rendu avancée de `step` (`PropAnimAdvance`, `0x020EA148`) : revenue
/// à 0 si elle atteint la longueur `length` (en images ; 0 : case vide, horloge à 0)
/// `[CRA][code lu]`.
fn advance_prop(frame: i32, step: i32, length: u16) -> i32 {
    if length == 0 {
        return 0;
    }
    let next = frame + step;
    if next >= i32::from(length) << 12 {
        0
    } else {
        next
    }
}

/// Les images (cases `+0x64` et `+0x6C`) de l'objet `prop` dessiné au tour `turn` de la
/// scène, après `scenes` scènes déjà finies dans le combat ; `lengths` = la longueur de ses
/// deux animations. Chaque objet est avancé **après** son dessin `[CRA][code lu]` :
/// - l'éclat, de 1,0 aux tours 0 à 30 (31 fois par scène, jamais remis à 0) ;
/// - le fond, de 1,5 aux tours 13 à 30, remis à 0 au tour 31 (donc à 0 au début de chaque
///   scène) ;
/// - les anneaux, de 1,0 aux tours 32 à 45 (14 fois par scène, jamais remis à 0).
///
/// Au chargement du combat, toutes les horloges valent 0 (vérifié : EXP-051, juge
/// `fusion_scene_draws_like_the_game`, 68 relevés sur 68 identiques au jeu, dès la première
/// scène du film).
fn scene_prop_frames(prop: Prop, lengths: [u16; 2], turn: i32, scenes: u32) -> [i32; 2] {
    let scenes = scenes as i32;
    let (step, count) = match prop {
        Prop::Shine => (0x1000, 31 * scenes + turn.clamp(0, SHINE_LAST_TURN + 1)),
        Prop::Backdrop if turn < hadron_sim::paint::SCENE_GOLD_TURN => {
            (0x1800, (turn - hadron_sim::paint::SCENE_GREY_FROM).max(0))
        }
        Prop::Backdrop => (0x1800, 0),
        Prop::Ring => (
            0x1000,
            14 * scenes + (turn - RING_TURNS.start()).clamp(0, 14),
        ),
    };
    lengths.map(|length| (0..count).fold(0, |f, _| advance_prop(f, step, length)))
}

/// Un Robo entier : corps, pièces, réacteurs, ombre (`UpdateRobo`, `0x020F4CC0`,
/// `0x020FA7E4`, `0x02024D94`).
#[allow(clippy::too_many_arguments)]
fn draw_robo(
    sender: &mut Sender,
    flush_p: &Matrix44,
    models: &RoboModels,
    pose: &RoboPose,
    jet: Option<i32>,
    shadow: Option<&Drawable>,
    projection: &Matrix44,
    camera: &[i32; 12],
    translucent: bool,
    glow: Option<u16>,
    paint: &RoboPaint,
) -> Option<Vec3> {
    let (pieces, mut ge) = match pose.table_slot {
        Some(slot) => pose
            .poser
            .draw_engine_table(slot, pose.animator, pose.mover)?,
        None => pose.poser.draw_engine(pose.animator, pose.mover)?,
    };
    // L'apparence des Robos : le matériau repeint ([`hadron_sim::paint`], EXP-051 : couleurs de
    // chacun des cinq modèles, lampes 0 et 1 ou la lampe 2 seule pendant la Fusion, numéro 1 :
    // `011F0083`) ; alpha 16 quand le Robo est à moitié transparent (`Training::translucent`,
    // EXP-048 : corps, pistolet, bombe, pod, jambes ; pas les réacteurs).
    let alpha = if translucent { 16 } else { 31 };
    let detail = models.detail.as_ref().filter(|_| crate::hd::detailed());
    // `model` : 0 corps, 1 pistolet, 2 bombe, 3 pod, 4 jambes.
    let robo_look = |drawable: &Drawable, material: u8, model: usize| {
        let attr = drawable
            .model
            .materials
            .get(usize::from(material))
            .map_or(0x001F_0080, |m| m.polygon_attr);
        let (dif_amb, spe_emi) = paint.colors[model].words();
        // La lueur de l'attaque chargée (`ChargeGlow`, EXP-049) : l'ambiante (bits 16 à 30 de
        // `DIF_AMB`) devient ce rouge (`MdlSetAmbient`, canal rouge seul), corps et pièces.
        let dif_amb = glow.map_or(dif_amb, |red| {
            (dif_amb & 0x0000_FFFF) | (u32::from(red & 0x1F) << 16)
        });
        Look {
            attr: with_alpha(with_lights_and_id(attr, paint.lights, 1), alpha),
            dif_amb,
            spe_emi,
        }
    };
    // Les textures du corps et des quatre pièces, détachées pendant la Fusion pure.
    sender.texture_mask = if paint.textured {
        u32::MAX
    } else {
        hadron_sim::paint::DETACHED_TEXTURE_MASK
    };

    // Le corps : chaque morceau avec sa matrice notée par la recette (`draw_matrices`).
    // Matériau 0 : le seul des corps `model_lo` (`mat_body`).
    for piece in &pieces {
        let mut call = PieceCall {
            piece: piece.piece,
            material: 0,
            position: piece.position,
            vector: piece.vector,
        };
        let mut body = &models.body;
        if let Some(detail) = detail {
            (call.piece, call.material) = detail.pieces[usize::from(piece.piece)];
            call.position.scale([detail.scale; 3]);
            body = &detail.body;
        }
        let look = robo_look(body, call.material, 0);
        sender.send(flush_p, body, call, look);
    }

    // Les pièces (`0x020FA7E4`) `[CRA][code lu, ordre confirmé par les textures]` ; ordre
    // des morceaux dans chaque pièce = celui de son programme `[CRA][CONFIRMÉ EXP-038]`
    // (`software_frames`).
    // (Amélioration PC : la pièce du Garage à sa place, ses os de rappel sur les mêmes cases.)
    let play_detail = |ge: &GeometryEngine, sender: &mut Sender, k: usize, model: usize| {
        let Some(detail) = detail else {
            return false;
        };
        let ((drawable, open), hooks) = (&detail.parts[k], DETAIL_HOOKS[k].1);
        let hook = |b: u8| {
            let rest =
                (open.get(usize::from(b))).map_or(BoneMove::Rest, |&j| BoneMove::Animated(j));
            let name = (drawable.model.bones.get(usize::from(b))).map(|x| x.name.as_str());
            (hooks.iter().find(|(n, _)| Some(*n) == name))
                .map_or(rest, |&(_, slot)| BoneMove::Slot(slot))
        };
        play_program(&mut ge.clone(), &drawable.model, hook, |call| {
            let look = robo_look(drawable, call.material, model);
            sender.send(flush_p, drawable, call, look);
        });
        true
    };
    // Bombe : `MTX_RESTORE` 30, son programme.
    ge.restore(30);
    if !play_detail(&ge, sender, 1, 2) {
        play_program(
            &mut ge,
            &models.bomb.model,
            |_| BoneMove::Rest,
            |call| {
                let look = robo_look(&models.bomb, call.material, 2);
                sender.send(flush_p, &models.bomb, call, look);
            },
        );
    }
    // Pistolet : `MTX_RESTORE` 29, son programme (son rappel range le bout du canon, sans
    // effet sur le dessin).
    ge.restore(29);
    if !play_detail(&ge, sender, 0, 1) {
        play_program(
            &mut ge,
            &models.gun.model,
            |_| BoneMove::Rest,
            |call| {
                let look = robo_look(&models.gun, call.material, 1);
                sender.send(flush_p, &models.gun, call, look);
            },
        );
    }
    // Pod : `MTX_RESTORE` 26, « un matériau, un morceau ».
    ge.restore(26);
    // (Le pod du Garage sur le dos du grand corps : la case 26 décalée, dans une copie de la puce,
    // les jambes partant ensuite de la matrice courante du jeu.)
    let mut back = ge.clone();
    if let Some(detail) = detail {
        back.translate(detail.back_shift);
        back.store(26);
    }
    let detailed_pod = play_detail(&back, sender, 2, 3);
    if !detailed_pod {
        play_one_shape(&mut ge, &models.pod.model, |call| {
            let look = robo_look(&models.pod, call.material, 3);
            sender.send(flush_p, &models.pod, call, look);
        });
    }
    // Puis la translation de la matrice courante, rangée en `S + 0x3434` : la place du halo de
    // charge du pod `[CRA][code lu : 0x020FA7E4]` (matrices de la puce dans le repère du monde,
    // la caméra n'entre qu'à l'envoi).
    let m = if detailed_pod { &back } else { &ge }.position.to_4x3();
    let pod_point = Vec3::from_raw([m[9], m[10], m[11]]);
    // Jambes : sans reprise ; le rappel `0x020FA76C` remplace `msh_hizaL` et `msh_hizaR` par
    // les cases 28 et 27 `[CRA][code lu]` : la reprise **remplace** la translation de repos de
    // ces os (2 847 ; 11 878 ; 0), qui n'est pas envoyée `[CRA][CONFIRMÉ EXP-038]` (jambes
    // identiques au jeu, `software_frames`).
    let legs = &models.legs.model;
    let knee = |b: u8| match legs.bones.get(usize::from(b)).map(|x| x.name.as_str()) {
        Some("msh_hizaL") => BoneMove::Slot(28),
        Some("msh_hizaR") => BoneMove::Slot(27),
        _ => BoneMove::Rest,
    };
    if !play_detail(&ge, sender, 3, 4) {
        play_program(&mut ge, legs, knee, |call| {
            let look = robo_look(&models.legs, call.material, 4);
            sender.send(flush_p, &models.legs, call, look);
        });
    }
    // Les réacteurs gardent leurs textures (`DetachTextures` ne touche que les cinq modèles).
    sender.texture_mask = u32::MAX;
    // Réacteurs (`0x020F1554`) : si leur puissance n'est pas nulle (`hadron_sim::jets`,
    // EXP-050), le même modèle sur la case 28 puis sur la case 27, à l'image de la simulation,
    // ramenée à 0 si elle dépasse la longueur de l'animation (`0x020F1660`).
    if let Some(frame) = jet {
        let animated = models.jet_clip.as_ref().map(|clip| {
            let frame = if frame >= i32::from(clip.frame_count) << 12 {
                0
            } else {
                frame
            };
            clip.joint(0, frame)
        });
        let bone = |_: u8| animated.map_or(BoneMove::Rest, BoneMove::Animated);
        for slot in [28, 27] {
            ge.restore(slot);
            play_program(&mut ge, &models.jet.model, bone, |call| {
                // Ni leurs lampes ni leurs couleurs ne sont repeintes (`MdlSetLightEnable` ne
                // touche que les cinq modèles) : lampes 0 et 1.
                let look = Look {
                    attr: with_lights_and_id(
                        models.jet.model.materials[usize::from(call.material)].polygon_attr,
                        hadron_sim::paint::LIGHTS_NORMAL,
                        1,
                    ),
                    ..robo_look(&models.jet, call.material, 0)
                };
                // Les sommets des réacteurs ont leur couleur (`COLOR`), pas de normale : la
                // peinture n'y change rien. Leur matériau n'est pas repeint (vérifié : EXP-050, juge `arena_frames`, réacteurs
                // identiques au jeu polygone par polygone dans 21 arènes sur 22).
                let material = &models.jet.model.materials[usize::from(call.material)];
                // Leur alpha n'est pas réglé par la transparence du Robo (`0x020F4B40` ne
                // touche pas l'objet des réacteurs) : celui du fichier.
                let look = Look {
                    attr: with_alpha(look.attr, (material.polygon_attr >> 16) & 0x1F),
                    dif_amb: material.light.diffuse_ambient.0,
                    spe_emi: material.light.specular_emission.0,
                };
                sender.send(flush_p, &models.jet, call, look);
            });
        }
    }

    // L'ombre (`0x02024D94`) : base = échelle (fiche du corps + 0x240), rotation `S + 0x104`,
    // translation `S + 0x70` ; envoyée par `GlbFlushVP` (`0x020A3620`) : la projection seule,
    // la caméra dans la position **et** les directions `[CRA][code lu]`. Ordre des commandes
    // supposé par analogie avec `GlbFlushP` (`MTX_MODE` 2, `MTX_LOAD_4x3` caméra,
    // `MTX_MULT_4x3` base, `MTX_SCALE`) : `[CRA][CONFIRMÉ EXP-038]` par les sommets (5 779
    // polygones d'ombre identiques au jeu, `software_frames`).
    if let Some(shadow) = shadow {
        send_shadow(
            sender,
            projection,
            camera,
            shadow,
            pose.animator.rotation,
            pose.mover.walker.position.raw(),
            models.shadow_scale,
        );
    }
    Some(pod_point)
}

/// L'ombre en cône d'un objet (`0x02024D94`, `DrawShadowVolume`) : le modèle `shadow` (`SHADOW`
/// pour les Robos, `SHADOW_1P` / `SHADOW_2P` pour les obus et les pods de chaque joueur,
/// EXP-046), base = `rotation`, `position`, échelle `scale` ; envoyée par `GlbFlushVP`, en
/// deux passes (masque, puis ombre de numéro 1).
pub(crate) fn send_shadow(
    sender: &mut Sender,
    projection: &Matrix44,
    camera: &[i32; 12],
    shadow: &Drawable,
    rotation: [i32; 9],
    position: [i32; 3],
    scale: i32,
) {
    let (r, t) = (rotation, position);
    let mut ge = GeometryEngine::default();
    ge.set_mode(2);
    ge.load_4x3(camera);
    ge.mult_4x3(&[
        r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], t[0], t[1], t[2],
    ]);
    ge.scale([scale; 3]);
    let file_attr = shadow.model.materials.first().map_or(0, |m| m.polygon_attr);
    let material = shadow.model.materials.first();
    let (dif_amb, spe_emi) = material.map_or((0x8000, 0), |m| {
        (m.light.diffuse_ambient.0, m.light.specular_emission.0)
    });
    // Deux passes `[CRA][CONFIRMÉ EXP-038]` (attributs relevés) : masque (dos seul, numéro 0)
    // puis ombre (deux faces, numéro 1) ; sans lampe, mode 3, alpha 15.
    for (faces, id) in [(1u32, 0u32), (3, 1)] {
        let attr = (file_attr & !0x3F1F_00FF) | (id << 24) | (15 << 16) | (faces << 6) | 0x30;
        let look = Look {
            attr,
            dif_amb,
            spe_emi,
        };
        play_one_shape(&mut ge, &shadow.model, |call| {
            sender.send(projection, shadow, call, look);
        });
    }
}

/// Comme [`render_list`], l'image avec sa notice haute définition ([`crate::hd::painted`]) : les
/// peintres de l'aventure.
pub(crate) fn paint_list(
    renderer: &mut Renderer,
    vram: &VideoMemory,
    list: &DrawList,
) -> crate::hd::Painted {
    crate::hd::painted(render_list(renderer, vram, list), list, vram)
}

/// Remplit l'image de `list` : tri de la liste dessinée (opaques par leur clé, translucides
/// dans l'ordre d'envoi), puis le rastériseur avec les registres de CRA et la mémoire vidéo
/// `vram`. Commun au combat ([`SoftwareScene::render`]) et à la scène de fin
/// (`crate::ending`).
pub fn render_list(renderer: &mut Renderer, vram: &VideoMemory, list: &DrawList) -> Image {
    let sent: Vec<Polygon> = list.polygons.iter().map(|a| a.polygon.clone()).collect();
    // Chaque polygone pris une fois, dans l'ordre du tri (`Option::take` : on le sort de sa
    // case sans le recopier).
    let order = sort_for_drawing(&sent, !list.auto_translucent_sort);
    let mut slots: Vec<Option<Polygon>> = sent.into_iter().map(Some).collect();
    let sorted: Vec<Polygon> = order.iter().filter_map(|&i| slots[i].take()).collect();
    let memory = TextureMemory::new(&vram.textures, &vram.palettes)
        .expect("mémoire vidéo aux tailles de la puce (VideoMemory)");
    let mut scene = Scene::new(&sorted, memory);
    scene.disp3dcnt = DISP3DCNT;
    scene.clear_color = CLEAR_COLOR;
    scene.clear_depth = CLEAR_DEPTH;
    renderer.render(&scene).image
}

#[cfg(test)]
mod detail_tests {
    use super::*;

    /// Les modèles du Garage en combat : chaque corps et chaque pièce de la ROM a les siens, morceau
    /// pour morceau, et ils tiennent en mémoire vidéo avec chaque arène.
    #[test]
    fn every_robo_and_arena_takes_the_detailed_models() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = Rom::from_bytes(bytes).expect("ROM");
        let names = |family: &str| -> Vec<String> {
            let folder = format!("perform/{family}/");
            rom.files()
                .filter_map(|f| f.path.strip_prefix(&folder)?.strip_suffix(".bin"))
                .map(str::to_owned)
                .collect()
        };
        let mut tried = 0;
        for family in ["body", "gun", "bomb", "pod", "leg"] {
            for name in names(family) {
                let mut loadout = Loadout::default();
                *match family {
                    "body" => &mut loadout.body,
                    "gun" => &mut loadout.gun,
                    "bomb" => &mut loadout.bomb,
                    "pod" => &mut loadout.pod,
                    _ => &mut loadout.legs,
                } = name.clone();
                let path = hadron_assets::body_model_path(&rom, &loadout.body).expect("corps");
                let mut vram = VideoMemory::new();
                let body = Drawable::load(&rom, &path, &mut vram).expect("modèle du combat");
                let detail = DetailedRobo::load(&rom, &loadout, &body.model, &mut vram);
                let detail = detail.unwrap_or_else(|e| panic!("{name} : {e:#}"));
                let faces = |m: &Model| m.pieces.len();
                assert_eq!(faces(&detail.body.model), faces(&body.model), "{name}");
                tried += 1;
            }
        }
        assert!(tried > 250, "{tried} équipements");
        let loadout = Loadout::default();
        for arena in names("stage") {
            let Ok(venue) = Venue::load(&rom, &arena) else {
                continue;
            };
            let Ok(mut scene) = SoftwareScene::load(&rom, &venue, &loadout) else {
                continue;
            };
            scene.load_detail(&rom, &venue, &loadout);
            assert!(scene.robos.iter().all(|r| r.detail.is_some()), "{arena}");
        }
    }
}
