//! La fenêtre du jeu (`--game` ; Phase 11, EXP-065, EXP-067, EXP-068) : l'écran-titre, puis la
//! ville du parc, notre personnage à pied, et les menus ; les deux écrans dessinés par le
//! moteur 2D comme sur la console. Avec `--no-title`, le jeu commence sur la carte.
//!
//! L'écran-titre : Espace = A (ou T, le stylet) sur « Touch to Start!! », puis la croix et
//! Espace dans le menu, J = B dans le sous-menu d'*Options* ; Story mène à la carte, Battle
//! Data et Options → System aux écrans faits ; Exit to Title (menu de la carte) y revient.
//!
//! Image : une boucle très simple. Le métronome dit combien de tours du jeu sont dus ; pour
//! chacun, on lit la croix et on fait un tour de la carte ; puis on peint les deux écrans et on
//! les agrandit dans la fenêtre. L'écran du bas montre la fiche du joueur et son Robo en 3D
//! (partie e).
//!
//! Touches : ZQSD (croix), K = X (le menu ; Q et D tournent la roue, J = B le ferme), Espace = A
//! (sur l'icône System : l'écran System, EXP-067 ; Z et S y changent de ligne, Q et D de
//! valeur, E = R remet les réglages, Espace confirme puis enregistre, J sort ; sur l'icône Notes :
//! l'écran Notes, ZQSD, Espace ouvre, J revient, A et E = L et R tournent les pages, T = toucher
//! l'écran, le portrait suivant), manette (Y : le stylet) ; F4 la mise en page des deux écrans ;
//! F1 le menu des réglages du PC, par-dessus le jeu figé
//! ([`hadron_client::settings_menu`]) ; F11 le plein écran ; Échap quitter.
//!
//! Le métronome compte les images DS : un tour de la carte ou de System toutes les 2, un de
//! Notes à chaque image (`Adventure::frames_per_tour`).
//!
//! « Save settings » écrit le bloc système dans la sauvegarde lue au départ (`--save`, défaut
//! `rom/cra-usa.sav`) : ses deux copies seulement, le reste du fichier ne change pas ; sans
//! fichier, une puce vierge qui ne porte que ce bloc (comme une cartouche neuve réglée avant la
//! première partie).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use gilrs::Gilrs;
use hadron_client::adventure_flow::{
    Adventure, BattleDataAssets, ItemsAssets, NotesAssets, SystemAssets, TitleAssets,
};
use hadron_client::controls::{
    DS_BUTTONS, FAST_KEY, MENU_KEY, PEEK_BUTTON, PEEK_KEY, PadStylus, TOUCH_KEY, gamepad_touching,
    right_stick,
};
use hadron_client::demo_scene::DemoAssets;
use hadron_client::enhancements::Counter;
use hadron_client::notes_scene::NotesArt;
use hadron_client::screen::{DsScreen, HdScreens, View};
use hadron_client::settings_menu::Action;
use hadron_client::speaker::Speaker;
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::cadence::FRAMES_PER_STEP;
use hadron_sim::sound::SoundRequest;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::game_thread::{FPS, FromGame, Game, Input, ToGame, Tour};
use crate::settings_pane::{
    MenuKey, SettingsPane, read_presses, toggle_fullscreen, write_settings,
};
use crate::{center_on_screen, opening_size};

/// Ouvre la fenêtre de la carte et la fait vivre jusqu'à sa fermeture ; la fiche du bas et
/// le menu d'après la sauvegarde `save` (déjà complétée : [`crate::read_save_file`]), lue dans
/// `save_path`, où System écrit ses réglages.
pub fn run(
    rom: &std::sync::Arc<Rom>,
    save: &hadron_formats::Save,
    save_path: &std::path::Path,
    title: bool,
    enhancements: hadron_client::enhancements::Enhancements,
) -> anyhow::Result<()> {
    play(
        EventLoop::new()?,
        None,
        rom,
        save,
        save_path,
        title,
        enhancements,
    )
}

/// Tout ce que le jeu charge au lancement (ADR-0008) : la carte de la sauvegarde `save`, ses
/// écrans, et avec `title` l'écran-titre et les démos. Sans le son (la fenêtre l'ajoute).
fn load_adventure(
    rom: &std::sync::Arc<Rom>,
    save: &hadron_formats::Save,
    title: bool,
    enhancements: hadron_client::enhancements::Enhancements,
) -> anyhow::Result<Adventure> {
    let saved = hadron_assets::read_saved_game(rom, save).context("sauvegarde")?;
    let block = save.game.as_ref().context("partie (complétée)")?.to_bytes();
    let scene = hadron_client::adventure_flow::resumed_map(rom, &block, &saved)?;
    let map = scene.field.map;
    let block = save
        .system
        .clone()
        .context("bloc système (partie complétée)")?;
    let assets = SystemAssets::load(rom).context("écran System")?;
    let notes = NotesAssets {
        art: NotesArt::load(rom).context("écran Notes")?,
        tables: hadron_assets::load_advice_tables(rom).context("listes de Notes")?,
        progress: hadron_assets::notes_progress(rom, save),
        args: hadron_assets::hero_sheet_args(rom, save).context("fiche du héros")?,
    };
    let items = ItemsAssets::load(rom).context("écran Items")?;
    let battle = BattleDataAssets::load(rom, save).context("écran Battle Data")?;
    let mut flow = Adventure::new(scene, block, assets)
        .with_notes(notes)
        .with_items(items)
        .with_parts(hadron_client::part_get::PartsAssets::load(rom).context("pièces annoncées")?)
        .with_battle_data(battle)
        // Le combat libre de `boyc` (EXP-070) : notre Robo et la saleté de la sauvegarde.
        .with_free_battle(
            rom.clone(),
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        );
    flow.broken_save = save.broken;
    flow.loaded_language = hadron_client::menu_text::menu_language(&enhancements);
    flow.enhancements = enhancements;
    if let Some(records) = &save.records {
        flow.records.clone_from(records);
    }
    if let Some(game) = &save.game {
        flow = flow.with_game(game.to_bytes());
        // Le Garage lit l'équipement, la saleté et le diorama de la partie (sans partie : son
        // icône rend aussitôt la carte).
        flow = flow.with_garage(
            hadron_client::garage_scene::GarageAssets::load(rom, save).context("Garage")?,
        );
    }
    if title {
        flow = flow
            .with_title(TitleAssets::load(rom).context("écran-titre")?)
            .with_name_entry(
                hadron_client::name_entry_scene::NameEntryArt::load(rom).context("écran du nom")?,
            )
            .with_data_clear(
                hadron_client::data_clear_scene::DataClearArtSet::load(rom)
                    .context("écran d'effacement")?,
            )
            .with_errors(hadron_client::error_scene::ErrorArt::load(rom).context("écran d'erreur")?)
            .with_demos(DemoAssets::load_all(rom).context("démos de combat")?)
            .with_garage_demos(
                hadron_client::garage_scene::GarageDemoAssets::load(rom)
                    .context("démos du Garage")?,
            );
    }
    // Le son du jeu : un seul moteur pour tous les écrans et les combats ; la musique de la
    // carte lue dans sa table. Sans carte son, le jeu continue, muet.
    flow = flow
        .with_map_music(hadron_assets::map_music(rom, map as u32).context("musique de la carte")?)
        .with_story_movies(
            hadron_client::adventure_flow::StoryMovies::load(rom).context("films de l'histoire")?,
        )
        .with_credits(
            hadron_client::credits_scene::CreditsArtSet::load(rom).context("générique de fin")?,
        )
        .with_tobe(hadron_client::tobe_scene::TobeArtSet::load(rom).context("écran « à suivre »")?)
        .with_shops(
            hadron_client::adventure_flow::ShopAssets::load(rom.clone()).context("boutiques")?,
        )
        .with_brush(
            hadron_client::brush_contest::BrushAssets::load(rom.clone())
                .context("concours de nettoyage")?,
        )
        .with_arcade(
            hadron_client::arcade_session::ArcadeAssets::load(rom.clone()).context("arcade")?,
        )
        .with_survive(
            hadron_client::survive_session::SurviveAssets::load(rom.clone()).context("survie")?,
        )
        .with_maps(rom.clone());
    Ok(flow)
}

/// La ROM `rom` sans ses remplacements, dans la langue de `settings` (posée depuis la ROM Europe,
/// `settings.europe`), avec les dessins de la carte pris à l'Europe (`europe_chibis`).
pub(crate) fn rom_in_language(
    rom: &Rom,
    settings: &hadron_client::enhancements::Enhancements,
) -> anyhow::Result<std::sync::Arc<Rom>> {
    let mut rom = Rom::clone(rom);
    rom.clear_replacements();
    let suffix = settings.language.suffix();
    let chibis = settings.europe_chibis();
    if suffix.is_some() || !chibis.is_empty() {
        let path = settings.europe.as_ref().context("ROM Europe absente")?;
        let bytes = std::fs::read(path).with_context(|| format!("{}", path.display()))?;
        let europe = Rom::from_bytes(bytes)?;
        if let Some(suffix) = suffix {
            hadron_assets::use_europe_language(&mut rom, &europe, suffix)?;
        }
        for name in chibis {
            hadron_assets::use_europe_chibi(&mut rom, &europe, name);
        }
    }
    Ok(std::sync::Arc::new(rom))
}

/// Le jeu refait dans la langue de `settings` (13.4) à partir de `old`, au moment `resume` qu'il
/// a donné ([`Adventure::resume_point`]) : sa ROM sans remplacements, la langue posée depuis la
/// ROM Europe (`settings.europe`), tout ce que le lancement charge, le son si `old` en avait un ;
/// puis la carte (la partie photographiée) ou le menu du titre (la puce).
pub(crate) fn relanguage(
    old: &Adventure,
    resume: &hadron_client::adventure_flow::Resume,
    settings: hadron_client::enhancements::Enhancements,
) -> anyhow::Result<Adventure> {
    use hadron_client::adventure_flow::Resume;
    let rom = rom_in_language(old.rom().context("ROM du jeu absente")?, &settings)?;
    let save = match resume {
        Resume::Map(save) => (**save).clone(),
        Resume::Title => old.chip_save(),
    };
    let mut flow = load_adventure(&rom, &save, old.has_title(), settings)?;
    if old.engine.is_some() {
        let engine = hadron_assets::BattleSound::screens(&rom).context("son")?;
        flow = flow.with_sound(engine, rom.clone());
    }
    flow.take_over(old, resume);
    Ok(flow)
}

