//! Le dessinateur haute définition (Phase 13, étape 13.5, [EXP-075]) : la liste des polygones
//! de notre puce imitée, redessinée par la carte graphique, à n'importe quelle échelle.
//!
//! Image : le rastériseur logiciel (`hadron_raster`) reste le peintre officiel, celui de la
//! qualité DS. Ce module est un second peintre, qui lit le **même carnet de commandes** (la
//! `DrawList` et la mémoire vidéo) mais peint sur une toile plus grande, avec les outils de la
//! carte graphique. Il ne reproduit pas la puce au pixel près (ADR-0012) : c'est une option.
//!
//! Ce qu'il reprend de la puce (EXP-075 : ce que CRA emploie) :
//! - les coins pris **avant** leur pose sur la grille de la DS (`ChipVertex::clip`) : la carte
//!   les pose elle-même, aussi fin que la toile ;
//! - les textures lues dans la mémoire vidéo brute par la règle de la puce (le shader recopie
//!   `texture::lookup`) : les couleurs des texels sont exactement les siennes ;
//! - la modulation par la couleur des sommets, le decal, la transparence ;
//! - l'ordre de dessin de la puce (`sort_for_drawing`) ;
//! - les ombres par un **pochoir** (stencil) : le masque marque les pixels où il passe derrière
//!   le décor, l'ombre ne peint que sur les pixels marqués, et jamais sur un pixel opaque de
//!   son propre numéro (la règle de `plot_translucent`).
//!
//! Le pochoir (8 bits par pixel) : bits 0 à 5, le numéro du dernier polygone opaque ; bit 7, la
//! marque d'un masque d'ombre.
//!
//! [EXP-075]: ../../../docs/experiments/EXP-075-liste-des-polygones.md

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use hadron_assets::VideoMemory;
use hadron_raster::engine2d::{Engine, blend5, master_brightness};
use hadron_raster::render::{Image, Renderer, sort_for_drawing};
use wgpu::util::DeviceExt;

use crate::software::DrawList;

/// Le format de l'image rendue (couleurs prémultipliées par leur opacité, voir le shader).
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// L'écran large (13.5, EXP-077) : la largeur de l'écran du haut en pixels DS (≈ 16:9 sur 192 ;
/// l'image 4:3 du jeu pile au centre, [`WIDE_BAND`] pixels de chaque côté).
pub const WIDE_WIDTH: u32 = 342;
/// La largeur au large avec la bande du HUD « un seul écran » (disposition 4) : 380 × (192 + 22)
/// fait le 16:9 de l'écran, sans bandes noires (EXP-077 rejouée à 380 : même conclusion).
pub const BAND_WIDTH: u32 = 380;
/// La 2D de derrière au large est faite à la plus grande largeur, [`BACK_BAND`] pixels de chaque
/// côté de l'image du jeu ; l'assemblage en prend le milieu à la largeur montrée.
pub const BACK_WIDTH: u32 = BAND_WIDTH;
pub const BACK_BAND: u32 = (BACK_WIDTH - 256) / 2;

/// La marque du masque d'ombre dans le pochoir, et le masque du numéro opaque.
const MASK_BIT: u32 = 0x80;
const ID_BITS: u32 = 0x3F;

/// Un sommet envoyé à la carte : position de découpe (4 nombres), couleur sur 6 bits (3), s et t
/// en 12.4 (2), puis `TEXIMAGE_PARAM`, `PLTT_BASE`, `POLYGON_ATTR` et 0 (4 entiers).
const VERTEX_SIZE: u64 = 4 * (4 + 3 + 2 + 4);
const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x3,
    2 => Float32x2,
    3 => Uint32x4,
];

/// Ce que fait une suite de polygones : le choix de la recette de dessin (« pipeline »).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    /// Opaque : profondeur testée et écrite, son numéro écrit dans le pochoir ; `equal` : le
    /// test « profondeur égale » (bit 14 de `POLYGON_ATTR`).
    Opaque { equal: bool },
    /// Transparent : mélangé ; `depth` : écrit sa profondeur (bit 11).
    Translucent { equal: bool, depth: bool },
    /// Efface la marque des masques d'ombre (un triangle plein écran).
    ClearMarks,
    /// Masque d'ombre : rien de peint ; marque les pixels où il échoue au test de profondeur.
    Mask,
    /// Avant une ombre : efface la marque là où le pixel opaque porte le numéro de l'ombre.
    Unmark,
    /// Ombre : peinte sur les pixels marqués (puis la marque effacée : pas deux fois).
    Shadow { depth: bool },
}

/// Une suite de triangles dessinés d'un coup : sa recette, la valeur de référence du pochoir,
/// ses sommets dans le tampon.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Draw {
    kind: Kind,
    stencil: u32,
    vertices: std::ops::Range<u32>,
}

/// Ajoute un dessin, ou allonge le dernier s'il a la même recette et suit ses sommets.
fn push(draws: &mut Vec<Draw>, kind: Kind, stencil: u32, range: std::ops::Range<u32>) {
    match draws.last_mut() {
        Some(last)
            if last.kind == kind && last.stencil == stencil && last.vertices.end == range.start =>
        {
            last.vertices.end = range.end;
        }
        _ => draws.push(Draw {
            kind,
            stencil,
            vertices: range,
        }),
    }
}

