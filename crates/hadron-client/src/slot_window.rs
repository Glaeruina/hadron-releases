//! La fenêtre du choix de la sauvegarde (amélioration PC, `--slots` ;
//! [`hadron_client::slot_picker`]) : elle s'ouvre avant le jeu et lui passe la main, sans se fermer.
//!
//! Image : le guichet d'une salle d'arcade. On y choisit sa carte de membre ; on peut y régler la
//! salle (le menu des réglages, F1 ou Start : la langue s'y change sur-le-champ) ; puis on entre,
//! par la même porte.
//!
//! Le réglage `quick_start` passe devant le guichet sans s'arrêter : la dernière partie enregistrée.
//! La suite (logos, film, titre) est celle du jeu, ou celle de `skip_intro`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use gilrs::Gilrs;
use hadron_client::controls::{DS_BUTTONS, MENU_KEY};
use hadron_client::enhancements::{Enhancements, Language, WidePart};
use hadron_client::garage_hud::GarageHudPainter;
use hadron_client::hud_wide::{HitTarget, HudArt, HudFrame};
use hadron_client::menu_text::menu_language;
use hadron_client::screen::{Layout, View};
use hadron_client::settings_menu::Action;
use hadron_client::slot_cards::{SlotArt, read_slots};
use hadron_client::slot_ds::DsSlots;
use hadron_client::slot_picker::{SlotPicker, latest_slot, slot_path};
use hadron_client::speaker::Speaker;
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::cadence::FRAMES_PER_STEP;
use hadron_sim::garage::Pick;
use hadron_sim::sound::SoundRequest;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::WindowId;

use crate::map_app::{MapGpu, play, play_at, rom_in_language};
use crate::settings_pane::{
    MenuKey, SettingsPane, read_presses, toggle_fullscreen, write_settings,
};

/// Le jeu entier, la sauvegarde choisie d'abord parmi les emplacements de `base`, dans la même
/// fenêtre : la boucle des événements tourne une première fois pour le choix
/// (`run_app_on_demand`), puis pour le jeu. `slot` (`--slot`, le launcher) : déjà choisi.
pub fn run_slots(
    rom: &Arc<Rom>,
    base: &Path,
    slot: Option<usize>,
    title: bool,
    settings: Enhancements,
) -> anyhow::Result<()> {
    let mut event_loop = EventLoop::new()?;
    let quick = slot.or_else(|| latest_slot(base).filter(|_| settings.quick_start));
    let (rom, k, gpu, settings) = if let Some(k) = quick {
        (rom.clone(), k, None, settings)
    } else {
        let mut app = SlotApp::new(rom, base, settings)?;
        event_loop.run_app_on_demand(&mut app)?;
        if let Some(error) = app.error {
            return Err(error);
        }
        // La fenêtre fermée sans choix : rien d'autre.
        let Some(k) = app.screen.picker.chosen else {
            return Ok(());
        };
        // (Son haut-parleur se ferme ici, avant celui du jeu : un seul ouvert à la fois.)
        (app.rom, k, app.gpu, app.settings)
    };
    let save_path = slot_path(base, k + 1);
    let save = crate::read_save_file(&rom, &save_path)?;
    eprintln!("emplacement {} : {}", k + 1, save_path.display());
    play(event_loop, gpu, &rom, &save, &save_path, title, settings)
}

/// Ce que l'écran montre, dans la langue et la finesse des réglages.
struct Screen {
    picker: SlotPicker,
    /// Au large : le peintre du HUD et ses images.
    hud: Option<(GarageHudPainter, HudArt)>,
    /// Les réglages qui l'ont fait ([`Screen::key`]).
    made_for: ScreenKey,
}

type ScreenKey = (Language, Option<u8>, bool);

impl Screen {
    /// La langue, la finesse au large (`None` : les deux écrans de la DS) et la haute définition.
    fn key(settings: &Enhancements) -> ScreenKey {
        let wide = settings.wide_in(WidePart::Files);
        let fine = wide.then(|| settings.resolution.clamp(2, 4));
        // En mode DS : la 3D de la fiche redessinée en haute définition, ou non.
        (menu_language(settings), fine, settings.hd())
    }

