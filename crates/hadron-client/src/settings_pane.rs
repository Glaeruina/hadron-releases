//! Le menu des réglages dans une fenêtre ([`hadron_client::settings_menu`]) : sa souris, son clavier,
//! la manette qui prend une touche, sa toile, l'affichage qu'il change, son fichier. Partagé par la
//! fenêtre du jeu et celle du choix de la sauvegarde ([`crate::map_app`]).

use gilrs::Gilrs;
use hadron_client::controls::{FAST_BUTTON, MENU_KEY, PadButton, paddles};
use hadron_client::enhancements::{Display, Enhancements};
use hadron_client::screen::{OVERLAY_HEIGHT, OVERLAY_WIDTH};
use hadron_client::settings_menu::{Action, Hits, MenuArt, SettingsMenu, hit_at};
use hadron_rom::Rom;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta};
use winit::keyboard::{Key, KeyCode, PhysicalKey};

use crate::map_app::MapGpu;

/// Les réglages qui donnent sa forme à la fenêtre ([`SettingsPane::apply_display`]).
type DisplayKey = (Display, u8, Option<[u32; 3]>, (u32, u32));

pub struct SettingsPane {
    pub menu: SettingsMenu,
    /// Ses images (aucune : pas de menu).
    pub art: Option<MenuArt>,
    /// Les endroits cliquables de sa dernière toile, et le pointeur dessus (pixels de la toile).
    hits: Hits,
    at: Option<(i32, i32)>,
    /// Le mode d'affichage appliqué à la fenêtre.
    applied: Option<DisplayKey>,
}

/// Une touche du clavier vue par le menu.
pub enum MenuKey {
    /// Elle n'est pas pour lui.
    Free,
    /// Il l'a prise ; vrai : un réglage a changé.
    Taken(bool),
}

impl SettingsPane {
    pub fn load(rom: &Rom) -> Self {
        let art = MenuArt::load(rom)
            .inspect_err(|error| eprintln!("menu des réglages indisponible ({error:#})"))
            .ok();
        Self {
            menu: SettingsMenu::default(),
            art,
            hits: Vec::new(),
            at: None,
            applied: None,
        }
    }

    /// Ses images dans la langue de `rom`.
    pub fn reload_art(&mut self, rom: &Rom) {
        match MenuArt::load(rom) {
            Ok(art) => self.art = Some(art),
            Err(error) => eprintln!("menu des réglages non traduit ({error:#})"),
        }
    }

    /// F1 ou Start : l'ouvre ou le ferme.
    pub fn toggle(&mut self) {
        if self.art.is_some() {
            self.menu.toggle();
            // Les sorties son du moment (un casque branché entre-temps), à chaque ouverture.
            if self.menu.active() {
                (self.menu).set_audio_devices(hadron_client::speaker::output_devices());
            }
        }
    }

    /// Le point `(x, y)` de la fenêtre (pixels physiques) sur la toile ; `None` hors d'elle.
    fn point(gpu: &MapGpu, x: f64, y: f64) -> Option<(i32, i32)> {
        let [rx, ry, w, h] = gpu.menu_rect();
        let (px, py) = (x as f32 - rx, y as f32 - ry);
        ((0.0..w).contains(&px) && (0.0..h).contains(&py)).then(|| {
            let scale = OVERLAY_WIDTH as f32 / w;
            ((px * scale) as i32, (py * OVERLAY_HEIGHT as f32 / h) as i32)
        })
    }

    /// La souris bouge.
    pub fn pointer(&mut self, gpu: Option<&MapGpu>, x: f64, y: f64) {
        let at = gpu.and_then(|gpu| Self::point(gpu, x, y));
        if at != self.at
            && let Some(at) = at
        {
            self.menu.hover(hit_at(&self.hits, at));
        }
        self.at = at;
    }

    pub fn mouse(&mut self, state: ElementState, button: MouseButton) {
        if state != ElementState::Pressed {
            return;
        }
        match button {
            MouseButton::Left => {
                if let Some(at) = self.at {
                    self.menu.click(hit_at(&self.hits, at), at);
                }
            }
            MouseButton::Right => self.menu.back(),
            _ => {}
        }
    }

    pub fn wheel(&mut self, delta: MouseScrollDelta) {
        self.menu.wheel(match delta {
            MouseScrollDelta::LineDelta(_, y) => y > 0.0,
            MouseScrollDelta::PixelDelta(p) => p.y > 0.0,
        });
    }