/// Les sommets d'une image et la liste des dessins, dans l'ordre de la puce.
fn prepare(list: &DrawList) -> (Vec<u8>, Vec<Draw>) {
    let polygons: Vec<_> = list.polygons.iter().map(|a| a.polygon.clone()).collect();
    let order = sort_for_drawing(&polygons, !list.auto_translucent_sort);
    let mut bytes = Vec::new();
    let mut draws: Vec<Draw> = Vec::new();
    let mut count = 0u32;
    let mut previous_mask = false;
    for &i in &order {
        let assembled = &list.polygons[i];
        let p = &assembled.polygon;
        if p.degenerate || assembled.vertices.len() < 3 {
            continue;
        }
        // Le polygone en éventail de triangles (ses coins sont déjà coupés par le volume de vue).
        let start = count;
        let v = &assembled.vertices;
        for k in 1..v.len() - 1 {
            for corner in [&v[0], &v[k], &v[k + 1]] {
                for c in corner.clip {
                    bytes.extend((c as f32).to_le_bytes());
                }
                // La couleur de la puce (12 bits de fraction, 5 bits) sur 6 bits : `c · 2 + 1`,
                // le noir reste noir (`pixel::widen`, à la fraction près).
                for c in corner.color {
                    let c5 = c as f32 / 4096.0;
                    let c6 = if c5 < 0.5 { 0.0 } else { c5 * 2.0 + 1.0 };
                    bytes.extend(c6.to_le_bytes());
                }
                for t in corner.tex {
                    bytes.extend(f32::from(t).to_le_bytes());
                }
                for w in [p.tex_param, p.tex_palette, p.attr, 0] {
                    bytes.extend(w.to_le_bytes());
                }
            }
            count += 3;
        }
        let range = start..count;
        let id = (p.attr >> 24) & ID_BITS;
        let equal = p.attr & (1 << 14) != 0;
        let depth = p.attr & (1 << 11) != 0;
        if p.shadow_mask {
            // Une suite de masques commence : les marques d'avant s'effacent (la puce efface
            // son pochoir quand le polygone précédent n'était pas un masque).
            if !previous_mask {
                push(&mut draws, Kind::ClearMarks, 0, 0..3);
            }
            push(&mut draws, Kind::Mask, MASK_BIT, range);
        } else if p.shadow {
            push(&mut draws, Kind::Unmark, MASK_BIT | id, range.clone());
            push(&mut draws, Kind::Shadow { depth }, MASK_BIT, range);
        } else if p.translucent {
            push(&mut draws, Kind::Translucent { equal, depth }, 0, range);
        } else {
            push(&mut draws, Kind::Opaque { equal }, id, range);
        }
        previous_mask = p.shadow_mask;
    }
    (bytes, draws)
}

/// Les images de la toile : la couleur (plusieurs échantillons par pixel avec l'anticrénelage),
/// l'image finale lisible, la profondeur et le pochoir.
struct Target {
    size: (u32, u32),
    samples: u32,
    multisampled: Option<wgpu::TextureView>,
    resolved: wgpu::Texture,
    depth: wgpu::TextureView,
}

/// Le second peintre. Se garde d'une image à l'autre (recettes, tampons, toile).
pub struct HdRenderer {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    bind_group: wgpu::BindGroup,
    frame: wgpu::Buffer,
    textures: wgpu::Buffer,
    palettes: wgpu::Buffer,
    pipelines: HashMap<(Kind, u32), wgpu::RenderPipeline>,
    target: Option<Target>,
    /// La mémoire vidéo déjà envoyée à la carte (tenue : son adresse ne peut pas resservir).
    sent_vram: Option<Arc<VideoMemory>>,
    /// Les textures lissées au lieu de leurs carrés (réglage `smooth_textures`).
    pub smooth_textures: bool,
}