    /// Les emplacements de `base` : au large (16:9), les fiches des parties ; sinon (ou sans leurs
    /// images), les deux écrans de la DS.
    fn new(rom: &Rom, base: &Path, settings: &Enhancements) -> anyhow::Result<Self> {
        let made_for = Self::key(settings);
        let (lang, fine, hd) = made_for;
        let mut picker = SlotPicker::new(base, lang);
        let mut hud = None;
        if let Some(fine) = fine {
            let cards = read_slots(rom, base, lang, u32::from(fine));
            let loaded = cards.and_then(|c| Ok((c, SlotArt::load(rom)?, HudArt::load(rom)?)));
            match loaded {
                Ok((cards, art, hud_art)) => {
                    picker = picker.with_cards(cards, art);
                    hud = Some((GarageHudPainter::default(), hud_art));
                }
                Err(error) => eprintln!("emplacements au large : {error:#}"),
            }
        }
        if hud.is_none() {
            // (Sans lui, la 3D de la fiche ne garde pas de quoi être redessinée ; le jeu le pose
            // aussi au lancement, `adventure_flow`.)
            hadron_client::hd::set_wanted(hd);
            let cards = read_slots(rom, base, lang, 0)?;
            let art = SlotArt::load(rom)?;
            let ds = DsSlots::load(rom, Arc::new(cards), &art, lang);
            picker = picker.with_ds(ds.context("choix des emplacements en mode DS")?);
        }
        Ok(Self {
            picker,
            hud,
            made_for,
        })
    }
}

struct SlotApp {
    rom: Arc<Rom>,
    base: PathBuf,
    screen: Screen,
    /// La dernière feuille du HUD (aucune : le tableau) et les tours joués.
    frame: Option<HudFrame>,
    tours: u64,
    settings: Enhancements,
    pane: SettingsPane,
    gpu: Option<MapGpu>,
    /// Les touches tenues au clavier ; celles tenues quand le menu des réglages s'est fermé,
    /// cachées à l'écran jusqu'à leur relâchement ; Start au tour d'avant.
    keys: Buttons,
    swallow: Buttons,
    start_before: bool,
    /// Les boutons de manette enfoncés depuis le tour d'avant (leur événement), même si la
    /// manette les croit encore tenus : un relâchement perdu (la fenêtre qui change de taille au
    /// passage en 16:9) ne bloque plus le menu des réglages.
    tapped: Buttons,
    gamepads: Option<Gilrs>,
    paddles: u8,
    /// La souris dans la fenêtre.
    cursor: Option<(f64, f64)>,
    /// L'instant du dernier tour (un tour toutes les deux images de la console).
    last: Instant,
    error: Option<anyhow::Error>,
    /// Le son de l'écran (un moteur des écrans à lui ; aucun : muet), et son premier tour, qui
    /// charge le jeu de sons des écrans (celui du menu de l'écran-titre).
    sound: Option<(hadron_assets::BattleSound, Speaker)>,
    first: bool,
}

impl SlotApp {
    fn new(rom: &Arc<Rom>, base: &Path, settings: Enhancements) -> anyhow::Result<Self> {
        Ok(Self {
            screen: Screen::new(rom, base, &settings)?,
            pane: SettingsPane::load(rom),
            sound: slot_sound(rom, &settings),
            rom: rom.clone(),
            base: base.to_owned(),
            frame: None,
            tours: 0,
            settings,
            gpu: None,
            keys: Buttons::NONE,
            swallow: Buttons::NONE,
            start_before: false,
            tapped: Buttons::NONE,
            gamepads: Gilrs::new().ok(),
            paddles: 0,
            cursor: None,
            last: Instant::now(),
            error: None,
            first: true,
        })
    }

