//! Les aperçus du banc : notre Robo équipé comme dans le formulaire, et l'arène choisie,
//! chacun sur une platine qui tourne (Phase 8, sous-étape 7, paliers 3 et 4).
//!
//! Image : un présentoir de magasin. Le sujet est posé au centre et tourne lentement ; une
//! petite caméra fixe le filme : presque de face pour un Robo (qui joue sa garde), de haut
//! pour une arène. On peint sur une image à part, que le menu d'egui affiche comme une photo.
//!
//! Outil seulement (ADR-0011) : la caméra, la lumière et la vitesse de la platine sont les
//! nôtres, rien ne vient du jeu ici, sauf les modèles (le même assemblage que le combat :
//! `training::load_equipped_actor`, le décor nommé par la fiche de l'arène). Le décor est
//! montré entier : les objets que l'animation de visibilité `stg.nsbva` éteint (EXP-036) ne
//! sont pas cachés ici.

use std::time::Instant;

use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3};
use hadron_assets::RoboScene;
use hadron_rom::Rom;
use hadron_sim::cadence::StepClock;

use crate::animation::{Actor, Role};
use crate::robo::GpuRobo;
use crate::screen::DEPTH_FORMAT;
use crate::training::load_equipped_actor;
use hadron_assets::Loadout;
use hadron_assets::Venue;

/// Côté de l'image d'un aperçu, en pixels : assez pour rester nette dans une grande fenêtre
/// (le menu l'affiche à la taille de la place restante).
pub const PREVIEW_SIZE: u32 = 512;

/// Format des octets de l'image : celui qu'egui accepte pour une image fournie par nous.
const STORED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Format de la vue par laquelle on peint : la même mémoire, mais la carte **encode** en sRGB
/// en écrivant (notre peintre de Robos calcule des couleurs linéaires).
const PAINTED: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Le fond du présentoir (linéaire).
const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.025,
    b: 0.035,
    a: 1.0,
};

/// Ce que tourne la platine à chaque pas de combat (en radians) : un tour en 7 secondes
/// environ.
const TURN_PER_STEP: f32 = std::f32::consts::TAU / 210.0;

/// D'où la caméra regarde : un Robo presque de face, une arène de haut.
const ROBO_PITCH: f32 = 4.0;
const ARENA_PITCH: f32 = 40.0;

/// Le sujet monté sur la platine.
struct Mounted {
    gpu: GpuRobo,
    /// La marionnette d'un Robo (`None` : une arène, immobile).
    actor: Option<Actor>,
    /// Ce qui amène l'axe de la platine au centre du sujet (le centre d'une arène n'est pas
    /// forcément l'origine de son modèle).
    center: Vec3,
    /// La caméra, cadrée une fois pour toutes sur ce sujet ([`framing`]).
    camera: Mat4,
}

/// Ce qu'on monte : un Robo (sa marionnette, qui porte son modèle) ou le décor d'une arène.
/// Préparé loin de la carte graphique ([`prepare_robo`], [`prepare_arena`] : un autre fil
/// d'exécution peut s'en charger), puis installé ([`Preview::install`]).
pub enum Subject {
    Robo(Actor),
    Arena(RoboScene),
}

/// Le sujet posé sur la platine tournée de `angle`, son centre `center` sur l'axe : pour un
/// Robo (`actor`), remonté de la correction de son bassin et à l'échelle de son corps (même
/// ordre que le combat).
fn placement(actor: Option<&Actor>, center: Vec3, angle: f32) -> Mat4 {
    let turn = Mat4::from_rotation_y(angle) * Mat4::from_translation(-center);
    match actor {
        Some(actor) => {
            Mat4::from_translation(Vec3::Y * actor.lift())
                * turn
                * Mat4::from_scale(Vec3::splat(actor.scale))
        }
        None => turn,
    }
}

/// Une platine : l'image, sa profondeur, et le sujet monté.
pub struct Preview {
    /// L'image (octets `Rgba8Unorm`), aussi lisible pour les tests (`COPY_SRC`).
    texture: wgpu::Texture,
    /// La vue sRGB par laquelle on peint.
    painted: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Le numéro de l'image chez egui.
    id: egui::TextureId,
    mounted: Option<Mounted>,
    /// Ce qui est monté (ou dont le montage a échoué : on ne réessaie pas à chaque image),
    /// écrit en clair : l'équipement, ou le nom de l'arène.
    shown: Option<String>,
    /// Ce qu'on a commandé et qu'on attend (`None` : rien en route).
    pending: Option<String>,
    /// Le métronome du combat : la garde avance d'une image par pas, comme en jeu.
    clock: StepClock,
    last: Instant,
    /// L'angle de la platine.
    angle: f32,
}

