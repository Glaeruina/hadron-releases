//! La scène de fin du combat dessinée par la puce imitée (Phase 9, EXP-041, pas B3b) : notre
//! Robo « de vitrine » (`model_hi`) posé seul dans l'arène, vu par la caméra de fin
//! (`hadron_sim::ending`).
//!
//! Image : le jeu sort la figurine de vitrine. Il pose d'abord le corps, animé par la pose de
//! fin ; en passant, il laisse des « crochets » à cinq os (coudes, dos, genoux). Puis chaque
//! pièce arrive et s'accroche par son os du même nom. Enfin l'arène est dessinée autour.
//!
//! Ce que fait le jeu `[CRA][code lu, EXP-041 pas B3b]` (`0x020F729C`, overlay 0) :
//! 1. le corps (`0x020F70BC`) : base = place du Robo (`R + 0x272C`) montée du décalage du
//!    bassin ([`pelvis_lift`]), rotation identité, échelle 1 ; son programme joué avec la
//!    pose ; son rappel (`0x020F8ED0`, `NODEDESC` moment C) range `jnt_hijiR` en case 30,
//!    `jnt_hijiL` en 29, `jnt_senaka` en 28, `jnt_hizaL` en 27, `jnt_hizaR` en 26, `jnt_base`
//!    en 25 ;
//! 2. le pistolet, la bombe, le pod, les jambes (`0x020F7004`…`0x020F6DE4`), base vide, au
//!    repos ; le rappel de chacun reprend la case de son os racine (`jnt_hijiR` 30, `jnt_hijiL`
//!    29, `jnt_senaka` 28, `jnt_hizaL` 27 et `jnt_hizaR` 26) ;
//! 3. l'arène (`0x02025DF4`), comme en combat.
//!
//! Matériaux du Robo : ceux des fichiers (quatre lampes, diffuse 25, ambiante 20), sans
//! repeinte (vérifié : juge `day1_fight_frames`, la scène de fin des cinq combats du jour 1
//! identique au jeu à chaque image, couleurs comprises) ; un numéro de polygone
//! par matériau, à la suite (corps 1 à 7, puis les pièces) `[CRA][CONFIRMÉ EXP-041 relevé 5]`
//! pour `SP_07` et les pièces Standard. Lampes : celles de la fiche de l'arène, la 0 seule
//! allumée `[CRA][CONFIRMÉ EXP-041 relevé 5]`.

use hadron_assets::{
    BACKGROUND_CONTROL, BACKGROUND_MAP_AT, BACKGROUND_TILES_AT, DirtLevels, EndLower,
    EndWordSprites, PartKind, VideoMemory, load_end_lower, load_end_word,
};
use hadron_formats::{AnimationBank, CellBank, Font, Model, read_animations};
use hadron_fx::geometry::{GeometryEngine, Matrix44};
use hadron_fx::light::{Lamp, aimed_light_vector};
use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};
use hadron_raster::engine2d::{Affine, Engine, Memory, Registers, Unit};
use hadron_raster::render::Renderer;
use hadron_rom::Rom;
use hadron_sim::bout::Verdict as BoutVerdict;
use hadron_sim::camera::IntroPath;
use hadron_sim::ending::{
    EndCamera, EndPose, Finale, Framing, Panel, Retry, Verdict, Word, end_pose_slot,
};
use hadron_sim::pose::Clip;
use hadron_sim::rewards::{self, Fight, Tables};

use crate::hud2d::Oam;
use crate::software::{
    BoneMove, DrawList, Drawable, Look, Sender, paint_list, play_program_hooked, with_alpha,
    with_lights_and_id,
};
use crate::text::{self, Align, Canvas, Pitch, Slate};
use crate::view::COMBAT_LENS;
use hadron_assets::Loadout;
use hadron_assets::Venue;

/// Les crochets du corps : l'os (par son nom) et la case où le rappel le range.
pub(crate) const BODY_HOOKS: [(&str, u8); 6] = [
    ("jnt_hijiR", 30),
    ("jnt_hijiL", 29),
    ("jnt_senaka", 28),
    ("jnt_hizaL", 27),
    ("jnt_hizaR", 26),
    ("jnt_base", 25),
];

/// Les pièces dans l'ordre du dessin, et les os qu'elles accrochent (nom, case reprise).
pub(crate) const PART_HOOKS: [(PartKind, &[(&str, u8)]); 4] = [
    (PartKind::Gun, &[("jnt_hijiR", 30)]),
    (PartKind::Bomb, &[("jnt_hijiL", 29)]),
    (PartKind::Pod, &[("jnt_senaka", 28)]),
    (PartKind::Legs, &[("jnt_hizaL", 27), ("jnt_hizaR", 26)]),
];

/// La hauteur du bassin pour laquelle les poses « hi » sont faites : 5,0
/// (`data_ov000_021153A8`, `0x5000`) ; 5,1875 en combat.
const REFERENCE_PELVIS: i32 = 0x5000;

/// Les numéros des os de `model` nommés dans `hooks`, avec leur case (un nom absent est
/// sauté, comme le `0x7FFF` de la table du jeu).
pub(crate) fn hooks_of(model: &Model, hooks: &[(&str, u8)]) -> Vec<(u8, u8)> {
    hooks
        .iter()
        .filter_map(|&(name, slot)| {
            let bone = model.bones.iter().position(|b| b.name == name)?;
            Some((u8::try_from(bone).ok()?, slot))
        })
        .collect()
}

/// Une pièce « hi » prête à dessiner : son modèle, ses os accrochés, le premier numéro de
/// polygone de ses matériaux.
struct HiPart {
    drawable: Drawable,
    hooks: Vec<(u8, u8)>,
    first_id: u32,
}

/// La scène de fin, prête à dessiner à chaque pas.
pub struct EndScene {
    arena: Drawable,
    body: Drawable,
    /// Les crochets du corps (os, case).
    body_hooks: Vec<(u8, u8)>,
    /// Le numéro de `jnt_base`, où le dessin à blanc lit la hauteur du bassin.
    pelvis_bone: Option<u8>,
    /// La hauteur de repos de `jnt_base` (`R + 0x278C`, 7,4397 pour `SP_07_H`).
    pelvis_rest: i32,
    parts: Vec<HiPart>,
    /// Les poses de la fiche `body_motion_hi` du corps, par case (animation et longueur en
    /// images ; `None` : case vide ou illisible), et celle qui joue ([`EndScene::select_pose`]).
    poses: Vec<Option<(Clip, u16)>>,
    pose: usize,
    lamps: [Lamp; 4],
    projection: [i32; 16],
    vram: VideoMemory,
    /// Le fond 2D de l'écran du haut (BG1), `None` s'il est introuvable.
    background: Option<Background>,
    /// Les sprites des quatre grands mots (`battle/btl_res.lz`), ceux qui se lisent.
    words: Vec<(Word, EndWordSprites)>,
    renderer: Renderer,
    /// Les textures de saleté du Robo pas encore versées en mémoire vidéo, et où en est le
    /// versement (copie, octets : déjà copiés, mis en file) : voir
    /// [`EndScene::stream_textures`].
    stream: Vec<StreamCopy>,
    streamed: (usize, usize),
    queued: (usize, usize),
    streaming: bool,
    /// Pour les juges : garder la liste des polygones du dernier dessin ([`EndScene::frame`]).
    pub keep_list: bool,
    pub last_list: Option<DrawList>,
}

impl EndScene {
    /// Charge la scène de fin du lieu `venue` : notre Robo `loadout` en modèles « hi », sali
    /// selon `dirt`, et toutes les poses de sa fiche `body_motion_hi` (la case 0 joue tant
    /// qu'une autre n'est pas choisie : [`EndScene::select_pose`]).
    pub fn load(
        rom: &Rom,
        venue: &Venue,
        loadout: &Loadout,
        dirt: &DirtLevels,
    ) -> anyhow::Result<Self> {
        let mut vram = VideoMemory::new();
        // Le Robo d'abord (ordre de chargement du jeu : corps, pièces), l'arène ensuite ; les
        // adresses en mémoire vidéo sont les nôtres (sans effet sur l'image).
        let body_path = hadron_assets::hi_body_model_path(rom, &loadout.body)?;
        let body = load_dirty(rom, &body_path, None, dirt, &mut vram)?;
        let mut next_id = 1 + body.model.materials.len() as u32;
        let mut parts = Vec::with_capacity(PART_HOOKS.len());
        for (kind, hooks) in PART_HOOKS {
            let sheet = match kind {
                PartKind::Gun => &loadout.gun,
                PartKind::Bomb => &loadout.bomb,
                PartKind::Pod => &loadout.pod,
                PartKind::Legs => &loadout.legs,
            };
            let path = hadron_assets::hi_part_model_path(rom, kind, sheet)?;
            let drawable = load_dirty(rom, &path, Some(kind), dirt, &mut vram)?;
            let first_id = next_id;
            next_id += drawable.model.materials.len() as u32;
            parts.push(HiPart {
                hooks: hooks_of(&drawable.model, hooks),
                drawable,
                first_id,
            });
        }
        let stream = queue_dirt_textures(&mut vram);
        let arena = Drawable::load(rom, &venue.model, &mut vram)?;

        // Les poses de la fiche, case par case (les poses de fin sont les cases 0 à 3).
        let names = hadron_assets::body_motion_hi_names(rom, &loadout.body)?;
        let poses = names
            .iter()
            .map(|name| {
                if name.is_empty() {
                    return None;
                }
                let bytes =
                    hadron_assets::plain_file(rom, &format!("model_hi/body_motion/{name}.nsbcalz"))
                        .ok()?;
                let animation = read_animations(&bytes).ok()?.into_iter().next()?;
                let clip = hadron_assets::clip_from(&animation, &bytes, &body.model.bones).ok()?;
                Some((clip, animation.frame_count))
            })
            .collect::<Vec<_>>();
        anyhow::ensure!(
            poses.first().is_some_and(Option::is_some),
            "{} : pas de pose de fin en case 0",
            loadout.body
        );

        let pelvis_bone = body
            .model
            .bones
            .iter()
            .position(|b| b.name == "jnt_base")
            .and_then(|i| u8::try_from(i).ok());
        let pelvis_rest = pelvis_bone
            .and_then(|i| body.model.bones[usize::from(i)].translation)
            .map_or(0, |t| t[1]);

        // Les lampes de la fiche de l'arène ; seule la 0 garde sa couleur.
        let stage_lamps = hadron_assets::load_stage_lamps(rom, &venue.name)?;
        let lamps = std::array::from_fn(|i| {
            let l = stage_lamps[i];
            let word = aimed_light_vector(i as u8, Vec3::from_raw(l.direction));
            let color = if i == 0 {
                l.color.map(|c| c.clamp(0, 31) as u8)
            } else {
                [0; 3]
            };
            Lamp::new(word, &Matrix44::IDENTITY, color)
        });
        let lens = Lens {
            sin: COMBAT_LENS.fov_sin,
            cos: COMBAT_LENS.fov_cos,
            aspect: COMBAT_LENS.aspect,
            near: COMBAT_LENS.near,
            far: COMBAT_LENS.far,
        };
        Ok(Self {
            arena,
            body_hooks: hooks_of(&body.model, &BODY_HOOKS),
            body,
            pelvis_bone,
            pelvis_rest,
            parts,
            poses,
            pose: 0,
            lamps,
            projection: perspective_w(&lens, Fx32::ONE),
            vram,
            renderer: Renderer::new(),
            stream,
            streamed: (0, 0),
            queued: (0, 0),
            streaming: false,
            keep_list: false,
            last_list: None,
            background: Background::load(rom, &venue.name)
                .inspect_err(|e| eprintln!("fond 2D de {} indisponible ({e:#})", venue.name))
                .ok(),
            words: [Word::Victory, Word::Defeat, Word::Draw, Word::Perfect]
                .into_iter()
                .filter_map(|w| Some((w, load_end_word(rom, w.file_name()).ok()?)))
                .collect(),
        })
    }

