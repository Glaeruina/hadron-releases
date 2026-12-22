//! Le menu des réglages du PC (Phase 13, étape 13.2 ; [ADR-0015](../../../docs/decisions/ADR-0015-ameliorations-options-en-jeu.md)) :
//! F1 l'ouvre par-dessus le jeu, qui s'arrête tant qu'il est là ;
//! L et R changent d'onglet (GAME, VIDEO, 16:9, HUD, AUDIO, KEYS pour le clavier, PAD pour la manette), la
//! croix choisit et règle, B le ferme.
//!
//! Image : on emprunte le tableau noir du menu de pause des combats (EXP-064) et on y écrit nos
//! lignes. Tout vient de la ROM : le tableau à quatre lignes (`scr_4line`), sa loupe
//! d'ouverture, la barre lumineuse, les marques, les aides « B Back / A Confirm », la police ;
//! son titre « PAUSE » est effacé et remplacé par « SYSTEM », découpé dans l'écran des réglages
//! du jeu (même lettrage argenté). La barre des onglets, dessous, et les noms des réglages sont
//! à nous, écrits avec la police du jeu ; la liste descend d'une ligne pour leur faire place.
//!
//! Le dessin : un moteur 2D à part, qui ne porte que le menu, sur un fond d'une couleur que le
//! menu n'emploie jamais (`MenuArt::key`) ; ses pixels d'une autre couleur sont collés sur
//! l'image du haut du jeu. Le jeu ne voit rien passer : sa simulation ne fait pas un tour de plus.

use anyhow::Context;
use hadron_assets::{PAUSE_MAPS_AT, PAUSE_TILES_AT, PauseArt, TOP_OBJ_VRAM_SIZE};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_rom::Rom;
use hadron_sim::Buttons;

use crate::controls::{Bindings, DS_BUTTONS, PadButton, RESERVED_KEYS};
use crate::enhancements::Enhancements;
use crate::enhancements::{Display, Language, WidePart};
use crate::hud2d::{Oam, TOP_COUNT, TOP_FIRST};
use crate::menu_text::{menu_language, tr, tr_with};
use crate::pause_menu;
use crate::screen::Layout;
use winit::keyboard::KeyCode;

mod view;
pub use view::{Hit, Hits, hit_at};

/// La durée de la loupe d'ouverture et de fermeture, en tours (`BgEffectOpen(…, 5, …)`).
pub const OPENING: i32 = 5;
/// `DISPCNT` du moteur du menu : mode 1 (BG3 tourné), sprites en tuiles 1D (32 octets),
/// BG3 et sprites affichés ; celui du haut des combats sans la 3D ni BG1 (EXP-040).
const DISPCNT: u32 = 0x0001_1811;
/// `BG3CNT` du tableau (celui du menu de pause : carte au bloc 3, priorité 0).
const BG3CNT: u16 = 0x4300;
/// Le titre « PAUSE » dans la carte du tableau à quatre lignes (32 cases par ligne) : lignes 4
/// et 5, colonnes 11 à 20 ; la case 22 est le noir de l'intérieur du tableau.
const PAUSE_TITLE: (std::ops::Range<usize>, std::ops::Range<usize>) = (4..6, 11..21);
const BLACK_TILE: u8 = 22;
/// Le centre du titre sur l'écran, tableau grand ouvert : celui de « PAUSE », deux pixels plus
/// haut (la barre des onglets dessous).
const TITLE_CENTER: (usize, usize) = (128, 38);

/// Les onglets du menu (L et R) : une famille de réglages chacun, au plus quatre lignes (le
/// tableau du jeu n'en a pas plus).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Game,
    Video,
    /// L'écran large : ce qu'il demande, et les écrans du jeu qui y sont, un par un (demande du
    /// développeur, 2026-12-16 : le joueur mélange les deux comme il veut).
    Wide,
    /// Les HUD au large (13.5) : à part, pour les dispositions et options à venir (hors
    /// combat, l'histoire), choix du développeur (2026-12-14).
    Hud,
    Audio,
    /// Le remappage du clavier.
    Keys,
    /// Le remappage de la manette.
    Pad,
}

const TABS: [Tab; 7] = [
    Tab::Game,
    Tab::Video,
    Tab::Wide,
    Tab::Hud,
    Tab::Audio,
    Tab::Keys,
    Tab::Pad,
];

/// Les lignes des onglets KEYS et PAD : une par touche de la DS, puis le retour au défaut.
const KEY_ROWS: [Row; 13] = [
    Row::Bind(0),
    Row::Bind(1),
    Row::Bind(2),
    Row::Bind(3),
    Row::Bind(4),
    Row::Bind(5),
    Row::Bind(6),
    Row::Bind(7),
    Row::Bind(8),
    Row::Bind(9),
    Row::Bind(10),
    Row::Bind(11),
    Row::ResetKeys,
];

/// Les tailles des dispositions 3 et 6 du HUD proposées, en pour cent.
const HUD_SIZES: [u8; 5] = [100, 90, 80, 70, 60];

/// Les reculs de la caméra en combat proposés, en pour cent (100 : le jeu).
const CAMERA_PULLS: [u16; 4] = [100, 110, 125, 150];

/// Les noms des lignes des éléments du HUD, dans l'ordre de [`crate::hud_wide::Item::ALL`].
const HUD_ITEM_NAMES: [&str; 5] = [
    "Show gun",
    "Show bomb",
    "Show pod",
    "Show Soulboost",
    "Show speed",
];

const SURVIVE_ROBO: &str = "Survival: Robo";
const SURVIVE_SCORE: &str = "Survival: wins";

/// Les éléments du HUD se retirent-ils ? Seulement dans les dispositions 3 et 6, à l'écran large.
fn hud_items_apply(settings: &Enhancements) -> bool {
    settings.wide_in(WidePart::Battles) && settings.hud.has_items()
}

/// Le HUD de la survie se règle-t-il ? Dans les combats au large.
fn survive_rows_apply(settings: &Enhancements) -> bool {
    settings.wide_in(WidePart::Battles)
}

/// La confirmation de *Quit game* : ses deux réponses, la prudente d'abord, et son aide.
const QUIT_CHOICES: [&str; 2] = ["Keep playing", "Quit game"];
const QUIT_QUESTION: &str = "Really quit? Everything since your last save is lost.";

/// Allume ou éteint l'écran large ; l'allumer monte la résolution 3D de la DS à x2, sans quoi il
/// resterait sans effet.
fn set_widescreen(settings: &mut Enhancements, on: bool) {
    settings.widescreen = on;
    if on {
        settings.resolution = settings.resolution.max(2);
    }
}

/// Le nombre de lignes du tableau : au-delà, la liste défile.
const VISIBLE_ROWS: usize = 12;

/// Les lignes du menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Autosave,
    SkipIntro,
    QuickStart,
    FastForward,
    Rumble,
    StylusSpeed,
    /// La langue (13.4), changée au premier moment libre (la carte, l'écran-titre).
    Language,
    /// Les dessins européens du président Halburn et de la passante, changés comme la langue.
    Halburn,
    Woman,
    Quit,
    Screens,
    Swap,
    Scale,
    /// Fenêtre, plein écran sans bordure, plein écran exclusif ; la taille de la fenêtre ; la
    /// définition du plein écran exclusif.
    Display,
    WindowSize,
    FullscreenMode,
    AutoSwap,
    /// La 3D redessinée par la carte graphique (13.5).
    Resolution,
    Antialiasing,
    /// Les textures de la 3D lissées.
    SmoothTextures,
    /// Les Robos du combat avec leurs modèles du Garage.
    DetailedRobos,
    /// L'écran large (13.5).
    Widescreen,
    /// Le recul de la caméra en combat (13.5).
    CameraPull,
    /// Le HUD « un seul écran » (13.5) : sa disposition, l'opacité de ses fonds, et l'élément
    /// n° k ([`crate::hud_wide::Item::ALL`]) montré ou non.
    Hud,
    HudOpacity,
    HudSize,
    /// Le HUD masqué en combat : aucune interface (13.5).
    HudHidden,
    /// La taille des étiquettes P1/P2 du jeu (13.5).
    LabelSize,
    HudItem(usize),
    /// En survie (13.6) : les armes et la vitesse montrées, la série montrée.
    SurviveRobo,
    SurviveScore,
    /// Le HUD de la carte au large (13.5) : sa disposition, et Y qui montre aussi le Robo.
    MapHud,
    MapHudRobo,
    MapEdges,
    /// Nos insignes des rangs (ceux du jeu ou redessinés) et l'annonce du gain d'étoiles.
    ClassBadges,
    GainNotice,
    /// Un écran du jeu en 16:9, ou comme sur la DS.
    WideIn(WidePart),
    /// Les images intermédiaires (13.5).
    FrameRate,
    FpsCounter,
    Vsync,
    Volume,
    Music,
    Effects,
    Smoothing,
    AudioDevice,
    /// La touche DS n° k ([`DS_BUTTONS`]).
    Bind(usize),
    ResetKeys,
}

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Tab::Game => "GAME",
            Tab::Video => "VIDEO",
            Tab::Wide => "16:9",
            Tab::Hud => "HUD",
            Tab::Audio => "AUDIO",
            Tab::Keys => "KEYS",
            Tab::Pad => "PAD",
        }
    }

    /// Les parties de l'onglet, les plus réglées d'abord (demande du développeur, 2026-12-14) ;
    /// *Quit* toujours en dernier.
    fn sections(self) -> &'static [Section] {
        match self {
            Tab::Game => &[
                ("General", &[Row::Language, Row::FastForward, Row::Autosave]),
                ("At launch", &[Row::SkipIntro, Row::QuickStart]),
                ("Gamepad", &[Row::Rumble, Row::StylusSpeed]),
                ("Europe version", &[Row::Halburn, Row::Woman]),
                ("", &[Row::Quit]),
            ],
            Tab::Video => &[
                (
                    "Window",
                    &[Row::Display, Row::WindowSize, Row::FullscreenMode],
                ),
                (
                    "3D picture",
                    &[Row::Resolution, Row::Antialiasing, Row::CameraPull],
                ),
                ("Textures", &[Row::SmoothTextures, Row::DetailedRobos]),
                ("Smoothness", &[Row::FrameRate, Row::Vsync, Row::FpsCounter]),
                (
                    "DS screens",
                    &[Row::Screens, Row::Scale, Row::Swap, Row::AutoSwap],
                ),
            ],
            // (La résolution 3D qu'il demande se règle dans VIDEO seul ; l'allumer la monte : [`set_widescreen`].)
            Tab::Wide => &[
                ("Turn it on", &[Row::Widescreen]),
                (
                    "Adventure",
                    &[
                        Row::WideIn(WidePart::Map),
                        Row::WideIn(WidePart::Battles),
                        Row::WideIn(WidePart::Shops),
                        Row::WideIn(WidePart::Contest),
                        Row::WideIn(WidePart::Films),
                    ],
                ),
                (
                    "Menus",
                    &[
                        Row::WideIn(WidePart::Garage),
                        Row::WideIn(WidePart::Items),
                        Row::WideIn(WidePart::BattleData),
                        Row::WideIn(WidePart::Notes),
                        Row::WideIn(WidePart::System),
                    ],
                ),
                (
                    "Battle modes",
                    &[
                        Row::WideIn(WidePart::FreeBattle),
                        Row::WideIn(WidePart::Arcade),
                        Row::WideIn(WidePart::Dungeon),
                    ],
                ),
                (
                    "Beginning and end",
                    &[
                        Row::WideIn(WidePart::Files),
                        Row::WideIn(WidePart::Title),
                        Row::WideIn(WidePart::Name),
                        Row::WideIn(WidePart::Credits),
                    ],
                ),
            ],
            Tab::Hud => &[
                ("Battles", &[Row::Hud, Row::HudHidden, Row::LabelSize]),
                (
                    "Adventure map",
                    &[
                        Row::MapHud,
                        Row::MapHudRobo,
                        Row::MapEdges,
                        Row::ClassBadges,
                        Row::GainNotice,
                    ],
                ),
                ("Look", &[Row::HudSize, Row::HudOpacity]),
                (
                    "Shown in battle",
                    &[
                        Row::HudItem(0),
                        Row::HudItem(1),
                        Row::HudItem(2),
                        Row::HudItem(3),
                        Row::HudItem(4),
                    ],
                ),
                ("Dungeon Arena", &[Row::SurviveScore, Row::SurviveRobo]),
            ],
            Tab::Audio => &[
                ("Volume", &[Row::Volume, Row::Music, Row::Effects]),
                ("Quality", &[Row::Smoothing]),
                ("Output", &[Row::AudioDevice]),
            ],
            Tab::Keys | Tab::Pad => &[("", &KEY_ROWS)],
        }
    }

    /// Ses réglages, à la suite.
    fn rows(self) -> Vec<Row> {
        (self.sections().iter())
            .flat_map(|(_, rows)| rows.iter().copied())
            .collect()
    }

    /// Ses lignes telles que le tableau les montre : le titre de chaque partie (s'il en a un), puis
    /// ses réglages (leur rang dans [`Self::rows`]).
    fn lines(self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut rank = 0;
        for &(title, rows) in self.sections() {
            if !title.is_empty() {
                lines.push(Line::Title(title));
            }
            lines.extend((rank..rank + rows.len()).map(Line::Row));
            rank += rows.len();
        }
        lines
    }
}