impl HdRenderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("hd.wgsl"));
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hd : mémoire vidéo"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage(1),
                storage(2),
            ],
        });
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let frame = buffer("hd : DISP3DCNT", 16, wgpu::BufferUsages::UNIFORM);
        let textures = buffer(
            "hd : textures",
            hadron_raster::texture::TEXTURE_SIZE as u64,
            wgpu::BufferUsages::STORAGE,
        );
        let palettes = buffer(
            "hd : palettes",
            hadron_raster::texture::PALETTE_SIZE as u64,
            wgpu::BufferUsages::STORAGE,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hd : mémoire vidéo"),
            layout: &group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: textures.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: palettes.as_entire_binding(),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hd"),
            bind_group_layouts: &[Some(&group_layout)],
            immediate_size: 0,
        });
        Self {
            shader,
            layout,
            bind_group,
            frame,
            textures,
            palettes,
            pipelines: HashMap::new(),
            target: None,
            sent_vram: None,
            smooth_textures: false,
        }
    }

    /// La toile de `scale` fois `width` × 192 (256, ou [`WIDE_WIDTH`] au large), à `samples`
    /// échantillons par pixel (1 : sans anticrénelage ; 4 : MSAA ×4), refaite si elle a changé.
    fn target(&mut self, device: &wgpu::Device, width: u32, scale: u32, samples: u32) {
        let size = (width * scale, 192 * scale);
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.size == size && t.samples == samples)
        {
            return;
        }
        let texture = |label, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let resolved = texture(
            "hd : image",
            FORMAT,
            1,
            attachment | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let multisampled = (samples > 1).then(|| {
            texture("hd : échantillons", FORMAT, samples, attachment)
                .create_view(&Default::default())
        });
        let depth = texture(
            "hd : profondeur et pochoir",
            DEPTH_FORMAT,
            samples,
            attachment,
        )
        .create_view(&Default::default());
        self.target = Some(Target {
            size,
            samples,
            multisampled,
            resolved,
            depth,
        });
        // Les recettes dépendent du nombre d'échantillons.
        self.pipelines.retain(|(_, s), _| *s == samples);
    }

    /// La recette de dessin d'une sorte de polygones.
    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        kind: Kind,
        samples: u32,
    ) -> &wgpu::RenderPipeline {
        let (shader, layout) = (&self.shader, &self.layout);
        self.pipelines
            .entry((kind, samples))
            .or_insert_with(|| create_pipeline(device, layout, shader, kind, samples))
    }

    /// L'image du dernier [`Self::render`], s'il y en a eu un.
    pub fn last(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref().map(|t| &t.resolved)
    }

    /// Dessine `list` avec la mémoire vidéo `vram` (`disp3dcnt` : le registre de la puce) sur
    /// une toile de `scale` fois `width` × 192 (256 ; [`WIDE_WIDTH`] pour une liste vue au large)
    /// à `samples` échantillons par pixel ; rend l'image (RGBA prémultiplié, transparente là où
    /// rien n'est dessiné).
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        list: &DrawList,
        vram: &Arc<VideoMemory>,
        disp3dcnt: u32,
        width: u32,
        scale: u32,
        samples: u32,
    ) -> &wgpu::Texture {
        self.target(device, width, scale, samples);
        // décision : la mémoire vidéo envoyée entière quand elle change (640 Kio : rien à côté de
        // ce que la carte transfère), plutôt que de suivre ce qui a changé dedans ; les images
        // intermédiaires d'un tour partagent la sienne.
        if !self
            .sent_vram
            .as_ref()
            .is_some_and(|v| Arc::ptr_eq(v, vram))
        {
            queue.write_buffer(&self.textures, 0, &vram.textures);
            queue.write_buffer(&self.palettes, 0, &vram.palettes);
            self.sent_vram = Some(vram.clone());
        }
        let mut frame = [0u8; 16];
        frame[..4].copy_from_slice(&disp3dcnt.to_le_bytes());
        frame[4] = u8::from(self.smooth_textures);
        queue.write_buffer(&self.frame, 0, &frame);
        let (bytes, draws) = prepare(list);
        let vertices = (!bytes.is_empty()).then(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("hd : sommets"),
                contents: &bytes,
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        for draw in &draws {
            self.pipeline(device, draw.kind, samples);
        }
        let target = self.target.as_ref().expect("toile prête");
        let resolved = target.resolved.create_view(&Default::default());
        let (view, resolve_target) = match &target.multisampled {
            Some(m) => (m, Some(&resolved)),
            None => (&resolved, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hd"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    // `CLEAR_COLOR` de CRA : noir, opacité 0.
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.bind_group, &[]);
        if let Some(vertices) = &vertices {
            pass.set_vertex_buffer(0, vertices.slice(..));
        }
        for draw in &draws {
            pass.set_pipeline(&self.pipelines[&(draw.kind, samples)]);
            pass.set_stencil_reference(draw.stencil);
            pass.draw(draw.vertices.clone(), 0..1);
        }
        drop(pass);
        &target.resolved
    }
}

/// Une recette de dessin : le shader, la profondeur, le pochoir et le mélange de la sorte
/// `kind`, à `samples` échantillons par pixel.
fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    kind: Kind,
    samples: u32,
) -> wgpu::RenderPipeline {
    use wgpu::{CompareFunction as Cmp, StencilOperation as Op};
    let face = |compare, fail_depth, pass| wgpu::StencilFaceState {
        compare,
        fail_op: Op::Keep,
        depth_fail_op: fail_depth,
        pass_op: pass,
    };
    let stencil = |state: wgpu::StencilFaceState, read_mask, write_mask| wgpu::StencilState {
        front: state,
        back: state,
        read_mask,
        write_mask,
    };
    // La profondeur testée (strictement devant, ou égale à peu près), écrite ou non ; le
    // pochoir ; le mélange ; la couleur écrite ou non.
    let less = |equal: bool| if equal { Cmp::LessEqual } else { Cmp::Less };
    let (compare, write, stencil_state, blend, color) = match kind {
        Kind::Opaque { equal } => (
            less(equal),
            true,
            stencil(face(Cmp::Always, Op::Keep, Op::Replace), 0xFF, ID_BITS),
            None,
            true,
        ),
        Kind::Translucent { equal, depth } => (
            less(equal),
            depth,
            Default::default(),
            Some(premultiplied()),
            true,
        ),
        Kind::ClearMarks => (
            Cmp::Always,
            false,
            stencil(face(Cmp::Always, Op::Zero, Op::Zero), 0xFF, MASK_BIT),
            None,
            false,
        ),
        Kind::Mask => (
            Cmp::Less,
            false,
            stencil(face(Cmp::Always, Op::Replace, Op::Keep), 0xFF, MASK_BIT),
            None,
            false,
        ),
        Kind::Unmark => (
            Cmp::Always,
            false,
            stencil(
                face(Cmp::Equal, Op::Keep, Op::Zero),
                MASK_BIT | ID_BITS,
                MASK_BIT,
            ),
            None,
            false,
        ),
        Kind::Shadow { depth } => (
            Cmp::Less,
            depth,
            stencil(face(Cmp::Equal, Op::Keep, Op::Zero), MASK_BIT, MASK_BIT),
            Some(premultiplied()),
            true,
        ),
    };
    let full = kind == Kind::ClearMarks;
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hd"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(if full { "vs_full" } else { "vs_main" }),
            compilation_options: Default::default(),
            buffers: if full {
                &[]
            } else {
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_SIZE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &VERTEX_ATTRIBUTES,
                })]
            },
        },
        // Les faces de dos sont déjà jetées par la puce : la carte dessine tout.
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: stencil_state,
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if full { "fs_none" } else { "fs_main" }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend,
                write_mask: if color {
                    wgpu::ColorWrites::ALL
                } else {
                    wgpu::ColorWrites::empty()
                },
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Le mélange d'une couleur prémultipliée : `source + destination · (1 − a)` ; l'opacité gardée
/// est la plus grande des deux (`Shading::alpha_blend`).
fn premultiplied() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        },
    }
}