    /// L'écran du haut d'un pas de la scène de fin, en RGBA de 256 × 192 : la 3D de
    /// `draw_list` sur le fond de l'arène, par notre moteur 2D, avec les réglages `effects`
    /// et le grand mot `word` s'il est à l'écran `[CRA][CONFIRMÉ EXP-041]` (`end_frames.rs` :
    /// écrans entiers identiques au jeu). Sans fond, la 3D seule.
    pub fn frame(
        &mut self,
        camera: &EndCamera,
        pose: &EndPose,
        effects: TopEffects,
        word: Option<Word>,
    ) -> Vec<u8> {
        self.frame_shot(camera, pose, effects, word).0
    }

    /// Comme [`Self::frame`], avec la recette haute définition de l'écran (13.5).
    pub fn frame_shot(
        &mut self,
        camera: &EndCamera,
        pose: &EndPose,
        effects: TopEffects,
        word: Option<Word>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        let list = self.draw_list(camera, pose);
        let image = self.render(&list);
        if self.keep_list {
            self.last_list = Some(list);
        }
        let sprites = word.and_then(|w| self.words.iter().find(|(k, _)| *k == w).map(|(_, s)| s));
        match &self.background {
            Some(bg) => bg.compose(&image, effects, sprites),
            None => (image.to_rgba8(), None),
        }
    }

    /// Choisit la pose de la case `slot` de la fiche `body_motion_hi`
    /// (`hadron_sim::ending::end_pose_slot`) ; une case vide garde la pose d'avant (rend
    /// `false`).
    pub fn select_pose(&mut self, slot: usize) -> bool {
        let usable = self.poses.get(slot).is_some_and(Option::is_some);
        if usable {
            self.pose = slot;
        }
        usable
    }

    /// La pose qui joue et sa longueur (images).
    fn clip(&self) -> &Clip {
        &self.poses[self.pose]
            .as_ref()
            .expect("pose choisie chargée")
            .0
    }

    /// La longueur de la pose qui joue, en images.
    pub fn length(&self) -> u16 {
        self.poses[self.pose].as_ref().map_or(1, |p| p.1)
    }

    /// Le résultat d'animation de l'os `bone` du corps à l'horloge `clock` de la pose.
    fn body_move(&self, clock: Fx32) -> impl Fn(u8) -> BoneMove + '_ {
        let clip = self.clip();
        move |bone| BoneMove::Animated(clip.joint(usize::from(bone), clock.raw()))
    }

    /// Le décalage du bassin à l'horloge `clock` ([`pelvis_lift`]), 0 si la pose ne le
    /// demande pas (`Clip::rescale_pelvis`, le même drapeau qu'en combat : options de la
    /// piste n° 1, `0x0203314C` puis `0x02033130`).
    pub fn pelvis_lift(&self, clock: Fx32) -> i32 {
        let Some(pelvis) = self.pelvis_bone.filter(|_| self.clip().rescale_pelvis) else {
            return 0;
        };
        // Le dessin à blanc : base vide, le programme joué jusqu'à `jnt_base`.
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        let mut y = 0;
        play_program_hooked(
            &mut ge,
            &self.body.model,
            self.body_move(clock),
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

    /// Les polygones d'un pas de la scène de fin : la caméra `camera`, la pose `pose`.
    pub fn draw_list(&self, camera: &EndCamera, pose: &EndPose) -> DrawList {
        let mut sender = Sender::new(&self.lamps, "nous");
        // La caméra du pas (`CameraToGlb`) multipliée dans la projection (`GlbFlushP`), comme
        // en combat.
        let view_matrix = look_at(camera.eye, camera.up, camera.target);
        let mut view = GeometryEngine::default();
        view.set_mode(0);
        view.load_4x4(&self.projection);
        view.mult_4x3(&view_matrix);
        let flush_p = view.projection;

        // 1. Le corps : base = place + décalage du bassin, rotation identité, échelle 1.
        let clock = pose.clock;
        let lift = self.pelvis_lift(clock);
        let spot = camera.spot.raw();
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        ge.mult_4x3(&[
            4096,
            0,
            0,
            0,
            4096,
            0,
            0,
            0,
            4096,
            spot[0],
            spot[1] + lift,
            spot[2],
        ]);
        let body = &self.body;
        let hooks = &self.body_hooks;
        play_program_hooked(
            &mut ge,
            &body.model,
            self.body_move(clock),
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
                let look = hi_look(body, call.material, 1);
                sender.send(&flush_p, body, call, look);
            },
        );

        // 2. Les pièces : base vide (la reprise remplace leur os racine), au repos.
        for part in &self.parts {
            let mut ge2 = GeometryEngine::default();
            ge2.set_mode(2);
            ge2.identity();
            // Les cases rangées par le corps restent dans la pile de la puce.
            ge2.position_stack = ge.position_stack;
            ge2.vector_stack = ge.vector_stack;
            let drawable = &part.drawable;
            let hooks = &part.hooks;
            play_program_hooked(
                &mut ge2,
                &drawable.model,
                |bone| match hooks.iter().find(|(b, _)| *b == bone) {
                    Some(&(_, slot)) => BoneMove::Slot(slot),
                    None => BoneMove::Rest,
                },
                |_, visible| visible,
                |_, _| true,
                |call| {
                    let look = hi_look(drawable, call.material, part.first_id);
                    sender.send(&flush_p, drawable, call, look);
                },
            );
        }

        // 3. L'arène, comme en combat (base identité, sans lampe, numéro 2), au repos.
        sender.who = "arène";
        let arena = &self.arena;
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        play_program_hooked(
            &mut ge,
            &arena.model,
            |_| BoneMove::Rest,
            |_, visible| visible,
            |_, _| true,
            |call| {
                let material = &arena.model.materials[usize::from(call.material)];
                let attr = with_lights_and_id(material.polygon_attr, 0, 2);
                let look = Look {
                    attr: with_alpha(attr, u32::from(material.alpha())),
                    dif_amb: material.light.diffuse_ambient.0,
                    spe_emi: material.light.specular_emission.0,
                };
                sender.send(&flush_p, arena, call, look);
            },
        );
        sender.finish()
    }

    /// Notre mémoire vidéo des textures (pour les comparer à celle du jeu).
    pub fn video_memory(&self) -> &VideoMemory {
        &self.vram
    }

    /// Un tour de la file des textures de saleté : la tranche mise en file au tour d'avant est
    /// copiée en mémoire vidéo (`FrameEnd` : `NNS_GfdDoVramTransfer`), puis, si `queue`, une
    /// nouvelle tranche de [`STREAM_BUDGET`] octets est mise en file, dans l'ordre de la file du
    /// jeu, la dernière copie coupée s'il le faut (`VramCopyLargeQueueFlush`).
    pub fn stream_textures(&mut self, queue: bool, taken: usize) {
        if !self.streaming {
            return;
        }
        let target = std::mem::replace(&mut self.streamed, self.queued);
        self.copy_streamed(target, self.queued);
        if queue {
            let mut budget = STREAM_BUDGET.saturating_sub(taken);
            while budget > 0
                && let Some(copy) = self.stream.get(self.queued.0)
            {
                let n = (copy.game_len - self.queued.1).min(budget);
                budget -= n;
                self.queued = if self.queued.1 + n == copy.game_len {
                    (self.queued.0 + 1, 0)
                } else {
                    (self.queued.0, self.queued.1 + n)
                };
            }
        }
    }

    /// Le départ d'une fin : les zones des textures de saleté vidées, le versement repris au
    /// début de la file (les dessins hors d'une fin, eux, ont toutes leurs textures).
    pub fn begin_streaming(&mut self) {
        for copy in &self.stream {
            let memory = if copy.texels {
                &mut self.vram.textures
            } else {
                &mut self.vram.palettes
            };
            memory[copy.at..copy.at + copy.bytes.len()].fill(0);
        }
        self.streamed = (0, 0);
        self.queued = (0, 0);
        self.streaming = true;
    }

    /// Copie les octets de la file de `from` à `to` (copie, octets dans le compte du jeu).
    fn copy_streamed(&mut self, from: (usize, usize), to: (usize, usize)) {
        let mut at = from;
        while at < to {
            let Some(copy) = self.stream.get(at.0) else {
                break;
            };
            let end = if at.0 == to.0 { to.1 } else { copy.game_len };
            // Les octets du jeu [at.1, end) : les nôtres en sont le début (une palette du jeu
            // fait toujours 0x200 octets, la nôtre seulement ses couleurs).
            let ours = copy.bytes.len();
            let (lo, hi) = (at.1.min(ours), end.min(ours));
            let memory = if copy.texels {
                &mut self.vram.textures
            } else {
                &mut self.vram.palettes
            };
            memory[copy.at + lo..copy.at + hi].copy_from_slice(&copy.bytes[lo..hi]);
            at = (at.0 + 1, 0);
        }
    }

    /// L'image de `list` (256 × 192).
    pub fn render(&mut self, list: &DrawList) -> crate::hd::Painted {
        paint_list(&mut self.renderer, &self.vram, list)
    }
}

/// Le décalage du bassin `[CRA][code lu]` (`0x02032EE0`) : `y` = hauteur animée de `jnt_base`
/// (dessin à blanc), `rest` = sa hauteur de repos dans le modèle ;
/// `FX_Div(arrondi(y × rest), 5,0) − y`.
pub fn pelvis_lift(y: i32, rest: i32) -> i32 {
    let scaled = Fx32::from_raw(y).mul_round(Fx32::from_raw(rest));
    scaled.div(Fx32::from_raw(REFERENCE_PELVIS)).raw() - y
}

