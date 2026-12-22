//! Les améliorations PC (Phase 13, [ADR-0015](../../../docs/decisions/ADR-0015-ameliorations-options-en-jeu.md)) :
//! un interrupteur par amélioration, tous éteints par défaut. Éteint, le client est le jeu de la
//! DS ; les juges tournent ainsi.
//!
//! Les réglages du joueur vivent dans un fichier TOML à côté de l'exécutable
//! ([`SETTINGS_FILE`]), jamais dans le `.sav` : une ligne par réglage, `nom = valeur` ; `#`
//! commence un commentaire. `serde` fait le lien entre le texte et la structure.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::screen::{Layout, View};

/// Le nom du fichier de réglages, cherché dans le dossier de l'exécutable.
pub const SETTINGS_FILE: &str = "reglages.toml";

/// Le chemin du fichier de réglages : à côté de l'exécutable (`None` si le système ne dit pas
/// où il est).
pub fn settings_path() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(SETTINGS_FILE))
}

/// Un écran du jeu (ou une famille) que le joueur montre en 16:9 ou garde comme sur la DS, à part des
/// autres (réglage `ds_screens` ; onglet 16:9). Lequel est montré : `Adventure::part`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidePart {
    /// La carte de l'aventure.
    Map,
    /// Un combat, de l'écran d'avant (son Garage compris) aux résultats ; *Test Fire* ; les démos.
    Battles,
    Garage,
    Shops,
    /// Le concours de nettoyage.
    Contest,
    Items,
    BattleData,
    /// Notes et ses missions.
    Notes,
    System,
    /// La borne : les pièces, les réglages, l'arène (ses combats : [`WidePart::Battles`]).
    FreeBattle,
    /// Le choix du parcours, les résultats de la série.
    Arcade,
    /// L'escalier de la survie.
    Dungeon,
    /// Le choix de la sauvegarde.
    Files,
    /// Les logos, le film d'ouverture, l'écran-titre, l'effacement des données.
    Title,
    /// L'écran du nom.
    Name,
    /// Le générique et « à suivre ».
    Credits,
    /// Les films de l'histoire (aussi rejoués depuis Notes, et la démo du titre).
    Films,
}

impl WidePart {
    pub const ALL: [WidePart; 17] = [
        WidePart::Map,
        WidePart::Battles,
        WidePart::Garage,
        WidePart::Shops,
        WidePart::Contest,
        WidePart::Items,
        WidePart::BattleData,
        WidePart::Notes,
        WidePart::System,
        WidePart::FreeBattle,
        WidePart::Arcade,
        WidePart::Dungeon,
        WidePart::Files,
        WidePart::Title,
        WidePart::Name,
        WidePart::Credits,
        WidePart::Films,
    ];

    /// Les menus que l'ancien réglage `garage_hud` éteignait ensemble.
    fn has_old_hud(self) -> bool {
        !matches!(self, WidePart::Map | WidePart::Battles)
    }

    /// Son nom dans le menu (en anglais ; traduit par `menu_text`).
    pub fn name(self) -> &'static str {
        match self {
            WidePart::Map => "Adventure map",
            WidePart::Battles => "Battles",
            WidePart::Garage => "Garage",
            WidePart::Shops => "Shops",
            WidePart::Contest => "Cleaning contest",
            WidePart::Items => "Items",
            WidePart::BattleData => "Battle Data",
            WidePart::Notes => "Notes",
            WidePart::System => "System",
            WidePart::FreeBattle => "Free Battle",
            WidePart::Arcade => "Arcade",
            WidePart::Dungeon => "Dungeon Arena",
            WidePart::Files => "File select",
            WidePart::Title => "Title screen",
            WidePart::Name => "Name entry",
            WidePart::Credits => "Credits",
            WidePart::Films => "Movies",
        }
    }
}

/// Comment la fenêtre occupe l'écran (réglage `display`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Display {
    #[default]
    Windowed,
    /// Le plein écran sans bordure : une fenêtre de la taille de l'écran, qui en garde la
    /// définition (passer à une autre fenêtre est immédiat).
    Borderless,
    /// Le plein écran exclusif : le jeu prend l'écran, à la définition choisie.
    Fullscreen,
}

impl Display {
    /// Le suivant (`forward`) ou le précédent, en boucle.
    pub fn cycle(self, forward: bool) -> Self {
        const ALL: [Display; 3] = [Display::Windowed, Display::Borderless, Display::Fullscreen];
        let k = ALL.iter().position(|&d| d == self).unwrap_or(0);
        ALL[(k + if forward { 1 } else { 2 }) % 3]
    }
}