/// Une partie d'un onglet : son titre (en anglais ; vide : aucun) et ses réglages.
type Section = (&'static str, &'static [Row]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Title(&'static str),
    Row(usize),
}

/// Les multiples de 256 × 192 de la 3D redessinée (1 : la DS, le rastériseur).
const RESOLUTIONS: [u8; 6] = [1, 2, 3, 4, 5, 6];
/// La plus grande taille de fenêtre proposée (multiple de la mise en page des écrans).
const MAX_WINDOW_SCALE: u8 = 5;
/// Les images par seconde de la fenêtre (30 : celles du jeu ; 0 : sans limite) ; les deux
/// premières seules en qualité DS ([`Enhancements::rate`]).
const FRAME_RATES: [u16; 10] = [30, 60, 90, 120, 144, 165, 170, 200, 240, 0];

/// Les facteurs de l'accélération, dans l'ordre du menu.
const FAST_FACTORS: [u8; 3] = [2, 4, 8];

/// Les choix de la ligne Autosave, dans l'ordre du menu : éteinte, chaque jour (0 minute), puis
/// toutes les 5 à 30 minutes (des nombres seuls : la police du jeu n'a pas de « m »).
const AUTOSAVE_NAMES: [&str; 8] = ["Off", "Day", "5", "10", "15", "20", "25", "30"];
const AUTOSAVE_MINUTES: [u8; 7] = [0, 5, 10, 15, 20, 25, 30];

/// Le choix retenu de la ligne Autosave (une durée hors de la liste : « Day »).
fn autosave_choice(settings: &Enhancements) -> usize {
    if !settings.autosave {
        return 0;
    }
    1 + (AUTOSAVE_MINUTES.iter())
        .position(|&m| m == settings.autosave_minutes)
        .unwrap_or(0)
}

/// Pose le choix n° `k` de la ligne Autosave.
fn set_autosave(settings: &mut Enhancements, k: usize) {
    settings.autosave = k > 0;
    if k > 0 {
        settings.autosave_minutes = AUTOSAVE_MINUTES[(k - 1).min(AUTOSAVE_MINUTES.len() - 1)];
    }
}

/// Les sons des menus de la carte (`SoundRequest::Screen`), que le menu reprend : ouverture,
/// fermeture, changement d'onglet (ceux de la roue), déplacement, validation, annulation.
pub use hadron_sim::adventure::sounds::{
    BACK as SOUND_BACK, MENU_CLOSE as SOUND_CLOSE, MENU_OPEN as SOUND_OPEN,
    MENU_ROTATE as SOUND_TAB, MOVE as SOUND_MOVE, OK as SOUND_OK,
};

/// Une direction tenue, comme dans les listes du jeu (`ListMenuUpdateWithKeys`, le menu de
/// pause, `hadron_sim::pause`) : le curseur bouge au premier tour, puis au 19ᵉ et tous les 3
/// tours ; la liste ne fait le tour (de la dernière ligne à la première) qu'avant la répétition.
#[derive(Clone, Copy, Debug, Default)]
pub struct Repeat(i32);

impl Repeat {
    const DELAY: i32 = 0x12;
    const EVERY: i32 = 3;

    /// Un tour, la direction tenue ou non : (bouger ce tour, faire le tour permis).
    pub fn tick(&mut self, held: bool) -> (bool, bool) {
        if !held {
            self.0 = 0;
            return (false, false);
        }
        let r = self.0;
        self.0 += 1;
        let tick = r == 0 || (r >= Self::DELAY && (r - Self::DELAY) % Self::EVERY == 0);
        (tick, self.0 < Self::DELAY)
    }
}

/// Le curseur d'une liste de `rows` lignes après un tour, `held` les touches tenues
/// (haut, bas) ; vrai s'il a bougé.
pub fn move_cursor(cursor: &mut usize, rows: usize, held: Buttons, repeat: &mut Repeat) -> bool {
    let vertical = held.contains(Buttons::UP) || held.contains(Buttons::DOWN);
    let (tick, wrap) = repeat.tick(vertical);
    if !tick || rows < 2 {
        return false;
    }
    let before = *cursor;
    if held.contains(Buttons::UP) {
        if *cursor > 0 {
            *cursor -= 1;
        } else if wrap {
            *cursor = rows - 1;
        }
    } else if *cursor + 1 < rows {
        *cursor += 1;
    } else if wrap {
        *cursor = 0;
    }
    *cursor != before
}

/// Le pas du volume, en pour cent.
const VOLUME_STEP: u8 = 10;

/// L'écran `part` en 16:9 (`wide`) ou gardé comme sur la DS.
fn show_wide(settings: &mut Enhancements, part: WidePart, wide: bool) {
    if wide {
        settings.ds_screens.remove(&part);
    } else {
        settings.ds_screens.insert(part);
    }
}

/// Le texte d'un réglage allumé ou éteint.
fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// Ce que le menu demande à la fenêtre après un tour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Nothing,
    /// Un réglage a changé : l'appliquer et réécrire le fichier.
    Changed,
    /// « Quit » : fermer Hadron.
    Quit,
}

/// Les images du menu, lues dans la ROM.
pub struct MenuArt {
    pause: PauseArt,
    /// Les 256 couleurs des sprites du HUD du haut (celles de la barre et des aides).
    sprite_colors: Vec<u16>,
    /// La couleur du fond du moteur du menu (BGR555), absente de toutes ses palettes : ses
    /// pixels laissent voir le jeu. (Le magenta ne va pas : des palettes en remplissent leurs
    /// cases vides.)
    key: u16,
    /// Le titre « SYSTEM » : largeur, hauteur, pixels RGBA (alpha 0 : rien).
    title: (usize, usize, Vec<[u8; 4]>),
    /// L'icône de la clé de l'écran System, comme le titre.
    icon: (usize, usize, Vec<[u8; 4]>),
    /// Le fond de l'écran du bas de System (RGBA, 256 × 192) : son seul BG3 (dégradé, anneaux,
    /// « CUSTOM ROBO »), sans les boîtes des autres couches.
    background: Vec<u8>,
}

impl MenuArt {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        let pause = hadron_assets::load_pause_art(rom)?;
        let mut sprite_colors =
            hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP)?.palette;
        sprite_colors.resize(256, 0);
        let used: std::collections::BTreeSet<u16> = pause.bg_colors[128..]
            .iter()
            .chain(&pause.text_colors)
            .chain(&sprite_colors)
            .map(|&c| c & 0x7FFF)
            .collect();
        let key = (1..0x8000)
            .find(|c| !used.contains(c))
            .context("menu des réglages : aucune couleur libre pour le fond")?;
        let title = system_cell(rom, hadron_assets::system_top_cells::TITLE)?;
        let icon = system_cell(rom, hadron_assets::system_top_cells::ICON)?;
        Ok(Self {
            pause,
            sprite_colors,
            key,
            title,
            icon,
            background: system_background(rom)?,
        })
    }
}

/// Le menu des réglages : son état (les images à part, [`MenuArt`]).
#[derive(Clone, Debug, Default)]
pub struct SettingsMenu {
    open: bool,
    /// L'onglet montré (son rang dans [`TABS`]).
    tab: usize,
    /// La première ligne montrée de l'onglet (la liste défile au-delà de quatre).
    /// La première ligne montrée du tableau ([`Tab::lines`] : les titres comptent).
    scroll: usize,
    /// La touche DS qui attend sa nouvelle touche (« Press a key… » dans KEYS, « Press a
    /// button… » dans PAD).
    waiting: Option<usize>,
    /// Les noms des touches du clavier vues pendant la séance, tels que le clavier les écrit
    /// (une touche physique `KeyW` s'écrit Z sur un clavier AZERTY).
    key_names: std::collections::HashMap<KeyCode, String>,
    /// La croix tenue : haut et bas (les lignes), gauche et droite (les volumes).
    repeat: Repeat,
    repeat_side: Repeat,
    /// Les sons demandés depuis le dernier [`Self::take_sounds`] (`SoundRequest::Screen`).
    sounds: Vec<u8>,
    /// La loupe : 0 fermé, [`OPENING`] grand ouvert.
    counter: i32,
    cursor: usize,
    /// Le compteur des tours, pour les animations de la barre et des aides.
    time: u32,
    /// Les touches du tour d'avant (un appui = une touche qui vient d'être enfoncée).
    last: Buttons,
    /// Les modes du plein écran exclusif de l'écran de la fenêtre (largeur, hauteur, fréquence
    /// en millièmes de hertz), du meilleur au moins bon ([`Self::set_video_modes`]).
    video_modes: Vec<[u32; 3]>,
    /// Les sorties son du système ([`Self::set_audio_devices`]).
    audio_devices: Vec<String>,
    /// La liste déroulante de la ligne du curseur ouverte ([`Self::choices`] : les modes du plein
    /// écran, les langues) : la ligne choisie et la première montrée.
    picking: Option<(usize, usize)>,
    /// La souris (13.2) : des touches à compter comme appuyées au prochain tour (A, B, la
    /// croix), et un réglage à changer au prochain tour (un bouton, une jauge cliqués).
    injected: Buttons,
    pending: Option<view::Pending>,
}

impl SettingsMenu {
    /// Les modes du plein écran exclusif que l'écran propose (la fenêtre les donne).
    pub fn set_video_modes(&mut self, modes: Vec<[u32; 3]>) {
        self.video_modes = modes;
    }

    /// Les noms des sorties son que le système propose (le volet les lit à l'ouverture).
    pub fn set_audio_devices(&mut self, devices: Vec<String>) {
        self.audio_devices = devices;
    }