/// La fenêtre du jeu sur la boucle `event_loop`, avec la fenêtre déjà ouverte `gpu` s'il y en
/// a une (celle du choix des emplacements).
pub(crate) fn play(
    event_loop: EventLoop<()>,
    gpu: Option<MapGpu>,
    rom: &std::sync::Arc<Rom>,
    save: &hadron_formats::Save,
    save_path: &std::path::Path,
    title: bool,
    enhancements: hadron_client::enhancements::Enhancements,
) -> anyhow::Result<()> {
    let device = enhancements.audio_device.clone();
    let mut flow = load_adventure(rom, save, title, enhancements)?;
    let speaker = Speaker::open(device.as_deref())
        .inspect_err(|error| eprintln!("sortie son indisponible ({error:#})"))
        .ok();
    if speaker.is_some() {
        match hadron_assets::BattleSound::screens(rom) {
            Ok(engine) => flow = flow.with_sound(engine, rom.clone()),
            Err(error) => eprintln!("son indisponible ({error:#})"),
        }
    }
    let gamepads = Gilrs::new()
        .inspect_err(|error| eprintln!("manettes indisponibles ({error}) : clavier seulement."))
        .ok();
    let mut app = MapApp {
        settings: flow.enhancements.clone(),
        waiting: Some((flow, save_path.to_owned())),
        game: None,
        tour: None,
        epoch: Instant::now(),
        tick: Instant::now(),
        stick: ((0.0, 0.0), false),
        gpu,
        keys: Buttons::NONE,
        gamepads,
        touch_key: false,
        mouse: None,
        mouse_down: false,
        cursor: None,
        mouse_press: Default::default(),
        cloth: None,
        pick: (0, None),
        wheel: 0,
        clicks: 0,
        pad_press: Default::default(),
        error: None,
        speaker,
        fast: false,
        pane: SettingsPane::load(rom),
        frozen: None,
        swallow: Buttons::NONE,
        stylus: PadStylus::default(),
        rumble_effect: None,
        peek_key: false,
        paddles: 0,
        start_before: false,
        start_tapped: false,
        tween: hadron_client::hd::Tween::default(),
        counter: FpsCounter::default(),
        save_cube: (
            hadron_client::save_cube::SaveCube::load(rom)
                .inspect_err(|error| eprintln!("cube de la sauvegarde indisponible ({error:#})"))
                .ok(),
            None,
        ),
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

struct MapApp {
    /// Les réglages du joueur : la fenêtre en est la seule propriétaire (le menu, F4, F11), et
    /// les publie au jeu à chaque image.
    settings: hadron_client::enhancements::Enhancements,
    /// Le jeu, avant son lancement (à la première image de la fenêtre), et sa sauvegarde.
    waiting: Option<(Adventure, std::path::PathBuf)>,
    /// Le jeu sur son fil ([`crate::game_thread`]).
    game: Option<Game>,
    /// Le dernier tour reçu du jeu (ses écrans, ce qu'il dit de la scène).
    tour: Option<Box<Tour>>,
    /// L'origine des horloges de la fenêtre (en images DS, pour les images intermédiaires).
    epoch: Instant,
    /// Le métronome du menu des réglages et du stylet à la manette (un tour toutes les deux
    /// images DS, comme le jeu).
    tick: Instant,
    /// Le stick droit et le bouton du stylet de la manette, lus à la dernière image.
    stick: ((f32, f32), bool),
    gpu: Option<MapGpu>,
    /// Les touches tenues au clavier.
    keys: Buttons,
    gamepads: Option<Gilrs>,
    /// Le stylet posé au clavier (T), au centre de l'écran du bas.
    touch_key: bool,
    /// Le stylet à la souris : la place visée sur l'écran du bas (pixels DS) et le bouton
    /// gauche tenu (*Polish Robo* : frotter, viser une tache).
    mouse: Option<(i32, i32)>,
    mouse_down: bool,
    /// La dernière place de la souris dans la fenêtre.
    cursor: Option<(f64, f64)>,
    /// Ce que tiennent la souris et le stylet à la manette sur le HUD du Garage au large (13.6).
    mouse_press: hadron_client::hud_wide::Press,
    /// Le décalage du chiffon de l'établi par rapport au stylet, et l'instant de sa dernière
    /// image : il rejoint en douceur celui de l'image suivante.
    cloth: Option<((f32, f32), Instant)>,
    /// Ce que la souris a désigné au Garage (numéroté), les crans de la molette (13.6).
    pick: (u32, Option<hadron_sim::garage::Pick>),
    wheel: i32,
    /// Les clics gauches depuis le début (la carte du monde, Phase 13).
    clicks: u32,
    pad_press: hadron_client::hud_wide::Press,
    error: Option<anyhow::Error>,
    /// La sortie son (aucune : muet).
    speaker: Option<Speaker>,
    /// L'accélération allumée (F5, L2 à la manette) : `fast_forward` images DS par image de
    /// l'écran, le son coupé.
    fast: bool,
    /// Le menu des réglages (F1).
    pane: SettingsPane,
    /// Les deux écrans du jeu, figés pendant que le menu est là.
    frozen: Option<hadron_client::garage_scene::Shots>,
    /// Les touches tenues à la fermeture du menu : cachées au jeu jusqu'à leur relâchement
    /// (le A de « Continue » ne doit pas parler au voisin).
    swallow: Buttons,
    /// Le stylet à la manette : la flèche que le stick droit déplace sur l'écran du bas.
    stylus: PadStylus,
    /// La vibration en cours (la lâcher l'arrêterait).
    rumble_effect: Option<gilrs::ff::Effect>,
    /// Maj gauche tenue : l'écran du bas en grand le temps de l'appui.
    peek_key: bool,
    /// Start tenu au tour d'avant (sur la carte, un appui franc ouvre le menu des réglages).
    start_before: bool,
    /// Start enfoncé depuis le dernier tour, même relâché depuis : un appui bref entre deux
    /// tours compterait pour rien (le menu des réglages ne s'ouvrait pas à tous les coups).
    /// Seul le menu le lit ; le jeu, lui, lit les touches comme la console.
    start_tapped: bool,
    /// Les palettes arrière tenues au tour d'avant ([`paddles`]) : un appui est une palette qui
    /// vient d'être enfoncée.
    paddles: u8,
    /// Les images intermédiaires (13.5) : ce que la fenêtre montre entre deux tours.
    tween: hadron_client::hd::Tween,
    /// Le compteur d'images (réglage `fps_counter`).
    counter: FpsCounter,
    /// Le cube des sauvegardes automatiques ([`hadron_client::save_cube`]) et l'instant de la
    /// dernière copie écrite, le temps qu'il se montre.
    save_cube: (Option<hadron_client::save_cube::SaveCube>, Option<Instant>),
}

/// Le compteur d'images : les pages du jeu montrées (une par tour, plus les images
/// intermédiaires : [`hadron_client::hd::Tween::page`]) et le temps de travail de la fenêtre par
/// image, totalisés sur une seconde.
///
/// Comme un émulateur, il compte les images que le jeu produit, même identiques (une carte
/// immobile tourne à 30) ; une page sautée (la fenêtre en retard) ne compte pas.
#[derive(Default)]
struct FpsCounter {
    /// Le début de la seconde en cours.
    since: Option<Instant>,
    /// La dernière page montrée ; les pages, les images de la fenêtre et leur travail dans la
    /// seconde.
    page: Option<u64>,
    pages: u32,
    redraws: u32,
    work: Duration,
    /// Les mesures de la seconde d'avant (aucune avant la première seconde) : images par
    /// seconde, ms par image.
    measured: Option<(f64, f64)>,
}

impl FpsCounter {
    /// Une image de la fenêtre, qui montre la page `page` et a coûté `work`, à l'instant `now`.
    fn frame(&mut self, page: u64, work: Duration, now: Instant) {
        if self.page != Some(page) {
            self.page = Some(page);
            self.pages += 1;
        }
        self.redraws += 1;
        self.work += work;
        let since = *self.since.get_or_insert(now);
        let spent = now - since;
        if spent >= Duration::from_secs(1) {
            let fps = f64::from(self.pages) / spent.as_secs_f64();
            let ms = self.work.as_secs_f64() * 1000.0 / f64::from(self.redraws);
            self.measured = Some((fps, ms));
            (self.since, self.pages, self.redraws, self.work) = (Some(now), 0, 0, Duration::ZERO);
        }
    }

    /// Le texte du compteur selon le réglage `shown` (vide avant la première seconde).
    fn text(&self, shown: Counter) -> String {
        let Some((fps, ms)) = self.measured else {
            return String::new();
        };
        let (fps, ms) = (format!("{fps:.0} fps"), format!("{ms:.1} ms"));
        match shown {
            Counter::Off => String::new(),
            Counter::Fps => fps,
            Counter::Ms => ms,
            Counter::Both => format!("{fps} {ms}"),
        }
    }
}

/// La fenêtre et la carte graphique, juste ce qu'il faut pour agrandir les deux écrans.
pub(crate) struct MapGpu {
    pub(crate) window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    screen: DsScreen,
    /// Le dessin haute définition (13.5).
    hd: HdScreens,
}

impl MapGpu {
    /// La taille de la fenêtre, en pixels.
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        (self.config.width, self.config.height) = (width.max(1), height.max(1));
        self.surface.configure(&self.device, &self.config);
    }

    /// La feuille du HUD « un seul écran » d'un tour.
    pub(crate) fn upload_hud(&mut self, frame: &hadron_client::hud_wide::HudFrame) {
        self.screen.upload_hud(&self.device, &self.queue, frame);
    }

    /// La fenêtre, à la taille de la mise en page `view` (ses deux écrans agrandis).
    pub(crate) fn new(event_loop: &ActiveEventLoop, view: View) -> anyhow::Result<Self> {
        let attributes = Window::default_attributes()
            .with_title("Hadron — carte")
            .with_window_icon(hadron_client::screen::window_icon())
            .with_inner_size(opening_size(event_loop, view))
            .with_visible(false);
        let window = Arc::new(event_loop.create_window(attributes)?);
        center_on_screen(&window);
        window.set_visible(true);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .context("aucune carte graphique compatible")?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("surface non prise en charge par cette carte")?;
        surface.configure(&device, &config);
        let screen = DsScreen::new(&device, config.format);
        Ok(Self {
            window,
            surface,
            device,
            queue,
            config,
            screen,
            hd: HdScreens::default(),
        })
    }

    /// Les modes du plein écran exclusif de l'écran de la fenêtre (largeur, hauteur, fréquence
    /// en millièmes de hertz), de la plus grande définition à la plus petite, de la plus haute
    /// fréquence à la plus basse (sans les doublons de profondeur de couleur).
    pub(crate) fn video_modes(&self) -> Vec<[u32; 3]> {
        let Some(monitor) = self.window.current_monitor() else {
            return Vec::new();
        };
        let mut modes: Vec<[u32; 3]> = (monitor.video_modes())
            .map(|m| [m.size().width, m.size().height, m.refresh_rate_millihertz()])
            .collect();
        modes.sort_by_key(|&[w, h, r]| std::cmp::Reverse((u64::from(w) * u64::from(h), w, r)));
        modes.dedup();
        modes
    }

    /// La fenêtre selon le réglage `display` : en fenêtre (à la taille `window_scale` s'il en
    /// donne une), en plein écran sans bordure, ou en plein écran exclusif au mode
    /// `fullscreen_mode` (le meilleur sans lui ; sans mode de l'écran, sans bordure).
    pub(crate) fn apply_display(&self, settings: &hadron_client::enhancements::Enhancements) {
        use hadron_client::enhancements::Display;
        use winit::window::Fullscreen;
        match settings.display {
            Display::Windowed => {
                self.window.set_fullscreen(None);
                if settings.window_scale > 0 {
                    let (w, h) = settings.view().size();
                    let k = u32::from(settings.window_scale);
                    let _ = (self.window)
                        .request_inner_size(winit::dpi::PhysicalSize::new(w * k, h * k));
                }
            }
            Display::Borderless => self
                .window
                .set_fullscreen(Some(Fullscreen::Borderless(None))),
            Display::Fullscreen => {
                let mode = self.window.current_monitor().and_then(|monitor| {
                    let modes = monitor.video_modes();
                    match settings.fullscreen_mode {
                        Some([w, h, r]) => modes.into_iter().find(|m| {
                            [m.size().width, m.size().height, m.refresh_rate_millihertz()]
                                == [w, h, r]
                        }),
                        None => {
                            let size = monitor.size();
                            (modes.filter(|m| m.size() == size))
                                .max_by_key(|m| (m.refresh_rate_millihertz(), m.bit_depth()))
                        }
                    }
                });
                self.window.set_fullscreen(Some(match mode {
                    Some(mode) => Fullscreen::Exclusive(mode),
                    None => Fullscreen::Borderless(None),
                }));
            }
        }
    }

    /// La place de la toile du menu des réglages dans la fenêtre (`screen::overlay_rect` : sa
    /// taille vient de l'écran du PC où est la fenêtre).
    pub(crate) fn menu_rect(&self) -> [f32; 4] {
        let monitor = (self.window.current_monitor()).map(|m| [m.size().width, m.size().height]);
        hadron_client::screen::overlay_rect(self.config.width, self.config.height, monitor)
    }

    /// Peint les écrans `top` et `bottom` (RGBA) et les présente selon `screens` ; un écran qui
    /// porte une recette (`recipes`, 13.5) est redessiné en haute définition selon `settings`.
    // Ce que montre une image : les deux écrans, leur mise en page, et ce qui se pose dessus.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render(
        &mut self,
        top: &[u8],
        bottom: &[u8],
        screens: View,
        recipes: &hadron_client::hd::Recipes,
        settings: &hadron_client::enhancements::Enhancements,
        menu: Option<(&[u8], f32)>,
        hud: bool,
    ) {
        // La synchronisation verticale (réglage `vsync`) : attendre le rafraîchissement de
        // l'écran, ou non (wgpu prend ce que la carte sait faire : sans attente, sinon avec).
        let mode = if settings.vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
        // La carte au large (13.5) arrive en une image de 342 pixels : sa propre texture.
        let top_is_wide = self.screen.upload_top(&self.queue, top);
        self.screen.upload_bottom(&self.queue, bottom);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.surface.configure(&self.device, &self.config);
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // Les écrans haute définition : la 3D redessinée, puis assemblée avec la photo.
        let gpu = (&self.device, &self.queue, self.config.format);
        let shots = ([top, bottom], recipes);
        let (mut instead, wide_3d) =
            self.hd
                .compose(gpu, &mut encoder, &self.screen, settings, screens, shots);
        let top_wide = top_is_wide || wide_3d;
        if screens.film && instead[0].is_none() {
            instead[0] = Some((self.screen).film_bind(&self.device, &self.queue, top, bottom));
        }
        self.screen.present_with(
            &mut encoder,
            &view,
            self.config.width,
            self.config.height,
            screens,
            true,
            [
                (instead[0].as_ref()).or(top_is_wide.then(|| self.screen.wide_bind())),
                instead[1].as_ref(),
            ],
            top_wide,
            hud,
        );
        // Le HUD « un seul écran » (13.5) : sa feuille par-dessus l'écran du haut (et sa bande).
        if let Some((canvas, zoom)) = menu {
            self.screen.upload_overlay(&self.queue, canvas);
            let rect = self.menu_rect();
            self.screen.present_overlay(&mut encoder, &view, rect, zoom);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

/// Écrit les blocs `blocks` dans la sauvegarde `path` (`BackupWriteTaskStep`), chacun dans ses
/// deux copies de la puce lue (une puce vierge s'il n'y a pas de fichier) ; un fichier qui n'a
/// pas la taille d'une puce n'est pas touché.
fn write_blocks(
    path: &std::path::Path,
    blocks: &[(hadron_formats::BlockKind, &[u8])],
) -> anyhow::Result<()> {
    let mut chip = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            vec![0xFF; hadron_formats::SAVE_SIZE]
        }
        Err(error) => return Err(error).with_context(|| format!("{}", path.display())),
    };
    for (kind, block) in blocks {
        hadron_formats::write_block(&mut chip, *kind, block).with_context(|| {
            format!(
                "{} : pas une sauvegarde de 64 Kio, non écrite",
                path.display()
            )
        })?;
    }
    write_chip(path, &chip)
}

/// Remplace la sauvegarde `path` par `chip` d'un coup : écrite à côté, puis renommée. Une coupure
/// ou un disque plein laisse l'ancienne intacte.
fn write_chip(path: &std::path::Path, chip: &[u8]) -> anyhow::Result<()> {
    let beside = path.with_extension("sav.tmp");
    // Le renommage passerait outre un fichier en lecture seule.
    let locked = std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly());
    anyhow::ensure!(!locked, "{} : en lecture seule", path.display());
    std::fs::write(&beside, chip)
        .and_then(|()| std::fs::rename(&beside, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&beside);
        })
        .with_context(|| format!("{}", path.display()))
}