/// L'apparence d'un matériau du Robo « hi » : celle du fichier (lampes, peinture), son
/// numéro de polygone = `first_id` + son rang.
pub(crate) fn hi_look(drawable: &Drawable, material: u8, first_id: u32) -> Look {
    hi_look_id(drawable, material, first_id + u32::from(material))
}

/// Comme [`hi_look`], le numéro de polygone `id` donné (la réserve du Garage,
/// [`crate::poly_ids`]).
pub(crate) fn hi_look_id(drawable: &Drawable, material: u8, id: u32) -> Look {
    let m = &drawable.model.materials[usize::from(material)];
    Look {
        attr: with_lights_and_id(m.polygon_attr, m.polygon_attr & 0xF, id),
        dif_amb: m.light.diffuse_ambient.0,
        spe_emi: m.light.specular_emission.0,
    }
}

/// Le budget du versement des grosses copies vers la mémoire vidéo : `0x5000` octets par tour
/// (`VramCopyLargeQueueFlush`, à chaque fin de tour) `[CRA][code lu ; CONFIRMÉ EXP-073 :
/// vram_copies.lua]`.
pub const STREAM_BUDGET: usize = 0x5000;

/// L'ordre des textures du corps dans la file du jeu : celui de ses segments de saleté
/// (`EndRoboBodyColorsSetup` : segments 0, 1, 2, 3, 5, 7, 9) `[CRA][code lu ; hypothèse
/// vérifiée EXP-073 : SP_07, vram_copies.lua]`.
const BODY_QUEUE: [&str; 7] = [
    "tex_kubi",
    "tex_mune",
    "tex_kosi",
    "tex_kataL",
    "tex_kataR",
    "tex_momoL",
    "tex_momoR",
];

/// Une copie de la file des textures de saleté : ses octets, où les verser, sa taille dans le
/// compte du jeu.
#[derive(Clone, Debug)]
struct StreamCopy {
    texels: bool,
    at: usize,
    bytes: Vec<u8>,
    game_len: usize,
}

/// Les textures de saleté du Robo rangées dans `vram` (corps puis pièces, dans l'ordre de
/// chargement), mises en file comme le jeu (`EndRoboQueuePartLevelTexture` →
/// `QueueVramCopyLarge` : la texture, puis sa palette de `0x200` octets ; le corps dans l'ordre
/// de [`BODY_QUEUE`], chaque pièce dans l'ordre de son fichier). Le jeu les met en file pendant
/// le gel du chargement, puis les verse par tranches après la reprise
/// ([`EndScene::begin_streaming`]).
fn queue_dirt_textures(vram: &mut VideoMemory) -> Vec<StreamCopy> {
    let mut swapped = std::mem::take(&mut vram.swapped);
    let body = swapped
        .iter()
        .take_while(|s| BODY_QUEUE.contains(&s.name.as_str()))
        .count();
    swapped[..body].sort_by_key(|s| BODY_QUEUE.iter().position(|n| *n == s.name));
    let mut copies = Vec::with_capacity(2 * swapped.len());
    for s in swapped {
        for (texels, range, game_len) in [
            (true, s.texels.clone(), s.texels.len()),
            (false, s.palette.clone(), 0x200),
        ] {
            let memory = if texels {
                &mut vram.textures
            } else {
                &mut vram.palettes
            };
            let bytes = memory[range.clone()].to_vec();
            copies.push(StreamCopy {
                texels,
                at: range.start,
                bytes,
                game_len,
            });
        }
    }
    copies
}

/// Un modèle « hi » (corps : `part` = `None`) aux textures prises dans son archive de
/// saletés, au niveau de `dirt`, propre compris (le jeu n'emploie jamais les textures rangées
/// dans le modèle : [`hadron_assets::dirt_texture`]) ; une variante absente garde la texture du
/// modèle.
pub(crate) fn load_dirty(
    rom: &Rom,
    path: &str,
    part: Option<PartKind>,
    dirt: &DirtLevels,
    vram: &mut VideoMemory,
) -> anyhow::Result<Drawable> {
    Drawable::load_with(rom, path, vram, |_, name| {
        let level = dirt.of_texture(part, name);
        hadron_assets::dirt_texture(rom, path, name, level).ok()
    })
}

/// Les registres du moteur A pendant la scène de fin, relevés (`end_draw.lua`, lignes `B`)
/// `[CRA][CONFIRMÉ EXP-041]` : mode 0, BG0 = 3D, BG1 et sprites affichés (`DISPCNT` =
/// `0x00011318` ; en combat, mode 1) ; `BG0CNT` = `0x3882` comme en combat.
const END_DISPCNT: u32 = 0x0001_1318;
/// La place du grand mot : le centre de l'écran du haut (`0x020600D4` : x = 0x80000, y =
/// 0x60000 en fx32) `[CRA][code lu]`.
const WORD_X: i32 = 128;
const WORD_Y: i32 = 96;
const END_BG0CNT: u16 = 0x3882;

/// Les registres du moteur B pendant la scène de fin, relevés (`end_bottom.lua`, lignes `R`)
/// `[CRA][CONFIRMÉ EXP-041]` : mode 2, BG0 et sprites affichés (`DISPCNT` B = `0x80211112` ;
/// BG2 s'y ajoute avec le panneau, palier C) ; `BG0CNT` = `0x0007` (priorité 3, tuiles en
/// `0x4000`, carte en 0, 16 couleurs, 256 × 256).
const LOWER_DISPCNT: u32 = 0x8021_1112;
const LOWER_BG0CNT: u16 = 0x0007;

/// Le panneau des résultats (EXP-041, pas C3a) `[CRA][code lu ; CONFIRMÉ relevé 8]` : le
/// cadre sur BG2, fond affine (`BG2CNT` = `0x4112` : priorité 2, tuiles au bloc 4, carte au
/// bloc 1, 256 × 256), allumé dans `DISPCNT` B (bit 10) tant que le cadre est ouvert ; mêlé à
/// moitié au logo et aux sprites (`BLDCNT` B = `0x3144`, `BLDALPHA` B = `0x0808`, réglés à la
/// création du panneau, `0x0203C794`).
const LOWER_BG2CNT: u16 = 0x4112;
const LOWER_BG2_ON: u32 = 0x0400;
const LOWER_BLDCNT: u16 = 0x3144;
const LOWER_BLDALPHA: u16 = 0x0808;

/// Les cellules du panneau dans `obj_s.NCER` (rôles retrouvés en rendant les cellules) : rangs
/// S à D (1 à 5), étiquettes HP, TIME, COMBO (6 à 8), « Cash / Exp » (9), « PERFECT » (11),
/// « BATTLE RESULTS » (12), chiffres 0 à 9 (21 à 30).
const CELL_RANK: usize = 1;
const CELL_LABEL: usize = 6;
const CELL_GAIN: usize = 9;
const CELL_ILLEGAL: usize = 10;
const CELL_PERFECT: usize = 11;
const CELL_TITLE: usize = 12;
const CELL_DIGIT: usize = 21;
/// La hauteur des lignes HP, TIME, COMBO (`0x0200F2E8`), et les colonnes : étiquette, rang.
const ROW_Y: [i32; 3] = [36, 64, 92];
const LABEL_X: i32 = 72;
const RANK_X: i32 = 176;

/// La première case de l'OAM des textes du panneau.
const TEXT_FIRST: usize = 48;
/// La première tuile des textes (unités de 128 octets), palette 1, priorité 1 (relevé 8).
const TEXT_TILE: usize = 0x368;

/// Les boîtes de l'argent et de l'expérience, `(x, y, largeur)`, 16 pixels de haut, dans la
/// langue de l'argent (`hadron_sim::adventure::scene::money_language`) :
/// - le jeu USA (`EndPanelMoneyExpText`, `0x0200E704`) `[CRA][code lu ; CONFIRMÉ relevé 8]` :
///   l'argent en (112 ; 138), 80 de large ; l'expérience en (216 ; 138), 32 ;
/// - la ROM Europe (`0x0200E71C`) `[CRA][code lu, ROM Europe ; jamais relevé]` : l'argent en
///   (112 ; 136), 72 ; l'expérience en y = 136, 24 de large, x = 204 en français, allemand et
///   espagnol, 224 en anglais et en italien (un `switch` sur la langue de la console,
///   `0x02040494`).
fn money_exp_boxes() -> [(i32, i32, u32); 2] {
    match hadron_sim::adventure::scene::money_language() {
        0 => [(112, 138, 80), (216, 138, 32)],
        lang => [
            (112, 136, 72),
            (if matches!(lang, 2 | 3 | 5) { 204 } else { 224 }, 136, 24),
        ],
    }
}

/// Les morceaux (sprites) des deux boîtes, leur place et leur largeur : la boîte de
/// l'expérience commence une tuile après celle de l'argent (`TextSlotOpenNext`).
fn money_exp_strips() -> [(Vec<Slate>, (i32, i32), u32); 2] {
    let [(mx, my, mw), (ex, ey, ew)] = money_exp_boxes();
    let exp_tile = text::next_box_tile(TEXT_TILE, mw, 16);
    [
        (text::strip(mw, TEXT_TILE), (mx, my), mw),
        (text::strip(ew, exp_tile), (ex, ey), ew),
    ]
}

/// Écrit l'argent (calé à droite, `$x.xx` ou, en Europe, `638 ¢`) et l'expérience (`%3d`, calé
/// à gauche) que montre `panel` dans la mémoire des sprites `vram` (voir [`crate::text`]), en
/// mode fixe, chacun dans sa boîte ([`money_exp_boxes`]).
pub fn write_panel_texts(vram: &mut [u8], font: &Font, panel: &Panel) {
    let (cash, exp) = panel.shown_gain();
    let [(money_slates, _, money_w), (exp_slates, _, exp_w)] = money_exp_strips();
    let money_canvas = Canvas {
        width: money_w,
        height: 16,
        slates: &money_slates,
        ink: text::INK,
        unit: text::TILE_UNIT,
    };
    money_canvas.write(vram, font, &text::money(cash), Pitch::Fixed, Align::Right);
    let exp_canvas = Canvas {
        width: exp_w,
        height: 16,
        slates: &exp_slates,
        // Pièces illégales : l'expérience en couleur 2 (`0x0200E7B8`–`0x0200E7F8`).
        ink: if panel.results.illegal { 2 } else { text::INK },
        unit: text::TILE_UNIT,
    };
    exp_canvas.write(vram, font, &format!("{exp:3}"), Pitch::Fixed, Align::Left);
}