    /// Les réglages ont changé, de `old` à ceux-ci : leur fichier, l'affichage, le son ; l'écran est
    /// refait s'il se voit autrement (la langue, le 16:9, la finesse), l'emplacement visé gardé.
    fn settings_changed(&mut self, old: &Enhancements) {
        let from_europe = |s: &Enhancements| (s.language, s.europe_chibis());
        if from_europe(&self.settings) != from_europe(old) {
            match rom_in_language(&self.rom, &self.settings) {
                Ok(rom) => {
                    self.rom = rom;
                    self.pane.reload_art(&self.rom);
                }
                Err(error) => {
                    eprintln!("langue : {error:#}");
                    self.settings.language = old.language;
                    self.settings.europe_halburn = old.europe_halburn;
                    self.settings.europe_woman = old.europe_woman;
                }
            }
        }
        self.pane.apply_display(self.gpu.as_ref(), &self.settings);
        write_settings(&self.settings);
        if let Some((engine, _)) = &mut self.sound {
            engine.set_volumes(self.settings.music_volume, self.settings.effects_volume);
            engine.set_smoothing(self.settings.sound_smoothing.chip());
        }
        if Screen::key(&self.settings) == self.screen.made_for {
            return;
        }
        match Screen::new(&self.rom, &self.base, &self.settings) {
            Ok(mut screen) => {
                screen.picker.resume(self.screen.picker.cursor());
                (self.screen, self.frame) = (screen, None);
            }
            Err(error) => eprintln!("choix des emplacements : {error:#}"),
        }
    }

    /// Comment montrer les écrans : au large, celui du haut seul.
    fn view(&self) -> View {
        let wide = self.screen.made_for.1.is_some();
        let view = View {
            wide,
            ..self.settings.view()
        };
        if self.frame.is_none() {
            return view;
        }
        View {
            layout: Layout::TopOnly,
            swap: false,
            ..view
        }
    }

    /// Les touches DS tenues, au clavier et à la manette ; une touche du menu des réglages qui
    /// attend prend le bouton enfoncé. Un bouton de manette enfoncé depuis le tour d'avant compte
    /// comme tenu, même déjà relâché : un appui bref entre deux tours (33 ms) se perdait (Start
    /// n'ouvrait le menu des réglages qu'une fois sur deux ; la carte a le même remède,
    /// `start_tapped`).
    fn held(&mut self) -> Buttons {
        let mut held = self.keys;
        let mut bound = false;
        if let Some(gilrs) = &mut self.gamepads {
            let (presses, _) = read_presses(gilrs, &mut self.paddles);
            let waiting = self.pane.menu.waiting();
            bound = self.pane.pads(&presses, &mut self.settings);
            let bindings = &self.settings.bindings;
            for (k, (button, _)) in DS_BUTTONS.iter().enumerate() {
                let pad = bindings.pad[k];
                if !waiting && !pad.reserved() && presses.contains(&pad) {
                    held = held | *button;
                    self.tapped = self.tapped | *button;
                }
            }
            for (_, pad) in gilrs.gamepads() {
                held = held | bindings.gamepad(&pad, self.paddles);
            }
        }
        if bound {
            write_settings(&self.settings);
        }
        held
    }

    /// Un tour : le menu des réglages s'il est là, sinon l'écran ; puis leurs sons et la feuille du
    /// HUD.
    fn tour(&mut self, event_loop: &ActiveEventLoop) {
        let held = self.held();
        let tapped = std::mem::replace(&mut self.tapped, Buttons::NONE);
        let start = held.contains(Buttons::START);
        let fresh = start && !std::mem::replace(&mut self.start_before, start);
        let fresh = fresh || tapped.contains(Buttons::START);
        if self.pane.menu.active() {
            self.pane.menu.inject(tapped);
            let old = self.settings.clone();
            match self.pane.menu.tour(held, &mut self.settings) {
                Action::Nothing => {}
                Action::Changed => self.settings_changed(&old),
                Action::Quit => event_loop.exit(),
            }
            self.swallow = held;
        } else if fresh && self.screen.picker.chosen.is_none() {
            self.pane.toggle();
        } else {
            self.swallow = self.swallow & held;
            if self.screen.picker.tour(held & !self.swallow) {
                event_loop.exit();
            }
        }
        self.sound_tour();
        self.paint();
    }

    /// La feuille du HUD du tour, envoyée à la carte graphique.
    fn paint(&mut self) {
        let Screen { picker, hud, .. } = &mut self.screen;
        let (Some((painter, art)), Some((_, values)), Some(gpu)) =
            (hud, picker.wide(), &mut self.gpu)
        else {
            return;
        };
        self.tours += 1;
        self.frame = painter.frame(&self.settings, &values, art, self.tours);
        if let Some(frame) = &self.frame {
            gpu.upload_hud(frame);
        }
    }