/// Comment la puce son passe d'un point d'échantillon au suivant (réglage `sound_smoothing`,
/// maquettes sonores de la Phase 13) ; avec toute interpolation, la sortie reste aussi en 16 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundSmoothing {
    /// La puce de la DS, en escalier.
    #[default]
    Off,
    Linear,
    Cubic,
    Sinc,
}

impl SoundSmoothing {
    /// Toutes, dans l'ordre du menu.
    pub const ALL: [SoundSmoothing; 4] = [Self::Off, Self::Linear, Self::Cubic, Self::Sinc];

    /// Le réglage de la puce qui lui correspond.
    pub fn chip(self) -> hadron_audio::chip::Smoothing {
        use hadron_audio::chip::Smoothing;
        match self {
            Self::Off => Smoothing::Off,
            Self::Linear => Smoothing::Linear,
            Self::Cubic => Smoothing::Cubic,
            Self::Sinc => Smoothing::Sinc,
        }
    }

    /// Son nom dans le menu (anglais, traduit par `menu_text`).
    pub fn name(self) -> &'static str {
        ["Off", "Linear", "Cubic", "Sinc"][self as usize]
    }
}

/// Ce que montre le compteur d'images (réglage `fps_counter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Counter {
    #[default]
    Off,
    Fps,
    Ms,
    Both,
}

/// La langue des textes et des images (13.4, EXP-076) : l'anglais de la ROM USA, ou une
/// traduction prise dans la ROM Europe ([`hadron_assets::use_europe_language`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    English,
    French,
    German,
    Spanish,
    Italian,
}

impl Language {
    /// Toutes, dans l'ordre du menu.
    pub const ALL: [Language; 5] = [
        Language::English,
        Language::French,
        Language::German,
        Language::Spanish,
        Language::Italian,
    ];

    /// Le suffixe de ses fichiers dans la ROM Europe (`None` : l'anglais de la ROM USA).
    pub fn suffix(self) -> Option<&'static str> {
        match self {
            Language::English => None,
            Language::French => Some("fr"),
            Language::German => Some("de"),
            Language::Spanish => Some("es"),
            Language::Italian => Some("it"),
        }
    }

    /// Son nom, dans sa langue.
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::French => "Français",
            Language::German => "Deutsch",
            Language::Spanish => "Español",
            Language::Italian => "Italiano",
        }
    }

    /// Son rang parmi les langues de la console (2 français, 3 allemand, 4 italien, 5 espagnol)
    /// `[DS][SOURCE NitroSDK]`, celui que le code de la ROM Europe lit (`0x02040494`) ; 0 pour
    /// l'anglais, joué avec le code USA.
    pub fn console_code(self) -> u8 {
        match self {
            Language::English => 0,
            Language::French => 2,
            Language::German => 3,
            Language::Italian => 4,
            Language::Spanish => 5,
        }
    }
}

