//! Le banc d'essai (Phase 8, sous-étape 7 ; ADR-0011) : un menu de test dessiné par `egui`
//! par-dessus le combat, ouvert et fermé par F2. Outil de développement : ce module n'existe
//! qu'avec la feature Cargo `bench` (active par défaut, retirée de la version finale).
//!
//! Image : `egui` est un **tableau blanc** qu'on efface et qu'on réécrit à chaque image
//! (mode « immédiat », comme Dear ImGui). On ne garde aucun bouton d'une image à l'autre : on
//! redécrit le menu, et chaque bouton répond aussitôt « on vient de me cliquer » ou non.
//!
//! Trois pièces travaillent ensemble :
//! - `egui::Context` : le **cerveau**, qui reçoit les événements et la description du menu,
//!   et en tire des formes à peindre ;
//! - `egui_winit::State` : l'**interprète**, qui traduit les événements de winit (souris,
//!   clavier, taille de la fenêtre) dans la langue d'egui ;
//! - `egui_wgpu::Renderer` : le **peintre**, qui dessine ces formes avec notre carte
//!   graphique, dans sa propre passe, par-dessus l'image du jeu.
//!
//! Le contenu du menu vit dans deux sous-modules (fichiers `bench/catalog.rs` et
//! `bench/menu.rs`, rangés dans un dossier au nom de ce module) : le catalogue lu dans la ROM,
//! et le formulaire. Ce fichier-ci ne fait que l'egui. Tant que le menu est ouvert, le combat
//! est en pause et le clavier ne va qu'au menu (`main.rs`).

mod catalog;
mod loader;
mod menu;
mod preview;
mod tuning;

pub use catalog::{Catalog, Entry};
pub use loader::{Done, Job, Loader};
pub use menu::Menu;
pub use preview::{PREVIEW_SIZE, Preview, Subject, prepare_arena, prepare_robo};

use winit::event::WindowEvent;
use winit::window::Window;

use crate::setup::Fight;

/// La part de la fenêtre que le banc occupe, en largeur et en hauteur.
const WINDOW_SHARE: f32 = 0.85;

/// Le cadre du banc dans la fenêtre `screen` : 85 % de sa largeur et de sa hauteur, centré.
/// Assez grand pour des aperçus confortables, en laissant voir le combat (en pause) autour.
pub fn window_rect(screen: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(screen.center(), screen.size() * WINDOW_SHARE)
}

/// Le banc d'essai : ouvert ou fermé, et les trois pièces d'egui.
pub struct Bench {
    /// Le menu est-il montré ? (F2 bascule.)
    pub open: bool,
    /// Le formulaire : ce qu'on choisit, et le bon posé par « Lancer ».
    pub menu: Menu,
    /// Les aperçus, chacun sur sa platine : notre Robo équipé comme dans le formulaire, et
    /// l'arène choisie.
    robo_preview: Preview,
    arena_preview: Preview,
    /// Le commis, qui lit la ROM sur un autre fil d'exécution.
    loader: Loader,
    /// Le cerveau d'egui. `Context` est un pointeur partagé (`Arc` à l'intérieur) : le
    /// cloner ne copie rien, l'interprète et nous parlons au même cerveau.
    ctx: egui::Context,
    /// L'interprète des événements de winit.
    input: egui_winit::State,
    /// Le peintre, sur notre carte graphique.
    painter: egui_wgpu::Renderer,
}

impl Bench {
    /// Prépare le banc (fermé) pour cette fenêtre, et pour des images au format `format`
    /// (celui de la surface : egui doit écrire les mêmes pixels que nous), avec le
    /// formulaire `menu` et le commis `loader`.
    pub fn new(
        window: &Window,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        menu: Menu,
        loader: Loader,
    ) -> Self {
        let ctx = egui::Context::default();
        let input = egui_winit::State::new(
            // Le même cerveau (clone du pointeur).
            ctx.clone(),
            // egui sait gérer plusieurs fenêtres (« viewports ») ; nous n'en avons qu'une.
            egui::ViewportId::ROOT,
            // De quoi parler au système de fenêtres (le presse-papiers, par exemple).
            window,
            // L'échelle de l'écran (125 % sous Windows → 1,25) : le texte garde sa taille.
            Some(window.scale_factor() as f32),
            // Thème clair ou sombre : celui d'egui par défaut.
            None,
            // La plus grande texture que la carte accepte (egui y range sa police).
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        // Pas de lissage multiple (MSAA) ni de tampon de profondeur : du dessin à plat.
        let mut painter =
            egui_wgpu::Renderer::new(device, format, egui_wgpu::RendererOptions::default());
        // Les images des aperçus sont confiées au peintre d'egui, qui les montrera dans le menu.
        let robo_preview = Preview::new(device, &mut painter);
        let arena_preview = Preview::new(device, &mut painter);
        Self {
            open: false,
            menu,
            robo_preview,
            arena_preview,
            loader,
            ctx,
            input,
            painter,
        }
    }

    /// Donne un événement de la fenêtre au menu, s'il est ouvert. Rend `true` si egui l'a
    /// gardé pour lui (un clic sur le menu, une lettre tapée dans un champ…).
    ///
    /// Menu fermé : egui ne reçoit rien (sinon il accumulerait les touches du combat, et les
    /// rejouerait toutes à la réouverture).
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.open && self.input.on_window_event(window, event).consumed
    }