// --- La recette d'un écran (B2) -----------------------------------------------------------------

thread_local! {
    /// Le dessin haute définition est-il demandé (le réglage du joueur, posé par l'aventure à
    /// chaque tour) ? Un interrupteur du seul travail en plus : les peintres de l'aventure ne
    /// gardent la notice de leur 3D ([`Painted::hd`]) que s'il est allumé, et les combats ne font
    /// leurs recettes qu'alors ; une composition fait la sienne dès que sa 3D porte une notice
    /// ([`shot`]). Les recettes, elles, voyagent avec les écrans.
    ///
    /// Propre à chaque fil : l'aventure joue et peint sur un seul fil (celui de la fenêtre), et des
    /// tests qui rejouent plusieurs films en parallèle ne s'éteignent pas l'un l'autre.
    static WANTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// L'écran large voulu (13.5) : les recettes du combat portent alors leur panorama élargi.
    static WIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Les Robos du combat montrés avec leurs modèles du Garage (13.7).
    static DETAILED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Montre en combat les modèles du Garage des Robos, ou ceux du combat (sur ce fil).
pub fn set_detailed(on: bool) {
    DETAILED.set(on);
}

/// Les modèles du Garage sont-ils montrés en combat (sur ce fil) ?
pub fn detailed() -> bool {
    DETAILED.get()
}

/// Allume ou éteint l'écran large (sur ce fil).
pub fn set_wide(on: bool) {
    WIDE.set(on);
}

/// L'écran large est-il voulu (sur ce fil) ?
pub fn wide() -> bool {
    WIDE.get()
}

/// Allume ou éteint le travail du dessin haute définition (sur ce fil).
pub fn set_wanted(on: bool) {
    WANTED.set(on);
}

/// Le travail du dessin haute définition est-il allumé (sur ce fil) ?
pub fn wanted() -> bool {
    WANTED.get()
}

/// La recette d'un écran, partagée ; celles des deux écrans d'une image (haut, bas).
pub type Recipe = Option<Arc<HdRecipe>>;
pub type Recipes = [Recipe; 2];

/// Une image 3D peinte par le rastériseur, avec sa notice : de quoi la redessiner en haute
/// définition (seulement si le travail est allumé). Se lit comme l'image (`Deref`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Painted {
    pub image: Image,
    pub hd: Option<Arc<Hd3d>>,
}

impl std::ops::Deref for Painted {
    type Target = Image;
    fn deref(&self) -> &Image {
        &self.image
    }
}

impl PartialEq for Hd3d {
    /// Deux notices sont égales si elles sont la même (les images, elles, se comparent).
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for Hd3d {}

/// L'image `image` peinte d'après `list` et la mémoire vidéo `vram`, avec sa notice si le
/// travail du dessin haute définition est allumé.
pub fn painted(image: Image, list: &DrawList, vram: &VideoMemory) -> Painted {
    let hd = wanted().then(|| {
        Arc::new(Hd3d {
            list: list.clone(),
            vram: Arc::new(vram.clone()),
            disp3dcnt: crate::software::DISP3DCNT,
        })
    });
    Painted { image, hd }
}

/// L'écran que dessine `engine` avec la 3D `layer` (posée sur BG0 du moteur), et sa recette si
/// la 3D porte sa notice (elle n'en porte que si le travail était allumé à sa peinture).
pub fn shot<'a>(engine: Engine<'a>, layer: Option<&'a Painted>) -> (Vec<u8>, Recipe) {
    let engine = Engine {
        layer3d: layer.map(|p| &p.image),
        ..engine
    };
    match layer.and_then(|p| p.hd.clone()) {
        Some(scene) => {
            let recipe = recipe(engine, scene);
            (recipe.composite.clone(), Some(Arc::new(recipe)))
        }
        _ => (engine.draw().to_rgba8(), None),
    }
}

/// La 3D d'une image, de quoi la redessiner : la liste rangée, la mémoire vidéo et `DISP3DCNT`.
/// Partagée par les écrans qui la montrent (les deux images d'un tour de combat).
#[derive(Clone, Debug)]
pub struct Hd3d {
    pub list: DrawList,
    /// Partagée (640 Kio) : les images intermédiaires d'un tour la reprennent sans la recopier,
    /// et la carte graphique ne la reçoit qu'une fois par tour ([`HdRenderer::render`]).
    pub vram: Arc<VideoMemory>,
    pub disp3dcnt: u32,
}