/// Écrit ce que le tour de `flow` demande dans la sauvegarde `path` : l'effacement, les
/// réglages, la partie.
pub(crate) fn write_save(path: &std::path::Path, flow: &Adventure) -> anyhow::Result<()> {
    use hadron_formats::BlockKind;
    if flow.erased {
        // Une sauvegarde abîmée, effacée de force : sa copie reste à côté.
        if flow.broken_save {
            let copy = path.with_extension("sav.abimee");
            std::fs::copy(path, &copy).with_context(|| format!("{}", copy.display()))?;
            eprintln!("sauvegarde abîmée gardée dans {}", copy.display());
        }
        // L'écran d'effacement a effacé la puce : plus aucun bloc valide.
        // décision : la puce de la console garde quelques octets épars après l'effacement (relevé
        // `traces/dataclear/`) ; seuls comptent les blocs, tous absents : le fichier est mis à
        // zéro.
        write_chip(path, &vec![0u8; hadron_formats::SAVE_SIZE])?;
    }
    let system = flow.block.to_bytes();
    let mut blocks: Vec<(BlockKind, &[u8])> = Vec::new();
    if flow.first_save {
        blocks.push((BlockKind::E600, &flow.records));
    }
    if flow.saved {
        blocks.push((BlockKind::System, &system));
    }
    if let (true, Some((block, _))) = (flow.game_saved, &flow.game) {
        blocks.push((BlockKind::Game, block));
    }
    if blocks.is_empty() {
        return Ok(());
    }
    write_blocks(path, &blocks)
}

/// Amélioration PC (`--autosave`) : la partie du début ou de la fin d'un jour dans un fichier à
/// part, à côté de `save_path` (`partie.sav` → `partie.jour08.sav`, `partie.jour08.fin.sav`,
/// ou, avec la minuterie, `partie.auto.sav`).
/// Les trois blocs qu'une première sauvegarde écrit : le fichier se suffit, même sur une partie
/// neuve jamais enregistrée. Rend vrai si une copie a été écrite.
pub(crate) fn write_autosave(save_path: &std::path::Path, flow: &Adventure) -> bool {
    use hadron_formats::BlockKind;
    let Some((name, game)) = &flow.autosave else {
        return false;
    };
    let path = save_path.with_extension(format!("{name}.sav"));
    let system = flow.block.to_bytes();
    let blocks: [(BlockKind, &[u8]); 3] = [
        (BlockKind::E600, &flow.records),
        (BlockKind::System, &system),
        (BlockKind::Game, game),
    ];
    match write_blocks(&path, &blocks) {
        Ok(()) => {
            eprintln!("sauvegarde automatique : {}", path.display());
            true
        }
        Err(error) => {
            eprintln!("sauvegarde automatique non écrite : {error:#}");
            false
        }
    }
}

/// Joue les points `points` sur `speaker` au volume `volume` (en pour cent ; 100 : tels quels).
pub(crate) fn play_at(speaker: &mut Speaker, points: &[[i16; 2]], volume: u8) {
    let volume = i32::from(volume);
    if volume >= 100 {
        speaker.play(points);
    } else {
        let scale = |v: i16| (i32::from(v) * volume / 100) as i16;
        let points: Vec<[i16; 2]> = points.iter().map(|&[l, r]| [scale(l), scale(r)]).collect();
        speaker.play(&points);
    }
}

impl MapApp {
    /// Le HUD du Garage au large (13.6) quand son image est l'écran du bas : on y touche.
    fn wide_hud(&self) -> Option<&hadron_client::hud_wide::HudFrame> {
        let top_only = self.view().layout == hadron_client::screen::Layout::TopOnly;
        (self.tour.as_ref()?.hud.as_ref()).filter(|frame| frame.wide_touch && top_only)
    }

    /// La place de la souris sur l'image au large, en pixels de l'écran du bas de la DS (au-delà
    /// de ses bords dans les bandes des côtés) ; `None` hors de l'image.
    fn wide_point(&self) -> Option<(f32, f32)> {
        self.wide_hud()?;
        let view = self.view();
        let (cx, cy) = self.cursor?;
        let gpu = self.gpu.as_ref()?;
        let [x, y, w, h] = view.rects(gpu.config.width, gpu.config.height)[0]?;
        let (px, py) = (cx as f32 - x, cy as f32 - y);
        let width = view.top_width() as f32;
        ((0.0..w).contains(&px) && (0.0..h).contains(&py))
            .then(|| (px * width / w - (width - 256.0) / 2.0, py * 192.0 / h))
    }

    /// La place de la souris sur l'écran du haut, en pixels DS de l'image au large (0 à 342) ;
    /// `None` hors de lui (la carte du monde, Phase 13).
    fn top_point(&self) -> Option<(f32, f32)> {
        let view = self.view();
        let (cx, cy) = self.cursor?;
        let gpu = self.gpu.as_ref()?;
        let [x, y, w, h] = view.rects(gpu.config.width, gpu.config.height)[0]?;
        let (px, py) = (cx as f32 - x, cy as f32 - y);
        let width = view.top_width() as f32;
        let wide = hadron_client::screen::WIDE_WIDTH as f32;
        ((0.0..w).contains(&px) && (0.0..h).contains(&py))
            .then(|| (px * width / w - (width - wide) / 2.0, py * 192.0 / h))
    }

    /// Où poser le chiffon de l'établi à cet instant, dans l'image au large (pixels DS) : sous le
    /// stylet du moment (la souris, ou la pointe de la manette glissée d'un tour à l'autre), pas
    /// celui du dernier tour.
    fn cloth_at(&mut self, now: Instant) -> Option<(f32, f32)> {
        let frame = self.tour.as_ref()?.hud.as_ref();
        let Some((offset, at)) = frame
            .and_then(|f| f.cloth.as_ref())
            .map(|c| (c.offset, c.at))
        else {
            self.cloth = None;
            return None;
        };
        let live = if self.mouse_down && self.mouse_press.is_free() {
            self.wide_point()
        } else if self.stick.1 {
            let step = f64::from(FRAMES_PER_STEP as u32) / FPS;
            let since = now.saturating_duration_since(self.tick).as_secs_f64();
            Some(self.stylus.between((since / step) as f32))
        } else {
            None
        };
        let (x, y) = live.unwrap_or(at);
        let eased = match self.cloth {
            None => offset,
            Some((from, then)) => {
                let t = now.saturating_duration_since(then).as_secs_f32();
                let k = 1.0 - (-t * 25.0).exp();
                let go = |a: f32, b: f32| a + (b - a) * k;
                (go(from.0, offset.0), go(from.1, offset.1))
            }
        };
        self.cloth = Some((eased, now));
        let side = hadron_client::garage_hud::SIDE;
        Some((
            x.clamp(0.0, 255.0) + side + eased.0,
            y.clamp(0.0, 191.0) + eased.1,
        ))
    }