    /// F1 : ouvre le menu (sur sa première ligne), ou le ferme.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.cursor = 0;
            self.scroll = 0;
        }
        self.sounds
            .push(if self.open { SOUND_OPEN } else { SOUND_CLOSE });
        self.waiting = None;
    }

    /// Les sons demandés depuis l'appel d'avant, à jouer (`SoundRequest::Screen`).
    pub fn take_sounds(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.sounds)
    }

    /// Le menu est-il à l'écran (ouvert, ou en train de s'ouvrir ou de se fermer) : le jeu
    /// attend.
    pub fn active(&self) -> bool {
        self.open || self.counter > 0
    }

    /// Une touche DS attend-elle sa nouvelle touche : le clavier et la manette vont au menu
    /// ([`Self::bind_key`], [`Self::bind_pad`]), pas au jeu. L'appareil de l'autre onglet
    /// annule l'attente.
    pub fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Échap pendant l'attente : rien ne change.
    pub fn cancel_binding(&mut self) {
        self.waiting = None;
        self.sounds.push(SOUND_BACK);
    }

    /// Note le nom qu'écrit le clavier pour la touche physique `code`.
    pub fn note_key_name(&mut self, code: KeyCode, name: String) {
        self.key_names.insert(code, name);
    }

    /// Le nom d'une touche du clavier : celui que le clavier écrit, s'il a déjà servi ; sinon
    /// son nom physique (celui d'un clavier QWERTY).
    fn key_name(&self, code: KeyCode) -> String {
        if let Some(name) = self.key_names.get(&code) {
            return name.clone();
        }
        let name = format!("{code:?}");
        let short = name
            .strip_prefix("Key")
            .or_else(|| name.strip_prefix("Digit"));
        short.unwrap_or(&name).to_owned()
    }

    /// La touche du clavier `code` pour la touche DS qui attend (onglet KEYS) ; une touche
    /// réservée au PC est refusée (l'attente continue). Dans l'onglet PAD, elle annule.
    pub fn bind_key(&mut self, code: KeyCode, settings: &mut Enhancements) -> Action {
        let Some(k) = self.waiting else {
            return Action::Nothing;
        };
        if TABS[self.tab] != Tab::Keys {
            self.cancel_binding();
            return Action::Nothing;
        }
        if RESERVED_KEYS.contains(&code) {
            return Action::Nothing;
        }
        settings.bindings.bind_key(k, code);
        self.bound();
        Action::Changed
    }

    /// Le bouton de manette `button` pour la touche DS qui attend (onglet PAD ; refusé s'il est
    /// réservé). Dans l'onglet KEYS, il annule.
    pub fn bind_pad(&mut self, button: PadButton, settings: &mut Enhancements) -> Action {
        let Some(k) = self.waiting else {
            return Action::Nothing;
        };
        if TABS[self.tab] != Tab::Pad {
            self.cancel_binding();
            return Action::Nothing;
        }
        if button.reserved() {
            return Action::Nothing;
        }
        settings.bindings.bind_pad(k, button);
        self.bound();
        Action::Changed
    }

    /// Fin d'une attente : la touche qui vient d'être prise ne compte pas comme un appui au
    /// tour suivant (il faut la relâcher).
    fn bound(&mut self) {
        self.waiting = None;
        self.last = Buttons::from_bits(Buttons::MASK);
        self.sounds.push(SOUND_OK);
    }

    /// La ligne du tableau où est le curseur, titres compris.
    fn cursor_line(&self) -> usize {
        let lines = TABS[self.tab].lines();
        (lines.iter().position(|&l| l == Line::Row(self.cursor))).unwrap_or(0)
    }

    /// La liste suit le curseur ; le titre d'une partie reste en vue avec son premier réglage.
    fn follow_cursor(&mut self) {
        let at = self.cursor_line();
        let titled = at > 0 && matches!(TABS[self.tab].lines()[at - 1], Line::Title(_));
        let first = at - usize::from(titled);
        self.scroll = (self.scroll).clamp(at.saturating_sub(VISIBLE_ROWS - 1), first);
    }

    /// Un tour du menu (à la cadence du jeu, un toutes les deux images) avec les touches DS
    /// `held` ; change `settings` selon les choix.
    pub fn tour(&mut self, held: Buttons, settings: &mut Enhancements) -> Action {
        // Les touches de la souris comptent comme des appuis de ce seul tour.
        let injected = std::mem::take(&mut self.injected);
        let pressed = (held & !self.last) | injected;
        self.last = held;
        let held = held | injected;
        self.time = self.time.wrapping_add(1);
        // La loupe d'abord ; pas de touche tant qu'elle bouge.
        if self.open && self.counter < OPENING {
            self.counter += 1;
            return Action::Nothing;
        }
        if !self.open {
            self.counter = (self.counter - 1).max(0);
            return Action::Nothing;
        }
        let hit = |b: Buttons| pressed.contains(b);
        // Une touche attend la sienne : rien d'autre (Échap annule, [`Self::cancel_binding`]).
        if self.waiting.is_some() {
            return Action::Nothing;
        }
        // Un bouton ou une jauge cliqués au tour d'avant.
        if let Some(pending) = self.pending.take() {
            return self.apply(pending, settings);
        }
        // La liste déroulante : la croix choisit, A prend, B revient sans rien changer.
        if let Some((mut cursor, scroll)) = self.picking {
            if hit(Buttons::B) || hit(Buttons::START) {
                self.picking = None;
                self.sounds.push(SOUND_BACK);
                return Action::Nothing;
            }
            let row = TABS[self.tab].rows()[self.cursor];
            if hit(Buttons::A) {
                self.picking = None;
                if row == Row::Quit && cursor == 0 {
                    self.sounds.push(SOUND_BACK);
                    return Action::Nothing;
                }
                self.sounds.push(SOUND_OK);
                match row {
                    Row::Quit => return Action::Quit,
                    Row::Language => settings.language = Language::ALL[cursor],
                    Row::AudioDevice => {
                        settings.audio_device =
                            cursor.checked_sub(1).map(|i| self.audio_devices[i].clone());
                    }
                    _ => {
                        settings.fullscreen_mode =
                            cursor.checked_sub(1).map(|i| self.video_modes[i]);
                    }
                }
                return Action::Changed;
            }
            let n = self.choices(row).len();
            if move_cursor(&mut cursor, n, held, &mut self.repeat) {
                self.sounds.push(SOUND_MOVE);
            }
            let scroll = scroll.clamp(cursor.saturating_sub(VISIBLE_ROWS - 1), cursor);
            self.picking = Some((cursor, scroll));
            return Action::Nothing;
        }
        // B ferme ; Start aussi (il l'ouvre sur la carte).
        if hit(Buttons::B) || hit(Buttons::START) {
            self.open = false;
            self.sounds.push(SOUND_CLOSE);
            return Action::Nothing;
        }
        // L et R : l'onglet d'à côté (en boucle), sur sa première ligne.
        if hit(Buttons::L) || hit(Buttons::R) {
            let step = if hit(Buttons::R) { 1 } else { TABS.len() - 1 };
            self.tab = (self.tab + step) % TABS.len();
            (self.cursor, self.scroll) = (0, 0);
            self.sounds.push(SOUND_TAB);
            return Action::Nothing;
        }
        let rows = TABS[self.tab].rows();
        if move_cursor(&mut self.cursor, rows.len(), held, &mut self.repeat) {
            self.sounds.push(SOUND_MOVE);
        }
        self.follow_cursor();
        let (left, right, a) = (hit(Buttons::LEFT), hit(Buttons::RIGHT), hit(Buttons::A));
        // Gauche et droite tenues répètent (les volumes).
        let side = held.contains(Buttons::LEFT) || held.contains(Buttons::RIGHT);
        let (side_tick, _) = self.repeat_side.tick(side);
        // Une valeur : la croix seule la change (choix du développeur, 2026-12-13 : A n'ouvre que
        // les listes déroulantes et ne lance que les actions). Le son : A valide, la croix déplace.
        let flip = left || right;
        self.sounds.push(if a { SOUND_OK } else { SOUND_MOVE });
        let sound_at = self.sounds.len() - 1;
        let flag = match rows[self.cursor] {
            // Une confirmation d'abord, sur « rester ».
            Row::Quit if a => {
                self.open_list(0);
                return Action::Nothing;
            }
            Row::Bind(k) if a => {
                self.waiting = Some(k);
                return Action::Nothing;
            }
            // Le retour au défaut, du seul appareil de l'onglet.
            Row::ResetKeys if a => {
                let default = Bindings::default();
                if TABS[self.tab] == Tab::Keys {
                    settings.bindings.keys = default.keys;
                } else {
                    settings.bindings.pad = default.pad;
                }
                return Action::Changed;
            }
            Row::Screens if right => {
                settings.screens = settings.screens.next();
                return Action::Changed;
            }
            Row::Screens if left => {
                settings.screens = settings.screens.previous();
                return Action::Changed;
            }
            Row::FastForward if flip => {
                let k = FAST_FACTORS
                    .iter()
                    .position(|&f| f == settings.fast_forward);
                let n = FAST_FACTORS.len();
                let k = match (k, left) {
                    (Some(k), true) => (k + n - 1) % n,
                    (Some(k), false) => (k + 1) % n,
                    (None, _) => 0,
                };
                settings.fast_forward = FAST_FACTORS[k];
                return Action::Changed;
            }
            // La sauvegarde automatique : éteinte, chaque jour, puis les durées (comme Rumble).
            Row::Autosave if flip => {
                let n = AUTOSAVE_NAMES.len();
                let k = autosave_choice(settings);
                set_autosave(settings, if left { (k + n - 1) % n } else { (k + 1) % n });
                return Action::Changed;
            }
            // La vibration : éteinte, puis ses trois forces (la croix dans les deux sens, A en
            // avant).
            Row::Rumble if flip => {
                let level = if settings.rumble {
                    settings.rumble_strength.clamp(1, 3)
                } else {
                    0
                };
                let level = if left {
                    (level + 3) % 4
                } else {
                    (level + 1) % 4
                };
                settings.rumble = level > 0;
                if level > 0 {
                    settings.rumble_strength = level;
                }
                return Action::Changed;
            }
            Row::Resolution if flip => {
                let n = RESOLUTIONS.len();
                let k = RESOLUTIONS
                    .iter()
                    .position(|&r| r == settings.resolution)
                    .unwrap_or(0);
                let k = if left { (k + n - 1) % n } else { (k + 1) % n };
                settings.resolution = RESOLUTIONS[k];
                return Action::Changed;
            }
            Row::FrameRate if flip => {
                // En qualité DS, 30 et 60 seuls ; on part de la cadence en vigueur.
                let n = if settings.hd() { FRAME_RATES.len() } else { 2 };
                let now = match settings.rate() {
                    None => 0,
                    Some(_) if !settings.hd() => 1,
                    Some(_) => (FRAME_RATES.iter())
                        .position(|&r| r == settings.frame_rate)
                        .unwrap_or(0),
                };
                let k = if left {
                    (now + n - 1) % n
                } else {
                    (now + 1) % n
                };
                settings.frame_rate = FRAME_RATES[k];
                return Action::Changed;
            }
            // Sans haute définition, l'anticrénelage n'a pas lieu d'être : refusé (l'aide dit
            // pourquoi).
            Row::Antialiasing | Row::SmoothTextures | Row::DetailedRobos
                if flip && !settings.hd() =>
            {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::Display if flip => {
                settings.display = settings.display.cycle(!left);
                return Action::Changed;
            }
            Row::HudHidden if flip && !settings.wide_in(WidePart::Battles) => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::LabelSize if flip && !settings.wide_in(WidePart::Battles) => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::LabelSize if flip => {
                let n = HUD_SIZES.len();
                let k = HUD_SIZES.iter().position(|&p| p == settings.label_size);
                let k = k.unwrap_or(0) + if left { n - 1 } else { 1 };
                settings.label_size = HUD_SIZES[k % n];
                return Action::Changed;
            }
            Row::HudSize if flip => {
                let n = HUD_SIZES.len();
                let k = HUD_SIZES.iter().position(|&p| p == settings.hud_size);
                let k = k.unwrap_or(0) + if left { n - 1 } else { 1 };
                settings.hud_size = HUD_SIZES[k % n];
                return Action::Changed;
            }
            Row::CameraPull if flip => {
                let n = CAMERA_PULLS.len();
                let k = CAMERA_PULLS.iter().position(|&p| p == settings.camera_pull);
                let k = k.unwrap_or(0) + if left { n - 1 } else { 1 };
                settings.camera_pull = CAMERA_PULLS[k % n];
                return Action::Changed;
            }
            // Le HUD « un seul écran » n'a lieu qu'à l'écran large ; ses éléments ne se retirent
            // que dans les dispositions 3 et 6 : sinon refusés (l'aide dit pourquoi).
            Row::Hud if flip && !settings.wide_in(WidePart::Battles) => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::MapHud | Row::MapHudRobo | Row::MapEdges | Row::ClassBadges | Row::GainNotice
                if flip && !settings.wide_in(WidePart::Map) =>
            {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::WideIn(_) if flip && !settings.wide() => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::WideIn(part) if flip => {
                show_wide(settings, part, !settings.wide_in(part));
                return Action::Changed;
            }
            Row::Hud if flip => {
                use crate::hud_wide::HudStyle;
                let n = HudStyle::ALL.len();
                let k = HudStyle::ALL.iter().position(|&h| h == settings.hud);
                let k = k.unwrap_or(0) + if left { n - 1 } else { 1 };
                settings.hud = HudStyle::ALL[k % n];
                return Action::Changed;
            }
            Row::MapHud if flip => {
                use crate::map_hud::MapHud;
                let n = MapHud::ALL.len();
                let k = MapHud::ALL.iter().position(|&h| h == settings.map_hud);
                let k = k.unwrap_or(0) + if left { n - 1 } else { 1 };
                settings.map_hud = MapHud::ALL[k % n];
                return Action::Changed;
            }
            Row::HudSize | Row::HudItem(_) if flip && !hud_items_apply(settings) => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::SurviveRobo | Row::SurviveScore if flip && !survive_rows_apply(settings) => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            // La taille de la fenêtre n'a de sens qu'en fenêtre, la définition du plein écran
            // qu'en plein écran exclusif (et avec les modes de l'écran) : sinon refusées.
            Row::WindowSize if flip && settings.display != Display::Windowed => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::WindowSize if flip => {
                let n = usize::from(MAX_WINDOW_SCALE) + 1;
                let k = usize::from(settings.window_scale.min(MAX_WINDOW_SCALE));
                let k = if left { (k + n - 1) % n } else { (k + 1) % n };
                settings.window_scale = k as u8;
                return Action::Changed;
            }
            Row::FullscreenMode
                if a && (settings.display != Display::Fullscreen
                    || self.video_modes.is_empty()) =>
            {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            // Les listes déroulantes (choix du développeur, 2026-12-13) : A seul les ouvre, sur la
            // valeur en vigueur ; la croix ne les change pas. « Native » (aucun mode choisi),
            // puis les modes de l'écran.
            Row::FullscreenMode if a => {
                let k = settings
                    .fullscreen_mode
                    .and_then(|m| self.video_modes.iter().position(|&v| v == m))
                    .map_or(0, |i| i + 1);
                self.open_list(k);
                return Action::Nothing;
            }
            Row::AudioDevice if a && self.audio_devices.is_empty() => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            // A : la liste des sorties son, *Default* (celle du système) d'abord.
            Row::AudioDevice if a => {
                let k = (settings.audio_device.as_ref())
                    .and_then(|name| self.audio_devices.iter().position(|d| d == name))
                    .map_or(0, |i| i + 1);
                self.open_list(k);
                return Action::Nothing;
            }
            // Sans la ROM Europe, l'anglais seulement : refusé (l'aide dit pourquoi).
            Row::Halburn | Row::Woman if flip && settings.europe.is_none() => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            Row::Language if a && settings.europe.is_none() => {
                self.sounds[sound_at] = SOUND_BACK;
                return Action::Nothing;
            }
            // A : la liste déroulante des langues, sur celle en vigueur.
            Row::Language if a => {
                let k = Language::ALL.iter().position(|&l| l == settings.language);
                self.open_list(k.unwrap_or(0));
                return Action::Nothing;
            }
            Row::StylusSpeed if flip => {
                // Cinq niveaux, en boucle.
                let level = settings.stylus_speed.clamp(1, 5);
                settings.stylus_speed = if left {
                    (level + 3) % 5 + 1
                } else {
                    level % 5 + 1
                };
                return Action::Changed;
            }
            Row::Volume | Row::Music | Row::Effects | Row::HudOpacity if side_tick => {
                let volume = match rows[self.cursor] {
                    Row::Volume => &mut settings.volume,
                    Row::Music => &mut settings.music_volume,
                    Row::HudOpacity => &mut settings.hud_opacity,
                    _ => &mut settings.effects_volume,
                };
                *volume = if held.contains(Buttons::RIGHT) {
                    volume.saturating_add(VOLUME_STEP).min(100)
                } else {
                    volume.saturating_sub(VOLUME_STEP)
                };
                return Action::Changed;
            }
            Row::SkipIntro if flip => &mut settings.skip_intro,
            Row::QuickStart if flip => &mut settings.quick_start,
            Row::Halburn if flip => &mut settings.europe_halburn,
            Row::Woman if flip => &mut settings.europe_woman,
            Row::Swap if flip => &mut settings.swap_screens,
            Row::Scale if flip => &mut settings.stretch,
            Row::AutoSwap if flip => &mut settings.auto_swap,
            Row::Antialiasing if flip => &mut settings.antialiasing,
            Row::SmoothTextures if flip => &mut settings.smooth_textures,
            Row::DetailedRobos if flip => &mut settings.detailed_robos,
            Row::Widescreen if flip => {
                set_widescreen(settings, !settings.wide());
                return Action::Changed;
            }
            Row::HudItem(k) if flip => (settings.hud_items).get_mut(crate::hud_wide::Item::ALL[k]),
            Row::SurviveRobo if flip => &mut settings.survive_robo,
            Row::SurviveScore if flip => &mut settings.survive_score,
            Row::HudHidden if flip => &mut settings.hud_hidden,
            Row::MapHudRobo if flip => &mut settings.map_hud_robo,
            Row::MapEdges if flip => &mut settings.map_edges,
            Row::ClassBadges if flip => &mut settings.class_badges_game,
            Row::GainNotice if flip => &mut settings.gain_notice,
            Row::Smoothing if flip => {
                use crate::enhancements::SoundSmoothing;
                let k = SoundSmoothing::ALL
                    .iter()
                    .position(|&s| s == settings.sound_smoothing);
                let k = k.unwrap_or(0) + if left { 3 } else { 1 };
                settings.sound_smoothing = SoundSmoothing::ALL[k % 4];
                return Action::Changed;
            }
            Row::FpsCounter if flip => {
                use crate::enhancements::Counter;
                const ALL: [Counter; 4] = [Counter::Off, Counter::Fps, Counter::Ms, Counter::Both];
                let k = ALL.iter().position(|&c| c == settings.fps_counter);
                let k = k.unwrap_or(0) + if left { 3 } else { 1 };
                settings.fps_counter = ALL[k % 4];
                return Action::Changed;
            }
            Row::Vsync if flip => &mut settings.vsync,
            _ => {
                // Rien n'a changé : pas de son.
                self.sounds.remove(sound_at);
                return Action::Nothing;
            }
        };
        *flag = !*flag;
        Action::Changed
    }

    /// Les lignes de l'onglet ouvert, telles que le menu les écrit : (nom, valeur), dans la
    /// langue du jeu.
    fn lines(&self, settings: &Enhancements) -> Vec<(String, String)> {
        let [volume, music, effects] = [
            settings.volume,
            settings.music_volume,
            settings.effects_volume,
        ]
        .map(|v| format!("{v}%"));
        let fast = format!("x{}", settings.fast_forward);
        let resolution = match settings.resolution {
            0 | 1 => "DS".to_owned(),
            r => format!("x{r}"),
        };
        let display = match settings.display {
            Display::Windowed => "Windowed",
            Display::Borderless => "Borderless",
            Display::Fullscreen => "Fullscreen",
        };
        let window_size = match (settings.display, settings.window_scale) {
            (Display::Windowed, 0) => "Auto".to_owned(),
            (Display::Windowed, k) => format!("x{k}"),
            _ => "N/A".to_owned(),
        };
        let fullscreen_mode = match (settings.display, settings.fullscreen_mode) {
            (Display::Fullscreen, None) => "Native".to_owned(),
            (Display::Fullscreen, Some([w, h, mhz])) => {
                format!("{w}x{h}@{}", (mhz + 500) / 1000)
            }
            _ => "N/A".to_owned(),
        };
        let audio_device = (settings.audio_device.clone()).unwrap_or_else(|| "Default".to_owned());
        let frame_rate = match settings.rate() {
            None => "30".to_owned(),
            Some(r) if r.is_infinite() => "Unlimited".to_owned(),
            Some(r) => format!("{r:.0}"),
        };
        let hud_opacity = format!("{}%", settings.hud_opacity);
        let camera_pull = format!("{}%", settings.camera_pull);
        let hud_size = format!("{}%", settings.hud_size);
        let label_size = format!("{}%", settings.label_size);
        let row = |row: &Row| -> (&str, &str) {
            match row {
                Row::Autosave => ("Autosave", AUTOSAVE_NAMES[autosave_choice(settings)]),
                Row::SkipIntro => ("Skip intro", on_off(settings.skip_intro)),
                Row::QuickStart => ("Quick start", on_off(settings.quick_start)),
                Row::Halburn => ("President Halburn", on_off(settings.europe_halburn)),
                Row::Woman => ("Woman in pink", on_off(settings.europe_woman)),
                Row::FastForward => ("Fast forward", &fast),
                Row::Rumble => (
                    "Rumble (pad)",
                    match (settings.rumble, settings.rumble_strength) {
                        (false, _) => "Off",
                        (true, 1) => "Low",
                        (true, 3) => "High",
                        _ => "Medium",
                    },
                ),
                Row::StylusSpeed => (
                    "Stylus speed",
                    match settings.stylus_speed {
                        1 => "Slow",
                        3 => "Fast",
                        4 => "Very fast",
                        5 => "Max",
                        _ => "Normal",
                    },
                ),
                Row::Language => ("Language", settings.language.name()),
                Row::Quit => ("Quit game", ""),
                Row::Screens => (
                    "Screens",
                    match settings.screens {
                        Layout::Stacked => "Stacked",
                        Layout::SideBySide => "Side by side",
                        Layout::LargeSmall => "Large + small",
                        Layout::TopOnly => "Single",
                    },
                ),
                Row::Swap => ("Swap screens", on_off(settings.swap_screens)),
                Row::Scale => (
                    "Scale",
                    if settings.stretch {
                        "Fit"
                    } else {
                        "Pixel perfect"
                    },
                ),
                Row::Display => ("Display (F11)", display),
                Row::WindowSize => ("Window size", &window_size),
                Row::FullscreenMode => ("Monitor", &fullscreen_mode),
                Row::AutoSwap => ("Auto swap (touch)", on_off(settings.auto_swap)),
                Row::Resolution => ("3D resolution", &resolution),
                Row::Antialiasing => (
                    "Antialiasing",
                    if !settings.hd() {
                        "N/A"
                    } else {
                        on_off(settings.antialiasing)
                    },
                ),
                Row::SmoothTextures => (
                    "Smooth textures",
                    if !settings.hd() {
                        "N/A"
                    } else {
                        on_off(settings.smooth_textures)
                    },
                ),
                Row::DetailedRobos => (
                    "Detailed Robos",
                    if !settings.hd() {
                        "N/A"
                    } else {
                        on_off(settings.detailed_robos)
                    },
                ),
                Row::Widescreen => ("Widescreen", on_off(settings.wide())),
                Row::Hud => (
                    "HUD (16:9)",
                    if settings.wide_in(WidePart::Battles) {
                        settings.hud.name()
                    } else {
                        "N/A"
                    },
                ),
                Row::HudOpacity => ("HUD opacity", &hud_opacity),
                Row::MapHud => (
                    "Map info (Y)",
                    if settings.wide_in(WidePart::Map) {
                        settings.map_hud.name()
                    } else {
                        "N/A"
                    },
                ),
                Row::MapEdges => (
                    "Extend map edges",
                    if settings.wide_in(WidePart::Map) {
                        on_off(settings.map_edges)
                    } else {
                        "N/A"
                    },
                ),
                Row::ClassBadges => (
                    "Class badges",
                    if !settings.wide_in(WidePart::Map) {
                        "N/A"
                    } else if settings.class_badges_game {
                        "Game"
                    } else {
                        "Redrawn"
                    },
                ),
                Row::GainNotice => (
                    "Star gain notice",
                    if settings.wide_in(WidePart::Map) {
                        on_off(settings.gain_notice)
                    } else {
                        "N/A"
                    },
                ),
                Row::MapHudRobo => (
                    "Y shows Robo",
                    if settings.wide_in(WidePart::Map) {
                        on_off(settings.map_hud_robo)
                    } else {
                        "N/A"
                    },
                ),
                Row::WideIn(part) => (
                    part.name(),
                    if settings.wide() {
                        on_off(settings.wide_in(*part))
                    } else {
                        "N/A"
                    },
                ),
                Row::HudHidden => (
                    "Hide HUD",
                    if settings.wide_in(WidePart::Battles) {
                        on_off(settings.hud_hidden)
                    } else {
                        "N/A"
                    },
                ),
                Row::LabelSize => (
                    "P1/P2 size",
                    if settings.wide_in(WidePart::Battles) {
                        &label_size
                    } else {
                        "N/A"
                    },
                ),
                Row::HudSize => (
                    "HUD size",
                    if hud_items_apply(settings) {
                        &hud_size
                    } else {
                        "N/A"
                    },
                ),
                Row::HudItem(k) => (
                    HUD_ITEM_NAMES[*k],
                    if hud_items_apply(settings) {
                        on_off(settings.hud_items.get(crate::hud_wide::Item::ALL[*k]))
                    } else {
                        "N/A"
                    },
                ),
                Row::SurviveRobo | Row::SurviveScore => (
                    if *row == Row::SurviveRobo {
                        SURVIVE_ROBO
                    } else {
                        SURVIVE_SCORE
                    },
                    match row {
                        _ if !survive_rows_apply(settings) => "N/A",
                        Row::SurviveRobo => on_off(settings.survive_robo),
                        _ => on_off(settings.survive_score),
                    },
                ),
                Row::CameraPull => ("Camera distance", &camera_pull),
                Row::FrameRate => ("Frame rate", &frame_rate),
                Row::FpsCounter => (
                    "FPS counter",
                    match settings.fps_counter {
                        crate::enhancements::Counter::Off => "Off",
                        crate::enhancements::Counter::Fps => "FPS",
                        crate::enhancements::Counter::Ms => "ms",
                        crate::enhancements::Counter::Both => "FPS+ms",
                    },
                ),
                Row::Vsync => ("VSync", on_off(settings.vsync)),
                Row::Volume => ("Volume", &volume),
                Row::Music => ("Music", &music),
                Row::Effects => ("Sound effects", &effects),
                Row::Smoothing => ("Smooth sound", settings.sound_smoothing.name()),
                Row::AudioDevice => ("Output device", &audio_device),
                Row::Bind(_) | Row::ResetKeys => unreachable!("lignes écrites à part"),
            }
        };
        // Les lignes des touches : leur texte est fait ici (des chaînes à garder). KEYS montre le
        // clavier, PAD la manette.
        let keyboard = TABS[self.tab] == Tab::Keys;
        let bindings: Vec<(&str, String)> = (0..DS_BUTTONS.len())
            .map(|k| {
                let value = match (self.waiting == Some(k), keyboard) {
                    (true, true) => "Press a key".to_owned(),
                    (true, false) => "Press a button".to_owned(),
                    (false, true) => self.key_name(settings.bindings.keys[k]),
                    // Un bouton réservé au PC (l'accélération, le stylet) : aucun.
                    (false, false) => match settings.bindings.pad[k] {
                        b if b.reserved() => "---".to_owned(),
                        b => b.name(),
                    },
                };
                (DS_BUTTONS[k].1, value)
            })
            .collect();
        let reset = if keyboard {
            "Reset keys"
        } else {
            "Reset buttons"
        };
        // Dans la langue du jeu (ce qui n'est pas dans la table, tel quel : nombres, touches).
        let lang = menu_language(settings);
        let rows: Vec<(&str, &str)> = (TABS[self.tab].rows().iter())
            .map(|r| match r {
                Row::Bind(k) => (bindings[*k].0, bindings[*k].1.as_str()),
                Row::ResetKeys => (reset, ""),
                r => row(r),
            })
            .map(|(label, value)| (tr(lang, label), tr(lang, value)))
            .collect();
        rows.into_iter()
            .map(|(label, value)| (label.to_owned(), value.to_owned()))
            .collect()
    }
}

impl SettingsMenu {
    /// L'aide du réglage choisi : son nom, puis ce qu'il fait et change au jeu, en mots simples
    /// (et pourquoi il est indisponible), dans la langue du jeu.
    fn help_text(&self, settings: &Enhancements) -> (String, String) {
        let tab = TABS[self.tab];
        let row = tab.rows()[self.cursor];
        let lang = menu_language(settings);
        let title = match row {
            Row::Bind(k) => tr_with(lang, "{} button", tr(lang, DS_BUTTONS[k].1)),
            _ => tr(lang, &self.label(row)).to_owned(),
        };
        let text = if self.picking.is_some() && row == Row::Language {
            "Up and down: choose a language. A: use it. B: back, without changing anything."
                .to_owned()
        } else if self.picking.is_some() && row == Row::Quit {
            QUIT_QUESTION.to_owned()
        } else if self.picking.is_some() && row == Row::AudioDevice {
            "Up and down: choose a sound output. A: use it. B: back, without changing anything."
                .to_owned()
        } else if self.picking.is_some() {
            "Up and down: choose a resolution and refresh rate of your monitor. A: use it. B: \
             back, without changing anything."
                .to_owned()
        } else {
            help(row, tab, settings)
        };
        (title, tr(lang, &text).to_owned())
    }

    /// Ouvre la liste déroulante de la ligne du curseur, sur sa ligne `k`.
    fn open_list(&mut self, k: usize) {
        self.picking = Some((k, k.saturating_sub(VISIBLE_ROWS - 1)));
    }

    /// Les lignes de la liste déroulante de `row` (à gauche, à droite) : *Native* puis les modes
    /// de l'écran (la définition, la fréquence), ou les langues.
    fn choices(&self, row: Row) -> Vec<(String, String)> {
        if row == Row::Language {
            return (Language::ALL.iter())
                .map(|l| (l.name().to_owned(), String::new()))
                .collect();
        }
        if row == Row::Quit {
            return QUIT_CHOICES
                .map(|name| (name.to_owned(), String::new()))
                .to_vec();
        }
        if row == Row::AudioDevice {
            let names = self.audio_devices.iter().cloned();
            return std::iter::once("Default".to_owned())
                .chain(names)
                .map(|name| (name, String::new()))
                .collect();
        }
        let mut rows = vec![("Native".to_owned(), String::new())];
        rows.extend(
            (self.video_modes.iter())
                .map(|&[w, h, mhz]| (format!("{w}x{h}"), format!("{}Hz", (mhz + 500) / 1000))),
        );
        rows
    }

    /// Le nom d'un réglage tel que la ligne du menu l'écrit (sans sa valeur).
    fn label(&self, row: Row) -> String {
        let name = match row {
            Row::Autosave => "Autosave",
            Row::SkipIntro => "Skip intro",
            Row::QuickStart => "Quick start",
            Row::FastForward => "Fast forward",
            Row::Rumble => "Rumble",
            Row::StylusSpeed => "Stylus speed",
            Row::Language => "Language",
            Row::Halburn => "President Halburn",
            Row::Woman => "Woman in pink",
            Row::Quit => "Quit game",
            Row::Screens => "Screens",
            Row::Swap => "Swap screens",
            Row::Scale => "Scale",
            Row::Display => "Display",
            Row::WindowSize => "Window size",
            Row::FullscreenMode => "Monitor",
            Row::AutoSwap => "Auto swap (touch)",
            Row::Resolution => "3D resolution",
            Row::Antialiasing => "Antialiasing",
            Row::SmoothTextures => "Smooth textures",
            Row::DetailedRobos => "Detailed Robos",
            Row::Widescreen => "Widescreen",
            Row::CameraPull => "Camera distance",
            Row::Hud => "HUD (16:9)",
            Row::HudOpacity => "HUD opacity",
            Row::HudSize => "HUD size",
            Row::LabelSize => "P1/P2 size",
            Row::HudHidden => "Hide HUD",
            Row::HudItem(k) => HUD_ITEM_NAMES[k],
            Row::SurviveRobo => SURVIVE_ROBO,
            Row::SurviveScore => SURVIVE_SCORE,
            Row::MapHud => "Map info (Y)",
            Row::MapHudRobo => "Y shows Robo",
            Row::MapEdges => "Extend map edges",
            Row::ClassBadges => "Class badges",
            Row::GainNotice => "Star gain notice",
            Row::WideIn(part) => part.name(),
            Row::FrameRate => "Frame rate",
            Row::FpsCounter => "FPS counter",
            Row::Vsync => "VSync",
            Row::Volume => "Volume",
            Row::Music => "Music",
            Row::Effects => "Sound effects",
            Row::Smoothing => "Smooth sound",
            Row::AudioDevice => "Output device",
            Row::Bind(_) => "",
            Row::ResetKeys => "Reset",
        };
        name.to_owned()
    }
}

/// L'aide d'un réglage (dans l'onglet `tab`, d'après les réglages `settings`).
fn help(row: Row, tab: Tab, settings: &Enhancements) -> String {
    let keyboard = tab == Tab::Keys;
    let text = match row {
        Row::Autosave => {
            "Day: at each new story day, a copy of your game is written next to your save file. \
             5 to 30: a copy every 5 to 30 minutes of play instead, in one file rewritten each \
             time. Your own save is never touched."
        }
        Row::SkipIntro => {
            "Goes straight to the main menu, without the logos, the opening movie and the title \
             screen."
        }
        Row::QuickStart => {
            "Opens your latest save, without the file select screen. Turn it off to choose a file \
             again."
        }
        Row::FastForward => {
            "How much faster the game runs while fast forward is on (F5, or L2 on a pad). \
             The sound is muted meanwhile."
        }
        Row::Rumble => {
            "The pad vibrates like the DS Rumble Pak: when your Robo fires and when it is hit."
        }
        Row::StylusSpeed => {
            "How fast the right stick moves the stylus arrow. Max: slow when tilted a little, \
             very fast when pushed all the way, like a real stylus."
        }
        Row::Language if settings.europe.is_none() => {
            "Other languages need the Europe ROM of the game: cra-europe.nds next to the USA \
             ROM, or its path as europe_rom in reglages.toml."
        }
        Row::Language => {
            "The language of the texts and pictures, taken from the Europe ROM. It changes as \
             soon as you are free on the map, or on the title screen. A: the list of languages."
        }
        Row::Halburn | Row::Woman if settings.europe.is_none() => {
            "Needs the Europe ROM of the game: cra-europe.nds next to the USA ROM, or its path as \
             europe_rom in reglages.toml."
        }
        Row::Halburn => {
            "President Halburn looks like his portrait on the map, as in the Europe version. Off: the \
             USA version, where he has the looks of his butler."
        }
        Row::Woman => {
            "The woman in pink you meet on the map wears her hair long, as in the Europe version. Off: \
             the USA version, with pigtails."
        }
        Row::Quit => "Closes Hadron. Save in the game first!",
        Row::Screens => "How the two DS screens are laid out in the window (also F4).",
        Row::Swap => "Shows the bottom screen in place of the top one, and the other way round.",
        Row::AutoSwap => {
            "With a single screen or Large + small: the touch screen comes forward in the \
             scenes played with the stylus."
        }
        Row::Scale => {
            "Pixel perfect: every DS pixel keeps the same size, with black borders. \
             Fit: the screens fill the window."
        }
        Row::Display => {
            "Windowed: a window you can move and resize. Borderless: a window that covers the \
             whole monitor, at its own resolution; switching to another program is instant. \
             Fullscreen: Hadron takes the monitor, at the resolution of Monitor. F11 \
             switches between a window and borderless."
        }
        Row::WindowSize if settings.display != Display::Windowed => {
            "Only for Windowed display: the size of the window."
        }
        Row::WindowSize => {
            "The size of the window. Auto: chosen to fit your monitor when Hadron opens (you \
             can still resize it). x1 to x5: the DS screens that many times bigger."
        }
        Row::FullscreenMode if settings.display != Display::Fullscreen => {
            "Only for Fullscreen display: the resolution and refresh rate of the monitor."
        }
        Row::FullscreenMode => {
            "The resolution and refresh rate the monitor switches to. Native: its own \
             resolution, at its highest refresh rate. A: the list of your monitor's modes."
        }
        Row::Resolution => {
            "DS: the 3D is drawn exactly like on the console. x2 to x6: your graphics card \
             redraws the 3D that many times finer. The 2D (HUD, menus, backgrounds) stays as \
             on the DS. The game itself does not change."
        }
        Row::Antialiasing if !settings.hd() => {
            "Needs a 3D resolution above DS. In DS quality, the console already smooths the \
             edges of its 3D in its own way."
        }
        Row::Antialiasing => {
            "Smooths the jagged edges of the 3D (4 samples per pixel). Asks more of your \
             graphics card."
        }
        Row::SmoothTextures | Row::DetailedRobos if !settings.hd() => {
            "Needs a 3D resolution above DS."
        }
        Row::DetailedRobos => {
            "In battle, the Robos and their weapons are drawn with their finer Garage models, hands \
             included. Off: the simpler battle models of the DS. The fight itself does not change."
        }
        Row::SmoothTextures => {
            "The pictures laid on the 3D (Robos, arenas) are softened instead of showing their big \
             square pixels. Off: sharp pixels, as on the DS."
        }
        Row::Widescreen => {
            "The game in 16:9, on a single wide screen. If the 3D resolution (VIDEO) is on DS, it goes up \
             to x2. It works in a window; to fill a 16:9 monitor, choose Borderless or Fullscreen in VIDEO, \
             Display. Below, choose screen by screen: 16:9, or the two DS screens."
        }
        Row::WideIn(_) if !settings.wide() => "Turn Widescreen on first, at the top of this tab.",
        Row::WideIn(part) => match part {
            WidePart::Map => {
                "On: the adventure map in 16:9; HUD, Map info chooses where your information is shown. Off: the two DS screens."
            }
            WidePart::Battles => {
                "On: the battles in 16:9, with the screen before them, their results, Test Fire and the demos; HUD chooses their gauges. Off: the two DS screens."
            }
            WidePart::Notes => {
                "On: Notes and its Mission Battle screen on a single wide screen. Off: the two DS screens, as on the console."
            }
            WidePart::FreeBattle => {
                "On: the Free Battle screens (Robos, rules, arena) on a single wide screen. Off: the two DS screens. Its battles follow Battles."
            }
            WidePart::Arcade => {
                "On: the choice of the course and the results of the Arcade on a single wide screen. Off: the two DS screens. Its battles follow Battles."
            }
            WidePart::Dungeon => {
                "On: the stairs of the Dungeon Arena on a single wide screen. Off: the two DS screens. Its battles follow Battles."
            }
            WidePart::Title => {
                "On: the logos, the opening movie, the title screen, its menus and Erase Data on a single wide screen. Off: the two DS screens."
            }
            WidePart::Files => {
                "On: your saves on the card of each game, on a single wide screen. Off: a simple list. Only if Hadron is started with several save files."
            }
            WidePart::Films => {
                "On: the movies of the story in one piece, over the full height, with black sides. Off: the two DS screens, placed as in VIDEO, Screens."
            }
            WidePart::Credits => {
                "On: the staff credits and the last screen of the story on a single wide screen. Off: the two DS screens."
            }
            _ => {
                "On: this screen on a single wide screen. Off: the two DS screens, as on the console."
            }
        },
        Row::CameraPull => {
            "In battle, the camera steps back along its own line of sight: you see more of the \
             arena. 100%: as on the DS. The game itself does not change."
        }
        Row::Hud | Row::LabelSize | Row::HudHidden if !settings.wide_in(WidePart::Battles) => {
            "Needs Widescreen, and Battles on in the 16:9 tab: the HUD is drawn in the wide image."
        }
        Row::MapHud | Row::MapHudRobo | Row::MapEdges | Row::ClassBadges | Row::GainNotice
            if !settings.wide_in(WidePart::Map) =>
        {
            "Needs Widescreen, and Adventure map on in the 16:9 tab."
        }
        Row::HudHidden => {
            "In battle: no interface at all, whatever the layout: the top screen alone, without \
             gauges, labels or counters. The announcements (READY, KO) and the pause menu stay."
        }
        Row::LabelSize => {
            "In battle: the size of the P1 and P2 labels (HP and endurance) of the Robos. 100%: as \
             on the DS."
        }
        // Le mode choisi, décrit (avis du développeur : chacun le sien, qui change avec la
        // croix).
        Row::Hud => match settings.hud {
            crate::hud_wide::HudStyle::Band => {
                "Band: the top screen alone, with a thin band under the arena holding all the gauges. The arena is seen a little wider, so the whole 16:9 screen is filled."
            }
            crate::hud_wide::HudStyle::BandOver => {
                "Band over: the same band, laid over the bottom of the arena; its background lets the arena show through (HUD opacity)."
            }
            crate::hud_wide::HudStyle::Column => {
                "Column: hexagons on the left side of the arena, the Soulboost gauge as a decagon below them, then the speed. Each part can be hidden; HUD size shrinks it."
            }
            crate::hud_wide::HudStyle::Plates => {
                "Plates: slanted plates along the bottom, like the P1/P2 labels: gun, bomb, pod, Soulboost, and the speed on the right. Each part can be hidden; HUD size shrinks them."
            }
        },
        Row::HudOpacity => "How opaque the backgrounds of the HUD are (band, hexagons, plates).",
        Row::MapHud => match settings.map_hud {
            crate::map_hud::MapHud::Top => {
                "Top: on the 16:9 adventure map, Y shows or hides a thin strip along the top: name, rank, level, Soulboost, stars and money; and, if chosen, your Robo in a window."
            }
            crate::map_hud::MapHud::Bottom => {
                "Bottom: on the 16:9 adventure map, Y shows or hides a soft dark fade along the bottom: name, rank, level, Soulboost, stars and money; and, if chosen, your Robo in a small frame."
            }
        },
        Row::MapEdges => {
            "Where the DS never shows the map's sides, the wider view continues the ground, \
             paths and walls with the map's own tiles, instead of the empty background."
        }
        Row::ClassBadges => {
            "The class badges in the map's 16:9 displays (the strip, the fade, the class screen, \
             the star gain notice): the game's own, or redrawn. The DS bottom screen keeps the game's."
        }
        Row::GainNotice => {
            "After a battle, on the map in 16:9: a small box shows the stars won, your class, \
             your level and the way to the next one. Never at the 9,999 star cap."
        }
        Row::MapHudRobo => {
            "Y also shows your Robo: in a window with the top strip, in a small frame with the bottom fade. Off: Y shows the information alone."
        }
        Row::HudSize | Row::HudItem(_) if !hud_items_apply(settings) => {
            "Only for the Column and Plates HUDs."
        }
        Row::HudSize => "The size of the Column and Plates HUDs; they stay in their corner.",
        Row::SurviveRobo | Row::SurviveScore if !survive_rows_apply(settings) => {
            "Needs Widescreen, and Battles on in the 16:9 tab: the HUD is drawn in the wide image."
        }
        Row::SurviveRobo => {
            "In the Dungeon Arena, also shows your gun, bomb, pod and speed. Off: hidden, as on the console; the Soulboost gauge stays."
        }
        Row::SurviveScore => {
            "In the Dungeon Arena, shows your wins and your reward during the fight: in the band, or at the top left with Column and Plates."
        }
        Row::HudItem(_) => "Shows or hides this part of the HUD; the others close up.",
        Row::FrameRate if !settings.hd() => {
            "Images per second. 30: like the DS. 60: an extra image between two game frames, \
             so the moves slide smoothly; shown one game frame later. In DS quality, 60 at \
             most: each extra image is drawn by your processor, like the console's 3D. Above \
             (up to 240, or Unlimited) needs a 3D resolution above DS."
        }
        Row::FrameRate => {
            "Images per second. 30: like the DS. 60 to 240: extra images between two game \
             frames, so the moves slide smoothly; shown one game frame later. Unlimited: as many \
             as your computer can draw. The game itself keeps its speed. Your monitor must show \
             that many images (or turn VSync off)."
        }
        Row::FpsCounter => {
            "Top right of the top screen. FPS: the game images shown each second, in-between \
             ones included (30 is the DS's own). ms: the time Hadron spends to prepare each \
             image of the window, in milliseconds."
        }
        Row::Vsync => {
            "On: each image waits for your monitor to refresh, without tearing. Off: images are \
             shown as soon as they are ready, even more than the monitor refreshes, with some \
             tearing; uses more power."
        }
        Row::Volume => "The volume of everything.",
        Row::Music => "The volume of the music.",
        Row::Effects => "The volume of the sound effects and voices.",
        Row::Smoothing => {
            "Blends the sound samples, softer than the grain of the DS sound chip. Sinc: the \
             clearest, closest to the recorded instruments. The music itself does not change."
        }
        Row::AudioDevice => {
            "The speakers or headphones the sound goes to. Default: the one your system uses. \
             A: the list of your outputs."
        }
        Row::Bind(_) if keyboard => {
            "Press A, then the key for this DS button. Esc cancels. A key already used swaps \
             places."
        }
        Row::Bind(_) => {
            "Press A, then the pad button for this DS button. A button already used swaps \
             places."
        }
        Row::ResetKeys if keyboard => "Puts back the default keys.",
        Row::ResetKeys => "Puts back the default pad buttons.",
    };
    text.to_owned()
}

/// La largeur d'un texte dans la police, en pixels.
fn text_width(font: &hadron_formats::Font, text: &str) -> usize {
    text.chars()
        .map(|c| {
            let w = font.width(font.index(c as u16));
            (i32::from(w.left) + i32::from(w.glyph) + 1).max(0) as usize
        })
        .sum()
}

/// Ce que montre un tableau : sa loupe (0 fermé, [`OPENING`] grand ouvert), la barre sous le
/// titre (les noms des onglets et l'onglet ouvert ; un seul nom : une ligne de titre, sans L ni
/// R), ses lignes (texte, valeur), la ligne choisie, le compteur des tours (animations).
pub struct Board<'a> {
    pub counter: i32,
    pub tabs: &'a [&'a str],
    pub tab: usize,
    pub rows: &'a [(&'a str, &'a str)],
    /// Les lignes que la croix règle (une petite flèche de chaque côté de leur valeur) ; vide :
    /// aucune.
    pub arrows: &'a [bool],
    pub cursor: usize,
    pub time: u32,
}