/// La recette haute définition d'un écran : sa 3D, la photo qu'elle accompagne (l'écran tel que
/// le moteur 2D l'a composé), la 2D de derrière la 3D, et la luminosité de l'écran entier.
///
/// Un pixel ne passe en haute définition que si la 3D y est la couche visible **et** que la
/// photo montrée y est encore celle de la recette (un menu, la flèche du stylet, un écran figé
/// gardent leur photo).
#[derive(Clone, Debug)]
pub struct HdRecipe {
    pub scene: Arc<Hd3d>,
    /// La photo (RGBA, 256 × 192).
    pub composite: Vec<u8>,
    /// La 2D sans la 3D, sans la luminosité (RGBA) ; alpha 255 là où la 3D est la couche visible.
    pub behind: Vec<u8>,
    /// `MASTER_BRIGHT` du moteur.
    pub master_bright: u16,
    /// L'écran large (13.5) : la 2D de derrière la 3D sur toute la largeur large (RGBA,
    /// [`WIDE_WIDTH`] × 192, sans la luminosité) ; posée sous la 3D dans les bandes des côtés.
    /// Seules les scènes qui savent l'élargir la donnent (le fond d'arène du combat). Alpha nul :
    /// pas de 3D ici, la couleur telle quelle, sa luminosité déjà faite ([`crate::shop_wide`]).
    pub back_wide: Option<Vec<u8>>,
}

/// La couleur repère de la 3D témoin, sur 6 bits par canal, et telle que le moteur 2D la rend
/// en 8 bits (`(c << 2) | (c >> 4)`).
const MARKER: [u32; 3] = [63, 1, 62];
const MARKER8: [u8; 3] = [255, 4, 251];

/// La 3D témoin : la couleur repère, opaque, partout.
fn marker() -> &'static Image {
    static IMAGE: OnceLock<Image> = OnceLock::new();
    IMAGE.get_or_init(|| Image {
        pixels: vec![MARKER[0] | (MARKER[1] << 8) | (MARKER[2] << 16) | (31 << 24); 256 * 192],
    })
}

/// La recette de l'écran que dessine `engine` (sa 3D `scene`) : la photo, puis le moteur 2D
/// inchangé passé deux fois, la luminosité éteinte : avec la 3D témoin (là où la couleur repère
/// ressort, la 3D est la couche visible), puis sans 3D (ce qu'il y a derrière). Un pixel 2D de la
/// couleur repère par hasard est écarté : il l'a aussi sans 3D.
pub fn recipe(engine: Engine<'_>, scene: Arc<Hd3d>) -> HdRecipe {
    let composite = engine.draw().to_rgba8();
    let mut registers = engine.registers;
    registers.master_bright = 0;
    let probe = Engine {
        registers,
        layer3d: Some(marker()),
        ..engine
    }
    .draw()
    .to_rgba8();
    let mut behind = Engine {
        registers,
        layer3d: None,
        ..engine
    }
    .draw()
    .to_rgba8();
    for (b, p) in behind.chunks_mut(4).zip(probe.chunks(4)) {
        let shows = p[..3] == MARKER8 && b[..3] != MARKER8;
        b[3] = if shows { 255 } else { 0 };
    }
    HdRecipe {
        scene,
        composite,
        behind,
        master_bright: engine.registers.master_bright,
        back_wide: None,
    }
}

// --- L'assemblage (B2) ---------------------------------------------------------------------------

/// Le compositeur : la 3D haute définition posée sur la 2D agrandie, d'après une recette.
pub struct HdCompositor {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// La photo montrée et la 2D de derrière (avec le masque), 256 × 192 chacune ; la 2D de
    /// derrière au large ([`WIDE_WIDTH`] × 192).
    shown: wgpu::Texture,
    behind: wgpu::Texture,
    back_wide: wgpu::Texture,
    /// Le format de la feuille de la fenêtre ; l'image assemblée est rangée sans sRGB
    /// (`storage`) et lue avec (`format`) : les octets passent tels quels, comme les photos.
    format: wgpu::TextureFormat,
    output: Option<wgpu::Texture>,
}

impl HdCompositor {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("hd_compose.wgsl"));
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hd : assemblage"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
                texture_entry(4),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hd : assemblage"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hd : assemblage"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.remove_srgb_suffix().into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let small = |label, width| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height: 192,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hd : luminosité"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniform,
            shown: small("hd : photo", 256),
            behind: small("hd : derrière", 256),
            back_wide: small("hd : derrière au large", BACK_WIDTH),
            format,
            output: None,
        }
    }

    /// Assemble l'écran : la photo montrée `shown` (RGBA 256 × 192, menus compris), la recette
    /// `recipe` et sa 3D déjà redessinée `scene3d` ; rend l'image assemblée, à la taille de
    /// `scene3d`, à lire au format de la feuille. Une 3D au large ([`WIDE_WIDTH`] de large) et
    /// une recette qui porte son derrière au large : le centre comme d'habitude, les bandes des
    /// côtés en 3D sur ce derrière.
    pub fn compose(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        recipe: &HdRecipe,
        shown: &[u8],
        scene3d: &wgpu::Texture,
    ) -> wgpu::TextureView {
        // Le masque : la 3D visible, et la photo montrée encore celle de la recette.
        let mut behind = recipe.behind.clone();
        for ((b, now), then) in behind
            .chunks_mut(4)
            .zip(shown.chunks(4))
            .zip(recipe.composite.chunks(4))
        {
            if now != then {
                b[3] = 0;
            }
        }
        let write = |texture: &wgpu::Texture, rgba: &[u8]| {
            queue.write_texture(
                texture.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(texture.width() * 4),
                    rows_per_image: None,
                },
                texture.size(),
            );
        };
        write(&self.shown, shown);
        write(&self.behind, &behind);
        // Au large : une 3D plus large que 4:3, et le derrière qui va avec.
        let size = scene3d.size();
        let wide = size.width * 192 > size.height * 256 && recipe.back_wide.is_some();
        if let Some(back) = recipe.back_wide.as_ref().filter(|_| wide) {
            write(&self.back_wide, back);
        }
        // La largeur au large en pixels DS (342 ou 380), celle de la 3D ; 0 : pas au large.
        let width = if wide {
            (size.width * 192 + size.height / 2) / size.height
        } else {
            0
        };
        let mut uniform = [0u8; 16];
        uniform[..4].copy_from_slice(&u32::from(recipe.master_bright).to_le_bytes());
        uniform[4..8].copy_from_slice(&width.to_le_bytes());
        queue.write_buffer(&self.uniform, 0, &uniform);
        if self.output.as_ref().is_none_or(|o| o.size() != size) {
            self.output = Some(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hd : écran assemblé"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format.remove_srgb_suffix(),
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[self.format],
            }));
        }
        let output = self.output.as_ref().expect("image assemblée");
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hd : assemblage"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view(&self.shown)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&view(&self.behind)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&view(scene3d)),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&view(&self.back_wide)),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hd : assemblage"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view(output),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        output.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.format),
            ..Default::default()
        })
    }

    /// L'image assemblée par le dernier [`Self::compose`] (pour la relire dans les tests).
    pub fn output(&self) -> Option<&wgpu::Texture> {
        self.output.as_ref()
    }
}