    /// Un clic de la souris, là où elle est sur l'image au large.
    fn click(&mut self) {
        let view = self.view();
        let target = || {
            let (cx, cy) = self.cursor?;
            let (width, height) = self.gpu.as_ref()?.size();
            let [x, y, w, h] = view.rects(width, height)[0]?;
            let px = (cx as f32 - x) * view.top_width() as f32 / w;
            let py = (cy as f32 - y) * 192.0 / h;
            self.frame.as_ref()?.hit_at(px, py)
        };
        if self.frame.is_none() {
            let bottom = || {
                let (cx, cy) = self.cursor?;
                let (width, height) = self.gpu.as_ref()?.size();
                let [x, y, w, h] = view.rects(width, height)[1]?;
                let px = (cx as f32 - x) * 256.0 / w;
                let py = (cy as f32 - y) * 192.0 / h;
                DsSlots::slot_at(px.floor() as i32, py.floor() as i32)
            };
            if let Some(k) = bottom() {
                self.screen.picker.click(k);
            }
            return;
        }
        let picker = &mut self.screen.picker;
        match target() {
            Some(HitTarget::Pick(Pick::Entry(k))) => picker.click(k as usize),
            Some(HitTarget::Key(key)) if key == Buttons::START.bits() => self.pane.toggle(),
            Some(HitTarget::Key(_)) => picker.click(picker.cursor()),
            _ => {}
        }
    }

    /// Un tour du son : le jeu de sons des écrans au premier, puis ceux de l'écran et du menu des
    /// réglages.
    fn sound_tour(&mut self) {
        let Some((engine, speaker)) = &mut self.sound else {
            return;
        };
        let mut requests = Vec::new();
        if std::mem::take(&mut self.first) {
            requests.push(SoundRequest::SetLoad(2));
        }
        let sounds = self.screen.picker.take_sounds().into_iter();
        requests.extend(
            sounds
                .chain(self.pane.menu.take_sounds())
                .map(SoundRequest::Screen),
        );
        let mut points = Vec::new();
        match engine.turn_frames(&requests, FRAMES_PER_STEP as u32, &mut points) {
            Ok(()) => {
                speaker.follow(&self.settings.audio_device);
                play_at(speaker, &points, self.settings.volume);
            }
            Err(error) => {
                eprintln!("son du choix des emplacements : {error:#}");
                self.sound = None;
            }
        }
    }

    /// Une image : le décor et la feuille du HUD, ou les deux écrans de la DS ; le menu des
    /// réglages par-dessus.
    fn draw(&mut self) {
        let view = self.view();
        let hud = self.frame.is_some();
        let black = || [0, 0, 0, 255].repeat(256 * 192);
        let (top, bottom, recipe) = match self.screen.picker.wide() {
            Some((back, _)) if hud => (back.to_vec(), black(), None),
            _ => (self.screen.picker.ds_screens()).unwrap_or_else(|| (black(), black(), None)),
        };
        let menu = self.pane.canvas(&self.settings);
        let menu = (menu.as_ref()).map(|(canvas, zoom)| (canvas.as_slice(), *zoom));
        if let Some(gpu) = &mut self.gpu {
            gpu.render(
                &top,
                &bottom,
                view,
                &[recipe, None],
                &self.settings,
                menu,
                hud,
            );
            gpu.window.request_redraw();
        }
    }
}

/// Le son de l'écran des emplacements : un moteur des écrans et un haut-parleur, réglés comme
/// le jeu (volumes, interpolation) ; `None` sans carte son.
fn slot_sound(
    rom: &Arc<Rom>,
    settings: &Enhancements,
) -> Option<(hadron_assets::BattleSound, Speaker)> {
    let speaker = Speaker::open(settings.audio_device.as_deref()).ok()?;
    let mut engine = hadron_assets::BattleSound::screens(rom).ok()?;
    engine.set_volumes(settings.music_volume, settings.effects_volume);
    engine.set_smoothing(settings.sound_smoothing.chip());
    Some((engine, speaker))
}