impl Preview {
    /// Prépare l'image et la confie au peintre d'egui (`painter`).
    pub fn new(device: &wgpu::Device, painter: &mut egui_wgpu::Renderer) -> Self {
        let size = wgpu::Extent3d {
            width: PREVIEW_SIZE,
            height: PREVIEW_SIZE,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aperçu du banc"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: STORED,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            // La seconde façon de voir les mêmes octets, autorisée à la création.
            view_formats: &[PAINTED],
        });
        let painted = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(PAINTED),
            ..Default::default()
        });
        let depth = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("profondeur de l'aperçu"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        // egui lit la vue `Rgba8Unorm` : les octets tels quels, déjà encodés en sRGB, comme
        // ses propres images. Filtrage linéaire : l'image est agrandie ou réduite selon la
        // place, et une vue d'outil n'a pas à garder les gros pixels de la DS.
        let id = painter.register_native_texture(
            device,
            &texture.create_view(&Default::default()),
            wgpu::FilterMode::Linear,
        );
        Self {
            texture,
            painted,
            depth,
            id,
            mounted: None,
            shown: None,
            pending: None,
            clock: StepClock::new(),
            last: Instant::now(),
            angle: 0.0,
        }
    }

    /// Le numéro de l'image chez egui (à montrer avec `ui.image`).
    pub fn texture_id(&self) -> egui::TextureId {
        self.id
    }

    /// L'image elle-même (pour les tests, qui la relisent).
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Faut-il remonter la platine pour montrer `key` (l'équipement écrit en clair, ou le
    /// nom d'une arène) ?
    pub fn wants(&self, key: &str) -> bool {
        self.shown.as_deref() != Some(key)
    }

    /// Attend-on déjà `key` ?
    pub fn awaits(&self, key: &str) -> bool {
        self.pending.as_deref() == Some(key)
    }

    /// Un montage est-il en route ?
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Note qu'on a commandé `key` : seul son paquet sera installé ; un paquet commandé
    /// avant (périmé) sera jeté.
    pub fn order(&mut self, key: String) {
        self.pending = Some(key);
    }

    /// Installe le paquet `prepared` étiqueté `key`, s'il est celui qu'on attend (sinon il est
    /// périmé : jeté sans bruit). Une erreur laisse la platine vide, et n'est pas retentée
    /// tant que le choix ne change pas.
    pub fn install(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: String,
        prepared: anyhow::Result<Subject>,
    ) -> anyhow::Result<()> {
        if !self.awaits(&key) {
            return Ok(());
        }
        self.pending = None;
        self.shown = Some(key);
        self.mounted = None;
        self.mount(device, queue, prepared?);
        Ok(())
    }

    /// Monte notre Robo équipé de `loadout` d'un seul coup, sans autre fil d'exécution
    /// (les tests s'en servent).
    pub fn mount_robo(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rom: &Rom,
        loadout: &Loadout,
    ) -> anyhow::Result<()> {
        let key = loadout.to_string();
        self.order(key.clone());
        self.install(device, queue, key, prepare_robo(rom, loadout))
    }

    /// Monte le décor de l'arène `name` d'un seul coup (les tests s'en servent).
    pub fn mount_arena(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rom: &Rom,
        name: &str,
    ) -> anyhow::Result<()> {
        self.order(name.to_owned());
        self.install(device, queue, name.to_owned(), prepare_arena(rom, name))
    }

    /// Monte `subject` : la mesure, le cadrage, l'envoi sur la carte.
    fn mount(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, subject: Subject) {
        let pitch = match subject {
            Subject::Robo(_) => ROBO_PITCH,
            Subject::Arena(_) => ARENA_PITCH,
        };
        // On **emprunte** le modèle et la marionnette le temps de mesurer, puis on garde la
        // marionnette (une arène n'en a pas). Rien n'est recopié.
        let (scene, actor) = match &subject {
            Subject::Robo(actor) => (&actor.scene, Some(actor)),
            Subject::Arena(scene) => (scene, None),
        };
        let pose = actor.and_then(Actor::pose);
        // Un Robo tourne sur lui-même (son origine est entre ses pieds) ; une arène autour du
        // milieu de son sol : mesurée une première fois pour trouver ce milieu.
        let center = if actor.is_none() {
            let raw = bounds(scene, pose, placement(actor, Vec3::ZERO, 0.0));
            Vec3::new(
                (raw.min.x + raw.max.x) / 2.0,
                0.0,
                (raw.min.z + raw.max.z) / 2.0,
            )
        } else {
            Vec3::ZERO
        };
        let camera = framing(&bounds(scene, pose, placement(actor, center, 0.0)), pitch);
        let gpu = GpuRobo::new(device, queue, scene, PAINTED);
        // Les emprunts s'arrêtent ici : `subject` peut être défait (déplacé).
        let actor = match subject {
            Subject::Robo(actor) => Some(actor),
            Subject::Arena(_) => None,
        };
        self.mounted = Some(Mounted {
            gpu,
            actor,
            center,
            camera,
        });
        // Le métronome repart : pas de rattrapage du temps passé à charger.
        self.clock = StepClock::new();
        self.last = Instant::now();
    }

    /// Avance la platine du temps écoulé, puis peint l'aperçu.
    pub fn draw(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        let now = Instant::now();
        let steps = self.clock.advance(now - self.last);
        self.last = now;
        self.draw_after(queue, encoder, steps);
    }

    /// Avance la platine de `steps` pas de combat, puis peint l'aperçu (déterministe : les
    /// tests s'en servent).
    pub fn draw_after(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        steps: u64,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("aperçu du banc"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.painted,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BACKGROUND),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let Some(mounted) = &mut self.mounted else {
            return;
        };
        self.angle = (self.angle + steps as f32 * TURN_PER_STEP) % std::f32::consts::TAU;
        // Un Robo joue sa garde, une image par pas.
        if let Some(actor) = &mut mounted.actor {
            for _ in 0..steps {
                actor.step(Role::Stance);
            }
            if let Some(pose) = actor.pose() {
                mounted.gpu.set_pose(queue, pose);
            }
        }
        let matrix = mounted.camera * placement(mounted.actor.as_ref(), mounted.center, self.angle);
        mounted.gpu.draw(queue, &mut pass, matrix);
    }
}