    /// La zone cliquable du HUD au point `(x, y)` de l'écran du bas.
    fn hud_hit(&self, (x, y): (f32, f32)) -> Option<hadron_client::hud_wide::HitTarget> {
        (self.wide_hud()?).hit_at(x + hadron_client::garage_hud::SIDE, y)
    }

    /// Le stylet que la souris pose, d'après sa place : au Garage au large (13.6), ce que son
    /// appui a trouvé ([`Press`](hadron_client::hud_wide::Press)) ; sinon sur le rectangle de
    /// l'écran du bas.
    fn place_mouse(&mut self) {
        if self.wide_hud().is_some() {
            // Hors de l'image, l'appui garde sa dernière place.
            if let Some((x, y)) = self.wide_point() {
                self.mouse = (self.mouse_press).touch((x.floor() as i32, y as i32));
            }
            return;
        }
        let view = self.view();
        let Some((cx, cy)) = self.cursor else {
            return;
        };
        self.mouse = self.gpu.as_ref().and_then(|gpu| {
            let [x, y, w, h] = view.rects(gpu.config.width, gpu.config.height)[1]?;
            let (px, py) = (cx as f32 - x, cy as f32 - y);
            ((0.0..w).contains(&px) && (0.0..h).contains(&py))
                .then(|| ((px * 256.0 / w) as i32, (py * 192.0 / h) as i32))
        });
    }

    /// Comment montrer les deux écrans (des réglages ; le bas en grand dans une scène au stylet
    /// avec `auto_swap`).
    fn view(&self) -> View {
        if self.tour.as_ref().is_some_and(|t| t.film) {
            return View::FILM;
        }
        let stylus = self.tour.as_ref().is_some_and(|t| t.stylus_scene);
        let pad_peek = self
            .gamepads
            .as_ref()
            .is_some_and(|gilrs| gilrs.gamepads().any(|(_, pad)| pad.is_pressed(PEEK_BUTTON)));
        let peek = self.peek_key || pad_peek;
        let mut view = self.settings.view_for(stylus, peek);
        view.wide &= self.tour.as_ref().is_none_or(|t| t.wide);
        // Un HUD « un seul écran » (en combat, ou la carte au large) : le haut seul, la bande
        // dessous pour la disposition 4 (la touche de l'écran du bas le montre encore, tenue).
        let frame = (self.tour.as_ref()).and_then(|t| t.hud.as_ref());
        match frame {
            Some(frame) if !peek => view.under(frame),
            _ => view,
        }
    }

    /// Met la fenêtre dans le mode d'affichage des réglages ([`SettingsPane::apply_display`]).
    fn apply_display(&mut self) {
        (self.pane).apply_display(self.gpu.as_ref(), &self.settings);
    }

    /// Fait vibrer les manettes qui le peuvent selon le motif `pattern` : un moteur à la force
    /// du motif, pendant sa durée, une seule fois (un effet de gilrs se répète sans fin sinon).
    fn play_rumble(&mut self, pattern: hadron_client::rumble::Pattern) {
        let strength = self.settings.rumble_strength;
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks};
        let Some(gilrs) = &mut self.gamepads else {
            return;
        };
        let pads: Vec<_> = (gilrs.gamepads())
            .filter(|(_, pad)| pad.is_ff_supported())
            .map(|(id, _)| id)
            .collect();
        if pads.is_empty() {
            return;
        }
        let length = Ticks::from_ms(pattern.millis());
        let effect = EffectBuilder::new()
            .add_effect(BaseEffect {
                kind: BaseEffectType::Strong {
                    magnitude: pattern.magnitude_at(strength),
                },
                scheduling: Replay {
                    play_for: length,
                    ..Replay::default()
                },
                ..BaseEffect::default()
            })
            .repeat(Repeat::For(length))
            .gamepads(&pads)
            .finish(gilrs);
        match effect.and_then(|effect| effect.play().map(|()| effect)) {
            Ok(effect) => self.rumble_effect = Some(effect),
            Err(error) => eprintln!("vibration : {error}"),
        }
    }

    /// Joue les points de son `points`, au volume des réglages (100 : le son du jeu, tel quel).
    fn speak(&mut self, points: &[[i16; 2]]) {
        if let Some(speaker) = &mut self.speaker {
            speaker.follow(&self.settings.audio_device);
            play_at(speaker, points, self.settings.volume);
        }
    }

    /// Allume ou éteint l'accélération ; le titre de la fenêtre le dit.
    fn toggle_fast(&mut self) {
        self.fast = !self.fast;
        if let Some(gpu) = &self.gpu {
            let title = if self.fast {
                format!("Hadron — carte (accéléré x{})", self.settings.fast_forward)
            } else {
                "Hadron — carte".to_owned()
            };
            gpu.window.set_title(&title);
        }
    }

    /// Les touches DS tenues : clavier et manettes ; L2 (l'accélération) ne va pas au jeu. Lit
    /// aussi le stick droit et le bouton du stylet (pour le métronome, [`Self::tick_tour`]).
    fn held(&mut self) -> Buttons {
        let mut held = self.keys;
        let (mut fast, mut bound) = (false, false);
        if let Some(gilrs) = &mut self.gamepads {
            let waiting = self.pane.menu.waiting();
            let (presses, accelerate) = read_presses(gilrs, &mut self.paddles);
            let paddles = self.paddles;
            fast = accelerate && !waiting;
            // Start enfoncé, même déjà relâché (voir `start_tapped`).
            let start = DS_BUTTONS.iter().position(|(b, _)| *b == Buttons::START);
            let start = start.map(|k| self.settings.bindings.pad[k]);
            self.start_tapped |= start.is_some_and(|s| !s.reserved() && presses.contains(&s));
            // Une touche du menu attend la sienne : le premier bouton enfoncé va au menu.
            bound = self.pane.pads(&presses, &mut self.settings);
            let bindings = &self.settings.bindings;
            let (mut stick, mut touch) = ((0.0f32, 0.0f32), false);
            for (_, pad) in gilrs.gamepads() {
                held = held | bindings.gamepad(&pad, paddles);
                let (x, y) = right_stick(&pad);
                if x.abs() + y.abs() > stick.0.abs() + stick.1.abs() {
                    stick = (x, y);
                }
                touch |= gamepad_touching(&pad);
            }
            self.stick = (stick, touch);
        }
        if fast {
            self.toggle_fast();
        }
        if bound {
            write_settings(&self.settings);
        }
        held
    }

    /// Un tour du métronome de la fenêtre (deux images DS) : la flèche du stylet à la manette,
    /// puis le menu des réglages (ses tours, ses sons par le moteur du jeu), ou son ouverture
    /// par Start sur la carte libre.
    fn tick_tour(&mut self, event_loop: &ActiveEventLoop, held: Buttons) {
        let ((x, y), touch) = self.stick;
        self.stylus.tour(x, y, touch, self.settings.stylus_speed);
        let tapped = std::mem::take(&mut self.start_tapped);
        if self.pane.menu.active() {
            // Un appui bref sur Start compte pour le menu (il le referme).
            let held = if tapped { held | Buttons::START } else { held };
            let mut settings = self.settings.clone();
            match self.pane.menu.tour(held, &mut settings) {
                Action::Nothing => {}
                Action::Changed => {
                    self.settings = settings;
                    self.apply_display();
                    write_settings(&self.settings);
                }
                Action::Quit => event_loop.exit(),
            }
            if !self.pane.menu.active() {
                self.swallow = held;
            }
            // Les sons du menu : le moteur du son du jeu fait son tour avec eux seuls (la
            // musique continue, le jeu attend).
            let requests: Vec<SoundRequest> = (self.pane.menu.take_sounds().into_iter())
                .map(SoundRequest::Screen)
                .collect();
            if let Some(game) = &self.game {
                game.send(ToGame::MenuSounds(requests));
            }
            return;
        }
        // Sur la carte, où le jeu ignore Start, un appui franc ouvre le menu des réglages
        // (Phase 13) ; Start reste caché au jeu jusqu'à son relâchement.
        let start = held.contains(Buttons::START);
        let fresh = start && !std::mem::replace(&mut self.start_before, start);
        let map_free = self.tour.as_ref().is_some_and(|t| t.map_free);
        if (fresh || tapped) && self.pane.art.is_some() && map_free {
            self.pane.toggle();
            self.swallow = held;
        }
    }

    /// Les touches et réglages du moment, pour le jeu.
    fn input(&mut self, held: Buttons) -> Input {
        // Le stylet : la souris, sinon la flèche de la manette (R2), sinon le centre (T). Sur le
        // HUD du Garage au large (13.6), la flèche presse aussi ses boutons.
        let arrow = self.stylus.at();
        if !self.stick.1 {
            self.pad_press.up();
        } else if self.wide_hud().is_some() {
            let hit = self.hud_hit((arrow.0 as f32, arrow.1 as f32));
            if let Some(pick) = self.pad_press.down(hit, arrow.0) {
                self.pick = (self.pick.0.wrapping_add(1), Some(pick));
            }
        }
        let mouse = self.mouse.filter(|_| self.mouse_down);
        let pad = match self.wide_hud() {
            _ if !self.stick.1 => None,
            Some(_) => self.pad_press.touch(arrow),
            None => Some(arrow),
        };
        let touch = mouse.or(pad).or(self.touch_key.then_some((128, 96)));
        let pressed = if self.mouse_down {
            self.mouse_press.keys()
        } else {
            0
        } | self.pad_press.keys();
        Input {
            held: (held & !self.swallow).bits() | pressed,
            touching: touch.is_some(),
            touch_at: touch.unwrap_or((128, 96)),
            pick: self.pick,
            wheel: self.wheel,
            pointer: self.top_point(),
            clicks: self.clicks,
            settings: self.settings.clone(),
            paused: self.pane.menu.active(),
            fast: self.fast,
        }
    }

    /// Un instant en images DS depuis l'origine de la fenêtre.
    fn frames_at(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.epoch).as_secs_f64() * FPS
    }
}