    /// Le travail du banc à chaque image, sans jamais attendre :
    /// 1. ramasser les paquets du commis (aperçus à installer sur la carte, combat prêt) ;
    /// 2. menu ouvert : commander les aperçus qui ne suivent plus le formulaire ;
    /// 3. transmettre au commis le bon de « Lancer ».
    ///
    /// Rend le combat qui vient d'arriver, à mettre à la place de l'ancien (le menu se ferme
    /// alors). Une erreur s'affiche dans le menu.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Fight> {
        let mut ready = None;
        // `while let` : tant que la boîte aux lettres contient un paquet.
        while let Some(done) = self.loader.poll() {
            match done {
                Done::Robo(key, prepared) => {
                    if let Err(error) = self.robo_preview.install(device, queue, key, prepared) {
                        self.menu.error = Some(format!("aperçu du Robo : {error:#}"));
                    }
                }
                Done::Arena(key, prepared) => {
                    if let Err(error) = self.arena_preview.install(device, queue, key, prepared) {
                        self.menu.error = Some(format!("aperçu de l'arène : {error:#}"));
                    }
                }
                Done::Fight(result) => {
                    self.menu.loading_fight = false;
                    match result {
                        Ok(fight) => {
                            // `*fight` : on sort le combat de sa boîte.
                            ready = Some(*fight);
                            self.open = false;
                        }
                        Err(error) => self.menu.error = Some(format!("{error:#}")),
                    }
                }
            }
        }
        if self.open {
            let loadout = &self.menu.choice.loadout;
            let key = loadout.to_string();
            if self.robo_preview.wants(&key) && !self.robo_preview.awaits(&key) {
                self.robo_preview.order(key);
                self.loader.send(Job::Robo(loadout.clone()));
            }
            let arena = &self.menu.choice.arena;
            if self.arena_preview.wants(arena) && !self.arena_preview.awaits(arena) {
                self.arena_preview.order(arena.clone());
                self.loader.send(Job::Arena(arena.clone()));
            }
        }
        if let Some(setup) = self.menu.take_request() {
            self.menu.loading_fight = true;
            self.loader.send(Job::Fight(Box::new(setup)));
        }
        ready
    }

    /// Peint le menu par-dessus `view` (l'image finale, déjà peinte par le jeu), s'il est
    /// ouvert. `size` = taille de l'image en pixels.
    pub fn paint(
        &mut self,
        window: &Window,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: [u32; 2],
    ) {
        if !self.open {
            return;
        }
        // 0. L'aperçu, peint dans sa propre image avant le menu qui la montre.
        self.robo_preview.draw(queue, encoder);
        self.arena_preview.draw(queue, encoder);
        // 1. Ce qui s'est passé depuis l'image précédente (souris, touches, taille, heure).
        let raw = self.input.take_egui_input(window);
        // 2. On décrit le menu de cette image. Le cerveau en tire des formes (`shapes`),
        //    les changements de textures (la police, la première fois) et ce qu'il demande
        //    à la fenêtre (forme du curseur…).
        let mut close = false;
        // `menu` emprunté à part : la fermeture ci-dessous ne capture que ce champ, pas
        // `self` entier (dont `ctx`, déjà occupé par `run_pass`).
        let menu = &mut self.menu;
        // Chaque image, et si son montage est en route (une roue tourne dessus).
        let previews = [
            (self.robo_preview.texture_id(), self.robo_preview.loading()),
            (
                self.arena_preview.texture_id(),
                self.arena_preview.loading(),
            ),
        ];
        let mut output = self.ctx.run_pass(raw, |ctx| {
            egui::Window::new("Banc d'essai")
                .collapsible(false)
                .fixed_rect(window_rect(ctx.content_rect()))
                .show(ctx, |ui| close = menu.ui(ui, Some(previews)));
        });
        if close {
            self.open = false;
        }
        // 3. Les demandes à la fenêtre (curseur en main au-dessus d'un bouton…).
        self.input
            .handle_platform_output(window, output.platform_output);
        // 4. Formes → triangles (« tessellation »), à la densité de pixels de l'écran.
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: output.pixels_per_point,
        };
        // 5. Textures nouvelles ou changées (la police), puis triangles envoyés à la carte.
        //    Une texture peut recevoir plusieurs morceaux dans la même image : une liste.
        //    `drain` **vide** la liste en la parcourant : `TexturesDelta` vérifie à sa
        //    destruction (`Drop`) qu'elle est vide, preuve que le peintre a tout appliqué
        //    (sinon, panique en debug). La lire par `&` ne suffit pas.
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in &deltas {
                self.painter.update_texture(device, queue, id, delta);
            }
        }
        self.painter
            .update_buffers(device, queue, encoder, &jobs, &screen);
        // 6. La passe d'egui : `LoadOp::Load` garde l'image du jeu dessous (pas d'effacement).
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("banc d'essai"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            // egui veut une passe sans durée de vie attachée à l'encodeur (`'static`) :
            // `forget_lifetime` la lui donne. Elle doit être finie (lâchée) avant qu'on
            // se resserve de l'encodeur : c'est le `drop` juste après.
            .forget_lifetime();
        self.painter.render(&mut pass, &jobs, &screen);
        drop(pass);
        // 7. Les textures dont egui n'a plus besoin (vidées aussi, même raison).
        for id in output.textures_delta.free.drain() {
            self.painter.free_texture(&id);
        }
    }
}