/// Colle le tableau `board`, dessiné avec `art`, sur l'image du haut `top` (RGBA, 256 × 192) ;
/// rien quand il est fermé. Le menu des réglages et l'écran des emplacements de sauvegarde.
pub fn draw_board(art: &MenuArt, board: &Board, top: &mut [u8]) {
    if board.counter == 0 {
        return;
    }
    let (sprite_colors, key, title, art) = (&art.sprite_colors, art.key, &art.title, &art.pause);
    // Le fond : les tuiles du tableau à l'octet 0, sa carte au bloc 3 ; ses couleurs dans les
    // 128 dernières des fonds, comme en combat ; la couleur 0, celle du fond, est `key`.
    let mut bg_vram = vec![0u8; 0x10000];
    bg_vram[..art.bg_tiles.len()].copy_from_slice(&art.bg_tiles);
    let map = &art.maps[2];
    let at = PAUSE_MAPS_AT[0];
    bg_vram[at..at + map.len()].copy_from_slice(map);
    // « PAUSE » effacé : le noir du tableau à sa place.
    for row in PAUSE_TITLE.0 {
        for column in PAUSE_TITLE.1.clone() {
            bg_vram[at + row * 32 + column] = BLACK_TILE;
        }
    }
    let mut palette = vec![0u8; 0x400];
    let mut put = |i: usize, c: u16| palette[2 * i..2 * i + 2].copy_from_slice(&c.to_le_bytes());
    put(0, key);
    for (i, &c) in art.bg_colors.iter().enumerate().skip(128) {
        put(i, c);
    }
    for (i, &c) in sprite_colors.iter().enumerate() {
        put(256 + i, c);
    }
    for (i, &c) in art.text_colors.iter().enumerate() {
        put(256 + 14 * 16 + i, c);
    }
    // Les sprites : le texte (OAM 0 et suivantes), puis les cellules du menu.
    // 32 Kio (le moteur A en a jusqu'à 256) : la barre des onglets et la liste dépassent les 16
    // Kio du haut des combats (`TOP_OBJ_VRAM_SIZE`).
    let mut obj_vram = vec![0u8; 2 * TOP_OBJ_VRAM_SIZE];
    let end = (PAUSE_TILES_AT + art.tiles.len()).min(obj_vram.len());
    obj_vram[PAUSE_TILES_AT..end].copy_from_slice(&art.tiles[..end - PAUSE_TILES_AT]);
    let mut oam = Oam::default();
    if board.counter == OPENING {
        let text = pause_menu::write_tabbed(
            art,
            board.tabs,
            board.tab,
            board.rows,
            board.cursor,
            &mut obj_vram,
        );
        for (entry, attributes) in oam.entries.iter_mut().zip(&text) {
            entry[..3].copy_from_slice(attributes);
        }
        oam.begin(TOP_FIRST, TOP_COUNT);
        let cells = pause_menu::tabbed_cells(art, board.rows.len(), board.cursor, board.time);
        oam.draw_shifted_cells(&art.cells, &cells, pause_menu::CELL_TILE_OFFSET);
        oam.finish();
    }
    let mut registers = Registers {
        dispcnt: DISPCNT,
        ..Registers::default()
    };
    registers.bgcnt[3] = BG3CNT;
    registers.affine[1] = crate::ending::frame_opening(board.counter, OPENING);
    let oam = oam.to_bytes();
    let image = Engine {
        unit: Unit::A,
        enabled: true,
        registers,
        memory: Memory {
            palette: &palette,
            oam: &oam,
            bg_vram: &bg_vram,
            obj_vram: &obj_vram,
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8();
    let key = rgba8(key);
    for (mine, game) in image
        .as_chunks::<4>()
        .0
        .iter()
        .zip(top.as_chunks_mut::<4>().0)
    {
        if mine[..3] != key {
            game.copy_from_slice(mine);
        }
    }
    // Les boutons L et R de la barre, s'il y a des onglets à tourner (tableau grand ouvert).
    if board.counter == OPENING && board.tabs.len() > 1 {
        draw_shoulder(top, &art.font, true);
        draw_shoulder(top, &art.font, false);
    }
    // Les petites flèches des valeurs que la croix règle (tableau grand ouvert).
    if board.counter == OPENING {
        for (r, (_, value)) in board.rows.iter().enumerate() {
            if board.arrows.get(r) == Some(&true) {
                let (left, right, y) = pause_menu::tabbed_value_at(art, r, value);
                draw_side_arrows(top, left, right, y, r == board.cursor);
            }
        }
    }
    // « SYSTEM », tableau grand ouvert (il ne suit pas la loupe).
    if board.counter == OPENING {
        let (w, h, pixels) = title;
        let (x0, y0) = (TITLE_CENTER.0 - w / 2, TITLE_CENTER.1 - h / 2);
        for (i, pixel) in pixels.iter().enumerate() {
            if pixel[3] != 0 {
                let at = 4 * ((y0 + i / w) * 256 + x0 + i % w);
                top[at..at + 4].copy_from_slice(pixel);
            }
        }
    }
}

/// La ligne de la barre des onglets sur l'écran (son rectangle de texte commence à `0x2F`, la
/// case de la police deux lignes plus bas) et les places des boutons L et R, aux deux bouts.
const SHOULDER_Y: usize = 0x2F;
const SHOULDER_X: [usize; 2] = [31, 210];
/// Les couleurs des boutons : comme les boutons B et A des aides du jeu (gris clair, lettre
/// sombre), un filet plus sombre ; la flèche dans le cyan des bords du tableau.
const KEYCAP: [u8; 4] = [206, 210, 222, 255];
const KEYCAP_EDGE: [u8; 4] = [104, 112, 132, 255];
const KEYCAP_INK: [u8; 4] = [36, 40, 56, 255];
/// Les petites flèches des valeurs : le jaune des choix du jeu sur la ligne choisie, un gris
/// clair ailleurs.
const ARROW_CHOSEN: [u8; 4] = [248, 224, 64, 255];
const ARROW_OTHER: [u8; 4] = [168, 176, 192, 255];
/// Le haut des flèches sous le haut de la ligne (le milieu des lettres), et leur écart au texte.
const ARROW_DY: i32 = 5;
const ARROW_GAP: i32 = 3;

/// Une petite flèche ◄ avant la valeur écrite de `left` à `right`, et ► après (3 × 5 pixels),
/// sur la ligne dont le haut est `y`.
fn draw_side_arrows(top: &mut [u8], left: i32, right: i32, y: i32, chosen: bool) {
    let ink = if chosen { ARROW_CHOSEN } else { ARROW_OTHER };
    for dy in 0..5i32 {
        // La pointe au milieu : 1 pixel, puis 2, puis 3 au centre.
        let reach = 2 - (dy - 2).abs();
        for dx in 0..=reach {
            // La base contre le texte, la pointe vers le dehors : ◄ à gauche, ► à droite.
            for x in [left - ARROW_GAP - 1 - dx, right + ARROW_GAP + dx] {
                let (x, y) = (x, y + ARROW_DY + dy);
                if (0..256).contains(&x) && (0..192).contains(&y) {
                    let at = 4 * (y as usize * 256 + x as usize);
                    top[at..at + 4].copy_from_slice(&ink);
                }
            }
        }
    }
}
const ARROW: [u8; 4] = [96, 206, 222, 255];

/// Dessine le bouton L (`left`) ou R sur l'image du haut `top` : un bouton aux coins arrondis
/// (15 × 13), sa lettre dans la police du jeu, en gras (chaque pixel doublé à sa droite), et
/// une flèche vers l'extérieur.
fn draw_shoulder(top: &mut [u8], font: &hadron_formats::Font, left: bool) {
    let (w, h) = (15usize, 13usize);
    let x0 = SHOULDER_X[usize::from(!left)];
    let mut put = |x: usize, y: usize, c: [u8; 4]| {
        if x < 256 && y < 192 {
            let at = 4 * (y * 256 + x);
            top[at..at + 4].copy_from_slice(&c);
        }
    };
    for y in 0..h {
        for x in 0..w {
            let corner = (x == 0 || x == w - 1) && (y == 0 || y == h - 1);
            if corner {
                continue;
            }
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            put(
                x0 + x,
                SHOULDER_Y + y,
                if edge { KEYCAP_EDGE } else { KEYCAP },
            );
        }
    }
    // La lettre : ses pixels allumés, centrés dans le bouton.
    let index = font.index(if left { 'L' } else { 'R' } as u16);
    let (cw, ch) = (u32::from(font.cell_width), u32::from(font.cell_height));
    let lit: Vec<(u32, u32)> = (0..ch)
        .flat_map(|y| (0..cw).map(move |x| (x, y)))
        .filter(|&(x, y)| font.pixel(index, x, y) != 0)
        .collect();
    if let (Some(x_min), Some(x_max), Some(y_min), Some(y_max)) = (
        lit.iter().map(|p| p.0).min(),
        lit.iter().map(|p| p.0).max(),
        lit.iter().map(|p| p.1).min(),
        lit.iter().map(|p| p.1).max(),
    ) {
        // Une colonne de plus pour le gras.
        let dx = x0 + (w - (x_max - x_min + 2) as usize) / 2;
        let dy = SHOULDER_Y + (h - (y_max - y_min + 1) as usize) / 2;
        for (x, y) in lit {
            let (px, py) = (dx + (x - x_min) as usize, dy + (y - y_min) as usize);
            put(px, py, KEYCAP_INK);
            put(px + 1, py, KEYCAP_INK);
        }
    }
    // La flèche : un triangle de 3 colonnes, pointe vers l'extérieur.
    for k in 0..3usize {
        let x = if left { x0 - 2 - k } else { x0 + w + 1 + k };
        let half = 2 - k;
        let mid = SHOULDER_Y + h / 2;
        for y in mid - half..=mid + half {
            put(x, y, ARROW);
        }
    }
}

/// Le fond de l'écran du bas de System (RGBA, 256 × 192) : la scène System posée comme au jeu,
/// puis son seul BG3 dessiné (`DISPCNT` : les couches 0 à 2 et les sprites éteints).
fn system_background(rom: &Rom) -> anyhow::Result<Vec<u8>> {
    let mut scene = crate::system_scene::SystemScene::new(
        hadron_sim::options::SystemScreen::new(0, 0, 0, false),
        &hadron_assets::load_system_top(rom)?,
        hadron_assets::load_system_obj(rom)?,
        hadron_assets::load_system_texts(rom)?,
        hadron_assets::load_system_bottom(rom)?,
        hadron_assets::load_system_obj_down(rom)?,
    );
    scene.bottom.dispcnt = (scene.bottom.dispcnt & !0x1F00) | (1 << 11);
    Ok(crate::system_scene::bottom_image(&scene.bottom, 0))
}

/// Une cellule de l'écran System (`(numéro, x, y)` : le titre « SYSTEM », l'icône de la clé),
/// dessinée seule et rognée : largeur, hauteur, pixels RGBA (alpha 0 : rien).
fn system_cell(
    rom: &Rom,
    (n, x, y): (usize, i32, i32),
) -> anyhow::Result<(usize, usize, Vec<[u8; 4]>)> {
    let obj = hadron_assets::load_system_obj(rom)?;
    let cell = obj
        .cells
        .cells
        .get(n)
        .context("titre SYSTEM : cellule absente")?;
    let mut oam = Oam::default();
    oam.begin(0, 128);
    oam.draw_cell(cell, x, y);
    oam.finish();
    let oam = oam.to_bytes();
    let ext: Vec<u8> = obj.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
    // Le fond (couleur 0) : une couleur que le titre n'a pas.
    let key = (1..0x8000)
        .find(|c| obj.palette.iter().all(|p| p & 0x7FFF != *c))
        .context("titre SYSTEM : aucune couleur libre pour le fond")?;
    let mut palette = vec![0u8; 0x400];
    palette[..2].copy_from_slice(&key.to_le_bytes());
    // Affichage normal, sprites 1D par 128 octets, palettes étendues des sprites.
    let registers = Registers {
        dispcnt: (1 << 31) | (2 << 20) | (1 << 16) | (1 << 12) | (1 << 4),
        ..Registers::default()
    };
    let image = Engine {
        unit: Unit::B,
        enabled: true,
        registers,
        memory: Memory {
            palette: &palette,
            oam: &oam,
            bg_vram: &[],
            obj_vram: &obj.tiles,
            bg_ext_palettes: &[],
            obj_ext_palettes: &ext,
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8();
    let key = rgba8(key);
    let lit = |x: usize, y: usize| image[4 * (y * 256 + x)..][..3] != key;
    let rows: Vec<usize> = (0..192).filter(|&y| (0..256).any(|x| lit(x, y))).collect();
    let columns: Vec<usize> = (0..256).filter(|&x| (0..192).any(|y| lit(x, y))).collect();
    let (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) =
        (rows.first(), rows.last(), columns.first(), columns.last())
    else {
        anyhow::bail!("titre SYSTEM : rien de dessiné");
    };
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let pixels = (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = &image[4 * (y * 256 + x)..][..4];
            if p[..3] == key {
                [0; 4]
            } else {
                [p[0], p[1], p[2], 255]
            }
        })
        .collect();
    Ok((w, h, pixels))
}

/// Une couleur BGR555 telle que le moteur 2D la rend en 8 bits par canal (6 bits par `c << 1`,
/// puis `(c << 2) | (c >> 4)`).
fn rgba8(color: u16) -> [u8; 3] {
    let eight = |c: u16| {
        let six = (c & 0x1F) << 1;
        ((six << 2) | (six >> 4)) as u8
    };
    [eight(color), eight(color >> 5), eight(color >> 10)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un tour avec `held`, puis un tour les mains libres (un appui franc).
    fn press(m: &mut SettingsMenu, s: &mut Enhancements, held: Buttons) -> Action {
        let action = m.tour(held, s);
        m.tour(Buttons::NONE, s);
        action
    }

    /// Le curseur amené sur la ligne `row` de l'onglet ouvert, à la croix (les lignes sont
    /// rangées par usage : les tests les cherchent par leur nom).
    fn go(m: &mut SettingsMenu, s: &mut Enhancements, row: Row) {
        let at = (TABS[m.tab].rows().iter())
            .position(|&r| r == row)
            .expect("ligne de l'onglet");
        while m.cursor != at {
            let step = if m.cursor < at {
                Buttons::DOWN
            } else {
                Buttons::UP
            };
            press(m, s, step);
        }
    }

    #[test]
    fn opens_changes_settings_and_closes() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        // La loupe : cinq tours, sans touches.
        for _ in 0..OPENING {
            assert_eq!(m.tour(Buttons::A, &mut s), Action::Nothing);
        }
        m.tour(Buttons::NONE, &mut s);
        go(&mut m, &mut s, Row::Autosave);
        // GAME : Autosave. A ne change pas une valeur (il n'ouvre que les listes déroulantes et
        // ne lance que les actions) ; la croix, si, et tenue elle ne répète pas.
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
        assert!(!s.autosave);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert_eq!((s.autosave, s.autosave_minutes), (true, 0), "Day");
        assert_eq!(m.tour(Buttons::RIGHT, &mut s), Action::Changed);
        assert_eq!(m.tour(Buttons::RIGHT, &mut s), Action::Nothing);
        assert_eq!((s.autosave, s.autosave_minutes), (true, 5), "5");
        m.tour(Buttons::NONE, &mut s);
        // À gauche : Day, Off, puis le bout de la liste (30) ; à droite, Off de nouveau.
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!((s.autosave, s.autosave_minutes), (true, 0), "Day");
        press(&mut m, &mut s, Buttons::LEFT);
        assert!(!s.autosave);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!((s.autosave, s.autosave_minutes), (true, 30), "30");
        press(&mut m, &mut s, Buttons::RIGHT);
        assert!(!s.autosave);
        // R : VIDEO, sur sa première ligne.
        press(&mut m, &mut s, Buttons::DOWN);
        press(&mut m, &mut s, Buttons::R);
        assert_eq!((TABS[m.tab], m.cursor), (Tab::Video, 0));
        go(&mut m, &mut s, Row::Screens);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert_eq!(s.screens, Layout::SideBySide);
        assert_eq!(press(&mut m, &mut s, Buttons::LEFT), Action::Changed);
        assert_eq!(s.screens, Layout::Stacked);
        go(&mut m, &mut s, Row::Swap);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert!(s.swap_screens);
        // R, trois fois : 16:9, HUD, puis AUDIO ; le volume descend par dix, borné à 0 et 100.
        press(&mut m, &mut s, Buttons::R);
        assert_eq!(TABS[m.tab], Tab::Wide);
        press(&mut m, &mut s, Buttons::R);
        assert_eq!(TABS[m.tab], Tab::Hud);
        press(&mut m, &mut s, Buttons::R);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert_eq!(s.volume, 100);
        press(&mut m, &mut s, Buttons::LEFT);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.volume, 80);
        press(&mut m, &mut s, Buttons::DOWN);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!((s.music_volume, s.effects_volume), (90, 100));
        // R en boucle (KEYS, PAD, puis GAME), puis L : de GAME on revient à PAD.
        press(&mut m, &mut s, Buttons::R);
        press(&mut m, &mut s, Buttons::R);
        press(&mut m, &mut s, Buttons::R);
        assert_eq!(TABS[m.tab], Tab::Game);
        press(&mut m, &mut s, Buttons::L);
        assert_eq!(TABS[m.tab], Tab::Pad);
        press(&mut m, &mut s, Buttons::R);
        go(&mut m, &mut s, Row::SkipIntro);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert!(s.skip_intro);
        // L'accélération : ×2, ×4, ×8, puis ×2 ; à gauche, l'inverse.
        go(&mut m, &mut s, Row::FastForward);
        let mut factors = Vec::new();
        for _ in 0..3 {
            press(&mut m, &mut s, Buttons::RIGHT);
            factors.push(s.fast_forward);
        }
        assert_eq!(factors, [4, 8, 2]);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.fast_forward, 8);
        go(&mut m, &mut s, Row::Rumble);
        // La vibration : éteinte → faible → moyenne → forte → éteinte ; à gauche, l'inverse.
        let mut rumble = Vec::new();
        for _ in 0..4 {
            press(&mut m, &mut s, Buttons::RIGHT);
            rumble.push((s.rumble, s.rumble_strength));
        }
        assert_eq!(rumble, [(true, 1), (true, 2), (true, 3), (false, 3)]);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!((s.rumble, s.rumble_strength), (true, 3));
        // La vitesse du stylet : normale → rapide → très rapide → maximum → lente ; à gauche,
        // l'inverse.
        go(&mut m, &mut s, Row::StylusSpeed);
        let mut speeds = Vec::new();
        for _ in 0..4 {
            press(&mut m, &mut s, Buttons::RIGHT);
            speeds.push(s.stylus_speed);
        }
        assert_eq!(speeds, [3, 4, 5, 1]);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.stylus_speed, 5);
        // La langue : la liste déroulante seule. Sans la ROM Europe, A refusé ; la croix ne la
        // change jamais.
        go(&mut m, &mut s, Row::Language);
        m.take_sounds();
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
        assert_eq!((m.picking, m.take_sounds()), (None, vec![SOUND_BACK]));
        s.europe = Some("cra-europe.nds".into());
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        assert_eq!(press(&mut m, &mut s, Buttons::LEFT), Action::Nothing);
        assert_eq!(s.language, crate::enhancements::Language::English);
        // A : la liste, sur la langue en vigueur ; la croix choisit sans rien changer, B revient,
        // A prend.
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
        assert_eq!(m.picking, Some((0, 0)));
        press(&mut m, &mut s, Buttons::DOWN);
        assert_eq!(s.language, crate::enhancements::Language::English);
        press(&mut m, &mut s, Buttons::B);
        assert_eq!(m.picking, None);
        assert_eq!(s.language, crate::enhancements::Language::English);
        press(&mut m, &mut s, Buttons::A);
        press(&mut m, &mut s, Buttons::DOWN);
        press(&mut m, &mut s, Buttons::DOWN);
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Changed);
        assert_eq!(s.language, crate::enhancements::Language::German);
        // Rouverte : sur l'allemand.
        press(&mut m, &mut s, Buttons::A);
        assert_eq!(m.picking, Some((2, 0)));
        press(&mut m, &mut s, Buttons::B);
        go(&mut m, &mut s, Row::Quit);
        // Une confirmation, sur « rester » : A y reste, B aussi ; bas puis A quitte.
        for stay in [Buttons::A, Buttons::B] {
            assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
            assert_eq!(m.picking, Some((0, 0)));
            assert_eq!(press(&mut m, &mut s, stay), Action::Nothing);
            assert_eq!(m.picking, None);
        }
        press(&mut m, &mut s, Buttons::A);
        press(&mut m, &mut s, Buttons::DOWN);
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Quit);
        // B ferme ; la loupe se referme en cinq tours.
        press(&mut m, &mut s, Buttons::B);
        assert!(m.active());
        for _ in 0..OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        assert!(!m.active());
    }

    /// Start ferme le menu, comme B (il l'ouvre sur la carte, `map_app`).
    #[test]
    fn start_closes_the_menu() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        m.take_sounds();
        press(&mut m, &mut s, Buttons::START);
        assert_eq!(m.take_sounds(), [SOUND_CLOSE]);
        for _ in 0..OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        assert!(!m.active());
    }

    #[test]
    fn keys_are_rebound_and_the_list_scrolls() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        // L depuis GAME : PAD, sur A ; un bouton de manette l'y prend (une palette), une touche
        // du clavier annule.
        press(&mut m, &mut s, Buttons::L);
        assert_eq!(TABS[m.tab], Tab::Pad);
        press(&mut m, &mut s, Buttons::A);
        let r2 = PadButton::Named(gilrs::Button::RightTrigger2);
        assert_eq!(m.bind_pad(r2, &mut s), Action::Nothing, "réservé");
        let paddle = PadButton::Paddle { paddle: 1 };
        assert_eq!(m.bind_pad(paddle, &mut s), Action::Changed);
        assert_eq!(s.bindings.pad[0], paddle);
        m.tour(Buttons::NONE, &mut s);
        press(&mut m, &mut s, Buttons::A);
        assert_eq!(m.bind_key(KeyCode::KeyL, &mut s), Action::Nothing);
        assert!(!m.waiting(), "le clavier annule dans PAD");
        assert_eq!(s.bindings.keyboard(KeyCode::KeyL), None);
        // L : KEYS, sur A.
        press(&mut m, &mut s, Buttons::L);
        assert_eq!(TABS[m.tab], Tab::Keys);
        press(&mut m, &mut s, Buttons::A);
        assert!(m.waiting());
        // Pendant l'attente, les touches de la DS ne font rien ; une touche réservée est
        // refusée ; L prend la place.
        assert_eq!(press(&mut m, &mut s, Buttons::DOWN), Action::Nothing);
        assert_eq!(m.bind_key(KeyCode::F1, &mut s), Action::Nothing);
        assert_eq!(m.bind_key(KeyCode::KeyL, &mut s), Action::Changed);
        assert!(!m.waiting());
        assert_eq!(s.bindings.keyboard(KeyCode::KeyL), Some(Buttons::A));
        // La touche tenue au moment de la prise ne compte pas comme un appui.
        assert_eq!(m.tour(Buttons::A, &mut s), Action::Nothing);
        assert!(!m.waiting());
        m.tour(Buttons::NONE, &mut s);
        // Treize lignes pour douze places : la liste suit le curseur jusqu'à « Reset keys ».
        for _ in 0..12 {
            press(&mut m, &mut s, Buttons::DOWN);
        }
        assert_eq!((m.cursor, m.scroll), (12, 1));
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Changed);
        // « Reset keys » : le clavier seul ; la palette de la manette reste.
        assert_eq!(s.bindings.keys, Bindings::default().keys);
        assert_eq!(s.bindings.pad[0], paddle);
        press(&mut m, &mut s, Buttons::UP);
        assert_eq!((m.cursor, m.scroll), (11, 1));
        for _ in 0..11 {
            press(&mut m, &mut s, Buttons::UP);
        }
        assert_eq!((m.cursor, m.scroll), (0, 0));
    }

    /// Une direction tenue, comme dans les listes du jeu : au premier tour, puis au 19ᵉ et
    /// tous les 3 tours ; la liste fait le tour au premier appui, plus pendant la répétition.
    #[test]
    fn a_held_direction_repeats_like_the_game_lists() {
        let mut repeat = Repeat::default();
        let (mut cursor, rows) = (0usize, 13usize);
        let mut moves = Vec::new();
        for _ in 0..30 {
            if move_cursor(&mut cursor, rows, Buttons::DOWN, &mut repeat) {
                moves.push(cursor);
            }
        }
        assert_eq!(moves, [1, 2, 3, 4, 5], "tours 0, 18, 21, 24, 27");
        // Relâchée puis rappuyée en haut de la liste : elle fait le tour vers la dernière ligne.
        cursor = 0;
        move_cursor(&mut cursor, rows, Buttons::NONE, &mut repeat);
        assert!(move_cursor(&mut cursor, rows, Buttons::UP, &mut repeat));
        assert_eq!(cursor, 12);
        // Tenue en haut pendant la répétition : elle s'arrête à la première ligne.
        cursor = 1;
        let mut repeat = Repeat::default();
        for _ in 0..40 {
            move_cursor(&mut cursor, rows, Buttons::UP, &mut repeat);
        }
        assert_eq!(cursor, 0);
    }

    /// La souris (13.2), sur la vraie toile et ses endroits : un bouton, une catégorie, une jauge,
    /// la liste des langues, le survol, le clic droit. Sans ROM, test ignoré.
    #[test]
    fn the_mouse_clicks_what_the_canvas_shows() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let art = MenuArt::load(&hadron_rom::Rom::from_bytes(bytes).expect("ROM")).expect("menu");
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        s.europe = Some("x".into());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        // Le milieu de l'endroit qui fait `hit`, sur la toile du moment.
        let spot = |m: &SettingsMenu, s: &Enhancements, wanted: &dyn Fn(&Hit) -> bool| {
            let (_, hits) = m.canvas(&art, s).expect("ouvert");
            let ([x, y, w, h], _) = *hits
                .iter()
                .rev()
                .find(|(_, hit)| wanted(hit))
                .expect("endroit");
            (x + w / 2, y + h / 2)
        };
        let click = |m: &mut SettingsMenu, s: &mut Enhancements, at: (i32, i32)| {
            let (_, hits) = m.canvas(&art, s).expect("ouvert");
            m.click(hit_at(&hits, at), at);
            m.tour(Buttons::NONE, s)
        };
        // « 10 » de la ligne Autosave (Off, Day, 5, 10…).
        let row_of = |row: Row| {
            TABS[0]
                .rows()
                .iter()
                .position(|&r| r == row)
                .expect("ligne")
        };
        let autosave = row_of(Row::Autosave);
        let at = spot(&m, &s, &|h| *h == Hit::Choice(autosave, 3));
        assert_eq!(click(&mut m, &mut s, at), Action::Changed);
        assert_eq!((s.autosave, s.autosave_minutes), (true, 10));
        // Le survol : la ligne sous le pointeur devient la ligne choisie.
        let at = spot(&m, &s, &|h| *h == Hit::Row(3));
        let (_, hits) = m.canvas(&art, &s).unwrap();
        m.hover(hit_at(&hits, at));
        assert_eq!(m.cursor, 3);
        // La langue : la boîte ouvre la liste, « Deutsch » la prend.
        let language = row_of(Row::Language);
        let at = spot(&m, &s, &|h| *h == Hit::Open(language));
        click(&mut m, &mut s, at);
        assert!(m.picking.is_some());
        let at = spot(&m, &s, &|h| *h == Hit::Pick(2));
        assert_eq!(click(&mut m, &mut s, at), Action::Changed);
        assert_eq!((m.picking, s.language), (None, Language::German));
        // Ailleurs qu'une liste ouverte : elle se referme sans rien changer.
        let at = spot(&m, &s, &|h| *h == Hit::Open(language));
        click(&mut m, &mut s, at);
        assert_eq!(click(&mut m, &mut s, (5, 5)), Action::Nothing);
        assert_eq!((m.picking, s.language), (None, Language::German));
        // La catégorie Son, puis 30 % de la jauge de la musique.
        let audio = TABS
            .iter()
            .position(|&t| t == Tab::Audio)
            .expect("onglet Son");
        let at = spot(&m, &s, &|h| *h == Hit::Tab(audio));
        click(&mut m, &mut s, at);
        assert_eq!(TABS[m.tab], Tab::Audio);
        let (_, hits) = m.canvas(&art, &s).unwrap();
        let rect = hits.iter().find_map(|(_, h)| match h {
            Hit::Gauge(1, rect) => Some(*rect),
            _ => None,
        });
        let [x, y, w, h] = rect.expect("jauge de la musique");
        assert_eq!(
            click(&mut m, &mut s, (x + w * 3 / 10, y + h / 2)),
            Action::Changed
        );
        assert_eq!(s.music_volume, 30);
        // Erreur volontaire : un choix grisé (Anticrénelage en qualité DS) ne change rien.
        let at = spot(&m, &s, &|h| *h == Hit::Tab(1));
        click(&mut m, &mut s, at);
        let row = TABS[m.tab]
            .rows()
            .iter()
            .position(|&r| r == Row::Antialiasing)
            .unwrap();
        let at = spot(&m, &s, &|h| *h == Hit::Choice(row, 0));
        assert_eq!(click(&mut m, &mut s, at), Action::Nothing);
        assert!(!s.antialiasing);
        // Le clic droit : comme B, le menu se ferme.
        m.back();
        m.tour(Buttons::NONE, &mut s);
        assert!(!m.open);
    }

    /// Chaque nom tient dans sa cartouche, dans chaque langue (13.4) : les réglages, la ligne
    /// des onglets à côté du titre, les textes des touches dans leur boîte, et chaque aide dans
    /// ses cinq lignes ; mesurés dans la police du jeu.
    /// (Les choix en boutons qui ne tiennent pas passent d'eux-mêmes en « ◄ valeur ► n/N ».)
    /// Sans ROM, test ignoré.
    #[test]
    fn every_name_fits_in_every_language() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = hadron_rom::Rom::from_bytes(bytes).expect("ROM");
        let art = MenuArt::load(&rom).expect("images du menu");
        let font = &art.pause.font;
        let m = SettingsMenu::default();
        // (texte anglais, place en pixels) : 3 pixels de marge de chaque côté.
        let mut names: Vec<(String, i32)> = Vec::new();
        // La ligne des onglets tient à droite du titre de sa langue (le titre est une image de
        // la ROM : « CONFIGURACIÓN » en espagnol), 4 pixels d'écart ; les langues d'Europe
        // seulement avec la ROM Europe.
        let europe = std::fs::read(root.join("rom/cra-europe.nds"))
            .ok()
            .map(|b| hadron_rom::Rom::from_bytes(b).expect("ROM Europe"));
        // Chaque aide tient dans les lignes de sa boîte, dans la police de sa langue (la police
        // d'Europe est redessinée) : au-delà, les dernières lignes seraient perdues.
        let mut helps = vec![
            "Up and down: choose a language. A: use it. B: back, without changing anything."
                .to_owned(),
            "Up and down: choose a sound output. A: use it. B: back, without changing anything."
                .to_owned(),
            "Up and down: choose a resolution and refresh rate of your monitor. A: use it. B: \
             back, without changing anything."
                .to_owned(),
        ];
        for tab in TABS {
            for row in tab.rows() {
                helps.extend(help_variants().iter().map(|s| help(row, tab, s)));
            }
        }
        let mut too_many = Vec::new();
        for lang in Language::ALL {
            let europe_art = match (lang.suffix(), &europe) {
                (None, _) => None,
                (Some(code), Some(europe)) => {
                    let mut rom = rom.clone();
                    hadron_assets::use_europe_language(&mut rom, europe, code).expect("langue");
                    Some(MenuArt::load(&rom).expect("images du menu"))
                }
                (Some(_), None) => continue,
            };
            let lang_art = europe_art.as_ref().unwrap_or(&art);
            let title = lang_art.title.0 as i32;
            let (at, start, pad) = view::header_layout(&lang_art.pause.font, lang, title);
            let title_end = at + title + 4;
            assert!(
                start >= title_end,
                "{lang:?} : onglets à {start} (marge {pad}), titre jusqu'à {title_end}"
            );
            for text in &helps {
                let text = tr(lang, text);
                let lines = view::help_lines(&lang_art.pause.font, text);
                if lines > view::HELP_LINES {
                    too_many.push(format!("{lang:?} ({lines} lignes) : {text}"));
                }
            }
        }
        assert!(
            too_many.is_empty(),
            "aides trop longues :\n{}",
            too_many.join("\n")
        );
        for tab in TABS {
            for row in tab.rows() {
                let label = match row {
                    Row::Bind(k) => DS_BUTTONS[k].1.to_owned(),
                    Row::ResetKeys => "Reset buttons".to_owned(),
                    Row::Display => "Display (F11)".to_owned(),
                    Row::Rumble => "Rumble (pad)".to_owned(),
                    row => m.label(row),
                };
                names.push((label, view::LABEL_WIDTH - 6));
            }
        }
        names.push(("Reset keys".to_owned(), view::LABEL_WIDTH - 6));
        for key in ["Press a key", "Press a button", "Pad right"] {
            names.push((key.to_owned(), 150 - 10));
        }
        let mut too_long = Vec::new();
        for lang in Language::ALL {
            for (english, room) in &names {
                let text = tr(lang, english);
                let used = text_width(font, text) as i32;
                if used > *room {
                    too_long.push(format!("{lang:?} : {text} ({used} > {room})"));
                }
            }
        }
        assert!(too_long.is_empty(), "trop longs :\n{}", too_long.join("\n"));
    }

    /// Les réglages qui changent les aides : chaque aide sous chacune de ses formes.
    fn help_variants() -> Vec<Enhancements> {
        let mut variants = Vec::new();
        for europe in [None, Some("x".into())] {
            for display in [Display::Windowed, Display::Borderless, Display::Fullscreen] {
                for resolution in [1, 4] {
                    // L'écran large, et une disposition du HUD à éléments (13.5).
                    for (widescreen, hud) in [
                        (false, crate::hud_wide::HudStyle::Band),
                        (true, crate::hud_wide::HudStyle::Band),
                        (true, crate::hud_wide::HudStyle::BandOver),
                        (true, crate::hud_wide::HudStyle::Column),
                        (true, crate::hud_wide::HudStyle::Plates),
                    ] {
                        variants.push(Enhancements {
                            europe: europe.clone(),
                            display,
                            resolution,
                            widescreen,
                            hud,
                            ..Enhancements::default()
                        });
                    }
                }
            }
        }
        variants
    }

    /// Toute l'aide et tous les noms de lignes du menu sont dans la table des traductions
    /// (13.4), quels que soient les réglages (les aides qui changent avec eux comprises).
    #[test]
    fn every_menu_text_has_its_translations() {
        let m = SettingsMenu::default();
        let variants = help_variants();
        for tab in TABS {
            assert!(crate::menu_text::known(tab.name()), "onglet {}", tab.name());
            for row in tab.rows() {
                if !matches!(row, Row::Bind(_)) {
                    let label = m.label(row);
                    assert!(crate::menu_text::known(&label), "ligne {label}");
                }
                for s in &variants {
                    let text = help(row, tab, s);
                    assert!(crate::menu_text::known(&text), "aide : {text}");
                }
            }
        }
        for text in QUIT_CHOICES.into_iter().chain([QUIT_QUESTION]) {
            assert!(crate::menu_text::known(text), "{text}");
        }
        for (_, name) in DS_BUTTONS {
            let translated = crate::menu_text::tr(Language::French, name);
            assert!(
                name.len() == 1 || name.starts_with('S') || translated != name,
                "{name}"
            );
        }
    }

    #[test]
    fn the_menu_sounds_like_the_map_menus() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        assert_eq!(m.take_sounds(), [SOUND_OPEN]);
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        press(&mut m, &mut s, Buttons::DOWN);
        assert_eq!(m.take_sounds(), [SOUND_MOVE]);
        press(&mut m, &mut s, Buttons::A);
        assert_eq!(
            m.take_sounds(),
            [],
            "A ne bascule pas Skip intro : pas de son"
        );
        press(&mut m, &mut s, Buttons::RIGHT);
        assert_eq!(
            m.take_sounds(),
            [SOUND_MOVE],
            "Skip intro basculé par la croix"
        );
        press(&mut m, &mut s, Buttons::R);
        assert_eq!(m.take_sounds(), [SOUND_TAB]);
        // Rien ne change : pas de son.
        m.tour(Buttons::NONE, &mut s);
        assert_eq!(m.take_sounds(), []);
        press(&mut m, &mut s, Buttons::B);
        assert_eq!(m.take_sounds(), [SOUND_CLOSE]);
    }

    #[test]
    fn colors_are_turned_to_8_bits_like_the_engine() {
        // Magenta : rouge et bleu 31 → 6 bits 62 → 8 bits 251.
        assert_eq!(rgba8(0x7C1F), [251, 0, 251]);
    }

    /// La 3D en haute définition : DS, ×2 … ×6 en boucle ; l'anticrénelage refusé en qualité DS
    /// (le son d'annulation), permis au-dessus.
    #[test]
    fn antialiasing_needs_a_resolution_above_the_ds() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        press(&mut m, &mut s, Buttons::R);
        go(&mut m, &mut s, Row::Antialiasing);
        assert_eq!(TABS[m.tab].rows()[m.cursor], Row::Antialiasing);
        m.take_sounds();
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        assert!(!s.antialiasing);
        assert_eq!(m.take_sounds(), [SOUND_BACK]);
        go(&mut m, &mut s, Row::Resolution);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.resolution, 6, "de DS à x6 en boucle");
        press(&mut m, &mut s, Buttons::RIGHT);
        press(&mut m, &mut s, Buttons::RIGHT);
        assert_eq!(s.resolution, 2);
        go(&mut m, &mut s, Row::Antialiasing);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert!(s.antialiasing);
        // Les textures lissées : de même, à part.
        go(&mut m, &mut s, Row::SmoothTextures);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert!(s.smooth_textures && s.antialiasing);
        s.resolution = 1;
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        assert!(s.smooth_textures, "refusé en qualité DS");
    }

    /// L'affichage : fenêtre, sans bordure, plein écran exclusif ; la taille de la fenêtre
    /// seulement en fenêtre ; les modes de l'écran seulement en plein écran exclusif.
    #[test]
    fn display_window_size_and_fullscreen_mode() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.set_video_modes(vec![[2560, 1440, 170_000], [1920, 1080, 60_000]]);
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        press(&mut m, &mut s, Buttons::R);
        go(&mut m, &mut s, Row::Display);
        assert_eq!(TABS[m.tab].rows()[m.cursor], Row::Display);
        // En fenêtre : la taille, x1 à x5 puis Auto.
        go(&mut m, &mut s, Row::WindowSize);
        press(&mut m, &mut s, Buttons::RIGHT);
        press(&mut m, &mut s, Buttons::RIGHT);
        assert_eq!(s.window_scale, 2);
        press(&mut m, &mut s, Buttons::LEFT);
        press(&mut m, &mut s, Buttons::LEFT);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.window_scale, 5, "d'Auto à x5 en boucle");
        // Le mode du plein écran : sa liste refusée en fenêtre.
        go(&mut m, &mut s, Row::FullscreenMode);
        m.take_sounds();
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
        assert_eq!((m.picking, m.take_sounds()), (None, vec![SOUND_BACK]));
        // Plein écran exclusif : la taille refusée, les modes de l'écran après « Native ».
        go(&mut m, &mut s, Row::Display);
        press(&mut m, &mut s, Buttons::LEFT);
        assert_eq!(s.display, Display::Fullscreen);
        go(&mut m, &mut s, Row::WindowSize);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        go(&mut m, &mut s, Row::FullscreenMode);
        // La croix ne change pas le mode : la liste seule.
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        assert_eq!(s.fullscreen_mode, None);
        // A : la liste déroulante, sur le mode en vigueur ; bas, puis A le prend.
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Nothing);
        assert_eq!(m.picking, Some((0, 0)));
        press(&mut m, &mut s, Buttons::DOWN);
        press(&mut m, &mut s, Buttons::DOWN);
        assert_eq!(press(&mut m, &mut s, Buttons::A), Action::Changed);
        assert_eq!(s.fullscreen_mode, Some([1920, 1080, 60_000]));
        assert_eq!(m.picking, None);
        // B referme la liste sans rien changer (et le menu reste ouvert).
        press(&mut m, &mut s, Buttons::A);
        assert_eq!(m.picking, Some((2, 0)), "sur le mode en vigueur");
        press(&mut m, &mut s, Buttons::UP);
        press(&mut m, &mut s, Buttons::B);
        assert_eq!(
            (m.picking, s.fullscreen_mode),
            (None, Some([1920, 1080, 60_000]))
        );
        assert!(m.active());
    }

    /// L'écran large (13.5) demande la haute définition (le rastériseur fait 256 pixels de large) :
    /// l'allumer en qualité DS monte la résolution à x2, qui ne se règle que dans VIDEO.
    #[test]
    fn widescreen_raises_the_resolution_above_the_ds() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        press(&mut m, &mut s, Buttons::R);
        press(&mut m, &mut s, Buttons::R);
        let tabs = TABS.iter().filter(|t| t.rows().contains(&Row::Resolution));
        assert_eq!(tabs.collect::<Vec<_>>(), [&Tab::Video]);
        // Un écran du jeu : rien à régler tant que Widescreen est éteint.
        let shops = Row::WideIn(WidePart::Shops);
        go(&mut m, &mut s, shops);
        m.take_sounds();
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Nothing);
        assert_eq!(m.take_sounds(), [SOUND_BACK]);
        go(&mut m, &mut s, Row::Widescreen);
        assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
        assert!(s.widescreen && s.view().wide);
        assert_eq!(s.resolution, 2);
        // Une résolution déjà plus haute reste ; éteindre n'y touche pas.
        s.resolution = 4;
        press(&mut m, &mut s, Buttons::RIGHT);
        assert!(!s.wide() && s.resolution == 4);
        press(&mut m, &mut s, Buttons::RIGHT);
        assert!(s.wide() && s.resolution == 4);
        // Les écrans un par un : celui-là revient à la DS, les autres restent au large.
        go(&mut m, &mut s, shops);
        for wide in [false, true, false] {
            assert_eq!(press(&mut m, &mut s, Buttons::RIGHT), Action::Changed);
            assert_eq!(s.wide_in(WidePart::Shops), wide);
            assert!(s.wide_in(WidePart::Garage) && s.wide());
        }
        // Revenu en qualité DS, le réglage reste écrit, mais la vue n'est plus au large.
        s.resolution = 1;
        assert!(!s.view().wide);
    }

    /// Chaque choix montré en bouton répond à la souris (trois lignes du HUD l'ignoraient), et la
    /// valeur s'allume à sa place.
    #[test]
    fn every_choice_answers_a_click() {
        let mut s = Enhancements {
            widescreen: true,
            resolution: 4,
            hud: crate::hud_wide::HudStyle::Plates,
            map_hud: crate::map_hud::MapHud::Top,
            europe: Some("cra-europe.nds".into()),
            ..Default::default()
        };
        let mut m = SettingsMenu::default();
        let mut seen = 0;
        for (t, tab) in TABS.into_iter().enumerate() {
            m.tab = t;
            for (i, row) in tab.rows().into_iter().enumerate() {
                for k in (0..m.choice_count(row, &s)).rev() {
                    let before = s.clone();
                    let action = m.apply(view::Pending::Choose(i, k), &mut s);
                    // (Les lignes d'un autre mode d'affichage restent grisées.)
                    let grey = row == Row::WindowSize && s.display != Display::Windowed;
                    let want = if grey {
                        Action::Nothing
                    } else {
                        Action::Changed
                    };
                    assert_eq!(action, want, "{row:?}, choix {k}");
                    assert!(grey || m.chosen(row, &s) == Some(k), "{row:?}, choix {k}");
                    // Un HUD sans éléments griserait les lignes d'après.
                    if matches!(row, Row::Hud | Row::WideIn(_) | Row::Widescreen)
                        || row == Row::Resolution
                    {
                        s = before;
                    }
                    seen += 1;
                }
            }
        }
        assert!(seen > 100, "{seen} choix");
    }

    /// La fréquence des images : 30 et 60 seuls en qualité DS ; en haute définition, toutes,
    /// jusqu'à « sans limite », puis retour à 30.
    #[test]
    fn frame_rates_cycle_up_to_unlimited() {
        let (mut m, mut s) = (SettingsMenu::default(), Enhancements::default());
        m.toggle();
        for _ in 0..=OPENING {
            m.tour(Buttons::NONE, &mut s);
        }
        press(&mut m, &mut s, Buttons::R);
        let steps = (TABS[m.tab].rows().iter()).position(|&r| r == Row::FrameRate);
        for _ in 0..steps.expect("la ligne des images par seconde") {
            press(&mut m, &mut s, Buttons::DOWN);
        }
        assert_eq!(TABS[m.tab].rows()[m.cursor], Row::FrameRate);
        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut m, &mut s, Buttons::RIGHT);
            seen.push(s.rate());
        }
        assert_eq!(
            seen,
            [Some(60.0), None, Some(60.0)],
            "qualité DS : 30 et 60"
        );
        s.resolution = 4;
        let mut rates = Vec::new();
        for _ in 0..FRAME_RATES.len() {
            press(&mut m, &mut s, Buttons::RIGHT);
            rates.push(s.frame_rate);
        }
        assert_eq!(rates, [90, 120, 144, 165, 170, 200, 240, 0, 30, 60]);
        s.frame_rate = 0;
        assert_eq!(s.rate(), Some(f64::INFINITY));
        assert_eq!(s.slides_per_tour(), 8);
        s.frame_rate = 144;
        assert_eq!(s.slides_per_tour(), 5);
    }
}