// --- Les images intermédiaires (13.5) -------------------------------------------------------------

/// L'écran `shown` avec la 3D `image` (256 × 192, du rastériseur) posée d'après la recette
/// `recipe`, comme le moteur 2D l'aurait fait : là où la 3D est la couche visible et la photo
/// montrée encore celle de la recette, le pixel 3D sur la 2D de derrière (par son alpha), puis la
/// luminosité maître. Les images intermédiaires en qualité DS.
///
/// décision : un pixel 3D translucide est toujours fondu avec la 2D de derrière (`blend5`), sans
/// lire si cette couche est une seconde cible de `BLDCNT` : la recette ne le garde pas, et ces
/// pixels (les bords d'un Robo sur un fond 2D) ne vivent que le temps d'une image intermédiaire.
pub fn compose_ds(recipe: &HdRecipe, shown: &[u8], image: &Image) -> Vec<u8> {
    // Les octets 8 bits du moteur 2D (`(c << 2) | (c >> 4)`) ramenés à ses 6 bits, et retour.
    let six = |p: &[u8]| {
        u32::from(p[0] >> 2) | (u32::from(p[1] >> 2) << 8) | (u32::from(p[2] >> 2) << 16)
    };
    let eight = |c: u32| (((c & 0x3F) << 2) | ((c & 0x3F) >> 4)) as u8;
    let mut out = shown.to_vec();
    let pixels = out
        .chunks_mut(4)
        .zip(recipe.behind.chunks(4))
        .zip(recipe.composite.chunks(4))
        .zip(&image.pixels);
    for (((o, back), then), &p) in pixels {
        if back[3] != 255 || o != then {
            continue;
        }
        // Alpha 0 : la 3D est transparente, la 2D de derrière se montre.
        let c = match (p >> 24) & 0x1F {
            0 => six(back),
            _ => blend5(p, six(back)),
        };
        let c = master_brightness(c, recipe.master_bright);
        o[..3].copy_from_slice(&[eight(c), eight(c >> 8), eight(c >> 16)]);
    }
    out
}

/// Les images DS par seconde (≈ 59,83).
const DS_FPS: f64 =
    hadron_sim::cadence::DS_CLOCK_HZ as f64 / hadron_sim::cadence::CYCLES_PER_FRAME as f64;

/// Les images intermédiaires (13.5) : la fenêtre montre le tour d'avant qui glisse vers le
/// dernier.
///
/// Image : un folioscope dont on aurait dessiné des pages en plus entre deux pages du jeu. Le jeu
/// garde sa cadence (un tour toutes les deux images DS, ADR-0009) ; la fenêtre, elle, montre
/// avec un tour de retard : au tour qui vient d'arriver, encore la page d'avant, puis les pages
/// glissées, jusqu'à la nouvelle.
///
/// Détail : à chaque tour (`toured`), les écrans montrés juste avant deviennent la page d'avant.
/// À chaque image de la fenêtre (`frame`), une nouvelle image intermédiaire si son rendez-vous
/// est venu (un tous les `1 / rate` s, quelle que soit la cadence du jeu : 144 images par
/// seconde font 4,8 images par tour ; à un quart d'intervalle près, pour que la synchronisation
/// verticale n'en fasse pas sauter), sinon la même ; son moment `t` (0 à 1) est l'instant de sa
/// fenêtre rapporté au tour. Sans limite de fréquence : à chaque image. L'écran le plus proche
/// de `t` sert
/// de base (sa 2D, sa recette), et chaque écran dont la 3D a changé (deux recettes, deux scènes)
/// reçoit sa 3D glissée ([`DrawList::between`]) : dans sa recette (le dessin haute définition la
/// redessine) et, en qualité DS, peinte par le rastériseur et posée sur la 2D ([`compose_ds`]).
#[derive(Default)]
pub struct Tween {
    /// Les écrans montrés avant le dernier tour.
    before: Option<crate::garage_scene::Shots>,
    /// Le moment du dernier tour, en images DS.
    at: f64,
    /// Les 3D glissées déjà faites pour chaque écran : de, vers, moment, et la 3D (avec son image
    /// du rastériseur en qualité DS). La fenêtre se redessine plus souvent qu'une page ne change.
    made: [Option<Made>; 2],
    renderer: Renderer,
    /// Les tours joués, et la page montrée par le dernier `frame` ([`Self::page`]).
    tours: u64,
    page: u64,
    /// Les images intermédiaires montrées, l'instant de la dernière, et le rendez-vous de la
    /// suivante (en images DS).
    shown: u64,
    shown_at: f64,
    next: f64,
    /// Le moment montré par le dernier `frame`, s'il est entre deux tours ([`Self::moment`]).
    moment: Option<f64>,
}