/// Les attributs d'OAM des sprites des textes (cases 48 et suivantes) : ceux des morceaux des
/// deux boîtes, palette 1, priorité 1.
fn money_exp_sprites() -> Vec<[u16; 3]> {
    money_exp_strips()
        .iter()
        .flat_map(|(slates, at, _)| text::strip_sprites(slates, *at, 1, 1))
        .collect()
}

/// Le panneau « TRY AGAIN? » (EXP-041, pas C3d) `[CRA][code lu ; CONFIRMÉ relevé 8]` : les
/// boutons « No » (80 ; 128) et « Yes » (176 ; 128), sombres (cellules 13, 15) ou verts (14,
/// 16) selon le choix ; le curseur posé sur le bouton choisi, animé par la séquence 0
/// (« cur_idol ») d'`obj_s.NANR`, même après la validation : la séquence 1 (« cur_decide »)
/// n'est prise que si l'effet de la validation rend 4, et il rend 2 (EXP-070).
const RETRY_NO: (i32, i32) = (80, 128);
const RETRY_YES: (i32, i32) = (176, 128);
const CELL_NO: usize = 13;
const CELL_YES: usize = 15;
const CURSOR_WAITING: usize = 0;

/// Le texte « TRY AGAIN? » : rectangle (12 ; 64) de 232 × 64 (quatre lignes imposées,
/// `0x020523F4`), centré (`08 "CT"`), avance proportionnelle, couleur 8 ; rangé en 6 sprites
/// à partir de la tuile `0x368` (relevé 8 : cases 48 à 53 de l'OAM).
const RETRY_SLATES: [Slate; 6] = [
    Slate {
        x: 0,
        y: 0,
        columns: 8,
        rows: 8,
        tile: 0x368,
    },
    Slate {
        x: 64,
        y: 0,
        columns: 8,
        rows: 8,
        tile: 0x378,
    },
    Slate {
        x: 128,
        y: 0,
        columns: 8,
        rows: 8,
        tile: 0x388,
    },
    Slate {
        x: 192,
        y: 0,
        columns: 4,
        rows: 8,
        tile: 0x398,
    },
    Slate {
        x: 224,
        y: 0,
        columns: 1,
        rows: 4,
        tile: 0x3A0,
    },
    Slate {
        x: 224,
        y: 32,
        columns: 1,
        rows: 4,
        tile: 0x3A1,
    },
];
const RETRY_TEXT_SPRITES: [[u16; 3]; 6] = [
    [0x0040, 0xC00C, 0x1768],
    [0x0040, 0xC04C, 0x1778],
    [0x0040, 0xC08C, 0x1788],
    [0x8040, 0xC0CC, 0x1798],
    [0x8040, 0x40EC, 0x17A0],
    [0x8060, 0x40EC, 0x17A1],
];

/// Écrit « TRY AGAIN? » (`text`) dans la mémoire des sprites `vram`.
pub fn write_retry_text(vram: &mut [u8], font: &Font, text: &str) {
    let canvas = Canvas {
        width: 232,
        height: 64,
        slates: &RETRY_SLATES,
        ink: text::INK,
        unit: text::TILE_UNIT,
    };
    canvas.write(vram, font, text, Pitch::Proportional, Align::Center);
}

/// La cellule d'une séquence d'animation au temps `time` (en images, la séquence bouclée).
pub(crate) fn animated_cell(
    animations: &AnimationBank,
    sequence: usize,
    time: u32,
) -> Option<usize> {
    let frames = &animations.sequences.get(sequence)?.frames;
    let total: u32 = frames.iter().map(|f| u32::from(f.duration)).sum();
    let mut t = if total == 0 { 0 } else { time % total };
    for f in frames {
        if t < u32::from(f.duration) {
            return Some(usize::from(f.element.cell()));
        }
        t -= u32::from(f.duration);
    }
    None
}

/// L'OAM du moteur B pour le panneau « TRY AGAIN? » `retry` : curseur, « No », « Yes » à
/// partir de la case 0, le texte en cases 48 à 53.
pub fn retry_oam(lower: &EndLower, retry: &Retry) -> Oam {
    let mut oam = Oam::default();
    if !retry.shown() {
        return oam;
    }
    let cell = |n: usize| lower.cells.cells.get(n);
    let (yes, decided) = retry.drawn;
    let (cx, cy) = if yes { RETRY_YES } else { RETRY_NO };
    // La pulsation de la validation : le curseur et le bouton choisi, mis à l'échelle (un
    // groupe affine chacun, sans double taille).
    let scale = decided
        .then(|| {
            retry
                .pulse
                .flatten()
                .and_then(crate::title_menu::pulse_scale)
        })
        .flatten();
    let draw =
        |oam: &mut Oam, c: &hadron_formats::Cell, (x, y): (i32, i32), pulsing: bool| match scale {
            Some(s) if pulsing => {
                let (inverse, direct) = crate::hud2d::affine_matrices(0, s, s);
                let group = oam.add_group(inverse);
                if group != crate::hud2d::NO_GROUP {
                    oam.draw_cell_matrix_normal_size(c, x, y, direct, group);
                }
            }
            _ => oam.draw_cell(c, x, y),
        };
    oam.begin(0, TEXT_FIRST);
    if let Some(c) = animated_cell(&lower.animations, CURSOR_WAITING, retry.cursor).and_then(cell) {
        draw(&mut oam, c, (cx, cy), true);
    }
    let (no, yes_cell) = (CELL_NO + usize::from(!yes), CELL_YES + usize::from(yes));
    if let Some(c) = cell(no) {
        draw(&mut oam, c, RETRY_NO, !yes);
    }
    if let Some(c) = cell(yes_cell) {
        draw(&mut oam, c, RETRY_YES, yes);
    }
    oam.finish();
    for (entry, attributes) in oam.entries[TEXT_FIRST..].iter_mut().zip(RETRY_TEXT_SPRITES) {
        entry[..3].copy_from_slice(&attributes);
    }
    oam
}

/// Les registres du cadre qui s'ouvre, au compteur `c` (2 à 10) `[CRA][code lu ; CONFIRMÉ
/// relevé 8]` (`0x0203B03C`, puis `0x0206C2E0`) : le poids `t = ease(c, 10)`, son inverse
/// `m = FX_Inv(t)` (t au moins `0x21`, m borné à [−0x80000 ; 0x7FFFF]), une matrice diagonale
/// `m` centrée en (128 ; 96) : `PA = PD = m >> 4`, `X = (128 × 4096 − 128 m) >> 4`, `Y` de même
/// avec 96. Image : la loupe qui montre le cadre petit, puis à sa taille.
pub fn panel_opening(c: i32) -> Affine {
    frame_opening(c, 10)
}

/// Comme [`panel_opening`], pour un effet de durée `total` (le menu de pause : 5, EXP-064).
pub fn frame_opening(c: i32, total: i32) -> Affine {
    let t = hadron_sim::ending::ease(c, total).max(0x21);
    let m = Fx32::from_raw(t).inv().raw().clamp(-0x8_0000, 0x7_FFFF);
    Affine {
        pa: (m >> 4) as i16,
        pb: 0,
        pc: 0,
        pd: (m >> 4) as i16,
        x: ((128 << 12) - 128 * m) >> 4,
        y: ((96 << 12) - 96 * m) >> 4,
    }
}

/// L'OAM du moteur B pour le panneau `panel` (voir [`Panel`]) : dans l'ordre relevé, titre,
/// étiquettes, rangs, « Cash / Exp », mention, chiffres du COMBO, à partir de la case 0 ; les
/// textes en cases 48 à 51 ; les paramètres affines du groupe 0 (la mention agrandie).
pub fn panel_oam(cells: &CellBank, panel: &Panel) -> Oam {
    let mut oam = Oam::default();
    let rows = panel.rows();
    if rows == 0 {
        return oam;
    }
    let cell = |n: usize| cells.cells.get(n);
    oam.begin(0, TEXT_FIRST);
    if let Some(c) = cell(CELL_TITLE) {
        oam.draw_cell(c, 128, 16);
    }
    for (row, &y) in ROW_Y.iter().enumerate().take(rows) {
        if let Some(c) = cell(CELL_LABEL + row) {
            oam.draw_cell(c, LABEL_X, y);
        }
    }
    let ranks = [panel.results.hp_rank, panel.results.time_rank];
    for (rank, &y) in ranks.iter().zip(&ROW_Y).take(rows) {
        if let Some(c) = cell(CELL_RANK + usize::from(*rank)) {
            oam.draw_cell(c, RANK_X, y);
        }
    }
    if let Some(c) = cell(CELL_GAIN) {
        oam.draw_cell(c, 128, 144);
    }
    let mention = if panel.results.illegal {
        CELL_ILLEGAL
    } else {
        CELL_PERFECT
    };
    if let (Some(scale), Some(c)) = (panel.mention_scale(), cell(mention)) {
        oam.draw_cell_scaled(c, 128, 116, scale);
        let p = (Fx32::from_raw(scale).inv().raw() >> 4) as u16;
        oam.entries[0][3] = p;
        oam.entries[1][3] = 0;
        oam.entries[2][3] = 0;
        oam.entries[3][3] = p;
    }
    if rows == 3 {
        // Le nombre du COMBO (`0x0200E878`) : 1 à 4 chiffres sans zéros de tête, le k-ième en
        // x = 176 − 8 n + 16 k + 8.
        let digits: Vec<usize> = panel
            .results
            .combo
            .min(9999)
            .to_string()
            .bytes()
            .map(|b| usize::from(b - b'0'))
            .collect();
        let n = digits.len() as i32;
        for (k, d) in digits.iter().enumerate() {
            if let Some(c) = cell(CELL_DIGIT + d) {
                oam.draw_cell(c, RANK_X - 8 * n + 16 * k as i32 + 8, ROW_Y[2]);
            }
        }
    }
    oam.finish();
    for (entry, attributes) in oam.entries[TEXT_FIRST..]
        .iter_mut()
        .zip(money_exp_sprites())
    {
        entry[..3].copy_from_slice(&attributes);
    }
    oam
}

/// `SetWindowsEnableB(3)` : les fenêtres 0 et 1 du moteur B (`DISPCNT`, bits 13 et 14).
const MISSION_WINDOWS_ON: u32 = 0x6000;
/// Les cellules des deux grands mots d'une mission dans `obj_s.NCER` : « MISSION » et
/// « COMPLETE » (`0x11`, `0x12`), « MISSION » et « FAILED » (`0x13`, `0x14`).
const CELL_MISSION_WON: usize = 0x11;
const CELL_MISSION_FAILED: usize = 0x13;

