//! Le Robo sur la carte graphique : envoi des données (une fois) et dessin (à chaque image).
//!
//! Image : la carte graphique a sa propre mémoire, comme un atelier séparé de notre bureau.
//! On y **déménage** une fois les ingrédients préparés par `hadron-assets` (sommets, triangles,
//! images) ; ensuite, à chaque image, on ne lui envoie plus que de courts ordres : « avec tel
//! programme et telle image, dessine tels triangles ».
//!
//! Repris du prototype A d'EXP-011 (`viewer-wgpu`, supprimé ; voir le commit `08ad5df`), sans le cadrage de la caméra
//! orbitale : ici, c'est la caméra du combat qui filme, et le Robo est posé dans le monde
//! par la matrice qu'on passe à `draw`.

use glam::Mat4;
use hadron_assets::{Blend, RoboScene, Wrap};
use wgpu::util::DeviceExt;

/// Taille d'un sommet dans le tampon : position (3 × 4 octets) + coordonnée de texture
/// (2 × 4 octets) + numéro de l'os suivi (4 octets).
const VERTEX_SIZE: u64 = 24;

/// Description d'un sommet pour la carte : où trouver chaque champ dans les 24 octets, et à
/// quel `@location` du shader il correspond.
const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 12,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint32,
        offset: 20,
        shader_location: 2,
    },
];

use crate::screen::DEPTH_FORMAT;

/// Un morceau du Robo, déjà dans la mémoire de la carte.
struct GpuPart {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// L'image du morceau et sa façon d'être lue (groupe 1 du shader).
    texture: wgpu::BindGroup,
    /// Transparence progressive : dessiné après les autres, sans écrire la profondeur.
    blend: bool,
    double_sided: bool,
}

/// Le Robo entier sur la carte graphique.
/// L'aspect d'un Robo à l'écran (EXP-032, **provisoire**, L2) : en attendant l'éclairage de
/// la DS (Phase 9), une teinte qui multiplie ses textures, ou une couleur pleine qui les
/// remplace (la dorure : le jeu détache les textures et dore les matériaux). Couleurs en
/// linéaire (la sortie est en sRGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub tint: [f32; 3],
    pub solid: Option<[f32; 3]>,
}

impl Look {
    /// Les textures telles quelles.
    pub const NORMAL: Look = Look {
        tint: [1.0; 3],
        solid: None,
    };
}

pub struct GpuRobo {
    parts: Vec<GpuPart>,
    camera_buffer: wgpu::Buffer,
    camera: wgpu::BindGroup,
    /// Une matrice par os (16 nombres chacune) : la pose courante.
    joints_buffer: wgpu::Buffer,
    joint_count: usize,
    /// Les 4 « recettes » de dessin : `pipelines[transparent][deux faces]`.
    pipelines: [[wgpu::RenderPipeline; 2]; 2],
}

