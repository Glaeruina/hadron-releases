//! Les tests qui ouvrent la carte graphique (`wgpu`), dans un programme à part : mêlés aux
//! tests de calcul de `tests/main.rs` dans le même processus, ils le bloquaient sans fin
//! (2026-11-22 ; cause trouvée ensuite : voir [`instance`]).
//!
//! Lancer : `cargo test -p hadron-client --test gpu`.

use hadron_client::adventure_flow::Adventure;
use hadron_client::hud_wide::HudFrame;
use hadron_client::screen::{DsScreen, HdScreens};

// Où trouver la racine du dépôt, la ROM et les relevés (un seul exemplaire, dans hadron-rom).
mod bench;
#[path = "../../hadron-rom/tests/files.rs"]
mod files;
mod hd_frames;
mod received;
mod showcase;

/// L'instance `wgpu` d'un test, **sans OpenGL** (`Backends::PRIMARY` : Vulkan, DX12, Metal).
/// Le dorsal OpenGL crée un fil caché par instance ; quand ce fil se termine (fin d'un test),
/// Windows appelle le code de sortie du pilote NVIDIA en tenant le verrou du chargeur de DLL,
/// et ce code attend un verrou du pilote. Si un autre test crée au même moment une instance
/// Vulkan, il tient ce verrou du pilote et attend le chargeur : interblocage (piles des fils
/// relevées par `cdb`, 2026-11-22). Nos cartes passent par Vulkan ou DX12 : OpenGL ne sert pas.
pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}

/// Une fenêtre sans fenêtre : photographie le jeu par **le même chemin** qu'elle (les deux écrans,
/// l'assemblage, la vue, la feuille du HUD). Des photos assemblées autrement avaient caché l'écran du
/// bas resté sous une fiche (essai du développeur, 2026-12-21).
pub struct Booth {
    device: wgpu::Device,
    queue: wgpu::Queue,
    screen: DsScreen,
    hd: HdScreens,
    target: wgpu::Texture,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

impl Booth {
    pub fn new(width: u32, height: u32) -> Self {
        let adapter =
            pollster::block_on(instance().request_adapter(&Default::default())).expect("carte");
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fenêtre"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            screen: DsScreen::new(&device, FORMAT),
            hd: HdScreens::default(),
            device,
            queue,
            target,
        }
    }

    /// Ce que la fenêtre montre de `flow`, selon ses réglages, avec la feuille `frame` : RGBA.
    pub fn shoot(&mut self, flow: &Adventure, frame: Option<&HudFrame>) -> Vec<u8> {
        let (device, queue, screen) = (&self.device, &self.queue, &mut self.screen);
        let ((top, bottom), recipes) = flow.screens_hd(false);
        let settings = &flow.enhancements;
        let view = settings.view();
        let view = frame.map_or(view, |frame| view.under(frame));
        let top_is_wide = screen.upload_top(queue, &top);
        screen.upload_bottom(queue, &bottom);
        if let Some(frame) = frame {
            screen.upload_hud(device, queue, frame);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let gpu = (device, queue, FORMAT);
        let shots = ([&top[..], &bottom[..]], &recipes);
        let hd = &mut self.hd;
        let (instead, wide) = hd.compose(gpu, &mut encoder, screen, settings, view, shots);
        screen.present_with(
            &mut encoder,
            &self.target.create_view(&Default::default()),
            self.target.width(),
            self.target.height(),
            view,
            true,
            [
                (instead[0].as_ref()).or(top_is_wide.then(|| screen.wide_bind())),
                instead[1].as_ref(),
            ],
            top_is_wide || wide,
            frame.is_some(),
        );
        queue.submit([encoder.finish()]);
        hd_frames::read(device, queue, &self.target)
    }
}