/// Les interrupteurs. `Enhancements::default()` : tout éteint, le volume plein.
///
/// `default` : un réglage absent du fichier garde sa valeur par défaut ;
/// `deny_unknown_fields` : un nom mal écrit rend le fichier illisible, avec un message qui
/// montre la ligne, au lieu d'être ignoré sans un mot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Enhancements {
    /// `autosave = true` ou `--autosave` : à chaque changement de jour de l'histoire, la partie
    /// est écrite dans deux fichiers à part, à côté de la sauvegarde : le dernier moment libre
    /// du jour qui s'achève (`partie.sav` → `partie.jour07.fin.sav`), puis le premier moment
    /// libre du nouveau jour (`partie.jour08.sav`). La sauvegarde du joueur n'est pas touchée.
    pub autosave: bool,
    /// `autosave_minutes = 10` : avec `autosave`, au lieu des copies de chaque jour, une copie
    /// toutes les 10 minutes de jeu (le menu offre 5 à 30, par pas de 5), dans un seul fichier
    /// réécrit chaque fois (`partie.auto.sav`), au premier moment libre une fois le temps
    /// passé. 0 (le défaut) : les copies de chaque jour.
    pub autosave_minutes: u8,
    /// `screens = "stacked"`, `"side_by_side"` ou `"top_only"` : la mise en page des deux
    /// écrans (F4, ou le menu des réglages). Ce n'est pas un écart au jeu : la console n'a
    /// qu'une façon de les montrer, le PC en offre plusieurs.
    pub screens: Layout,
    /// `swap_screens = true` : l'écran du bas à la place du haut et inversement (le haut seul
    /// devient le bas seul : l'établi, le clavier du nom).
    pub swap_screens: bool,
    /// `stretch = true` : les écrans agrandis autant que la fenêtre le permet, même d'un
    /// facteur non entier (sinon : entier, des pixels tous de la même taille, des bandes
    /// noires autour).
    pub stretch: bool,
    /// L'ancien réglage du plein écran (avant `display`) : `true` se lit *Borderless*.
    pub fullscreen: bool,
    /// `display = "borderless"` : la fenêtre (`"windowed"`, le défaut), le plein écran sans
    /// bordure (`"borderless"`), ou le plein écran exclusif (`"fullscreen"`, à la définition
    /// `fullscreen_mode`). F11 passe de la fenêtre au plein écran sans bordure et retour.
    pub display: Display,
    /// `window_scale = 3` : en fenêtre, la taille de la mise en page des écrans de la DS
    /// multipliée par ce nombre ; 0, le défaut : la taille choisie à l'ouverture, ou celle que
    /// le joueur donne à la fenêtre.
    pub window_scale: u8,
    /// `fullscreen_mode = [1920, 1080, 170000]` : en plein écran exclusif, la définition et la
    /// fréquence (en millièmes de hertz) d'un mode de l'écran ; absent : le meilleur (la
    /// définition de l'écran, à sa plus haute fréquence).
    pub fullscreen_mode: Option<[u32; 3]>,
    /// `auto_swap = true` : avec un seul écran ou « grand + petit », celui du bas passe en
    /// grand dans les scènes qui se jouent au stylet (l'établi, les claviers, *Pose Robo*…).
    pub auto_swap: bool,
    /// `volume = 70` : le volume du son, en pour cent (100, le défaut : celui du jeu).
    pub volume: u8,
    /// `music_volume = 50` : celui de la musique seule (les lecteurs du groupe `PLAYER_BGM`
    /// de l'archive son), en pour cent, avant le volume général.
    pub music_volume: u8,
    /// `effects_volume = 50` : celui du reste (bruitages, voix).
    pub effects_volume: u8,
    /// `sound_smoothing = "sinc"` : les échantillons interpolés (`linear`, `cubic`, `sinc` : un
    /// son plus doux que le grain de la puce de la DS, qui tient chaque point jusqu'au suivant).
    pub sound_smoothing: SoundSmoothing,
    /// `audio_device = "Casque"` : la sortie son, par son nom dans le système ; absent, le
    /// défaut : celle du système (aussi quand la sortie nommée n'est plus branchée).
    pub audio_device: Option<String>,
    /// L'ancien réglage (avant `sound_smoothing`) : `true` se lit comme `linear`.
    #[serde(skip_serializing)]
    pub smoothing: bool,
    /// `fast_forward = 4` : le facteur de l'accélération (2, 4 ou 8 images de la console par
    /// image de l'écran), qu'une touche allume et éteint (F5, L2 à la manette ; son coupé
    /// pendant ce temps).
    pub fast_forward: u8,
    /// `rumble = true` : la manette vibre comme le Rumble Pak du jeu (nos tirs, nos pertes de
    /// PV ; [`crate::rumble`]).
    pub rumble: bool,
    /// `rumble_strength = 3` : sa force (1 faible, 2 moyenne, 3 forte).
    pub rumble_strength: u8,
    /// `stylus_speed = 3` : la vitesse de la flèche du stylet au stick droit (1 lente, 2
    /// normale, 3 rapide, 4 très rapide, 5 maximum).
    pub stylus_speed: u8,
    /// `skip_intro = true` : au lancement, ni les logos, ni le film d'ouverture, ni « appuie » ; le
    /// menu principal tout de suite (le film reste dans le cycle des démos du titre).
    pub skip_intro: bool,
    /// `quick_start = true` : avec les emplacements (`--slots`), la dernière partie enregistrée, sans
    /// passer par leur écran ([`crate::slot_picker::latest_slot`]) ; rien d'autre n'est sauté.
    pub quick_start: bool,
    /// `resolution = 4` : la 3D redessinée par la carte graphique à ce multiple de 256 × 192 (13.5,
    /// [`crate::hd`]) ; 1, le défaut : le rastériseur, la qualité de la DS.
    pub resolution: u8,
    /// `antialiasing = true` : avec la haute définition, les bords adoucis par la carte
    /// graphique (MSAA ×4).
    pub antialiasing: bool,
    /// `smooth_textures = true` : avec la haute définition, les textures de la 3D lissées (les quatre
    /// texels voisins mêlés) au lieu de leurs carrés.
    pub smooth_textures: bool,
    /// `detailed_robos = true` : avec la haute définition, les Robos du combat dessinés avec leurs
    /// modèles du Garage (plus de faces, des textures plus fines).
    pub detailed_robos: bool,
    /// `widescreen = true` : avec la haute définition, l'écran du haut au format 16:9 ; en combat,
    /// la caméra voit plus large (EXP-077), ailleurs l'image 4:3 entre deux bandes noires.
    pub widescreen: bool,
    /// `camera_pull = 125` : en combat, la caméra reculée sur sa ligne de visée, en pour cent de
    /// sa distance aux Robos (100, le défaut : le jeu ; 110, 125, 150). Seul le dessin change
    /// (`software::set_camera_pull`).
    pub camera_pull: u16,
    /// `hud = "plates"` : le HUD des combats en 16:9, dessiné dans l'image de l'écran du haut
    /// ([`crate::hud_wide`]) : `"band"`, le défaut, `"band_over"`, `"column"`, `"plates"`.
    pub hud: crate::hud_wide::HudStyle,
    /// `hud_opacity = 80` : l'opacité des fonds du HUD (bande, hexagones, plaques), en pour cent.
    pub hud_opacity: u8,
    /// `hud_size = 80` : la taille des dispositions `"column"` et `"plates"`, en pour cent (100,
    /// le défaut : celle des maquettes ; 90, 80, 70, 60).
    pub hud_size: u8,
    /// `label_size = 80` : à l'écran large, en combat, la taille des étiquettes P1/P2 du jeu (PV,
    /// endurance), en pour cent (100, le défaut : le jeu ; 90 à 60 : redessinées réduites par la
    /// feuille du HUD, `software::set_label_size`).
    pub label_size: u8,
    /// `hud_hidden = true` : à l'écran large, en combat, aucune interface, quelle que soit la
    /// disposition : l'écran du haut seul, sans HUD, étiquettes, compteur, pendule ni « START
    /// Back » ; les annonces (READY, KO) et le menu de pause restent (`software::set_hud_hidden`).
    pub hud_hidden: bool,
    /// `[hud_items]` : les éléments montrés par les dispositions `"column"` et `"plates"`
    /// (`gun`, `bomb`, `pod`, `fusion`, `speed` ; tous par défaut).
    pub hud_items: crate::hud_wide::HudItems,
    /// `survive_robo = true` : en survie, avec une disposition autre que `"ds"`, les armes et la
    /// vitesse montrées aussi (faux, le défaut : cachées, comme sur la DS ; la jauge de la Fusion
    /// pure reste).
    pub survive_robo: bool,
    /// `survive_score = false` : en survie, les victoires et la récompense cachées (vrai, le
    /// défaut : dans la bande, ou en haut à gauche avec `"column"` et `"plates"`).
    pub survive_score: bool,
    /// `map_hud = "top"` : sur la carte de l'aventure en 16:9, où Y montre et cache les
    /// informations du joueur ([`crate::map_hud`]) : le liseré du haut ; `"bottom"`, le défaut, le
    /// dégradé du bas.
    pub map_hud: crate::map_hud::MapHud,
    /// `map_hud_robo = false` : Y ne montre que les informations (vrai, le défaut : le Robo
    /// aussi, dans une fenêtre avec le liseré du haut, dans un petit cadre avec le dégradé du
    /// bas).
    pub map_hud_robo: bool,
    /// `map_edges = false` : au large, les côtés de la carte que la DS ne montre jamais restent
    /// tels quels (le vide, la mer) ; vrai, le défaut : prolongés avec les tuiles de la carte, sur
    /// les cartes retouchées (`hadron_assets::edge_rule`). Sans effet sans le large.
    pub map_edges: bool,
    /// `class_badges_game = false` : dans nos affichages de la carte au large (le liseré, le
    /// dégradé, l'écran des rangs, l'annonce du gain), les insignes des rangs redessinés ; vrai, le
    /// défaut : ceux du jeu. La fiche de l'écran du bas garde toujours ceux du jeu.
    pub class_badges_game: bool,
    /// `gain_notice = false` : pas d'annonce des étoiles gagnées sur la carte au large (vrai, le
    /// défaut : une petite boîte descend du haut ; jamais au plafond de 9 999).
    pub gain_notice: bool,
    /// L'ancien réglage du 16:9 hors combat (avant `ds_screens`) : `false` se lit comme tous les menus
    /// gardés comme sur la DS.
    #[serde(skip_serializing)]
    pub garage_hud: bool,
    /// `ds_screens = ["shops", "notes"]` : à l'écran large, les écrans gardés comme sur la DS, ses deux
    /// écrans compris ; les autres sont en 16:9 ([`WidePart`]). Vide, le défaut : tout en 16:9.
    pub ds_screens: BTreeSet<WidePart>,
    /// `frame_rate = 60` : les images par seconde de la fenêtre (13.5) : 30, le défaut, celles
    /// du jeu ; au-dessus (60 à 240), des images intermédiaires glissées entre deux tours
    /// ([`crate::hd::Tween`]), avec un tour de retard ; 0 : sans limite. En qualité DS, 60 au
    /// plus ([`Self::rate`]).
    pub frame_rate: u16,
    /// `fps_counter = "both"` : en haut à droite de l'écran du haut, les images du jeu montrées
    /// par seconde (`fps`, intermédiaires comprises), le temps de travail de la fenêtre par image
    /// (`ms`), ou les deux ; `"off"`, le défaut : rien.
    pub fps_counter: Counter,
    /// `vsync = false` : les images montrées sans attendre le rafraîchissement de l'écran (plus
    /// d'images que l'écran n'en rafraîchit, mais des déchirures) ; `true`, le défaut : attendre.
    pub vsync: bool,
    /// `[bindings]` : les touches du clavier et les boutons de la manette de chaque touche de
    /// la DS (le remappage ; défaut : le placement fixe de [`crate::controls`]).
    pub bindings: crate::controls::Bindings,
    /// `language = "french"` : la langue, prise au lancement ; changée dans le menu, au premier
    /// moment libre (la carte, l'écran-titre : `map_app::relanguage`). Autre que `"english"`, il
    /// faut la ROM Europe.
    pub language: Language,
    /// `europe_halburn = true` : le président Halburn a sur la carte son dessin de la version Europe ;
    /// faux, le défaut : celui de la version USA, le même que son majordome. Il faut la ROM Europe ;
    /// changé en jouant, comme la langue.
    pub europe_halburn: bool,
    /// `europe_woman = true` : la passante en rose de la version Europe, sans ses couettes.
    pub europe_woman: bool,
    /// `europe_rom = "D:/jeux/cra-europe.nds"` : où est la ROM Europe ; absent : `cra-europe.nds`
    /// à côté de la ROM USA ([`Self::europe_path`]).
    pub europe_rom: Option<PathBuf>,
    /// La ROM Europe trouvée au lancement (pas écrite dans le fichier) : sans elle, le menu ne
    /// propose que l'anglais ; avec elle, le jeu y relit une langue changée en jouant.
    #[serde(skip)]
    pub europe: Option<PathBuf>,
}