    /// Une touche du clavier. Le menu en retient le nom (celui des touches les montre) ; si l'une
    /// des siennes attend sa nouvelle touche, il la prend : Échap annule, toute autre touche (non
    /// réservée, hors F1) prend la place. La répétition automatique du système (la touche qui a
    /// ouvert l'attente, encore tenue) ne compte pas.
    pub fn key(&mut self, event: &KeyEvent, settings: &mut Enhancements) -> MenuKey {
        let PhysicalKey::Code(code) = event.physical_key else {
            return MenuKey::Free;
        };
        if event.state != ElementState::Pressed {
            return MenuKey::Free;
        }
        let name = match &event.logical_key {
            Key::Character(c) => Some(c.to_uppercase()),
            Key::Named(n) => Some(format!("{n:?}")),
            _ => None,
        };
        if let Some(name) = name {
            self.menu.note_key_name(code, name);
        }
        if !self.menu.waiting() {
            return MenuKey::Free;
        }
        match code {
            _ if event.repeat => MenuKey::Taken(false),
            MENU_KEY => MenuKey::Free,
            KeyCode::Escape => {
                self.menu.cancel_binding();
                MenuKey::Taken(false)
            }
            _ => MenuKey::Taken(self.menu.bind_key(code, settings) == Action::Changed),
        }
    }

    /// Les boutons de manette qu'on vient d'enfoncer : le premier va à la touche qui attend ; vrai
    /// si un réglage a changé.
    pub fn pads(&mut self, presses: &[PadButton], settings: &mut Enhancements) -> bool {
        let mut changed = false;
        for &button in presses {
            if self.menu.waiting() {
                changed |= self.menu.bind_pad(button, settings) == Action::Changed;
            }
        }
        changed
    }

    /// La toile du menu et le zoom de sa loupe, s'il est à l'écran.
    pub fn canvas(&mut self, settings: &Enhancements) -> Option<(Vec<u8>, f32)> {
        let (canvas, hits) = self.menu.canvas(self.art.as_ref()?, settings)?;
        self.hits = hits;
        Some((canvas, self.menu.zoom()))
    }

    /// Met la fenêtre dans le mode d'affichage des réglages, s'il a changé depuis la dernière
    /// fois (une taille donnée à la main n'est pas reprise à chaque réglage) ; le menu reçoit
    /// les modes du plein écran exclusif de l'écran.
    pub fn apply_display(&mut self, gpu: Option<&MapGpu>, s: &Enhancements) {
        let key = (
            s.display,
            s.window_scale,
            s.fullscreen_mode,
            s.view().size(),
        );
        let Some(gpu) = gpu.filter(|_| self.applied != Some(key)) else {
            return;
        };
        gpu.apply_display(s);
        self.menu.set_video_modes(gpu.video_modes());
        self.applied = Some(key);
    }
}

/// Écrit les réglages dans leur fichier (le menu, F4, F11).
pub fn write_settings(settings: &Enhancements) {
    let Some(path) = hadron_client::enhancements::settings_path() else {
        return;
    };
    if let Err(error) = settings.save(&path) {
        eprintln!("réglages non écrits ({}) : {error:#}", path.display());
    }
}

/// F11 : en fenêtre, ou en plein écran sans bord.
pub fn toggle_fullscreen(settings: &mut Enhancements) {
    settings.display = match settings.display {
        Display::Windowed => Display::Borderless,
        _ => Display::Windowed,
    };
}

/// Les boutons de manette enfoncés depuis la dernière lecture (les palettes de la manette Xbox
/// lues à part, `held` : celles tenues alors), et si L2 (l'accélération) en est.
pub fn read_presses(gilrs: &mut Gilrs, held: &mut u8) -> (Vec<PadButton>, bool) {
    let paddles = paddles();
    let mut presses: Vec<PadButton> = (0..4)
        .filter(|n| (paddles & !*held) & (1 << n) != 0)
        .map(|n| PadButton::Paddle { paddle: n + 1 })
        .collect();
    *held = paddles;
    let mut fast = false;
    while let Some(event) = gilrs.next_event() {
        if let gilrs::EventType::ButtonPressed(button, code) = event.event {
            fast |= button == FAST_BUTTON;
            presses.push(PadButton::from_event(button, code));
        }
    }
    (presses, fast)
}