/// Prépare notre Robo équipé de `loadout` : lu dans la ROM, assemblé, en garde (image 0 :
/// la pose qu'on mesurera pour cadrer). Aucune carte graphique ici.
pub fn prepare_robo(rom: &Rom, loadout: &Loadout) -> anyhow::Result<Subject> {
    let mut actor = load_equipped_actor(rom, loadout)?;
    actor.step(Role::Stance);
    Ok(Subject::Robo(actor))
}

/// Prépare le décor de l'arène `name` (le modèle que nomme sa fiche).
pub fn prepare_arena(rom: &Rom, name: &str) -> anyhow::Result<Subject> {
    let venue = Venue::load(rom, name)?;
    Ok(Subject::Arena(hadron_assets::load_robo(
        rom,
        &venue.model,
        &[],
    )?))
}

/// Une boîte englobante, et le rayon autour de l'axe vertical de la platine.
struct Bounds {
    min: Vec3,
    max: Vec3,
    radius: f32,
}

/// La caméra d'un aperçu, cadrée sur `bounds` : elle vise le milieu de la boîte, de
/// `pitch` degrés au-dessus de l'horizontale, d'assez loin pour que la boîte tienne en
/// tournant, avec 12 % de marge. Champ de 30°, image carrée.
fn framing(bounds: &Bounds, pitch: f32) -> Mat4 {
    let (low, high, radius) = (bounds.min.y, bounds.max.y, bounds.radius);
    let pitch = pitch.to_radians();
    // Vu en plongée, le sujet tient en hauteur dans `rayon × sin + demi-hauteur × cos` (la
    // profondeur d'une arène plate est écrasée par l'angle) ; en largeur, dans son rayon (la
    // platine montre toutes ses faces). On fait tenir la plus grande, avec 12 % de marge.
    let vertical = radius * pitch.sin() + (high - low) / 2.0 * pitch.cos();
    let half = vertical.max(radius) * 1.12;
    let fov = 30f32.to_radians();
    // Assez loin pour que `half` tienne dans le demi-champ, plus ce dont le côté tourné vers
    // la caméra est plus proche que l'axe.
    let distance = half / (fov / 2.0).tan() + radius * pitch.cos();
    let target = Vec3::new(0.0, (low + high) / 2.0, 0.0);
    let eye = target + distance * Vec3::new(0.0, pitch.sin(), pitch.cos());
    let lens = directx::perspective(fov, 1.0, 0.1, 10.0 * distance);
    lens * view::look_at_mat4(eye, target, Vec3::Y)
}

/// La boîte englobante de `scene` dans la pose `pose` (`None` : au repos), placée par
/// `place`, et son rayon autour de l'axe vertical.
fn bounds(scene: &RoboScene, pose: Option<&[[f32; 16]]>, place: Mat4) -> Bounds {
    let mut b = Bounds {
        min: Vec3::splat(f32::MAX),
        max: Vec3::splat(f32::MIN),
        radius: 0.0,
    };
    for vertex in scene.parts.iter().flat_map(|part| &part.vertices) {
        let rest = Vec3::from_array(vertex.position);
        // La matrice de son os l'emmène de la pose de repos à la pose animée.
        let posed = pose
            .and_then(|matrices| matrices.get(vertex.joint as usize))
            .map_or(rest, |m| Mat4::from_cols_array(m).transform_point3(rest));
        let p = place.transform_point3(posed);
        b.min = b.min.min(p);
        b.max = b.max.max(p);
        b.radius = b.radius.max(p.x.hypot(p.z));
    }
    if b.min.y > b.max.y {
        // Aucun sommet : une boîte d'une unité, pour ne pas diviser par zéro.
        return Bounds {
            min: Vec3::ZERO,
            max: Vec3::ONE,
            radius: 1.0,
        };
    }
    b
}