impl ApplicationHandler for MapApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // La fenêtre du choix des emplacements, reprise : on relance ses dessins.
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
            self.apply_display();
            return;
        }
        match MapGpu::new(event_loop, self.view()) {
            Ok(gpu) => {
                self.gpu = Some(gpu);
                self.apply_display();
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
            WindowEvent::CursorMoved { position, .. } => {
                (self.pane).pointer(self.gpu.as_ref(), position.x, position.y);
                self.cursor = Some((position.x, position.y));
                self.place_mouse();
            }
            // Le menu des réglages ouvert : la souris est à lui (13.2), pas au stylet.
            WindowEvent::MouseInput { state, button, .. } if self.pane.menu.active() => {
                self.mouse_down = false;
                self.pane.mouse(state, button);
            }
            WindowEvent::MouseWheel { delta, .. } if self.pane.menu.active() => {
                self.pane.wheel(delta);
            }
            // La molette au Garage au large (13.6) : la roue des pièces, les entrées du menu.
            WindowEvent::MouseWheel { delta, .. } if self.wide_hud().is_some() => {
                let up = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y,
                };
                self.wheel -= up.partial_cmp(&0.0).map_or(0, |order| order as i32);
            }
            WindowEvent::MouseInput {
                state,
                button: winit::event::MouseButton::Left,
                ..
            } => {
                self.mouse_down = state == ElementState::Pressed;
                self.clicks = self.clicks.wrapping_add(u32::from(self.mouse_down));
                self.mouse_press.up();
                let at = self.wide_point().filter(|_| self.mouse_down);
                if let Some((x, y)) = at {
                    let hit = self.hud_hit((x, y));
                    if let Some(pick) = self.mouse_press.down(hit, x.floor() as i32) {
                        self.pick = (self.pick.0.wrapping_add(1), Some(pick));
                    }
                }
                self.place_mouse();
                // Une jauge du HUD du Garage (13.6) : saisie par sa poignée.
                if let Some(at) = at
                    && let Some(hadron_client::hud_wide::HitTarget::Drag(x, y)) = self.hud_hit(at)
                {
                    self.mouse = Some((x, y));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let (pressed, repeat) = (event.state == ElementState::Pressed, event.repeat);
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
                    KeyCode::F4 if pressed => {
                        self.settings.screens = self.settings.screens.next();
                        self.apply_display();
                        write_settings(&self.settings);
                    }
                    KeyCode::F11 if pressed => {
                        toggle_fullscreen(&mut self.settings);
                        self.apply_display();
                        write_settings(&self.settings);
                    }
                    MENU_KEY if pressed => self.pane.toggle(),
                    FAST_KEY if pressed => self.toggle_fast(),
                    PEEK_KEY => self.peek_key = pressed,
                    TOUCH_KEY => self.touch_key = pressed,
                    _ => {
                        if let Some(button) = self.settings.bindings.keyboard(code) {
                            self.start_tapped |= pressed && !repeat && button == Buttons::START;
                            self.keys = if pressed {
                                self.keys | button
                            } else {
                                self.keys & !button
                            };
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                hadron_raster::frame!();
                let started = Instant::now();
                // Les touches, puis le métronome de la fenêtre (le menu des réglages, la flèche
                // du stylet), puis les touches et réglages publiés pour le jeu.
                let held = self.held();
                let step = Duration::from_secs_f64(f64::from(FRAMES_PER_STEP as u32) / FPS);
                let mut ticks = 0;
                while started.saturating_duration_since(self.tick) >= step {
                    self.tick += step;
                    ticks += 1;
                    if ticks > 8 {
                        // Un retard (fenêtre déplacée…) : on ne rattrape pas.
                        self.tick = started;
                        break;
                    }
                    self.tick_tour(event_loop, held);
                }
                self.swallow = self.swallow & held;
                let input = self.input(held);
                match &self.game {
                    Some(game) => game.publish(input),
                    None => {
                        // La première image : le jeu démarre, avec ces touches.
                        if let Some((flow, save_path)) = self.waiting.take() {
                            self.game = Some(Game::start(flow, save_path, input));
                        }
                    }
                }
                // Le fil du jeu arrêté sur une erreur : la fenêtre se ferme en le disant.
                if self.game.as_ref().is_some_and(Game::stopped) {
                    self.error = Some(anyhow::anyhow!("le fil du jeu s'est arrêté"));
                    event_loop.exit();
                    return;
                }
                // Ce que le jeu a fait depuis la dernière image.
                let messages: Vec<FromGame> = (self.game.iter())
                    .flat_map(|game| game.from.try_iter())
                    .collect();
                for message in messages {
                    match message {
                        FromGame::Sound(points) => self.speak(&points),
                        // Les images du menu des réglages dans la nouvelle langue.
                        FromGame::Language(rom) => self.pane.reload_art(&rom),
                        FromGame::Tour(tour) => {
                            self.speak(&tour.points);
                            if let Some(pattern) = tour.rumble {
                                self.play_rumble(pattern);
                            }
                            if tour.ended {
                                event_loop.exit();
                            }
                            if tour.autosaved {
                                self.save_cube.1 = Some(Instant::now());
                            }
                            // La feuille du HUD « un seul écran » : chaque colis écrit la sienne,
                            // dans l'ordre (seul ce qui a changé voyage, 13.5).
                            if let (Some(frame), Some(gpu)) = (&tour.hud, &mut self.gpu) {
                                gpu.upload_hud(frame);
                            }
                            // La carte du monde dessine son curseur : celui du système se cache.
                            let was = self.tour.as_ref().is_some_and(|t| t.world_open);
                            if tour.world_open != was
                                && let Some(gpu) = &self.gpu
                            {
                                gpu.window.set_cursor_visible(!tour.world_open);
                            }
                            let shown = self.tour.take().map(|t| t.last_shots().clone());
                            self.tween.toured(self.frames_at(tour.at), shown);
                            self.tour = Some(tour);
                        }
                    }
                }
                let cloth_at = self.cloth_at(started);
                let Some(tour) = &self.tour else {
                    // Pas encore de tour : l'écran noir.
                    let black = [0, 0, 0, 255].repeat(256 * 192);
                    let view = self.view();
                    if let Some(gpu) = &mut self.gpu {
                        gpu.render(
                            &black,
                            &black,
                            view,
                            &[None, None],
                            &self.settings,
                            None,
                            false,
                        );
                        gpu.window.request_redraw();
                    }
                    return;
                };
                // La première image DS du tour (Items y montre l'objet en avance) ou la suivante.
                let frame = Duration::from_secs_f64(1.0 / FPS);
                let first = started.saturating_duration_since(tour.at) < frame;
                let shots = if self.pane.menu.active() {
                    // Figés à l'ouverture : le jeu ne change plus.
                    &*self.frozen.get_or_insert_with(|| tour.shots(first).clone())
                } else {
                    self.frozen = None;
                    tour.shots(first)
                };
                // Les images intermédiaires (13.5) : ni pendant le menu, ni en accéléré.
                let settings = &self.settings;
                let rate = if self.pane.menu.active() || self.fast {
                    None
                } else {
                    settings.rate()
                };
                let now = started.saturating_duration_since(self.epoch).as_secs_f64() * FPS;
                let shown =
                    self.tween
                        .frame(shots, now, f64::from(tour.frames), rate, settings.hd());
                // Le compteur d'images : le travail de la fenêtre pour cette image. Le dessin
                // par la carte graphique n'y est pas : il attend la synchronisation de l'écran,
                // et ne dirait que la fréquence de l'écran.
                let counting = settings.fps_counter;
                if counting != Counter::Off {
                    let page = self.tween.page();
                    self.counter.frame(page, started.elapsed(), Instant::now());
                } else {
                    self.counter = FpsCounter::default();
                }
                let ((mut top, mut bottom), recipes) = shown;
                // La carte (2D) : son écran du haut glissé depuis le tour d'avant, le plus proche
                // de ce moment parmi ceux que le jeu a préparés (aux k / n du tour) ; au plus près
                // des bouts, l'écran d'avant ou le nouveau.
                if let Some(t) = self.tween.moment() {
                    let n = tour.slides.len() + 1;
                    let k = (t * n as f64).round() as usize;
                    if let Some((_, slid)) = k.checked_sub(1).and_then(|i| tour.slides.get(i)) {
                        top = slid.clone();
                    }
                }
                // Le compteur : sa petite image, posée au coin de l'écran du haut.
                if let Some(gpu) = &mut self.gpu {
                    // Le chiffon de l'établi, sous le stylet de cet instant.
                    let cloth = tour.hud.as_ref().and_then(|f| f.cloth.as_ref());
                    gpu.screen
                        .set_sprite(&gpu.device, &gpu.queue, cloth.zip(cloth_at));
                    let text = self.counter.text(counting);
                    gpu.screen.set_counter(&gpu.device, &gpu.queue, &text);
                    // Le cube d'une sauvegarde automatique, au temps réel (60 images par seconde).
                    let (cube, since) = &mut self.save_cube;
                    let image = (cube.as_ref()).zip(*since).and_then(|(cube, at)| {
                        cube.image((at.elapsed().as_secs_f64() * FPS) as u32)
                    });
                    if image.is_none() {
                        *since = None;
                    }
                    let image = image.as_ref().map(|(key, rgba)| (*key, rgba.as_slice()));
                    gpu.screen.set_save_cube(&gpu.device, &gpu.queue, image);
                }
                // Le menu des réglages : sa toile, par-dessus toute la fenêtre.
                let menu = self.pane.canvas(&self.settings);
                // La flèche du stylet à la manette : sur l'écran du bas, là où il est montré (au
                // Garage au large, c'est l'image du haut).
                if self.wide_hud().is_some() {
                    self.stylus.draw(&mut top);
                } else {
                    self.stylus.draw(&mut bottom);
                }
                let view = self.view();
                if let Some(gpu) = &mut self.gpu {
                    let menu = menu
                        .as_ref()
                        .map(|(canvas, zoom)| (canvas.as_slice(), *zoom));
                    let hud = tour.hud.is_some();
                    gpu.render(&top, &bottom, view, &recipes, &self.settings, menu, hud);
                    gpu.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hadron_formats::BlockKind;

    /// Le dessin européen de Halburn (`europe_halburn`) : en anglais comme en français, posé, puis
    /// retiré ; celui de la passante a son propre réglage ; les textes suivent la langue seule ;
    /// sans la ROM Europe, rien ne change.
    #[test]
    fn halburn_wears_his_european_drawing_when_asked() {
        use hadron_client::enhancements::{Enhancements, Language};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let europe = root.join("rom/cra-europe.nds");
        let read = |path| Some(Rom::from_bytes(std::fs::read(path).ok()?).expect("ROM"));
        let (Some(usa), Some(theirs)) = (read(root.join("rom/cra-usa.nds")), read(europe.clone()))
        else {
            eprintln!("ROM USA ou Europe absente : test ignoré.");
            return;
        };
        let file = |rom: &Rom, path: &str| rom.file(path).expect("fichier").data.to_vec();
        let (lam, woman) = ("chibi/lam.lz", "chibi/woman.lz");
        let names = "msg/parts_name.cbmg";
        for language in [Language::English, Language::French] {
            let mut settings = Enhancements {
                language,
                europe: Some(europe.clone()),
                europe_halburn: true,
                ..Enhancements::default()
            };
            let on = rom_in_language(&usa, &settings).expect("ROM");
            assert_eq!(file(&on, lam), file(&theirs, lam));
            assert_eq!(file(&on, woman), file(&usa, woman), "la passante à part");
            (settings.europe_halburn, settings.europe_woman) = (false, true);
            let off = rom_in_language(&on, &settings).expect("ROM");
            assert_eq!(file(&off, lam), file(&usa, lam), "le témoin");
            assert_eq!(file(&off, woman), file(&theirs, woman));
            assert_eq!(file(&on, names), file(&off, names), "les textes");
        }
        let alone = Enhancements {
            europe_halburn: true,
            ..Enhancements::default()
        };
        let same = rom_in_language(&usa, &alone).expect("sans ROM Europe");
        assert_eq!(file(&same, lam), file(&usa, lam));
    }

    /// La langue changée en jouant (13.4) : sur la carte, au premier moment libre, le jeu refait
    /// en français reprend la même partie au même endroit, avec la même puce et les fichiers
    /// français ; puis retour à l'anglais : les fichiers des USA. Sans ROM, test ignoré.
    #[test]
    fn the_language_changes_on_the_free_map_and_keeps_the_game() {
        use hadron_client::adventure_flow::Resume;
        use hadron_client::enhancements::{Enhancements, Language};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let europe = root.join("rom/cra-europe.nds");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save), true) = (
            read("rom/cra-usa.nds"),
            read("rom/cra-usa.sav"),
            europe.is_file(),
        ) else {
            eprintln!("ROM USA, ROM Europe ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let settings = Enhancements {
            europe: Some(europe.clone()),
            ..Enhancements::default()
        };
        let mut flow = load_adventure(&rom, &save, false, settings.clone()).expect("jeu");
        let where_ = |flow: &Adventure| {
            let field = &flow.map.field;
            let player = &field.actors[field.player];
            (field.map, player.x, player.y)
        };
        // Quelques pas vers la droite, puis le premier moment libre (à l'arrêt).
        let start = where_(&flow);
        for _ in 0..30 {
            let f = flow.frames_per_tour();
            flow.tour(hadron_sim::Buttons::RIGHT.bits(), f);
        }
        // Le premier moment libre de la carte (dès le chargement : la partie reprise d'une
        // sauvegarde est déjà là où *Save* la rangerait).
        let mut tours = 0;
        let resume = loop {
            if let Some(resume) = flow.resume_point() {
                break resume;
            }
            assert!(tours < 300, "jamais libre sur la carte");
            let f = flow.frames_per_tour();
            flow.tour(0, f);
            tours += 1;
        };
        let Resume::Map(photo) = &resume else {
            panic!("pas sur la carte");
        };
        let before = where_(&flow);
        assert_ne!(before, start, "le joueur n'a pas bougé : juge sans objet");
        let chip = flow.chip_save().game.map(|g| g.to_bytes());

        let french = Enhancements {
            language: Language::French,
            ..settings.clone()
        };
        let new = relanguage(&flow, &resume, french).expect("français");
        assert_eq!(new.step, hadron_client::adventure_flow::Step::Map);
        assert_eq!(where_(&new), before, "pas au même endroit");
        let game = &new.game.as_ref().expect("partie").0;
        assert_eq!(
            *game,
            photo.game.as_ref().unwrap().to_bytes(),
            "pas la même partie"
        );
        assert_eq!(
            new.chip_save().game.map(|g| g.to_bytes()),
            chip,
            "puce changée"
        );
        let europe = Rom::from_bytes(std::fs::read(&europe).unwrap()).unwrap();
        let names = "msg/parts_name.cbmg";
        let ours = |flow: &Adventure| flow.rom().unwrap().file(names).unwrap().data.to_vec();
        assert_eq!(
            ours(&new),
            europe.file(&format!("{names}_fr")).unwrap().data
        );

        // Le jeu continue, et retrouve l'anglais au moment libre suivant.
        let mut new = new;
        let resume = loop {
            let f = new.frames_per_tour();
            new.tour(0, f);
            if let Some(resume) = new.resume_point() {
                break resume;
            }
        };
        let english = relanguage(&new, &resume, settings).expect("anglais");
        assert_eq!(ours(&english), rom.file(names).unwrap().data);
        assert_eq!(where_(&english), before);
    }

    /// La langue changée à l'écran-titre (13.4) : le jeu refait revient sur le menu du titre, avec
    /// les images françaises. Sans ROM, test ignoré.
    #[test]
    fn the_language_changes_on_the_title_screen() {
        use hadron_client::adventure_flow::{Resume, Step};
        use hadron_client::enhancements::{Enhancements, Language};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let europe = root.join("rom/cra-europe.nds");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save), true) = (
            read("rom/cra-usa.nds"),
            read("rom/cra-usa.sav"),
            europe.is_file(),
        ) else {
            eprintln!("ROM USA, ROM Europe ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let settings = Enhancements {
            europe: Some(europe.clone()),
            skip_intro: true,
            ..Enhancements::default()
        };
        let mut flow = load_adventure(&rom, &save, true, settings.clone()).expect("jeu");
        // Les logos sautés : l'écran-titre ; avant lui, pas de moment pour changer.
        assert!(
            flow.resume_point().is_none(),
            "un moment libre avant le titre ?"
        );
        let resume = (0..100)
            .find_map(|_| {
                let f = flow.frames_per_tour();
                flow.tour(0, f);
                flow.resume_point()
            })
            .expect("jamais sur l'écran-titre");
        assert!(matches!(resume, Resume::Title));
        let french = Enhancements {
            language: Language::French,
            ..settings
        };
        let mut new = relanguage(&flow, &resume, french).expect("français");
        let f = new.frames_per_tour();
        new.tour(0, f);
        assert_eq!(new.step, Step::Title);
        let title = "title/title/obj_s.lz";
        let europe = Rom::from_bytes(std::fs::read(&europe).unwrap()).unwrap();
        assert_eq!(
            new.rom().unwrap().file(title).unwrap().data,
            europe.file(&format!("{title}_fr")).unwrap().data
        );
    }

    /// La langue changée par le vrai fil du jeu (13.4) : il refait le jeu au premier moment libre
    /// de la carte et continue de jouer ; ses écrans ne sont plus ceux de l'anglais. Le fil du jeu a
    /// sa propre pile : un rechargement qui la dépasse fait tomber le client (`STATUS_STACK_OVERFLOW`,
    /// vu par le développeur le 2026-12-13), ce que les juges hors du fil ne voyaient pas.
    #[test]
    fn the_game_thread_changes_the_language() {
        use crate::game_thread::{FromGame, Game, Input};
        use hadron_client::enhancements::{Enhancements, Language};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let europe = root.join("rom/cra-europe.nds");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save), true) = (
            read("rom/cra-usa.nds"),
            read("rom/cra-usa.sav"),
            europe.is_file(),
        ) else {
            eprintln!("ROM USA, ROM Europe ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        // Le dernier écran du bas après 40 colis, le jeu lancé en anglais et la langue demandée.
        let play = |language: Language| {
            let english = Enhancements {
                europe: Some(europe.clone()),
                fast_forward: 8,
                skip_intro: true,
                ..Enhancements::default()
            };
            // Avec l'écran-titre, comme `--game` : le changement s'y fait, démos comprises.
            let flow = load_adventure(&rom, &save, true, english.clone()).expect("jeu");
            let input = Input {
                held: 0,
                touching: false,
                touch_at: (128, 96),
                pick: (0, None),
                wheel: 0,
                pointer: None,
                clicks: 0,
                settings: english.clone(),
                paused: false,
                fast: true,
            };
            let path = std::env::temp_dir().join("hadron_langue.sav");
            let game = Game::start(flow, path, input.clone());
            let mut last = None;
            let mut received = 0;
            while received < 40 {
                // Après 5 colis, la langue choisie dans le menu.
                if received == 5 {
                    let settings = Enhancements {
                        language,
                        ..english.clone()
                    };
                    game.publish(Input {
                        settings,
                        ..input.clone()
                    });
                }
                match game.from.recv_timeout(Duration::from_secs(60)) {
                    Ok(FromGame::Tour(tour)) => {
                        received += 1;
                        last = Some(tour.last_shots().0.clone());
                    }
                    Ok(_) => {}
                    Err(error) => panic!("{language:?} : le fil du jeu est tombé ({error})"),
                }
            }
            assert!(!game.stopped(), "{language:?} : le fil du jeu s'est arrêté");
            last.expect("un colis")
        };
        let english = play(Language::English);
        let french = play(Language::French);
        assert_ne!(english, french, "les écrans n'ont pas changé de langue");
    }

    /// Chaque langue de la ROM Europe (13.4, EXP-076) : tout ce que le jeu charge au lancement,
    /// avec la sauvegarde de référence, se charge aussi avec les fichiers traduits. Sans l'une
    /// des deux ROM, le test l'annonce et se termine.
    #[test]
    fn every_language_loads_the_whole_game() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(europe), Some(save)) = (
            read("rom/cra-usa.nds"),
            read("rom/cra-europe.nds"),
            read("rom/cra-usa.sav"),
        ) else {
            eprintln!("ROM USA, ROM Europe ou sauvegarde absente : test ignoré.");
            return;
        };
        let europe = Rom::from_bytes(europe).expect("ROM Europe");
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        for suffix in ["fr", "de", "es", "it"] {
            let mut rom = Rom::from_bytes(usa.clone()).expect("ROM USA");
            hadron_assets::use_europe_language(&mut rom, &europe, suffix).expect(suffix);
            let rom = std::sync::Arc::new(rom);
            let at = Instant::now();
            if let Err(error) = load_adventure(&rom, &save, true, Default::default()) {
                panic!("{suffix} : {error:#}");
            }
            eprintln!("{suffix} : chargé en {:.1} s", at.elapsed().as_secs_f64());
        }
    }

    #[test]
    fn the_counter_counts_pages_and_the_work_per_window_image() {
        let (mut c, t0) = (FpsCounter::default(), Instant::now());
        let ms = Duration::from_millis;
        c.frame(7, ms(2), t0);
        // La même page redessinée : pas une page de plus, mais son travail compte.
        c.frame(7, ms(2), t0 + ms(400));
        assert_eq!(
            c.text(Counter::Both),
            "",
            "rien de mesuré avant une seconde"
        );
        c.frame(8, ms(4), t0 + ms(1000));
        assert_eq!(c.text(Counter::Both), "2 fps 2.7 ms");
        assert_eq!(c.text(Counter::Fps), "2 fps");
        assert_eq!(c.text(Counter::Ms), "2.7 ms");
        assert_eq!(c.text(Counter::Off), "");
        let (image, w, h) = hadron_client::screen::small_image("120 fps 12.3 ms").expect("image");
        assert_eq!((w, h), (60, 6));
        assert!(image.chunks(4).any(|p| p == [255; 4]), "le texte est écrit");
        assert_eq!(image[3], 0, "transparente autour du texte");
        assert!(hadron_client::screen::small_image("").is_none());
    }

    /// Un bloc système scellé, avec trois réglages.
    fn block() -> hadron_formats::SystemBlock {
        let mut chip = vec![0xFF; hadron_formats::SAVE_SIZE];
        let mut b = hadron_formats::SystemBlock::from_bytes(&[0; 0x34]).expect("bloc");
        (b.key_config, b.garage_hand, b.camera_option) = (3, 5, 7);
        let sealed = hadron_formats::write_block(
            &mut chip,
            hadron_formats::BlockKind::System,
            &b.to_bytes(),
        )
        .expect("écriture");
        hadron_formats::SystemBlock::from_bytes(&sealed).expect("bloc")
    }

    #[test]
    fn the_settings_are_written_without_touching_the_rest() {
        let dir = std::env::temp_dir().join(format!("hadron-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dossier");
        // Sans fichier : une puce vierge, le bloc système seul.
        let path = dir.join("absente.sav");
        let _ = std::fs::remove_file(&path);
        write_blocks(&path, &[(BlockKind::System, &block().to_bytes())]).expect("écrite");
        let save = hadron_formats::read_save(&std::fs::read(&path).expect("lue")).expect("puce");
        assert_eq!(save.system, Some(block()));
        assert!(save.game.is_none() && !save.broken, "le système seul");
        // Un fichier existant : seules les deux copies changent.
        let mut chip = std::fs::read(&path).expect("lue");
        chip[0x200] = 0x42;
        std::fs::write(&path, &chip).expect("écrite");
        write_blocks(&path, &[(BlockKind::System, &block().to_bytes())]).expect("réécrite");
        assert_eq!(
            std::fs::read(&path).expect("lue")[0x200],
            0x42,
            "le reste gardé"
        );
        // Pas une puce : rien d'écrit.
        let short = dir.join("courte.sav");
        std::fs::write(&short, [1, 2, 3]).expect("écrite");
        assert!(write_blocks(&short, &[(BlockKind::System, &block().to_bytes())]).is_err());
        assert_eq!(std::fs::read(&short).expect("lue"), [1, 2, 3]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// La carte au large (13.5) : l'écran du haut fait 342 pixels ; l'écran du jeu y est intact,
    /// au pixel près, à une seule place (témoin : décalé d'un pixel, il ne colle plus) ; sans le
    /// large, rien ne change ; au large, les chibis gardés sont ceux du jeu et d'autres en plus.
    /// Sans ROM ni sauvegarde, test ignoré.
    #[test]
    fn the_wide_map_keeps_the_game_screen_in_the_middle() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save)) = (read("rom/cra-usa.nds"), read("rom/cra-usa.sav")) else {
            eprintln!("ROM ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let wide = hadron_client::enhancements::Enhancements {
            widescreen: true,
            resolution: 2,
            ..Default::default()
        };
        let mut flow = load_adventure(&rom, &save, false, wide.clone()).expect("jeu");
        flow.enhancements = wide;
        let mut narrow = load_adventure(&rom, &save, false, Default::default()).expect("jeu");
        // La ville : à l'arrêt (trois chibis hors de l'écran du jeu, dans les bords), puis marcher
        // vers la gauche jusqu'au bord de la carte, puis vers le haut ; l'image regardée à chaque
        // tour.
        let mut places = std::collections::BTreeSet::new();
        let (mut more, mut spent, mut alone) =
            (0, std::time::Duration::ZERO, std::time::Duration::ZERO);
        for k in 0..240 {
            let keys = match k {
                0..90 => 0,
                90..170 => hadron_sim::Buttons::LEFT.bits(),
                _ => hadron_sim::Buttons::UP.bits(),
            };
            for f in [&mut flow, &mut narrow] {
                let frames = f.frames_per_tour();
                f.tour(keys, frames);
            }
            let clock = std::time::Instant::now();
            let shown = flow.map.top_shown();
            spent += clock.elapsed();
            let clock = std::time::Instant::now();
            let center = flow.map.top();
            alone += clock.elapsed();
            assert_eq!(shown.len(), 342 * 192 * 4, "tour {k} : 342 pixels de large");
            // Où l'écran du jeu (ses colonnes 0 à 254 ; la 255 est noire) tombe dans l'image.
            let fits = |off: usize| {
                (0..192).all(|y| {
                    shown[(y * 342 + off) * 4..(y * 342 + off + 255) * 4]
                        == center[y * 256 * 4..(y * 256 + 255) * 4]
                })
            };
            let found: Vec<usize> = (0..=86).filter(|&off| fits(off)).collect();
            assert_eq!(
                found.len(),
                1,
                "tour {k} : l'écran du jeu à une seule place ({found:?})"
            );
            places.insert(found[0]);
            // Sans le large : l'image du jeu elle-même, et le même écran du jeu.
            assert_eq!(
                narrow.map.top_shown(),
                narrow.map.top(),
                "tour {k} : sans le large"
            );
            assert_eq!(
                narrow.map.top(),
                center,
                "tour {k} : le large ne touche pas le jeu"
            );
            let (game, wider) = (
                flow.map.field.compute_shown(),
                flow.map
                    .field
                    .compute_shown_with(hadron_client::map_scene::WIDE_MARGIN),
            );
            // Le jeu garde chaque personnage dans sa liste, ceux hors de l'écran posés sous lui
            // (y = 256) : au large, certains reçoivent une vraie place.
            assert_eq!(game.len(), wider.len(), "tour {k} : les mêmes personnages");
            let placed = (wider.iter())
                .filter(|w| {
                    game.iter()
                        .any(|s| s.sprite == w.sprite && (s.x, s.y) != (w.x, w.y))
                })
                .count();
            // L'image du tour où le plus de chibis sont dans les bords, pour la regarder.
            if placed > more
                && let Ok(dir) = std::env::var("HADRON_WIDE_PNG")
            {
                let path = std::path::Path::new(&dir).join("carte_large.png");
                image::save_buffer(path, &shown, 342, 192, image::ColorType::Rgba8).expect("png");
            }
            more = more.max(placed);
        }
        eprintln!(
            "places de l'écran du jeu : {places:?} ; chibis en plus au large : {more} ; \
             image au large : {:.2} ms (l'écran du jeu seul : {:.2} ms)",
            spent.as_secs_f64() * 1000.0 / 240.0,
            alone.as_secs_f64() * 1000.0 / 240.0
        );
        assert!(more > 0, "au moins un chibi montré seulement au large");
        // Un volet fini (le rectangle au repos, tout l'écran, mais écrit : après une porte) : les
        // bords se voient ; un volet qui coupe l'écran en largeur : les bords sont noirs.
        let right_band_black = |flow: &Adventure| {
            let shown = flow.map.top_shown();
            (0..191).all(|y| shown[4 * (y * 342 + 341)..][..3] == [0, 0, 0])
        };
        let rect = &mut flow.map.field.scene.win_rect;
        rect.written = true;
        assert!(
            !right_band_black(&flow),
            "volet au repos : le bord de droite se voit"
        );
        flow.map.field.scene.win_rect.rect = [16 << 12, 0, 240 << 12, 192 << 12];
        assert!(
            right_band_black(&flow),
            "volet qui coupe la largeur : le bord est noir"
        );
    }

    /// EXP-078 : les bornes de la caméra de chaque image de carte dont le nom est dans le fichier
    /// `HADRON_MAP_NAMES` (une par ligne), écrites « B nom x0 y0 x1 y1 » (pour
    /// `tools/carte-large/margins.py`). À lancer à la main.
    #[test]
    #[ignore]
    fn exp078_map_bounds() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (Ok(bytes), Ok(list)) = (
            std::fs::read(root.join("rom/cra-usa.nds")),
            std::env::var("HADRON_MAP_NAMES"),
        ) else {
            eprintln!("ROM ou HADRON_MAP_NAMES absent : rien à faire.");
            return;
        };
        let rom = Rom::from_bytes(bytes).expect("ROM USA");
        let names = std::fs::read_to_string(list).expect("liste des cartes");
        for name in names.lines().filter(|l| !l.is_empty()) {
            if let Ok(g) = hadron_assets::load_map_grid(&rom, name) {
                let b = g.camera_bounds();
                eprintln!("B {name} {} {} {} {}", b[0], b[1], b[2], b[3]);
            }
        }
    }

    /// La carte du monde (Phase 13) : Select l'ouvre sur la carte libre au large (la région du
    /// héros), le jeu attend ; R passe aux vues connues ; la souris sur une icône déplie son nom ;
    /// B revient au monde puis ferme ; Select ferme. Sans ROM ni sauvegarde, test ignoré.
    /// `HADRON_WIDE_PNG=<dossier>` : les feuilles photographiées (`monde_*.png`).
    #[test]
    fn select_opens_the_world_map_on_the_free_map() {
        use hadron_client::map_hud::MapHudPainter;
        use hadron_client::world_map::SELECT;
        use hadron_sim::adventure::keys::{A, B, R};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save)) = (read("rom/cra-usa.nds"), read("rom/cra-usa.sav")) else {
            eprintln!("ROM ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let art = hadron_client::hud_wide::HudArt::load(&rom).expect("police du HUD");
        let settings = hadron_client::enhancements::Enhancements {
            widescreen: true,
            resolution: 3,
            ..Default::default()
        };
        let mut flow = load_adventure(&rom, &save, false, settings.clone()).expect("jeu");
        flow.enhancements = settings.clone();
        let play = |flow: &mut Adventure, keys: u16, n: usize| {
            for _ in 0..n {
                let frames = flow.frames_per_tour();
                flow.tour(keys, frames);
            }
        };
        play(&mut flow, 0, 90);
        assert!(flow.map_is_free(), "la carte libre");
        // La carte du monde se calcule sur un fil à part : Select l'ouvre dès qu'elle est prête.
        let started = std::time::Instant::now();
        while !flow.world.open {
            assert!(
                started.elapsed().as_secs() < 120,
                "la carte du monde ne s'ouvre pas"
            );
            play(&mut flow, SELECT, 1);
            play(&mut flow, 0, 1);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut shots: Vec<(String, hadron_client::hud_wide::HudFrame)> = Vec::new();
        // Un peintre neuf par photo : la feuille entière (un peintre gardé n'envoie que ce qui
        // change).
        let shoot = |flow: &Adventure, name: &str, shots: &mut Vec<_>| {
            let values = flow.map_hud().expect("la feuille de la carte");
            let world = values.world.as_ref().expect("le plan ouvert");
            eprintln!("{name} : {} ; {} icônes", world.title, world.marks.len());
            let mut painter = MapHudPainter::default();
            let frame = painter
                .frame(&settings, &values, &art, 300)
                .expect("une feuille");
            shots.push((name.to_owned(), frame));
        };
        let map_before = flow.map.field.actors[flow.map.field.player].x;
        play(&mut flow, 0, 8);
        shoot(&flow, "ouverture", &mut shots);
        assert_eq!(
            flow.map.field.actors[flow.map.field.player].x, map_before,
            "le jeu attend"
        );
        // La souris sur la première icône nommée : son nom se déplie.
        let marks = flow.world.values().expect("ouvert").marks;
        let robo = (marks.iter())
            .find(|m| m.size == 1)
            .expect("une icône sur badge");
        flow.world_pointer = Some((robo.x + 1.0, robo.y + 1.0));
        play(&mut flow, 0, 10);
        let hover = flow.world.values().expect("ouvert").hover;
        assert!(
            matches!(hover, Some((_, open)) if open >= 1.0),
            "le nom déplié"
        );
        shoot(&flow, "survol", &mut shots);
        flow.world_pointer = None;
        // Y cache tous les symboles, puis les remontre.
        let y = hadron_sim::adventure::keys::Y;
        play(&mut flow, y, 1);
        play(&mut flow, 0, 2);
        let bare = flow.world.values().expect("ouvert");
        assert!(bare.marks.is_empty() && bare.labels.is_empty() && bare.here.is_none());
        shoot(&flow, "sans_symboles", &mut shots);
        play(&mut flow, y, 1);
        play(&mut flow, 0, 2);
        assert!(
            !flow.world.values().expect("ouvert").marks.is_empty(),
            "Y les remontre"
        );
        // R : les autres vues connues ; puis B revient au monde, B ferme.
        for n in 0..3 {
            // Au début de l'histoire, seuls le monde et Milcœur sont connus : R va de l'un à l'autre.
            play(&mut flow, R, 1);
            play(&mut flow, 0, 6);
            shoot(&flow, &format!("vue_{n}"), &mut shots);
        }
        // Au monde : A sur Milcœur l'ouvre ; B revient au monde ; B ferme.
        assert_eq!(flow.world.values().expect("ouvert").title, "THE WORLD");
        let city = (flow.world.values().expect("ouvert").marks)
            .into_iter()
            .find(|m| m.name == "Midheart")
            .expect("Milcœur");
        flow.world_pointer = Some((city.x, city.y));
        play(&mut flow, 0, 2);
        play(&mut flow, A, 1);
        play(&mut flow, 0, 4);
        flow.world_pointer = None;
        assert_eq!(flow.world.values().expect("ouvert").title, "MIDHEART");
        play(&mut flow, B, 1);
        play(&mut flow, 0, 2);
        assert_eq!(flow.world.values().expect("ouvert").title, "THE WORLD");
        play(&mut flow, B, 1);
        play(&mut flow, 0, 2);
        assert!(!flow.world.open, "B, au monde, ferme le plan");
        play(&mut flow, SELECT, 1);
        play(&mut flow, 0, 2);
        assert!(flow.world.open, "Select le rouvre");
        play(&mut flow, SELECT, 1);
        play(&mut flow, 0, 2);
        assert!(!flow.world.open, "Select le ferme");
        if let Ok(dir) = std::env::var("HADRON_WIDE_PNG") {
            for (name, frame) in shots {
                let (w, h) = (frame.width as usize, frame.height as usize);
                let mut out = vec![0u8; w * h * 4];
                let [rx, ry, rw, _] = frame.region.map(|v| v as usize);
                for (k, px) in frame.rgba.chunks(4).enumerate() {
                    let (x, y) = (rx + k % rw, ry + k / rw);
                    out[4 * (y * w + x)..][..4].copy_from_slice(px);
                }
                let path = std::path::Path::new(&dir).join(format!("monde_{name}.png"));
                image::save_buffer(path, &out, w as u32, h as u32, image::ColorType::Rgba8)
                    .expect("png");
            }
        }
    }

    /// Les photos de la carte du monde en fin d'histoire (tout connu : le Mont Kazama, l'île),
    /// depuis une copie de sauvegarde avancée (`out/essai-after21.sav`, jamais versionnée) :
    /// `HADRON_WIDE_PNG=<dossier> cargo test … world_map_late_photos -- --ignored`.
    #[test]
    #[ignore]
    fn world_map_late_photos() {
        use hadron_client::map_hud::MapHudPainter;
        use hadron_client::world_map::SELECT;
        use hadron_sim::adventure::keys::R;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save), Ok(dir)) = (
            read("rom/cra-usa.nds"),
            read("out/essai-after21.sav"),
            std::env::var("HADRON_WIDE_PNG"),
        ) else {
            eprintln!("ROM, sauvegarde avancée ou HADRON_WIDE_PNG absent : rien à faire.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let europe_path = root.join("rom/cra-europe.nds");
        let europe = std::fs::read(&europe_path)
            .ok()
            .map(|b| Rom::from_bytes(b).expect("ROM Europe"));
        let mut settings = hadron_client::enhancements::Enhancements {
            widescreen: true,
            resolution: 3,
            ..Default::default()
        };
        let mut flow = load_adventure(&rom, &save, false, settings.clone()).expect("jeu");
        flow.enhancements = settings.clone();
        let play = |flow: &mut Adventure, keys: u16, n: usize| {
            for _ in 0..n {
                let frames = flow.frames_per_tour();
                flow.tour(keys, frames);
            }
        };
        play(&mut flow, 0, 90);
        let started = std::time::Instant::now();
        while !flow.world.open {
            assert!(
                started.elapsed().as_secs() < 120,
                "la carte du monde ne s'ouvre pas"
            );
            play(&mut flow, SELECT, 1);
            play(&mut flow, 0, 1);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Chaque langue : la police et les noms de sa ROM (la ROM Europe pour les quatre autres).
        for lang in hadron_client::enhancements::Language::ALL {
            let mut lang_rom = (*rom).clone();
            if let Some(code) = lang.suffix() {
                let Some(europe) = &europe else { continue };
                hadron_assets::use_europe_language(&mut lang_rom, europe, code).expect("langue");
                settings.europe = Some(europe_path.clone());
            }
            settings.language = lang;
            flow.enhancements = settings.clone();
            let art = hadron_client::hud_wide::HudArt::load(&lang_rom).expect("police du HUD");
            for n in 0..4 {
                play(&mut flow, 0, 6);
                let values = flow.map_hud().expect("la feuille");
                let world = values.world.as_ref().expect("ouvert");
                eprintln!("vue {n} : {}", world.title);
                // La souris sur la première icône sur badge : son nom déplié.
                let mark = world.marks.iter().find(|m| m.size == 1).cloned();
                if let Some(m) = mark {
                    flow.world_pointer = Some((m.x, m.y));
                    play(&mut flow, 0, 10);
                }
                let values = flow.map_hud().expect("la feuille");
                let frame = (MapHudPainter::default().frame(&settings, &values, &art, 300))
                    .expect("une feuille");
                let (w, h) = (frame.width as usize, frame.height as usize);
                let mut out = vec![0u8; w * h * 4];
                let [rx, ry, rw, _] = frame.region.map(|v| v as usize);
                for (k, px) in frame.rgba.chunks(4).enumerate() {
                    let (x, y) = (rx + k % rw, ry + k / rw);
                    out[4 * (y * w + x)..][..4].copy_from_slice(px);
                }
                let path = std::path::Path::new(&dir).join(format!(
                    "monde_tard_{}_{n}.png",
                    lang.suffix().unwrap_or("en")
                ));
                image::save_buffer(path, &out, w as u32, h as u32, image::ColorType::Rgba8)
                    .expect("png");
                flow.world_pointer = None;
                play(&mut flow, R, 1);
            }
        }
    }

    /// Le HUD de la carte au large (13.5) : Y, sur la carte libre, ouvre puis referme le liseré ;
    /// la fiche donne ses valeurs (le nom du rang découpé de l'insigne, le Robo, l'argent) ; la
    /// feuille demande l'écran du haut seul, dans les deux dispositions. Sans ROM ni sauvegarde,
    /// test ignoré. `HADRON_WIDE_PNG=<dossier>` : les images composées (carte et HUD).
    #[test]
    fn the_map_hud_shows_the_card_on_the_top_screen() {
        use hadron_client::map_hud::{MapHud, MapHudPainter};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |name: &str| std::fs::read(root.join(name)).ok();
        let (Some(usa), Some(save)) = (read("rom/cra-usa.nds"), read("rom/cra-usa.sav")) else {
            eprintln!("ROM ou sauvegarde absente : test ignoré.");
            return;
        };
        let rom = std::sync::Arc::new(Rom::from_bytes(usa).expect("ROM USA"));
        let save = hadron_formats::read_save(&save).expect("sauvegarde");
        let art = hadron_client::hud_wide::HudArt::load(&rom).expect("police du HUD");
        let mut settings = hadron_client::enhancements::Enhancements {
            widescreen: true,
            resolution: 3,
            map_hud: MapHud::Top,
            ..Default::default()
        };
        let mut flow = load_adventure(&rom, &save, false, settings.clone()).expect("jeu");
        flow.enhancements = settings.clone();
        let y = hadron_sim::Buttons::Y.bits();
        let play = |flow: &mut Adventure, keys: u16, n: usize| {
            for _ in 0..n {
                let frames = flow.frames_per_tour();
                flow.tour(keys, frames);
            }
        };
        play(&mut flow, 0, 90);
        let closed = flow.map_hud().expect("le HUD de la carte");
        assert_eq!(closed.open, 0.0, "fermé au départ");
        assert!(
            closed.robo.is_none(),
            "le Robo n'est lu que fenêtre ouverte"
        );
        play(&mut flow, y, 1);
        play(&mut flow, 0, 10);
        let open = flow.map_hud().expect("le HUD de la carte");
        assert_eq!(open.open, 1.0, "Y l'ouvre");
        assert_eq!(open.money, "$22.41");
        assert_eq!((open.class, open.level, open.stars), (0, Some(7), 49));
        let badge = open.badge.as_ref().expect("le nom du rang");
        assert!(
            badge.w > 20 && badge.h >= 8,
            "Novice découpé ({} × {})",
            badge.w,
            badge.h
        );
        assert!(open.robo.is_some(), "le Robo de la fiche");
        let mut painter = MapHudPainter::default();
        let mut shots = Vec::new();
        for (layout, robo) in [
            (MapHud::Top, true),
            (MapHud::Bottom, true),
            (MapHud::Bottom, false),
        ] {
            settings.map_hud = layout;
            settings.map_hud_robo = robo;
            let frame = (painter.frame(&settings, &open, &art, 200)).expect("une feuille");
            assert!(frame.single_screen, "{layout:?} : l'écran du haut seul");
            assert!(
                frame.painted.is_some(),
                "{layout:?} : quelque chose de peint"
            );
            let name = format!("{layout:?}{}", if robo { "" } else { "_sans_robo" });
            shots.push((name, frame));
        }
        settings.map_hud_robo = true;
        // Y la referme.
        play(&mut flow, y, 1);
        play(&mut flow, 0, 10);
        assert_eq!(flow.map_hud().expect("HUD").open, 0.0, "Y la referme");
        // Le dégradé du bas : Y le montre aussi.
        flow.enhancements.map_hud = MapHud::Bottom;
        play(&mut flow, y, 1);
        play(&mut flow, 0, 10);
        assert_eq!(
            flow.map_hud().expect("HUD").open,
            1.0,
            "Y montre le dégradé du bas"
        );
        settings.widescreen = false;
        assert!(painter.frame(&settings, &open, &art, 201).is_none());
        if let Ok(dir) = std::env::var("HADRON_WIDE_PNG") {
            let top = flow.map.top_shown();
            for (layout, frame) in shots {
                let (w, h) = (frame.width as usize, frame.height as usize);
                let s = w / 342;
                let mut out = vec![0u8; w * h * 4];
                for y in 0..h {
                    for x in 0..w {
                        let src = 4 * ((y / s) * 342 + x / s);
                        out[4 * (y * w + x)..][..4].copy_from_slice(&top[src..src + 4]);
                    }
                }
                let [rx, ry, rw, _] = frame.region.map(|v| v as usize);
                for (k, px) in frame.rgba.chunks(4).enumerate() {
                    let (x, y) = (rx + k % rw, ry + k / rw);
                    let a = f32::from(px[3]) / 255.0;
                    let o = &mut out[4 * (y * w + x)..][..3];
                    for i in 0..3 {
                        o[i] = (f32::from(px[i]) * a + f32::from(o[i]) * (1.0 - a)) as u8;
                    }
                }
                let path = std::path::Path::new(&dir).join(format!("hud_{layout}.png"));
                image::save_buffer(path, &out, w as u32, h as u32, image::ColorType::Rgba8)
                    .expect("png");
            }
        }
    }
}
