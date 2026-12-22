//! La présentation d'une image du combat, commune à la fenêtre (`main.rs`) et aux photos sans
//! fenêtre (`shots.rs`) : l'image du rastériseur logiciel (ADR-0012, identique au jeu) posée sur
//! l'écran DS, le plan des collisions par-dessus si on le veut (F1), puis l'écran agrandi.
//!
//! Image : le projecteur. Le rastériseur a déjà tourné la pellicule ; ici, on la passe sur
//! l'écran, avec en option un calque transparent qui montre les murs de l'arène.
//!
//! L'ancien dessin par la carte graphique (arène, Robos, balles, bombes, pods, dés, HUD maison)
//! a été retiré le 2026-12-17 (choix du développeur) : le dessin fidèle le remplaçait depuis la
//! Phase 9.

use crate::collision::GpuCollision;
use crate::screen::{DsScreen, Layout};
use crate::training::Arena;
use crate::view::{COMBAT_LENS, view_projection};
use hadron_sim::training::Training;

/// Couleur de l'écran quand il n'y a pas d'image à poser : un bleu nuit.
pub const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.03,
    b: 0.08,
    a: 1.0,
};

/// L'écran DS et le plan des collisions de l'arène.
pub struct Renderer {
    screen: DsScreen,
    /// Le plan des collisions de l'arène (murets, caisse, plinthe des murs).
    collision: GpuCollision,
    /// Montrer le plan des collisions par-dessus l'image (vue de débogage, F1).
    pub show_collisions: bool,
}

impl Renderer {
    /// `format` : celui de l'image finale (la fenêtre, ou la feuille des photos) ; `arena` :
    /// l'arène lue dans la ROM (`training::load_arena`).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, arena: &Arena) -> Self {
        Self {
            screen: DsScreen::new(device, format),
            collision: GpuCollision::new(device, format, &arena.collision),
            show_collisions: false,
        }
    }

    /// Pose l'image du haut (`software`, celle du rastériseur logiciel ; `None` : l'écran reste
    /// bleu nuit) et celle du bas (`bottom`, notre moteur 2D), le plan des collisions vu par la
    /// caméra de `training` si on le veut, puis l'écran agrandi au centre de `out` (`width` ×
    /// `height` pixels) selon la mise en page `layout`.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        training: &Training,
        software: Option<&[u8]>,
        bottom: Option<&[u8]>,
        layout: Layout,
        out: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        if let Some(rgba) = bottom {
            self.screen.upload_bottom(queue, rgba);
        }
        {
            let mut pass = match software {
                Some(rgba) => {
                    self.screen.upload(queue, rgba);
                    self.screen.begin_over(encoder)
                }
                None => self.screen.begin(encoder, BACKGROUND),
            };
            if self.show_collisions {
                let camera = view_projection(&training.camera, &COMBAT_LENS);
                self.collision.draw(queue, &mut pass, camera);
            }
        }
        self.screen
            .present(encoder, out, width, height, layout.into(), bottom.is_some());
    }
}