/// L'OAM du moteur B pour le panneau d'une mission : le titre, « Cash / Exp », les deux grands
/// mots à leur place du tour, à partir de la case 0 ; les textes en cases 48 à 51.
pub fn mission_oam(cells: &CellBank, mission: &hadron_sim::ending::MissionPanel) -> Oam {
    let mut oam = Oam::default();
    if !mission.shown {
        return oam;
    }
    let cell = |n: usize| cells.cells.get(n);
    oam.begin(0, TEXT_FIRST);
    if let Some(c) = cell(CELL_TITLE) {
        oam.draw_cell(c, 128, 16);
    }
    if let Some(c) = cell(CELL_GAIN) {
        oam.draw_cell(c, 128, 144);
    }
    let first = if mission.won {
        CELL_MISSION_WON
    } else {
        CELL_MISSION_FAILED
    };
    for (n, word) in mission.words.iter().enumerate() {
        if let Some(c) = cell(first + n) {
            // (La place arrondie au pixel, comme les sprites du Garage.)
            oam.draw_cell(c, (word.pos.0 + 0x800) >> 12, (word.pos.1 + 0x800) >> 12);
        }
    }
    oam.finish();
    for (entry, attributes) in oam.entries[TEXT_FIRST..]
        .iter_mut()
        .zip(money_exp_sprites())
    {
        entry[..3].copy_from_slice(&attributes);
    }
    oam
}