impl GpuRobo {
    /// Déménage le Robo dans la mémoire de la carte et prépare les recettes de dessin.
    /// `target` est le format de la toile (la surface de la fenêtre).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &RoboScene,
        target: wgpu::TextureFormat,
    ) -> Self {
        // --- Les « formulaires » des groupes du shader (ce que chaque groupe contient). ---
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("caméra et os"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    // La caméra et l'aspect (lu par le programme de pixels).
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // Les matrices des os : un tableau dont la taille dépend du Robo, d'où un
                // tampon « de stockage » (taille libre) plutôt qu'« uniforme » (taille fixe
                // dans le shader).
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        // --- La caméra : 16 nombres (une matrice 4×4), puis l'aspect (2 × 4 nombres), réécrits
        // à chaque image. ---
        let camera_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("caméra"),
            size: 96,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // --- Les os : au départ, toutes les matrices valent l'identité (« ne bouge pas ») :
        // le Robo reste en pose de repos tant qu'aucune animation n'est jouée. ---
        let joint_count = scene.joint_count;
        let identity: Vec<u8> = glam::Mat4::IDENTITY
            .to_cols_array()
            .repeat(joint_count)
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let joints_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("os"),
            contents: &identity,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let camera = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("caméra et os"),
            layout: &camera_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: joints_buffer.as_entire_binding(),
                },
            ],
        });

        // --- Les images. Si la toile est en sRGB, l'image aussi : les couleurs de la DS
        // passent alors telles quelles, sans conversion visible. ---
        let image_format = if target.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let upload = |name: &str, width: u32, height: u32, rgba: &[u8]| {
            device
                .create_texture_with_data(
                    queue,
                    &wgpu::TextureDescriptor {
                        label: Some(name),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: image_format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    rgba,
                )
                .create_view(&Default::default())
        };
        let images: Vec<wgpu::TextureView> = scene
            .textures
            .iter()
            .map(|t| upload(&t.name, t.width, t.height, &t.rgba))
            .collect();
        // Un morceau sans texture est peint avec un pixel blanc.
        let white = upload("blanc", 1, 1, &[255; 4]);

        // --- Les morceaux. ---
        let parts = scene
            .parts
            .iter()
            .map(|part| {
                let vertices: Vec<u8> = part
                    .vertices
                    .iter()
                    .flat_map(|v| {
                        let floats = v.position.into_iter().chain(v.uv);
                        floats
                            .flat_map(f32::to_le_bytes)
                            .chain(v.joint.to_le_bytes())
                    })
                    .collect();
                let indices: Vec<u8> = part.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                // « Au plus proche » : chaque pixel prend la couleur du texel le plus proche,
                // sans flou, comme la DS.
                let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                    address_mode_u: address_mode(part.wrap[0]),
                    address_mode_v: address_mode(part.wrap[1]),
                    mag_filter: wgpu::FilterMode::Nearest,
                    min_filter: wgpu::FilterMode::Nearest,
                    ..Default::default()
                });
                let image = part.texture.map_or(&white, |t| &images[t]);
                GpuPart {
                    vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("sommets"),
                        contents: &vertices,
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("triangles"),
                        contents: &indices,
                        usage: wgpu::BufferUsages::INDEX,
                    }),
                    index_count: part.indices.len() as u32,
                    texture: device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("texture"),
                        layout: &texture_layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(image),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(&sampler),
                            },
                        ],
                    }),
                    blend: part.blend == Blend::Blend,
                    double_sided: part.double_sided,
                }
            })
            .collect();

        // --- Les recettes de dessin (« pipelines »). ---
        let shader = device.create_shader_module(wgpu::include_wgsl!("robo.wgsl"));
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("robo"),
            bind_group_layouts: &[Some(&camera_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |blend, double_sided| {
            create_pipeline(device, &layout, &shader, target, blend, double_sided)
        };
        let pipelines = [
            [pipeline(false, false), pipeline(false, true)],
            [pipeline(true, false), pipeline(true, true)],
        ];

        Self {
            parts,
            camera_buffer,
            camera,
            joints_buffer,
            joint_count,
            pipelines,
        }
    }

    /// Pose le Robo : une matrice par os (rangée colonne par colonne), comme une image de
    /// `SceneAnimation::frames`. Elle emmène chaque sommet de sa pose de repos à sa pose
    /// animée.
    pub fn set_pose(&self, queue: &wgpu::Queue, matrices: &[[f32; 16]]) {
        assert_eq!(matrices.len(), self.joint_count, "une matrice par os");
        let bytes: Vec<u8> = matrices
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        queue.write_buffer(&self.joints_buffer, 0, &bytes);
    }

    /// Dessine le Robo dans une passe de rendu déjà ouverte. `matrix` = caméra × placement :
    /// elle emmène un point du Robo (repère du modèle) à sa place sur l'écran.
    ///
    /// Un même `GpuRobo` ne se dessine qu'**une fois** par passe : sa matrice est réécrite
    /// avant que la passe parte, donc deux dessins prendraient tous deux la dernière.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        view_projection: Mat4,
    ) {
        self.draw_with(queue, pass, view_projection, Look::NORMAL);
    }

    /// Comme [`GpuRobo::draw`], avec un aspect ([`Look`]).
    pub fn draw_with(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        view_projection: Mat4,
        look: Look,
    ) {
        let [r, g, b] = look.tint;
        let (solid, on) = look.solid.map_or(([0.0; 3], 0.0), |c| (c, 1.0));
        let numbers = view_projection
            .to_cols_array()
            .into_iter()
            .chain([r, g, b, 1.0])
            .chain([solid[0], solid[1], solid[2], on]);
        let matrix: Vec<u8> = numbers.flat_map(f32::to_le_bytes).collect();
        queue.write_buffer(&self.camera_buffer, 0, &matrix);

        pass.set_bind_group(0, &self.camera, &[]);
        // D'abord les morceaux opaques, puis les transparents (qui doivent voir ce qui est
        // derrière eux déjà peint).
        for blend in [false, true] {
            for part in self.parts.iter().filter(|p| p.blend == blend) {
                pass.set_pipeline(
                    &self.pipelines[usize::from(blend)][usize::from(part.double_sided)],
                );
                pass.set_bind_group(1, &part.texture, &[]);
                pass.set_vertex_buffer(0, part.vertices.slice(..));
                pass.set_index_buffer(part.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..part.index_count, 0, 0..1);
            }
        }
    }
}

/// Ce que fait la lecture de l'image au-delà de ses bords.
fn address_mode(wrap: Wrap) -> wgpu::AddressMode {
    match wrap {
        Wrap::Clamp => wgpu::AddressMode::ClampToEdge,
        Wrap::Repeat => wgpu::AddressMode::Repeat,
        Wrap::Mirror => wgpu::AddressMode::MirrorRepeat,
    }
}

/// Une recette de dessin : quel shader, quel format de sommet, quels réglages fixes.
fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    target: wgpu::TextureFormat,
    blend: bool,
    double_sided: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("robo"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_SIZE,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &VERTEX_ATTRIBUTES,
            })],
        },
        primitive: wgpu::PrimitiveState {
            // Endroit = sommets dans le sens inverse des aiguilles d'une montre (ordre gardé
            // de la DS, comme dans l'export glTF). L'envers n'est pas dessiné, sauf pour
            // les matériaux « deux faces ».
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: if double_sided {
                None
            } else {
                Some(wgpu::Face::Back)
            },
            ..Default::default()
        },
        // La carte de profondeur : un pixel n'est peint que s'il est plus proche que ce qui
        // est déjà là. Les transparents la consultent mais ne l'écrivent pas.
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(!blend),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target,
                blend: blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