struct Made {
    from: Arc<Hd3d>,
    to: Arc<Hd3d>,
    t: f64,
    scene: Arc<Hd3d>,
    image: Option<Image>,
}

impl Tween {
    /// Un tour du jeu vient d'être joué, à l'image DS `at` : les écrans du jeu montrés
    /// jusque-là, `shown` (ceux que la fenêtre garde, [`Self::frame`]), deviennent la page
    /// d'avant.
    pub fn toured(&mut self, at: f64, shown: Option<crate::garage_scene::Shots>) {
        self.before = shown;
        self.at = at;
        self.tours += 1;
    }

    /// La page montrée par le dernier [`Self::frame`] : une image du jeu (la fin d'un tour) ou
    /// une image intermédiaire (par son rang dans l'horloge des images). Le compteur d'images
    /// compte les pages différentes : une image qui attend le tour suivant ne compte pas deux
    /// fois.
    pub fn page(&self) -> u64 {
        self.page
    }

    /// Le moment (strictement entre 0 et 1) de l'image intermédiaire montrée par le dernier
    /// [`Self::frame`] ; `None` si c'était une image du jeu. La carte, dessinée en 2D, glisse
    /// ses défilements et ses personnages à ce moment (`Adventure::map_top_between`).
    pub fn moment(&self) -> Option<f64> {
        self.moment
    }