impl ApplicationHandler for SlotApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        match MapGpu::new(event_loop, self.settings.view()) {
            Ok(gpu) => {
                self.pane.apply_display(Some(&gpu), &self.settings);
                gpu.window.request_redraw();
                self.gpu = Some(gpu);
            }
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let pressed = event.state == ElementState::Pressed;
                if let MenuKey::Taken(changed) = self.pane.key(&event, &mut self.settings) {
                    if changed {
                        // Les touches tenues suivaient l'ancien placement.
                        self.keys = Buttons::NONE;
                        write_settings(&self.settings);
                    }
                    return;
                }
                match code {
                    KeyCode::Escape if pressed => event_loop.exit(),
                    MENU_KEY if pressed => {
                        if self.screen.picker.chosen.is_none() {
                            self.pane.toggle();
                        }
                    }
                    KeyCode::F11 if pressed => {
                        toggle_fullscreen(&mut self.settings);
                        self.pane.apply_display(self.gpu.as_ref(), &self.settings);
                        write_settings(&self.settings);
                    }
                    _ => {
                        if let Some(button) = self.settings.bindings.keyboard(code) {
                            self.keys = if pressed {
                                self.keys | button
                            } else {
                                self.keys & !button
                            };
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                (self.pane).pointer(self.gpu.as_ref(), position.x, position.y);
                self.cursor = Some((position.x, position.y));
            }
            // Le menu des réglages ouvert : la souris est à lui.
            WindowEvent::MouseInput { state, button, .. } if self.pane.menu.active() => {
                self.pane.mouse(state, button);
            }
            WindowEvent::MouseWheel { delta, .. } if self.pane.menu.active() => {
                self.pane.wheel(delta);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } => self.click(),
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                if now - self.last >= Duration::from_micros(33_333) {
                    self.last = now;
                    self.tour(event_loop);
                }
                if !event_loop.exiting() {
                    self.draw();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La langue changée dans le menu des réglages : l'écran refait la dit partout (les nôtres et ceux
    /// du jeu), l'emplacement visé gardé, et l'anglais revient. Hors du large, les écrans de la DS.
    #[test]
    fn the_screen_follows_the_language_and_the_width() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let europe = root.join("rom/cra-europe.nds");
        let (Ok(bytes), true) = (
            std::fs::read(root.join("rom/cra-usa.nds")),
            europe.is_file(),
        ) else {
            eprintln!("ROM absentes : test ignoré.");
            return;
        };
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let dir = root.join("target/tmp/emplacements_langue");
        std::fs::create_dir_all(&dir).expect("dossier");
        let base = dir.join("partie");
        std::fs::write(slot_path(&base, 1), save).expect("puce");
        let usa = Arc::new(Rom::from_bytes(bytes).expect("ROM"));
        let mut settings = Enhancements {
            widescreen: true,
            resolution: 2,
            europe: Some(europe),
            ..Default::default()
        };
        let english = Screen::new(&usa, &base, &settings).expect("écran");
        let sheet = |screen: &Screen| {
            let (_, values) = screen.picker.wide().expect("au large");
            let slots = values.slots.expect("emplacements");
            let hadron_client::slot_cards::SlotCard::Game(game) = &slots.cards[0] else {
                panic!("une partie");
            };
            (game.money.clone(), slots.cursor)
        };
        assert_eq!(sheet(&english), ("$22.41".to_owned(), 0));
        assert_eq!(english.picker.rows[0].1, "Day 2");

        settings.language = Language::French;
        assert!(Screen::key(&settings) != english.made_for, "à refaire");
        let rom = rom_in_language(&usa, &settings).expect("français");
        let mut french = Screen::new(&rom, &base, &settings).expect("écran");
        french.picker.resume(2);
        assert_eq!(french.picker.rows[0].1, "Jour 2");
        let (money, cursor) = sheet(&french);
        assert!(money.ends_with('¢') && cursor == 2, "{money}");

        // Depuis la ROM française, l'anglais revient.
        settings.language = Language::English;
        let back = rom_in_language(&rom, &settings).expect("anglais");
        let back = Screen::new(&back, &base, &settings).expect("écran");
        assert_eq!(sheet(&back).0, "$22.41");
        settings.widescreen = false;
        let board = Screen::new(&usa, &base, &settings).expect("écran");
        assert!(board.picker.wide().is_none() && board.hud.is_none());
        assert!(board.picker.ds_screens().is_some(), "les écrans de la DS");
    }
}