impl Default for Enhancements {
    fn default() -> Self {
        Self {
            autosave: false,
            autosave_minutes: 0,
            screens: Layout::default(),
            swap_screens: false,
            stretch: false,
            fullscreen: false,
            display: Display::Windowed,
            window_scale: 0,
            fullscreen_mode: None,
            auto_swap: false,
            volume: 100,
            music_volume: 100,
            effects_volume: 100,
            sound_smoothing: SoundSmoothing::Off,
            audio_device: None,
            smoothing: false,
            fast_forward: 2,
            rumble: false,
            rumble_strength: 2,
            stylus_speed: 2,
            skip_intro: false,
            europe_halburn: false,
            europe_woman: false,
            quick_start: false,
            resolution: 1,
            antialiasing: false,
            smooth_textures: false,
            detailed_robos: false,
            widescreen: false,
            camera_pull: 100,
            hud: crate::hud_wide::HudStyle::Band,
            hud_opacity: 80,
            hud_size: 100,
            label_size: 100,
            hud_hidden: false,
            hud_items: crate::hud_wide::HudItems::default(),
            survive_robo: false,
            survive_score: true,
            map_hud: crate::map_hud::MapHud::Bottom,
            map_hud_robo: true,
            map_edges: true,
            class_badges_game: true,
            gain_notice: true,
            garage_hud: true,
            ds_screens: BTreeSet::new(),
            frame_rate: 30,
            fps_counter: Counter::Off,
            vsync: true,
            bindings: crate::controls::Bindings::default(),
            language: Language::English,
            europe_rom: None,
            europe: None,
        }
    }
}

