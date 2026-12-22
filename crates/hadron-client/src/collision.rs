//! Le plan des collisions de l'arène (Phase 6, palier 1) : la géométrie de
//! `stage/stageNNN_HIT.lz`, dessinée pour la voir et la comparer au jeu.
//!
//! Image : la maquette en carton qu'on pose sur le plan d'un architecte. Elle ne montre ni
//! couleurs ni textures (ce sera la vraie arène, palier suivant) ; seulement les volumes qui
//! arrêtent les Robos : murets, caisse, murs.
//!
//! La géométrie vient du modèle de collision `[CONFIRMÉ EXP-036]` (chargé au début du combat ;
//! les contacts relevés tombent à ≈ 4 unités de ses bords : mur à −80 et Robo arrêté à −76,
//! caisse à −7,1 et Robo arrêté à −11,2). Le dessin arrange trois choses, pour la lisibilité :
//! - le **sol** (horizontal à 0) n'est pas dessiné : le damier est déjà là ;
//! - les **murs** (`msh_area`, 360 de haut, et son plafond) deviennent une plinthe de
//!   [`WALL_RIM`] : entiers, ils boucheraient la vue, la caméra étant souvent hors du carré ;
//! - chaque face est ombrée selon son orientation, pour distinguer les côtés des dessus.

use hadron_assets::RoboScene;

/// Hauteur des murs dessinés (la plinthe).
pub const WALL_RIM: f32 = 2.0;

/// Un sommet du plan : position dans le monde, couleur (linéaire).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

/// Couleurs : obstacles gris-bleu, murs rouge brique.
const OBSTACLE: [f32; 3] = [0.50, 0.56, 0.68];
const WALL: [f32; 3] = [0.75, 0.28, 0.22];

/// Les triangles à dessiner (3 sommets chacun), depuis le modèle de collision chargé par
/// `hadron_assets::load_robo` (pose de repos : les os d'une arène sont tous à l'identité).
pub fn collision_shape(scene: &RoboScene) -> Vec<ShapeVertex> {
    let mut out = Vec::new();
    for part in &scene.parts {
        let wall = part.bone == "msh_area";
        // Trois numéros de sommets par triangle (`as_chunks` : des tableaux de 3, pas des
        // tranches de longueur inconnue).
        for tri in part.indices.as_chunks::<3>().0 {
            let mut p = tri.map(|i| part.vertices[i as usize].position);
            // Horizontal (sol, plafond des murs) : pas dessiné.
            if p.iter().all(|v| (v[1] - p[0][1]).abs() < 1e-3) && (wall || p[0][1] == 0.0) {
                continue;
            }
            if wall {
                for v in &mut p {
                    v[1] = v[1].min(WALL_RIM);
                }
            }
            let base = if wall { WALL } else { OBSTACLE };
            let color = base.map(|c| c * shade(p));
            out.extend(p.map(|position| ShapeVertex { position, color }));
        }
    }
    out
}

/// L'éclairage d'une face : 0,35 (face tournée à l'opposé de la lumière, ou vue de biais)
/// à 1,0 (face en plein dans la lumière, venue d'en haut et de côté). Le sens du triangle
/// (dessus ou dessous) n'est pas sûr : on prend la valeur absolue.
pub(crate) fn shade([a, b, c]: [[f32; 3]; 3]) -> f32 {
    let u = glam::Vec3::from(b) - glam::Vec3::from(a);
    let v = glam::Vec3::from(c) - glam::Vec3::from(a);
    let normal = u.cross(v).normalize_or_zero();
    let light = glam::Vec3::new(0.3, 1.0, 0.5).normalize();
    0.35 + 0.65 * normal.dot(light).abs()
}

/// Un sommet dans le tampon : position (emplacement 0), puis couleur (emplacement 1).
const ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];

/// 6 nombres par sommet (position puis couleur), en octets pour la carte.
fn vertex_bytes(shape: &[ShapeVertex]) -> Vec<u8> {
    shape
        .iter()
        .flat_map(|v| v.position.into_iter().chain(v.color))
        .flat_map(f32::to_le_bytes)
        .collect()
}

/// Le plan des collisions sur la carte graphique (F1) : ses triangles, sa recette de dessin,
/// la caméra.
pub struct GpuCollision {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    /// Nombre de sommets à dessiner.
    count: u32,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl GpuCollision {
    /// Envoie les triangles `shape` à la carte ; `target` : le format de l'écran DS.
    pub fn new(device: &wgpu::Device, target: wgpu::TextureFormat, shape: &[ShapeVertex]) -> Self {
        use wgpu::util::DeviceExt;
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("collisions"),
            contents: &vertex_bytes(shape),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("collisions"),
            size: 4 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("collisions"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("collisions"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("collision.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("collisions"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("collisions"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 6 * 4,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRIBUTES,
                })],
            },
            // Pas d'élimination de l'envers : le sens des triangles du modèle n'est pas sûr.
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::screen::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            vertices,
            count: shape.len() as u32,
            uniform,
            bind_group,
        }
    }

    /// Dessine le plan vu par `view_projection`, dans une passe déjà ouverte.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass,
        view_projection: glam::Mat4,
    ) {
        let bytes: Vec<u8> = view_projection
            .to_cols_array()
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        queue.write_buffer(&self.uniform, 0, &bytes);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        if self.count > 0 {
            pass.draw(0..self.count, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_faces_are_brighter_than_side_faces() {
        let top = shade([[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0]]);
        let side = shade([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        assert!(top > side, "{top} contre {side}");
        assert!((0.35..=1.0).contains(&side));
    }
}