/// L'écran du bas de la scène de fin (RGBA 256 × 192) : le logo défilé de `[x, y]`, le panneau
/// des résultats `panel` s'il est parti, sous la luminosité `master_bright` (le registre :
/// vers le blanc à l'arrivée, vers le noir à la sortie, `Finale::master_bright`).
fn lower_screen(
    lower: &EndLower,
    [x, y]: [u16; 2],
    master_bright: u16,
    panel: Option<&Panel>,
    retry: Option<&Retry>,
    soul: Option<&EndSoul>,
) -> Vec<u8> {
    let mut registers = Registers {
        dispcnt: LOWER_DISPCNT,
        master_bright,
        bldcnt: LOWER_BLDCNT,
        bldalpha: LOWER_BLDALPHA,
        ..Registers::default()
    };
    registers.bgcnt[0] = LOWER_BG0CNT;
    registers.bgcnt[2] = LOWER_BG2CNT;
    registers.hofs[0] = x;
    registers.vofs[0] = y;
    let mut oam = Oam::default();
    let mut obj_vram = std::borrow::Cow::Borrowed(&lower.obj_vram[..]);
    let mut bg_vram = &lower.bg_vram;
    if let Some(panel) = panel {
        // (Le cadre d'une mission ratée entièrement refermé, compteur 0 : la couche est cachée.)
        if panel.opening() > 0 {
            registers.dispcnt |= LOWER_BG2_ON;
        }
        registers.affine[0] = panel_opening(panel.opening());
        if let Some(mission) = &panel.mission {
            bg_vram = &lower.mission_bg_vram;
            oam = mission_oam(&lower.cells, mission);
            if mission.shown {
                write_panel_texts(obj_vram.to_mut(), &lower.font, panel);
                // `EndPanelMissionWordsShow` : deux fenêtres sur les bords de l'écran (x 0 à 8
                // et 248 à 255, y 0 à 152), où les sprites ne passent pas : les deux mots y
                // entrent coupés.
                registers.dispcnt |= MISSION_WINDOWS_ON;
                registers.win_h = [0x0008, 0xF8FF];
                registers.win_v = [0x0098, 0x0098];
                registers.winin = 0x2525;
                registers.winout = 0x0035;
            }
        } else {
            oam = panel_oam(&lower.cells, panel);
            if panel.rows() > 0 {
                write_panel_texts(obj_vram.to_mut(), &lower.font, panel);
            }
        }
    }
    if let Some(retry) = retry {
        registers.dispcnt |= LOWER_BG2_ON;
        registers.affine[0] = panel_opening(retry.opening());
        bg_vram = &lower.retry_bg_vram;
        oam = retry_oam(lower, retry);
        if retry.shown() {
            write_retry_text(obj_vram.to_mut(), &lower.font, &lower.retry_text);
        }
    }
    let mut palette = vec![0u8; 0x400];
    for (i, c) in lower
        .palette
        .iter()
        .chain(&lower.obj_palette)
        .take(512)
        .enumerate()
    {
        palette[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
    }
    // La jauge de Fusion pure : ses quatre rangs de palette (le gris qui pulse), ses sprites,
    // rangés en tête, devant ceux du panneau : le jeu la dessine avant eux `[CRA][code lu]`.
    if let Some(soul) = soul {
        let rows = 32 * END_SOUL.1..32 * (END_SOUL.1 + 4);
        palette[0x200..][rows.clone()].copy_from_slice(&soul.palette[rows]);
        oam.prepend_with((0, 128), |head| soul.panel.draw(&soul.art.soul, head));
    }
    let oam = oam.to_bytes();
    Engine {
        unit: Unit::B,
        enabled: true,
        registers,
        memory: Memory {
            palette: &palette,
            oam: &oam,
            bg_vram,
            obj_vram: &obj_vram,
            bg_ext_palettes: &[],
            obj_ext_palettes: &lower.obj_ext_palettes,
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8()
}

/// Les réglages de l'écran du haut qui changent pendant la scène de fin (relevés, lignes `B`
/// d'`end_draw.lua`) : la luminosité maître (`0x4000 | n` vers le blanc au retour du blanc,
/// puis 0) et le mélange alpha (0 au début ; `BLDCNT` = `0x0340`, `BLDALPHA` de `0x1F00` à
/// `0x001F` quand le grand mot apparaît en fondu). Le mélange touche aussi les bords
/// anticrénelés de la 3D, mêlés au fond quand BG1 est seconde cible `[DS][SOURCE GBATEK]`
/// (`end_frames.rs`, image 4751). Qui les écrit et quand : palier C.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopEffects {
    pub master_bright: u16,
    pub bldcnt: u16,
    pub bldalpha: u16,
}

/// Le fond 2D de l'arène sur BG1, rangé comme en combat (tuiles, carte, couleurs ;
/// `hadron_assets::load_stage_background`). Il ne défile pas pendant la scène de fin : seul le
/// défilement 0 colle aux captures (`end_frames.rs`), quand la règle du combat (angle de la
/// caméra) aurait donné 126 puis 256 `[CRA][CONFIRMÉ EXP-041]` ; qui l'écrit : `[INCONNU]`.
struct Background {
    bg_vram: Vec<u8>,
    palette: Vec<u8>,
}

impl Background {
    fn load(rom: &Rom, stage: &str) -> anyhow::Result<Self> {
        let bg = hadron_assets::load_stage_background(rom, stage)?;
        let mut bg_vram = vec![0u8; 0x10000];
        let (t, m) = (BACKGROUND_TILES_AT, BACKGROUND_MAP_AT);
        bg_vram[t..t + bg.tiles.len()].copy_from_slice(&bg.tiles);
        bg_vram[m..m + bg.map.len()].copy_from_slice(&bg.map);
        let mut palette = vec![0u8; 0x400];
        for (i, c) in bg.palette.iter().enumerate() {
            palette[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        Ok(Self { bg_vram, palette })
    }

    /// `image` sur BG0, le fond sur BG1 sans défilement, les réglages `effects`.
    /// `word` : les sprites du grand mot, sa cellule 0 posée au centre de l'écran (128 ; 96 :
    /// `0x020600D4` règle sa place) par le collage des cellules (`DrawCell`, chaque OBJ garde
    /// ses attributs du NCER) ; tuiles à l'octet 0 de la mémoire des sprites, couleurs en
    /// palette des sprites.
    fn compose(
        &self,
        image: &crate::hd::Painted,
        effects: TopEffects,
        word: Option<&EndWordSprites>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        let mut registers = Registers {
            dispcnt: END_DISPCNT,
            master_bright: effects.master_bright,
            bldcnt: effects.bldcnt,
            bldalpha: effects.bldalpha,
            ..Registers::default()
        };
        registers.bgcnt[0] = END_BG0CNT;
        registers.bgcnt[1] = BACKGROUND_CONTROL;
        let mut sprites = Oam::default();
        let mut palette = self.palette.clone();
        if let Some(cell) = word.and_then(|w| w.cells.cells.first()) {
            sprites.begin(0, 128);
            sprites.draw_cell(cell, WORD_X, WORD_Y);
            sprites.finish();
        }
        if let Some(w) = word {
            for (i, c) in w.palette.iter().take(256).enumerate() {
                palette[0x200 + 2 * i..0x200 + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        let oam = sprites.to_bytes();
        let engine = Engine {
            unit: Unit::A,
            enabled: true,
            registers,
            memory: Memory {
                palette: &palette,
                oam: &oam,
                bg_vram: &self.bg_vram,
                obj_vram: word.map_or(&[][..], |w| &w.tiles),
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            },
            layer3d: None,
        };
        let (shown, recipe) = crate::hd::shot(engine, Some(image));
        // Au large (13.6) : le fond de l'arène jusque dans les bandes des côtés, comme en combat.
        let recipe = recipe.map(|recipe| {
            if !crate::hd::wide() {
                return recipe;
            }
            let mut recipe = std::sync::Arc::unwrap_or_clone(recipe);
            recipe.back_wide = Some(crate::software::panorama(engine));
            std::sync::Arc::new(recipe)
        });
        (shown, recipe)
    }
}

/// La fin du combat dans le client : la scène de fin préparée avec le combat, puis jouée
/// image par image à partir du verdict (`hadron_sim::ending::Finale` : blanc tenu, pas de la
/// scène, retour du blanc).
///
/// Image : le décor de la photo de fin est monté en coulisse avant le combat ; au verdict, on
/// tire le rideau blanc, on choisit la pose, et la caméra part sur son rail.
///
/// Vérifié contre le jeu image par image (`tests/end_timeline.rs`, relevé 6) : 327 écrans du
/// haut sur 336 identiques au pixel près, du blanc tenu jusqu'à 170 images après le verdict,
/// victoire et défaite (les 9 autres : les premières images de la scène, voir le test).
///
/// Ce que le client simplifie : il montre une image sur deux (un pas de combat dure deux
/// images), chacune identique à celle du jeu ; la saleté des pièces est celle d'un Robo propre
/// (le combat salit pourtant les pièces, EXP-041 relevé 5 : [`Ending::load`] la reçoit) ;
/// l'écran du bas reste vide sous la luminosité (le logo qui défile et le panneau des
/// résultats : palier C).
pub struct Ending {
    pub scene: EndScene,
    /// Ce qui a servi à préparer `scene`, pour la refaire si la saleté a changé pendant le
    /// combat ([`Ending::set_dirt`]).
    venue: Venue,
    loadout: Loadout,
    dirt: DirtLevels,
    /// Les rails de la caméra de fin, nommés par la fiche de l'arène : victoire, défaite.
    victory: Option<IntroPath>,
    down: Option<IntroPath>,
    spot: Vec3,
    framing: Framing,
    /// La fin en cours (après le verdict).
    run: Option<Run>,
    /// Le fond de l'écran du bas (le logo), `None` s'il est introuvable.
    lower: Option<EndLower>,
    /// Le barème des récompenses (classe 1 : celle de nos relevés), `None` s'il est illisible.
    rewards: Option<Tables>,
    /// Une mission (12.5) : ses conditions. La fin prend alors le panneau aux deux grands mots
    /// (`hadron_sim::ending::MissionPanel`) et la prime imposée par la mission.
    pub mission: Option<rewards::Conditions>,
    /// La reprise interdite (12.5, la survie : le genre 2 de la scène de fin) : une défaite
    /// n'ouvre pas « TRY AGAIN? ».
    pub no_retry: bool,
    /// Un combat d'arcade (12.5) : son panneau de score sur l'écran du bas, à la place du
    /// bulletin et de « TRY AGAIN? ».
    pub arcade: Option<ArcadeEnding>,
    /// La jauge de Fusion pure de la série (12.5, la survie), sous le bulletin.
    soul: Option<EndSoul>,
}

/// Ce qu'un combat d'arcade donne à sa scène de fin (`EndSceneMain`, genre 5) : de quoi calculer
/// et dessiner le panneau de score, puis le panneau lui-même, une fois le verdict tombé.
pub struct ArcadeEnding {
    pub set: std::sync::Arc<crate::arcade_scene::ArcadeArtSet>,
    /// Le parcours (depuis 0), la durée d'un combat de sa fiche (secondes), le nombre de pièces
    /// illégales que nous portons.
    pub course: usize,
    pub time_limit: i32,
    pub illegal: usize,
    /// La jauge de la série que le panneau montre (Fusion débloquée), sinon `None`.
    pub gauge: Option<i32>,
    /// Le panneau de la fin en cours, et le score qu'il affiche (lu par la séance d'arcade).
    panel: Option<Box<crate::arcade_scene::ArcadeEndPanelScene>>,
    pub score: Option<hadron_sim::arcade::FightScore>,
    /// Le panneau tel que l'écran le montre : celui du tour d'avant (voir [`arcade_tour`]) ;
    /// `None` avant, l'écran du bas reste au blanc du verdict.
    shown: Option<Box<crate::arcade_scene::ArcadeEndPanelScene>>,
}

impl ArcadeEnding {
    pub fn new(
        set: std::sync::Arc<crate::arcade_scene::ArcadeArtSet>,
        course: usize,
        time_limit: i32,
        illegal: usize,
    ) -> Self {
        Self {
            set,
            course,
            time_limit,
            illegal,
            gauge: None,
            panel: None,
            score: None,
            shown: None,
        }
    }
}

/// Le tour du panneau de l'arcade, après un pas de la scène (`EndSceneMain`, genre 5) : lancé
/// quand la scène atteint son état 5 (`ArcadeEndPanelStart`), mis à jour avec A si elle a déjà
/// été appuyée (`ArcadeEndPanelUpdate`), puis la scène lit A (`Finale::arcade_close`).
///
/// L'écran montre chaque tour du panneau un tour plus tard (ses registres et ses sprites partent
/// au matériel au tour suivant) `[CRA][CONFIRMÉ EXP-074 : la glissade de « GAME OVER »
/// d'arcade_garage, sautée par A, et celle d'arcade_lost, laissée finir]`.
fn arcade_tour(arcade: &mut Option<ArcadeEnding>, finale: &mut Finale) {
    let (Some(arcade), Some(state)) = (arcade.as_mut(), finale.arcade) else {
        return;
    };
    let Some(panel) = arcade.panel.as_mut() else {
        return;
    };
    if finale.steps > 1 {
        arcade.shown = Some(panel.clone());
    }
    if state.started {
        panel.panel.start();
    }
    // Les effets du panneau avancent des images écoulées (`BgEffectStepBoth(−1)`, bornées par
    // `FrameTickUpdate`).
    let done = panel.tour(&arcade.set, state.skip, finale.last_elapsed.clamp(1, 11));
    for &n in &panel.panel.sounds {
        finale
            .sounds
            .push(hadron_sim::sound::SoundRequest::Screen(n));
    }
    finale.arcade_close(done);
}

/// La jauge de Fusion pure sur l'écran du bas de la scène de fin (`EndPanelCreate` :
/// `SoulPanelCreate`, ses palettes depuis le rang 10, en bas de l'écran) `[CRA][code lu ;
/// CONFIRMÉ EXP-073 : captures de surv_lost, surv_win]`.
///
/// Image : la jauge du combat, recopiée sous le bulletin. Elle part de ce que le combat a
/// laissé, puis, quand le bulletin s'ouvre, monte d'un cran par tour jusqu'à la jauge d'après
/// les gains.
pub struct EndSoul {
    art: std::sync::Arc<hadron_assets::stairs_screen::SurviveHudArt>,
    panel: crate::survive_panel::SoulPanel,
    /// La jauge d'après les gains (`ModeRatingGet` au départ du panneau) : la cible de la montée.
    target: i32,
    /// La palette standard des sprites où la jauge écrit (ses rangs seuls servent).
    palette: Vec<u8>,
    started: bool,
    /// Le saut vu au pas d'avant : la valeur finale paraît à ce pas-ci, avec le panneau sauté.
    settle_due: bool,
}

/// Les tuiles de la jauge (`MessageBoxObjVramBase(0x20000) − 0x2000`), le rang de sa première
/// palette, sa mise en page (en bas de l'écran).
const END_SOUL: (usize, usize, usize) = (0x19000, 10, 1);
/// Les images que la jauge compte à son premier pas : celles du chargement de la scène, que
/// `FrameTickUpdate` borne à 11 (un chargement dure plus longtemps) `[CRA][code lu ; CONFIRMÉ
/// M6-c0 : pulse_probe.lua, FramesSinceLastTick = 11 au premier pas de hadron18 et surv_lost]`.
const END_SOUL_FIRST: i32 = 11;

/// Le tour de la jauge, après un pas de la scène (`EndPanelUpdate` : `SoulPanelGaugeUpdate`).
fn soul_tour(soul: &mut Option<EndSoul>, finale: &mut Finale) {
    let Some(soul) = soul else {
        return;
    };
    // `EndPanelStart` : la montée vers la jauge d'après les gains.
    if !soul.started && (finale.panel.is_some() || finale.retry.is_some()) {
        soul.started = true;
        soul.panel.set_target(soul.target);
    }
    // `EndPanelShowFinalState` (le saut) : la valeur finale d'un coup, au pas où paraît le
    // panneau sauté, un pas après le saut de la scène (`Finale::skipped_now`) `[CRA][CONFIRMÉ
    // M6-c0 : hadron18, cmd117, la jauge finale à l'image 5 793, pas 5 791]`.
    if std::mem::replace(&mut soul.settle_due, finale.skipped_now) {
        soul.panel.settle(soul.target);
    }
    // Le premier pas suit le chargement de la scène : la jauge n'y compte pas toute l'attente
    // (`FrameTickUpdate` borne les images comptées).
    let frames = if finale.steps == 1 {
        END_SOUL_FIRST
    } else {
        finale.last_elapsed
    };
    let sound = soul.panel.update(&soul.art.soul, frames, &mut soul.palette);
    if let Some(n) = sound {
        finale
            .sounds
            .push(hadron_sim::sound::SoundRequest::Screen(n));
    }
}

/// Une fin en cours : l'état de la dernière image, celui de l'image d'avant (l'écran de
/// l'image suivante montre la 3D de celui-ci : voir [`Ending::screens`]), et le rail.
#[derive(Clone, Copy, Debug)]
struct Run {
    finale: Finale,
    previous: Finale,
    /// L'état d'avant le dernier pas : la 3D montrée tant que l'échange de tampons de ce pas
    /// n'a pas pris effet (`hold` images, voir [`Ending::delay_swap`]).
    before_step: Finale,
    hold: u32,
    holding: bool,
    defeat: bool,
    /// Le grand mot de cette fin (« PERFECT », « VICTORY »…).
    word: Word,
}

impl Ending {
    /// Prépare la fin du combat du lieu `venue` avec notre Robo `loadout`, sali selon `dirt`
    /// (le client : la saleté du départ, celle de la sauvegarde ; [`Ending::set_dirt`] au
    /// verdict).
    pub fn load(
        rom: &Rom,
        venue: &Venue,
        loadout: &Loadout,
        dirt: &DirtLevels,
    ) -> anyhow::Result<Self> {
        let scene = EndScene::load(rom, venue, loadout, dirt)?;
        let rail = |name: &Option<String>| {
            name.as_deref()
                .and_then(|n| hadron_assets::load_intro_path(rom, n).ok())
        };
        // La place du Robo : le repère `nul_win` des collisions de l'arène
        // (`CollisionBoneMarkerCallback` le porte dans le monde, `+0x87E8`) ; l'origine s'il
        // manque `[CRA][code lu]` (H-057 corrigée : (0 ; 14 ; 0) dans
        // `stage001`, mesuré en EXP-041 ; (12,5 ; 14 ; 7,5) dans `stage002`, sur la caisse).
        let spot = hadron_assets::load_stage(rom, &venue.name)?.place("nul_win");
        let body = hadron_assets::plain_file(rom, &format!("perform/body/{}.bin", loadout.body))?;
        // La « taille » du corps, `body + 0x24` (fx32), d'où le cadrage (`Framing::of`).
        let size = body
            .get(0x24..0x28)
            .map_or(0, |w| i32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        Ok(Self {
            scene,
            venue: venue.clone(),
            loadout: loadout.clone(),
            dirt: *dirt,
            victory: rail(&venue.victory),
            down: rail(&venue.down),
            spot,
            framing: Framing::of(Fx32::from_raw(size)),
            run: None,
            lower: load_end_lower(rom)
                .inspect_err(|e| eprintln!("fond du bas de la fin indisponible ({e:#})"))
                .ok(),
            // Le barème : la classe de l'adversaire (`+0xA8` de sa fiche).
            rewards: hadron_assets::commander_reward_class(rom, &venue.foe_profile)
                .and_then(|class| hadron_assets::load_reward_tables(rom, class))
                .inspect_err(|e| eprintln!("barème des récompenses indisponible ({e:#})"))
                .ok(),
            mission: None,
            no_retry: false,
            arcade: None,
            soul: None,
        })
    }

    /// La saleté de notre Robo à la fin du combat : la scène de fin la montre (le jeu charge ses
    /// textures à ce moment-là, EXP-041). Refaite seulement si un niveau a changé depuis
    /// la préparation (un palier franchi pendant le combat, la Fusion pure…).
    pub fn set_dirt(&mut self, rom: &Rom, dirt: &DirtLevels) -> anyhow::Result<()> {
        if *dirt != self.dirt {
            self.scene = EndScene::load(rom, &self.venue, &self.loadout, dirt)?;
            self.dirt = *dirt;
        }
        Ok(())
    }

    /// Le verdict vient de tomber, nos PV valant `our_hp` : la fin commence (pose tirée dans
    /// `rand`, comme la préparation du jeu, `0x0200E1B8` ; grand mot selon le verdict et nos PV,
    /// `Word::of`). Sans rail pour ce verdict, rien ne se passe (rend `false`).
    pub fn start(
        &mut self,
        verdict: BoutVerdict,
        rand: &mut hadron_sim::Rand,
        fight: Fight,
    ) -> bool {
        let defeat = lost_by_ko(verdict, &fight);
        let rail = if defeat { &self.down } else { &self.victory };
        if rail.is_none() {
            return false;
        }
        // (Une défaite sans KO prend la pose de l'égalité : `EndChoosePoseAt`, « sinon 8 ».)
        let pose = match verdict {
            BoutVerdict::Loss if !defeat => Verdict::Draw,
            other => ending_verdict(other),
        };
        let slot = end_pose_slot(pose, rand);
        self.start_with_fight(verdict, slot, fight)
    }

    /// Pour les juges : le premier pas de la fin en cours à l'image `frame` (depuis le verdict)
    /// au lieu du calendrier (la durée du chargement mesurée dans un relevé).
    pub fn set_first_step(&mut self, frame: u32) {
        if let Some(run) = &mut self.run {
            run.finale.first_step = Some(frame);
            run.previous.first_step = Some(frame);
        }
    }

    /// Pour les juges : la préparation de la fin en cours tombée `cycles` cycles après le début
    /// de l'image du verdict (mesurée dans un relevé ; le panneau de l'arcade part sur l'horloge
    /// comptée depuis ce moment).
    pub fn set_prepared(&mut self, cycles: u64) {
        if let Some(run) = &mut self.run {
            run.finale.prepared_at = Some(cycles);
            run.previous.prepared_at = Some(cycles);
        }
    }

    /// Comme [`Ending::start`], la pose imposée (case `slot` de la fiche `body_motion_hi`) :
    /// pour rejouer un relevé, dont le tirage n'est pas celui de notre générateur. Le combat
    /// jugé : nos PV `our_hp` sur 1 000, une durée et un combo nuls.
    pub fn start_with_pose(&mut self, verdict: BoutVerdict, slot: usize, our_hp: i32) -> bool {
        let fight = Fight {
            hp_1000: our_hp,
            duration: 0,
            best_combo: 0,
            parts: 0,
            illegal: false,
        };
        self.start_with_fight(verdict, slot, fight)
    }

    /// Comme [`Ending::start_with_pose`], avec le combat jugé `fight` : le grand mot (selon
    /// nos PV sur 1 000) et, en victoire, le panneau des résultats calculés par
    /// `hadron_sim::rewards::victory` (EXP-041, pas C3c).
    pub fn start_with_fight(&mut self, verdict: BoutVerdict, slot: usize, fight: Fight) -> bool {
        let defeat = lost_by_ko(verdict, &fight);
        if (if defeat { &self.down } else { &self.victory }).is_none() {
            return false;
        }
        self.scene.select_pose(slot);
        self.scene.begin_streaming();
        let camera = EndCamera::new(defeat, self.spot, self.framing);
        let mut finale = Finale::new(camera, self.scene.length())
            .with_music(hadron_sim::sound::EndMusic::of(verdict, fight.hp_1000));
        // L'égalité, et la défaite sans KO (issue 3) : le rail et la caméra de la victoire,
        // « TRY AGAIN? » comme une défaite.
        if verdict != BoutVerdict::Win && !defeat {
            finale = finale.for_draw();
        }
        if self.no_retry {
            finale = finale.without_retry();
        }
        let word = Word::of(ending_verdict(verdict), fight.hp_1000);
        if let Some(arcade) = &mut self.arcade {
            // L'arcade (`ArcadeEndPanelCreate`, `ArcadeEndPanelComputeScore`) : le panneau du
            // score de ce combat, créé avec la scène ; ni bulletin ni « TRY AGAIN? ».
            let won = verdict == BoutVerdict::Win;
            let score =
                hadron_sim::arcade::fight_score(won, &fight, arcade.time_limit, arcade.illegal);
            arcade.panel = Some(Box::new(crate::arcade_scene::ArcadeEndPanelScene::new(
                &arcade.set,
                won,
                score,
                arcade.course,
                arcade.gauge,
            )));
            arcade.score = Some(score);
            arcade.shown = None;
            finale = finale.for_arcade(won, fight.hp_1000 == 1000);
        } else if let Some(conditions) = &self.mission {
            // Une mission : la prime imposée si elle est réussie, sinon rien (« $0.00 », 0).
            let won = verdict == BoutVerdict::Win;
            let results = match (&self.rewards, won) {
                (Some(tables), true) => rewards::victory_under(tables, &fight, conditions),
                _ => hadron_sim::ending::Results {
                    hp_rank: 0,
                    time_rank: 0,
                    combo: 0,
                    perfect: false,
                    illegal: false,
                    cash: 0,
                    exp: 0,
                },
            };
            finale = finale.for_mission(won, results);
        } else if let (Word::Perfect | Word::Victory, Some(tables)) = (word, &self.rewards) {
            finale.open_panel(rewards::victory(tables, &fight));
        }
        self.run = Some(Run {
            finale,
            previous: finale,
            before_step: finale,
            hold: 0,
            holding: false,
            defeat,
            word,
        });
        true
    }

    /// Le panneau des résultats de la fin en cours affichera `results` (au lieu de ceux
    /// calculés au départ).
    pub fn open_panel(&mut self, results: hadron_sim::ending::Results) {
        if let Some(run) = &mut self.run {
            run.finale.open_panel(results);
        }
    }

    /// Une croix gauche ou droite (`toggle`) ou A (`decide`) vient d'être appuyée : pour le
    /// panneau « TRY AGAIN? » (lue au prochain pas de la scène).
    pub fn press(&mut self, toggle: bool, decide: bool) {
        if let Some(run) = &mut self.run {
            run.finale.press(toggle, decide);
        }
    }

    /// B vient d'être appuyé : « TRY AGAIN? » le lira au prochain pas (il force « No »).
    pub fn refuse(&mut self) {
        if let Some(run) = &mut self.run {
            run.finale.refuse();
        }
    }

    /// Pose la jauge de Fusion pure sur l'écran du bas : `before` ce que le combat a laissé,
    /// `after` la jauge d'après ses gains (0 à 256), éteinte si les règles interdisent la Fusion
    /// (`allowed`). Sans écran du bas, rien.
    // La séance la pose quand le combat montre la jauge (la survie, et dès le jour 8 l'histoire,
    // les missions ; `FreeBattleSession::start_from`, EXP-074).
    pub fn set_soul(
        &mut self,
        art: std::sync::Arc<hadron_assets::stairs_screen::SurviveHudArt>,
        before: i32,
        after: i32,
        allowed: bool,
    ) {
        let Some(lower) = &mut self.lower else {
            return;
        };
        let mut panel =
            crate::survive_panel::SoulPanel::new(END_SOUL.0, END_SOUL.1, END_SOUL.2, true, allowed);
        let mut palette = vec![0u8; 0x200];
        panel.place(&art.soul, &mut lower.obj_vram, &mut palette);
        panel.set_value(before);
        panel.shows_previous_gray = true;
        self.soul = Some(EndSoul {
            art,
            panel,
            target: after,
            palette,
            started: false,
            settle_due: false,
        });
    }

    /// Ce qu'emploie l'écran du bas (cellules, police…), s'il est chargé.
    pub fn lower(&self) -> Option<&EndLower> {
        self.lower.as_ref()
    }

    /// L'état de la fin en cours (copie), pour le redessiner plus tard ([`Ending::screens_of`]).
    pub fn finale(&self) -> Option<Finale> {
        self.run.map(|run| run.finale)
    }

    /// La fin est-elle en cours ?
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Arrête la fin (nouveau combat).
    pub fn stop(&mut self) {
        self.run = None;
    }

    /// `frames` images de plus ; rend les sons qu'elles demandent, dans l'ordre (EXP-057).
    pub fn advance(&mut self, frames: u32) -> Vec<hadron_sim::sound::SoundRequest> {
        let mut sounds = Vec::new();
        let Some(run) = &mut self.run else {
            return sounds;
        };
        let rail = if run.defeat {
            &self.down
        } else {
            &self.victory
        };
        let Some(rail) = rail else {
            return sounds;
        };
        for _ in 0..frames {
            run.previous = run.finale;
            let step = run.finale.frame(rail);
            if step {
                arcade_tour(&mut self.arcade, &mut run.finale);
                soul_tour(&mut self.soul, &mut run.finale);
            }
            sounds.extend(run.finale.sounds.iter());
            stream_after_step(&mut self.scene, step, &run.finale);
        }
        sounds
    }

    /// Pour suivre un relevé : l'échange de tampons du tour qui vient de finir prend effet
    /// `images` images plus tard que la règle (un tour d'une image, rattrapage ou dérive de la
    /// console : l'échange écrit pendant le retour de balayage n'agit qu'au suivant) ; la 3D
    /// d'avant son pas reste à l'écran jusque-là `[CRA][CONFIRMÉ EXP-073 : lignes Y du carnet,
    /// captures de cmd001]`.
    pub fn delay_swap(&mut self, images: u32) {
        if let Some(run) = &mut self.run {
            run.hold = images;
        }
    }

    /// Une image de plus, le pas fait par les tours d'un relevé (`tour_end` : la dernière image
    /// du tour, voir `Finale::frame_at_tour`) ; rend les sons demandés.
    pub fn advance_at_tour(
        &mut self,
        tour_end: bool,
        elapsed: Option<u32>,
    ) -> Vec<hadron_sim::sound::SoundRequest> {
        let Some(run) = &mut self.run else {
            return Vec::new();
        };
        let rail = if run.defeat {
            &self.down
        } else {
            &self.victory
        };
        let Some(rail) = rail else {
            return Vec::new();
        };
        run.holding = run.hold > 0;
        run.hold = run.hold.saturating_sub(1);
        run.previous = run.finale;
        let step = run.finale.frame_at_tour(rail, tour_end, elapsed);
        if step {
            run.before_step = run.previous;
            arcade_tour(&mut self.arcade, &mut run.finale);
            soul_tour(&mut self.soul, &mut run.finale);
        }
        stream_after_step(&mut self.scene, step, &run.finale);
        run.finale.sounds.iter().collect()
    }

    /// Une image de plus, avec ou sans pas de la scène selon `step` (au lieu du calendrier :
    /// pour suivre un relevé, voir `Finale::frame_with`).
    pub fn advance_with(&mut self, step: bool) {
        let Some(run) = &mut self.run else {
            return;
        };
        let rail = if run.defeat {
            &self.down
        } else {
            &self.victory
        };
        let Some(rail) = rail else {
            return;
        };
        run.previous = run.finale;
        let stepped = run.finale.frame_with(rail, step);
        if stepped {
            arcade_tour(&mut self.arcade, &mut run.finale);
            soul_tour(&mut self.soul, &mut run.finale);
        }
        stream_after_step(&mut self.scene, stepped, &run.finale);
    }

    /// Les deux écrans de l'image qui suit la dernière image jouée (RGBA 256 × 192), comme le
    /// jeu les montre `[CRA][CONFIRMÉ EXP-041]` (`tests/end_timeline.rs`) : la 3D de l'état de
    /// l'image d'avant ; la luminosité, le mélange et les sprites du grand mot de la dernière
    /// (registres et OAM écrits pendant le pas, appliqués au retour de l'affichage). Deux écrans
    /// blancs sans fin en cours. En haut, blanc tant que la scène n'a pas commencé ; en bas, le
    /// logo qui défile, avec le défilement du pas d'avant (`Finale::shown_lower_scroll` : rangé
    /// en attente, appliqué au tour suivant) `[CRA][CONFIRMÉ EXP-041]` (relevés 7 et 8,
    /// `tests/end_lower.rs`, `tests/end_panel.rs`), et le panneau des résultats de la dernière
    /// image (cadre, sprites ; ses textes : pas C3b-2), sous la même luminosité. Juste après le
    /// chargement, le jeu rattrape les tours perdus (trois pas en trois images) : ses premières
    /// images tombent plus tôt que les nôtres (le juge les date en conséquence, EXP-071).
    pub fn screens(&mut self) -> (Vec<u8>, Vec<u8>) {
        self.screens_hd().0
    }

    /// Comme [`Self::screens`], avec la recette haute définition de l'écran du haut (13.5).
    pub fn screens_hd(&mut self) -> crate::garage_scene::Shots {
        let Some(run) = self.run else {
            return ((blank_top(16), blank_screen(16)), [None, None]);
        };
        let shown = if run.holding {
            run.before_step
        } else {
            run.previous
        };
        let now = run.finale;
        let master_bright = now.master_bright();
        let (top, top_hd) = if shown.started() {
            self.scene.frame_shot(
                &shown.camera,
                &shown.pose,
                TopEffects {
                    master_bright,
                    bldcnt: now.bldcnt(),
                    bldalpha: now.bldalpha(),
                },
                // Les sprites du mot suivent le mélange (même retard que les registres) :
                // posés sans lui, ils s'afficheraient en plein une image.
                now.word_shown().then_some(run.word),
            )
        } else {
            (blank_top(16), None)
        };
        // L'arcade : le panneau de score à la place du logo, sous la luminosité de la scène (les
        // deux écrans sortent ensemble du blanc, puis partent ensemble au noir).
        let arcade_panel = self
            .arcade
            .as_ref()
            .filter(|a| a.panel.is_some())
            .map(|a| a.shown.as_ref());
        let bottom = match &self.lower {
            // (Avant le premier tour du panneau : encore le blanc du verdict `[CRA][CONFIRMÉ
            // EXP-073 : captures d'arcade_lost, image 1 736]`.)
            _ if matches!(arcade_panel, Some(None)) => blank_screen(16),
            _ if let Some(Some(panel)) = arcade_panel.filter(|_| shown.started()) => {
                let bright = match now.exit {
                    Some(v) if v < 0 => v.max(-16),
                    _ => i32::from(now.whiteness()),
                };
                panel.image_under(bright)
            }
            Some(lower) if shown.started() => lower_screen(
                lower,
                now.shown_lower_scroll(),
                master_bright,
                now.panel.as_ref(),
                now.retry.as_ref(),
                self.soul.as_ref(),
            ),
            _ => blank_screen(now.whiteness()),
        };
        ((top, bottom), [top_hd, None])
    }
}

impl Ending {
    /// Ce que le HUD au large montre de la scène de fin (13.6, maquette F2) ; `None` hors d'elle.
    pub fn hud_values(&self) -> Option<crate::garage_hud::GarageHudValues> {
        use crate::garage_hud::{EndBody, EndValues, GarageHudValues};
        let now = self.run.as_ref()?.finale;
        let opened = |counter: i32| hadron_sim::ending::ease(counter, 10) as f32 / 4096.0;
        let soul =
            (self.soul.as_ref()).map(|s| (s.panel.value as f32 / 256.0, s.panel.full_effect));
        let ending = if let Some(arcade) = self.arcade.as_ref().filter(|a| a.panel.is_some()) {
            (arcade.shown.as_ref()).map_or_else(EndValues::nothing, |p| p.end_values())
        } else if let Some(retry) = &now.retry {
            let pulse = retry.pulse.flatten().filter(|_| retry.drawn.1);
            EndValues {
                open: opened(retry.opening()),
                body: EndBody::Retry {
                    text: (self.lower.as_ref()).map_or_else(String::new, |l| l.retry_text.clone()),
                    shown: retry.shown(),
                    yes: retry.drawn.0,
                    scale: (pulse.and_then(crate::title_menu::pulse_scale))
                        .map_or(1.0, |s| s as f32 / 4096.0),
                },
                soul,
            }
        } else if let Some(panel) = &now.panel {
            let (r, gain) = (&panel.results, panel.shown_gain());
            let body = match &panel.mission {
                // (Les mots glissent de 224 pixels.)
                Some(m) => EndBody::Mission {
                    won: m.won,
                    shown: m.shown,
                    away: ((m.words[0].pos.0 - (128 << 12)).abs() as f32 / (224 << 12) as f32)
                        .min(1.0),
                    gain,
                },
                // décision : « PERFECT » n'est pas redit dans le bandeau, sous le grand mot du même
                // écran (la DS le montre sur l'autre).
                None => EndBody::Results {
                    rows: panel.rows(),
                    ranks: [r.hp_rank, r.time_rank],
                    combo: r.combo,
                    illegal: r.illegal && panel.mention_scale().is_some(),
                    gain,
                },
            };
            EndValues {
                open: opened(panel.opening()),
                body,
                soul,
            }
        } else {
            EndValues::nothing()
        };
        let dark = now.exit.map_or(0, |v| (-v).clamp(0, 16));
        let veil = dark.max(i32::from(now.whiteness()));
        Some(GarageHudValues {
            ending: Some(ending),
            light: 1.0 - veil as f32 / 16.0,
            ..Default::default()
        })
    }
}

/// La fin du tour d'un pas copie la tranche du tour d'avant et met en file la suivante, sauf
/// au premier : les transferts de la scène qui vient de se charger occupent encore tout le
/// budget (relevé : `0x25730` octets en attente au tour de la reprise) `[CRA][CONFIRMÉ EXP-073 :
/// vram_copies.lua et captures, cmd002]`.
fn stream_after_step(scene: &mut EndScene, step: bool, finale: &Finale) {
    if step {
        // Ce que le saut a déjà mis en file au même tour (`Finale::skip_copies`).
        let taken = if finale.skipped_now {
            finale.skip_copies()
        } else {
            0
        };
        scene.stream_textures(finale.steps >= 2, taken);
    }
}

/// La défaite par KO (issue 4 du match : notre Robo à terre, la caméra de défaite), par
/// opposition à la défaite sans KO (issue 3 : le temps écoulé avec moins de PV, une mission
/// ratée), où notre Robo reste debout : `EndSceneSetup` et `EndSceneStep` ne prennent le décor
/// et la caméra de la défaite que pour l'issue 4, `EndChoosePoseAt` la pose 7 de même ; le mot
/// « DEFEAT » vaut pour les deux `[CRA][code lu ; CONFIRMÉ EXP-073 : captures de
/// mis_combo_failed et mis_time_up]`. L'issue 4 ne sort que de la phase du KO : nos PV y sont
/// à 0.
fn lost_by_ko(verdict: BoutVerdict, fight: &Fight) -> bool {
    verdict == BoutVerdict::Loss && fight.hp_1000 <= 0
}

/// Le verdict de l'arbitre dans les termes de la scène de fin.
fn ending_verdict(verdict: BoutVerdict) -> Verdict {
    match verdict {
        BoutVerdict::Win => Verdict::Victory,
        BoutVerdict::Loss => Verdict::Defeat,
        BoutVerdict::Draw => Verdict::Draw,
    }
}

/// Un écran noir éclairci vers le blanc de `white` seizièmes (`MASTER_BRIGHT`, mode 1 :
/// I + (63 − I) × n / 16 sur 6 bits `[DS][SOURCE GBATEK]`), en RGBA 8 bits comme les captures.
fn blank_screen(white: u16) -> Vec<u8> {
    let level = ((63 * u32::from(white.min(16))) / 16) as u8;
    let c = (level << 2) | (level >> 4);
    [c, c, c, 255].repeat(256 * 192)
}

/// Le même pour l'écran du haut : sur toute la largeur au large (13.6).
fn blank_top(white: u16) -> Vec<u8> {
    let screen = blank_screen(white);
    if crate::hd::wide() {
        return screen[..4].repeat(crate::hd::WIDE_WIDTH as usize * 192);
    }
    screen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les sprites des textes calculés des boîtes USA (`text::strip`, une tuile après la boîte
    /// de l'argent) sont ceux du relevé 8 ; en Europe (le français), 72 = 32 + 32 + 8 et 24 =
    /// 16 + 8, en y = 136, l'expérience en x = 204.
    #[test]
    fn the_text_sprites_come_from_the_boxes() {
        assert_eq!(
            money_exp_sprites(),
            vec![
                [0x408A, 0x8070, 0x1768],
                [0x408A, 0x8090, 0x176A],
                [0x008A, 0x40B0, 0x176C],
                [0x408A, 0x80D8, 0x176E],
            ]
        );
        hadron_sim::adventure::scene::set_money_language(2);
        let europe = money_exp_sprites();
        hadron_sim::adventure::scene::set_money_language(0);
        assert_eq!(
            europe,
            vec![
                [0x4088, 0x8070, 0x1768],
                [0x4088, 0x8090, 0x176A],
                [0x8088, 0x00B0, 0x176C],
                [0x0088, 0x40CC, 0x176D],
                [0x8088, 0x00DC, 0x176E],
            ]
        );
    }
}