    /// Les écrans à montrer à l'image DS `now` (un tour : `frames_per_tour` images DS), d'après
    /// les derniers écrans du jeu `shots`, à `rate` images par seconde (`None` : aucune image
    /// intermédiaire, les écrans du jeu tels quels ; l'infini : sans limite) ; `hd` : le dessin
    /// haute définition (sinon le rastériseur peint la 3D glissée).
    pub fn frame(
        &mut self,
        shots: &crate::garage_scene::Shots,
        now: f64,
        frames_per_tour: f64,
        rate: Option<f64>,
        hd: bool,
    ) -> crate::garage_scene::Shots {
        // Les images du jeu se comptent deux par tour sur la ligne du temps (fin du tour d'avant,
        // fin de celui-ci) ; les images intermédiaires à part, par leur rang.
        self.page = self.tours * 2;
        self.moment = None;
        let Some(rate) = rate else {
            self.before = None;
            self.made = [None, None];
            return shots.clone();
        };
        let Some(before) = &self.before else {
            return shots.clone();
        };
        // Une nouvelle image quand son rendez-vous est venu (un tous les `1 / rate` s, à un
        // quart d'intervalle près : les rafraîchissements de l'écran ne tombent pas pile), sinon
        // la même ; elle montre l'instant de sa fenêtre. Sans limite : chaque fois.
        let length = if rate.is_finite() { DS_FPS / rate } else { 0.0 };
        if now >= self.next - length / 4.0 {
            // Le rendez-vous suivant, sans laisser s'accumuler un retard.
            self.next = (self.next + length).max(now - length);
            self.shown_at = now;
            self.shown += 1;
        }
        let t = ((self.shown_at - self.at) / frames_per_tour).clamp(0.0, 1.0);
        self.page = (1 << 63) | self.shown;
        self.moment = (t > 0.0 && t < 1.0).then_some(t);
        if t >= 1.0 {
            return shots.clone();
        }
        if t <= 0.0 {
            return before.clone();
        }
        let ((top, bottom), mut recipes) = if t < 0.5 {
            before.clone()
        } else {
            shots.clone()
        };
        let mut screens = [top, bottom];
        for k in 0..2 {
            let (Some(from), Some(to), Some(base)) = (&before.1[k], &shots.1[k], &recipes[k])
            else {
                continue;
            };
            let (from, to) = (&from.scene, &to.scene);
            if Arc::ptr_eq(from, to) {
                continue;
            }
            let fresh = self.made[k].as_ref().is_some_and(|m| {
                Arc::ptr_eq(&m.from, from)
                    && Arc::ptr_eq(&m.to, to)
                    && m.t == t
                    && m.image.is_some() != hd
            });
            if !fresh {
                let list = from.list.between(&to.list, t as f32);
                let image = (!hd).then(|| {
                    crate::software::render_list(&mut self.renderer, &base.scene.vram, &list)
                });
                let scene = Arc::new(Hd3d {
                    list,
                    vram: base.scene.vram.clone(),
                    disp3dcnt: base.scene.disp3dcnt,
                });
                self.made[k] = Some(Made {
                    from: from.clone(),
                    to: to.clone(),
                    t,
                    scene,
                    image,
                });
            }
            let made = self.made[k].as_ref().expect("3D glissée");
            if let Some(image) = &made.image {
                screens[k] = compose_ds(base, &screens[k], image);
            }
            recipes[k] = Some(Arc::new(HdRecipe {
                scene: made.scene.clone(),
                ..HdRecipe::clone(base)
            }));
        }
        let [top, bottom] = screens;
        ((top, bottom), recipes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un écran d'une seule couleur, avec sa recette : la 3D (une liste vide, une scène à elle)
    /// partout la couche visible, devant une 2D grise.
    fn shots(gray: u8) -> crate::garage_scene::Shots {
        let photo = [gray, gray, gray, 255].repeat(256 * 192);
        let scene = Arc::new(Hd3d {
            list: DrawList::default(),
            vram: Arc::new(VideoMemory::new()),
            disp3dcnt: 0,
        });
        let recipe = HdRecipe {
            scene,
            composite: photo.clone(),
            behind: [8, 8, 8, 255].repeat(256 * 192),
            master_bright: 0,
            back_wide: None,
        };
        ((photo.clone(), photo), [Some(Arc::new(recipe)), None])
    }

    /// Les images montrées par seconde, l'écran rafraîchi à `refresh` Hz avec un retard de
    /// ±1 ms à chaque fois, la fréquence visée `rate`, le jeu qui envoie ses tours à sa cadence.
    fn shown_per_second(refresh: f64, rate: f64) -> u64 {
        let mut tween = Tween::default();
        let after = shots(200);
        let (mut at, mut seen, mut last) = (0.0, 0, None);
        tween.toured(at, Some(shots(100)));
        let mut jitter = 0x1234_5678u32;
        for k in 0..(refresh as usize * 2) {
            jitter = jitter.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let ms = f64::from(jitter >> 16) / 65_536.0 * 2.0 - 1.0;
            let now = (k as f64 / refresh + ms / 1000.0) * DS_FPS;
            while now - at >= 2.0 {
                at += 2.0;
                tween.toured(at, Some(after.clone()));
            }
            tween.frame(&after, now, 2.0, Some(rate), true);
            if k as f64 >= refresh && last != Some(tween.page()) {
                seen += 1;
            }
            last = Some(tween.page());
        }
        seen
    }

    /// La fréquence visée tenue, avec la synchronisation verticale (un écran à 170 Hz qui ne
    /// rafraîchit pas pile) ou sans (un écran très rapide) ; jamais au-dessus.
    #[test]
    fn the_aimed_frame_rate_holds_under_vsync() {
        for (refresh, rate, expected) in [
            (170.0, 170.0, 170),
            (170.0, 144.0, 144),
            (170.0, 120.0, 120),
            (170.0, 200.0, 170),
            (1000.0, 144.0, 144),
            (1000.0, 240.0, 240),
        ] {
            let seen = shown_per_second(refresh, rate);
            assert!(
                seen.abs_diff(expected) <= 2,
                "écran {refresh} Hz, visé {rate} : {seen} images"
            );
        }
    }

    #[test]
    fn the_window_shows_the_last_tour_sliding_to_the_new_one() {
        // Deux images par tour (un tour : deux images DS) : une image toutes les images DS.
        let rate = Some(DS_FPS);
        let mut tween = Tween::default();
        let (before, after) = (shots(100), shots(200));
        // Avant tout tour : les écrans du jeu tels quels.
        assert_eq!(tween.frame(&before, 0.0, 2.0, rate, false).0, before.0);
        tween.toured(10.0, Some(before.clone()));
        // Au tour : encore la page d'avant ; un tour plus tard, la nouvelle.
        assert_eq!(tween.frame(&after, 10.0, 2.0, rate, false).0, before.0);
        let end_of_before = tween.page();
        assert_eq!(tween.frame(&after, 12.0, 2.0, rate, false).0, after.0);
        let end_of_after = tween.page();
        // Au milieu : la base est la nouvelle page (2D, écran du bas), sa 3D glissée et
        // repeinte (la liste vide : rien, la 2D de derrière se montre), dans une recette neuve.
        let ((top, bottom), recipes) = tween.frame(&after, 11.0, 2.0, rate, false);
        let middle = tween.page();
        assert_eq!(tween.moment(), Some(0.5));
        assert_eq!(bottom, after.0.1);
        assert_eq!(&top[..4], &[8, 8, 8, 255]);
        let scene = &recipes[0].as_ref().expect("recette").scene;
        assert!(!Arc::ptr_eq(scene, &after.1[0].as_ref().unwrap().scene));
        // La même image de l'horloge redemandée : la même 3D glissée, pas refaite.
        let again = tween.frame(&after, 11.1, 2.0, rate, false).1;
        assert!(Arc::ptr_eq(scene, &again[0].as_ref().unwrap().scene));
        // En haute définition : la photo de la base, la 3D glissée seulement dans la recette.
        assert_eq!(tween.frame(&after, 11.0, 2.0, rate, true).0, after.0);
        // Les pages : trois différentes (la fin du tour d'avant, le milieu, la fin du tour).
        assert_ne!(end_of_before, middle);
        assert_ne!(middle, end_of_after);
        assert_ne!(end_of_before, end_of_after);
        // Sans limite : chaque image a son instant.
        let mut unlimited = Tween::default();
        unlimited.toured(10.0, Some(before.clone()));
        unlimited.frame(&after, 10.7, 2.0, Some(f64::INFINITY), false);
        assert!((unlimited.moment().expect("intermédiaire") - 0.35).abs() < 1e-12);
        // Sans images intermédiaires : les écrans du jeu, sans retard.
        tween.toured(20.0, None);
        assert_eq!(tween.frame(&after, 20.0, 2.0, None, false).0, after.0);
    }
}