impl Enhancements {
    /// Lit le fichier de réglages. Absent : le défaut, sans un mot (c'est le cas normal).
    /// Illisible (fichier ou contenu) : le défaut, avec un avertissement.
    pub fn load(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(e) => {
                eprintln!(
                    "réglages : {} illisible ({e}), réglages par défaut",
                    path.display()
                );
                return Self::default();
            }
        };
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|e| {
            eprintln!(
                "réglages : {} illisible, réglages par défaut\n{e}",
                path.display()
            );
            Self::default()
        });
        settings.upgrade();
        settings
    }

    /// Les anciens réglages rangés dans les nouveaux : `fullscreen = true` devient
    /// `display = "borderless"` ; `garage_hud = false`, chacun des menus gardé comme sur la DS ;
    /// `smoothing = true`, `sound_smoothing = "linear"`.
    pub fn upgrade(&mut self) {
        if std::mem::take(&mut self.smoothing) && self.sound_smoothing == SoundSmoothing::Off {
            self.sound_smoothing = SoundSmoothing::Linear;
        }
        if std::mem::take(&mut self.fullscreen) && self.display == Display::Windowed {
            self.display = Display::Borderless;
        }
        if !std::mem::replace(&mut self.garage_hud, true) {
            let menus = WidePart::ALL.into_iter().filter(|p| p.has_old_hud());
            self.ds_screens.extend(menus);
        }
    }

    /// Le chemin de la ROM Europe : `europe_rom`, sinon `cra-europe.nds` à côté de `usa` (la ROM
    /// de référence).
    pub fn europe_path(&self, usa: &Path) -> PathBuf {
        (self.europe_rom.clone()).unwrap_or_else(|| usa.with_file_name("cra-europe.nds"))
    }

    /// Les personnages de la carte dessinés comme dans la ROM Europe (aucun sans elle) : leurs noms
    /// pour [`hadron_assets::use_europe_chibi`].
    pub fn europe_chibis(&self) -> Vec<&'static str> {
        let here = self.europe.is_some();
        [(self.europe_halburn, "lam"), (self.europe_woman, "woman")]
            .into_iter()
            .filter_map(|(on, name)| (on && here).then_some(name))
            .collect()
    }

    /// La 3D redessinée en haute définition (13.5) ?
    pub fn hd(&self) -> bool {
        self.resolution > 1
    }

    /// L'écran du haut au format 16:9 (13.5) : `widescreen`, avec la haute définition.
    pub fn wide(&self) -> bool {
        self.widescreen && self.hd()
    }

    /// L'écran `part` au format 16:9 : l'écran large allumé, et pas gardé comme sur la DS.
    pub fn wide_in(&self, part: WidePart) -> bool {
        self.wide() && !self.ds_screens.contains(&part)
    }

    /// Les images par seconde des images intermédiaires : `None` sans elles (30, celles du jeu),
    /// l'infini sans limite. En qualité DS, 60 au plus : le rastériseur peint chaque image
    /// intermédiaire (≈ 2 ms), la carte graphique les autres.
    pub fn rate(&self) -> Option<f64> {
        let rate = match self.frame_rate {
            0 => f64::INFINITY,
            r => f64::from(r),
        };
        let rate = if self.hd() { rate } else { rate.min(60.0) };
        (rate > 30.0).then_some(rate)
    }

    /// Les écrans de la carte (2D) glissés que le jeu prépare par tour pour les images
    /// intermédiaires : de quoi en avoir un près de chaque image (8 au plus, au-delà de 240
    /// images par seconde l'œil ne voit plus la différence) ; 1 sans images intermédiaires.
    pub fn slides_per_tour(&self) -> u32 {
        // Un tour : deux images DS, ≈ 29,9 par seconde.
        self.rate()
            .map_or(1, |r| ((r / 29.9).ceil().min(8.0) as u32).max(2))
    }

    /// Le nombre d'échantillons par pixel du dessin haute définition (1 : sans anticrénelage).
    pub fn samples(&self) -> u32 {
        if self.antialiasing { 4 } else { 1 }
    }

    /// Comment montrer les deux écrans.
    pub fn view(&self) -> View {
        self.view_for(false, false)
    }

    /// Comment montrer les deux écrans, dans une scène au stylet ou non (`stylus_scene`), la
    /// touche de l'écran du bas tenue ou non (`peek`) : un seul écran ou « grand + petit »
    /// montrent alors le bas en grand (dans une scène au stylet, avec `auto_swap`).
    pub fn view_for(&self, stylus_scene: bool, peek: bool) -> View {
        let auto = ((self.auto_swap && stylus_scene) || peek)
            && matches!(self.screens, Layout::TopOnly | Layout::LargeSmall);
        View {
            layout: self.screens,
            swap: self.swap_screens != auto,
            stretch: self.stretch,
            wide: self.wide(),
            band: false,
            film: false,
        }
    }

    /// En combat au large (13.5) : l'écran du haut seul, la bande dessous pour la disposition 4 ;
    /// sinon `view` telle quelle.
    pub fn with_hud(&self, view: View) -> View {
        use crate::hud_wide::HudStyle;
        if !view.wide {
            return view;
        }
        View {
            layout: Layout::TopOnly,
            swap: false,
            band: self.hud == HudStyle::Band && !self.hud_hidden,
            ..view
        }
    }

    /// Écrit les réglages dans `path` (le menu, à chaque changement).
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        std::fs::write(path, toml::to_string(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Enhancements, Layout};

    #[test]
    fn empty_text_is_the_ds_game() {
        assert_eq!(
            toml::from_str::<Enhancements>(""),
            Ok(Enhancements::default())
        );
    }

    /// `map_hud = "ds"` et `hud = "ds"`, les anciens choix qui gardaient la carte et les combats aux
    /// deux écrans malgré l'onglet 16:9, se lisent comme les défauts : cet onglet décide seul.
    #[test]
    fn the_old_ds_huds_no_longer_block_the_wide_screens() {
        use crate::hud_wide::HudStyle;
        use crate::map_hud::MapHud;
        assert_eq!(Enhancements::default().hud, HudStyle::Band);
        let old: Enhancements = toml::from_str("hud = \"ds\"\n").expect("un ancien fichier");
        assert_eq!(old.hud, HudStyle::Band);
        assert_eq!(Enhancements::default().map_hud, MapHud::Bottom);
        for (text, want) in [("ds", MapHud::Bottom), ("top", MapHud::Top)] {
            let read: Enhancements =
                toml::from_str(&format!("map_hud = \"{text}\"\n")).expect(text);
            assert_eq!(read.map_hud, want);
        }
    }

    #[test]
    fn reads_a_setting_and_refuses_unknown_names() {
        let read: Enhancements = toml::from_str("# mes réglages\nautosave = true # chaque jour\n")
            .expect("texte valide");
        assert!(read.autosave);
        assert!(toml::from_str::<Enhancements>("vitesse = true").is_err());
        assert!(toml::from_str::<Enhancements>("autosave = oui").is_err());
    }

    /// Les fichiers d'avant `sound_smoothing` se lisent toujours : `smoothing = true` devient
    /// l'interpolation en ligne droite, qu'il était ; l'ancien nom n'est plus écrit.
    #[test]
    fn the_old_smoothing_switch_becomes_linear() {
        use super::SoundSmoothing;
        let mut e: Enhancements = toml::from_str("smoothing = true\n").expect("un ancien fichier");
        e.upgrade();
        assert_eq!(e.sound_smoothing, SoundSmoothing::Linear);
        let text = toml::to_string(&e).expect("texte");
        assert!(text.contains("sound_smoothing = \"linear\"") && !text.contains("\nsmoothing"));
    }

    /// Les fichiers d'avant `ds_screens` se lisent toujours : `garage_hud = true` ne change rien,
    /// `false` garde les menus à la DS (pas la carte ni les combats) ; il n'est plus écrit.
    #[test]
    fn the_old_garage_setting_becomes_screens_kept_on_the_ds() {
        use super::WidePart;
        let read = |text: &str| {
            let mut e: Enhancements = toml::from_str(text).expect("un ancien fichier");
            e.upgrade();
            e
        };
        let base = "resolution = 4\nwidescreen = true\n";
        let on = read(&format!("{base}garage_hud = true\n"));
        assert!(WidePart::ALL.into_iter().all(|part| on.wide_in(part)));
        let off = read(&format!("{base}garage_hud = false\n"));
        for part in WidePart::ALL {
            let wide = matches!(part, WidePart::Map | WidePart::Battles);
            assert_eq!(off.wide_in(part), wide, "{part:?}");
        }
        let text = toml::to_string(&off).expect("texte");
        assert!(
            !text.contains("garage_hud") && text.contains("free_battle"),
            "{text}"
        );
        assert_eq!(read(&text), off);
    }

    #[test]
    fn what_we_write_reads_back() {
        let on = Enhancements {
            autosave: true,
            autosave_minutes: 15,
            screens: Layout::SideBySide,
            swap_screens: true,
            stretch: true,
            fullscreen: false,
            display: super::Display::Fullscreen,
            window_scale: 3,
            fullscreen_mode: Some([1920, 1080, 170_000]),
            auto_swap: true,
            volume: 40,
            music_volume: 30,
            effects_volume: 90,
            sound_smoothing: super::SoundSmoothing::Sinc,
            audio_device: Some("Casque (USB)".to_owned()),
            smoothing: false,
            fast_forward: 8,
            rumble: true,
            rumble_strength: 3,
            stylus_speed: 1,
            skip_intro: true,
            europe_halburn: true,
            europe_woman: true,
            quick_start: true,
            resolution: 4,
            antialiasing: true,
            smooth_textures: true,
            detailed_robos: true,
            widescreen: true,
            camera_pull: 125,
            hud: crate::hud_wide::HudStyle::Plates,
            hud_opacity: 60,
            hud_size: 80,
            label_size: 70,
            hud_hidden: true,
            hud_items: crate::hud_wide::HudItems {
                bomb: false,
                ..Default::default()
            },
            survive_robo: true,
            survive_score: false,
            map_hud: crate::map_hud::MapHud::Top,
            map_hud_robo: false,
            map_edges: false,
            class_badges_game: false,
            gain_notice: false,
            garage_hud: true,
            ds_screens: [super::WidePart::Shops, super::WidePart::Title].into(),
            frame_rate: 120,
            fps_counter: super::Counter::Both,
            vsync: false,
            bindings: {
                let mut b = crate::controls::Bindings::default();
                b.bind_key(0, winit::keyboard::KeyCode::KeyL);
                b.bind_pad(
                    3,
                    crate::controls::PadButton::Named(gilrs::Button::RightThumb),
                );
                b.bind_pad(4, crate::controls::PadButton::Paddle { paddle: 1 });
                b
            },
            language: super::Language::Spanish,
            europe_rom: Some("D:/jeux/cra-europe.nds".into()),
            // Pas écrit : relu à `None`, comme au lancement avant la recherche de la ROM.
            europe: None,
        };
        let text = toml::to_string(&on).expect("écriture");
        assert_eq!(toml::from_str::<Enhancements>(&text), Ok(on));
    }

    #[test]
    fn the_old_fullscreen_setting_reads_as_borderless() {
        use super::Display;
        let mut old: Enhancements = toml::from_str("fullscreen = true\n").expect("texte valide");
        old.upgrade();
        assert_eq!(old.display, Display::Borderless);
        assert!(!old.fullscreen, "rangé dans `display`, plus réécrit");
        let mut new: Enhancements =
            toml::from_str("display = \"fullscreen\"\n").expect("texte valide");
        new.upgrade();
        assert_eq!(new.display, Display::Fullscreen);
        assert_eq!(Display::Fullscreen.cycle(true), Display::Windowed);
        assert_eq!(Display::Windowed.cycle(false), Display::Fullscreen);
    }

    /// Le HUD « un seul écran » (13.5) : en combat, au large, le haut seul (la bande dessous
    /// pour la disposition 4) ; l'écran du bas du jeu, ou sans écran large : la vue telle quelle.
    #[test]
    fn a_wide_hud_shows_the_top_screen_alone() {
        use crate::hud_wide::HudStyle;
        let mut e = Enhancements {
            screens: Layout::Stacked,
            resolution: 4,
            widescreen: true,
            hud: HudStyle::Column,
            ..Enhancements::default()
        };
        let hud = e.with_hud(e.view());
        assert_eq!(
            (hud.layout, hud.swap, hud.band),
            (Layout::TopOnly, false, false)
        );
        e.hud = HudStyle::Band;
        assert!(e.with_hud(e.view()).band);
        // Masqué : le haut seul, jamais la bande.
        e.hud_hidden = true;
        let hidden = e.with_hud(e.view());
        assert_eq!((hidden.layout, hidden.band), (Layout::TopOnly, false));
        e.hud_hidden = false;
        e.hud = HudStyle::Plates;
        e.resolution = 1;
        assert_eq!(
            e.with_hud(e.view()),
            e.view(),
            "pas d'écran large en qualité DS"
        );
    }

    #[test]
    fn auto_swap_brings_the_bottom_forward_in_stylus_scenes() {
        let mut e = Enhancements {
            auto_swap: true,
            screens: Layout::TopOnly,
            ..Enhancements::default()
        };
        assert!(!e.view_for(false, false).swap);
        assert!(e.view_for(true, false).swap, "le bas seul");
        e.swap_screens = true;
        assert!(
            !e.view_for(true, false).swap,
            "déjà échangés : le haut revient"
        );
        // Les deux écrans en entier : rien ne change.
        e.screens = Layout::Stacked;
        assert_eq!(e.view_for(true, false), e.view_for(false, false));
        e.auto_swap = false;
        e.screens = Layout::LargeSmall;
        assert_eq!(e.view_for(true, false), e.view_for(false, false));
        // La touche tenue : le bas en grand, même hors d'une scène au stylet.
        assert_ne!(e.view_for(false, true).swap, e.view_for(false, false).swap);
    }

    /// Au premier lancement, sans fichier de réglages : le jeu de la DS, ses deux écrans, et aucune
    /// option ajoutée allumée (choix du développeur, 2026-12-21). Celles qui valent vrai plus haut
    /// n'agissent qu'au 16:9, éteint ici.
    #[test]
    fn the_first_launch_is_the_ds_game() {
        let s = Enhancements::default();
        let view = s.view();
        assert_eq!(
            (view.layout, view.wide, view.swap),
            (Layout::Stacked, false, false)
        );
        assert!(!s.wide() && !s.hd() && s.camera_pull == 100 && s.frame_rate == 30);
        let added = [
            s.autosave,
            s.skip_intro,
            s.quick_start,
            s.smoothing,
            s.antialiasing,
            s.smooth_textures,
            s.detailed_robos,
            s.auto_swap,
            s.rumble,
            s.europe_halburn,
            s.europe_woman,
        ];
        assert_eq!(added, [false; 11]);
        assert_eq!(s.sound_smoothing, super::SoundSmoothing::Off);
        assert_eq!(s.language, super::Language::English);
    }

    #[test]
    fn a_missing_file_is_the_default() {
        let path = std::path::Path::new("ce/fichier/n/existe/pas.toml");
        assert_eq!(Enhancements::load(path), Enhancements::default());
    }
}
