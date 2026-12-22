//! L'aventure dans le client (EXP-067, System, partie e4b ; Notes, partie e2) : la carte et
//! l'écran qu'elle ouvre, dans une seule boucle, comme `GameFlowLoop` les enchaîne.
//!
//! Image : un aiguilleur. À chaque tour, il fait jouer la scène en cours (la carte ou System)
//! et, quand elle finit, il pose la suivante : la carte s'éteint et s'arrête → System
//! s'installe → System s'éteint → la carte est reprise. La manette du jeu (`g_pad`) est une
//! seule : celle de la carte, prêtée à System pendant qu'il est ouvert. Les temps de chargement
//! entre deux scènes ne sont pas imités (EXP-067, partie e1).
//!
//! Un tour de la carte, de System ou d'Items dure 2 images ; un « tour » de Notes, une seule
//! (ses tours comme ses fondus bloquants) : [`Adventure::frames_per_tour`]. Items et Battle
//! Data montrent deux images par tour ([`Adventure::screens_at`]) : la 3D y a une image
//! d'avance.

use std::borrow::Cow;

use hadron_assets::{
    AssetError, SystemBottomArt, SystemObjArt, SystemObjDownArt, SystemTexts, SystemTopArt,
};
use hadron_formats::SystemBlock;
use hadron_rom::Rom;
use hadron_sim::adventure::EXIT_TO_TITLE;
use hadron_sim::notes::{AdviceState, AdviceTables, NotesScreen, Progress, exits};
use hadron_sim::options::SystemScreen;
use hadron_sim::sound::{Music, SoundRequest};

use crate::battle_data_scene::{
    BattleDataArt, BattleDataContent, BattleDataPainter, BattleDataScene, BattleDataSession,
};
use crate::demo_scene::{DemoAssets, DemoEnd, DemoSession};
use crate::enhancements::WidePart;
use crate::garage_scene::{GarageAssets, GarageDemoAssets, GarageSession};
use crate::items_scene::{ItemLooks, ItemsArt, ItemsScene, ItemsSession};
use crate::map_scene::MapScene;
use crate::movie_scene::{LogosScene, MovieScene};
use crate::notes_scene::{NotesArt, NotesScene, NotesSession};
use crate::system_scene::SystemScene;
use crate::test_fire_scene::TrialSession as TestFireSession;
use crate::title_scene::TitleScene;

/// Le code de sortie de la carte vers Notes (`GameFlowLoop`, état 7), et celui que Notes rend
/// pour revenir à la carte (B au premier niveau).
pub const NOTES: u8 = 7;
pub const NOTES_BACK: i32 = -2;

/// Le code de sortie de la carte vers Items (`GameFlowLoop`, état 10 : `PartsViewerMain(1)`).
pub const ITEMS: u8 = 10;

/// Le code de sortie de la carte vers Battle Data (`GameFlowLoop`, état 9 :
/// `PartsViewerMain(0)`).
pub const BATTLE_DATA: u8 = 9;
/// Le code de sortie de la carte vers le Garage (`GameFlowLoop`, état 4).
pub const GARAGE: u8 = 4;

/// La carte où reprend la partie `block` (EXP-072 e) : montée par le script du jour, puis ses
/// personnages remis là où *Save* les a rangés (EXP-067) ; une partie neuve arrive dans la ville
/// du parc. La fiche du bas et son Robo d'après `saved`. Au lancement (`--game`) et quand *Story*
/// reprend la partie relue dans la puce (`SaveLoadAllOnBoot`).
pub fn resumed_map(
    rom: &Rom,
    block: &[u8],
    saved: &hadron_assets::SavedGame,
) -> anyhow::Result<MapScene> {
    use anyhow::Context;
    let mut town =
        hadron_assets::start_map(rom, block, &saved.player.0).context("carte de départ")?;
    town.field.scene.token = 60;
    let mut scene = MapScene::new(town, saved);
    scene.load_map(rom).context("carte de départ")?;
    // Le Robo de la fiche du bas, posé une fois (il ne bouge pas sur la carte).
    let pose = hadron_assets::plain_file(rom, crate::garage_robo::POSE_FILE)?;
    let mut robo = crate::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
        .context("Robo de la fiche")?;
    scene.show_robo(&mut robo);
    Ok(scene)
}

/// Où reprendre le jeu refait dans une autre langue (13.4, [`Adventure::resume_point`]).
pub enum Resume {
    /// La carte, joueur libre : la partie photographiée comme *Save* la rangerait.
    Map(Box<hadron_formats::Save>),
    /// Le menu de l'écran-titre.
    Title,
}

/// Ce que Battle Data lit, décodé au lancement (ADR-0008 ; choix du développeur, 2026-11-26) :
/// ses images, les listes et les fiches de résultats de la partie, et la 3D de chaque ligne ;
/// relu à chaque ouverture ([`BattleDataAssets::refresh`]).
pub struct BattleDataAssets {
    pub art: BattleDataArt,
    pub content: BattleDataContent,
    pub painter: BattleDataPainter,
}

impl BattleDataAssets {
    /// D'après la sauvegarde `save` (sans partie : aucune pièce).
    pub fn load(rom: &Rom, save: &hadron_formats::Save) -> anyhow::Result<Self> {
        let game = save
            .game
            .clone()
            .unwrap_or_else(hadron_formats::GameBlock::zeroed);
        let content = BattleDataContent::read(rom, &game, save.records.as_deref(), <[u8]>::to_vec)?;
        Ok(Self {
            art: BattleDataArt::load(rom)?,
            painter: BattleDataPainter::load(rom, &content)?,
            content,
        })
    }

    /// La partie `save` relue à l'ouverture (`PartsViewerMain`) : les fiches de résultats, et si
    /// une pièce a été gagnée ou perdue, les listes et leur 3D.
    fn refresh(&mut self, rom: &Rom, save: &hadron_formats::Save) -> anyhow::Result<()> {
        let Some(game) = &save.game else {
            return Ok(());
        };
        let records = save.records.as_deref();
        let rows = crate::battle_data_scene::owned_rows(rom, game)?;
        if rows == self.content.rows {
            self.content.read_records(game, records);
        } else {
            self.content = BattleDataContent::from_rows(rom, game, records, rows)?;
            self.painter.extend(rom, &self.content)?;
        }
        Ok(())
    }
}

/// Ce que l'écran-titre lit, décodé une fois au lancement (EXP-068, partie e2).
#[derive(Clone)]
pub struct TitleAssets {
    pub top: hadron_assets::TitleTopArt,
    pub bottom: hadron_assets::TitleBottomArt,
    pub obj: hadron_assets::TitleObjArt,
    pub texts: hadron_assets::TitleTexts,
    /// Les logos du démarrage, le film d'ouverture (9), celui de la démo (3) et les tables du
    /// décodeur VX (EXP-068, partie g).
    pub logos: hadron_assets::CompanyLogos,
    pub opening: hadron_assets::FilmFiles,
    pub demo_film: hadron_assets::FilmFiles,
    pub vx: hadron_formats::VxTables,
    /// Le décor et les portes au large (13.6), faits à leur premier dessin.
    wide: std::sync::Arc<std::sync::OnceLock<crate::title_wide::TitleWide>>,
}

impl TitleAssets {
    /// Le décor et les portes au large.
    pub fn wide(&self) -> &crate::title_wide::TitleWide {
        (self.wide).get_or_init(|| crate::title_wide::TitleWide::new(self))
    }

    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        Ok(Self {
            wide: Default::default(),
            top: hadron_assets::load_title_top(rom)?,
            bottom: hadron_assets::load_title_bottom(rom)?,
            obj: hadron_assets::load_title_obj(rom)?,
            texts: hadron_assets::load_title_texts(rom)?,
            logos: hadron_assets::load_company_logos(rom)?,
            opening: hadron_assets::load_film(rom, hadron_sim::movie::OPENING_FILM)?,
            demo_film: hadron_assets::load_film(rom, 3)?,
            vx: hadron_assets::load_vx_tables(rom)?,
        })
    }
}

/// Où revient un écran ouvert (Battle Data, System) : la carte, ou l'écran-titre dans un
/// mode (2 le menu, 3 le sous-menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Map,
    Title(i32),
}

/// Les drapeaux des objets dans le bloc de partie (bloc + `0xA5`, un octet par ligne du
/// catalogue, 30 lignes).
const ITEM_FLAGS: (usize, usize) = (0xA5, 30);

/// Ce qu'Items lit, décodé une fois au lancement : ses images, toutes les lignes du catalogue
/// (la liste d'une ouverture les filtre d'après la partie en mémoire), les réglages et les
/// modèles de leurs objets.
#[derive(Clone)]
pub struct ItemsAssets {
    pub art: ItemsArt,
    pub rows: Vec<hadron_assets::ItemRow>,
    pub setups: Vec<hadron_sim::item_view::ItemSetup>,
    pub looks: std::sync::Arc<ItemLooks>,
    /// Les petites images de la collection au large (13.6), faites à sa première ouverture.
    thumbs: std::sync::Arc<std::sync::OnceLock<std::sync::Arc<crate::items_scene::ItemThumbs>>>,
    /// Le message de l'annonce d'une pièce obtenue (`msg_system` 0x156), octets tels quels.
    pub got: Vec<u8>,
}

impl ItemsAssets {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        // Tous les objets possédés : toutes les lignes qui ont un groupe, dans l'ordre de la liste.
        let rows = hadron_assets::item_rows(rom, &[0x0F; ITEM_FLAGS.1])?;
        let setups = ItemsScene::setups(rom, &rows)?;
        let mut looks = ItemLooks::new();
        for row in &rows {
            looks.insert(
                row.file.clone(),
                crate::item_view::ItemLook::load(rom, &row.file)?,
            );
        }
        let messages =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?;
        Ok(Self {
            art: ItemsArt::load(rom)?,
            rows,
            setups,
            looks: std::sync::Arc::new(looks),
            thumbs: Default::default(),
            got: messages
                .get(0x156)
                .map(|m| m.raw.clone())
                .unwrap_or_default(),
        })
    }
}

impl ItemsAssets {
    /// Les petites images de tous les objets.
    pub fn thumbs(&self) -> &std::sync::Arc<crate::items_scene::ItemThumbs> {
        (self.thumbs).get_or_init(|| {
            std::sync::Arc::new(crate::items_scene::item_thumbs(&self.looks, &self.setups))
        })
    }
}

/// Ce que Notes lit : ses images et textes, les tables de l'overlay (décodés au lancement) ; le
/// déblocage et les textes de la fiche du héros, lus dans la partie à chaque ouverture.
#[derive(Clone)]
pub struct NotesAssets {
    pub art: NotesArt,
    pub tables: AdviceTables,
    pub progress: Progress,
    pub args: Vec<String>,
}

/// Les images et les textes de l'écran System, décodés une fois au lancement (ADR-0008).
#[derive(Clone)]
pub struct SystemAssets {
    pub top: SystemTopArt,
    pub obj: SystemObjArt,
    pub texts: SystemTexts,
    pub bottom: SystemBottomArt,
    pub obj_down: SystemObjDownArt,
}

impl SystemAssets {
    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        Ok(Self {
            top: hadron_assets::load_system_top(rom)?,
            obj: hadron_assets::load_system_obj(rom)?,
            texts: hadron_assets::load_system_texts(rom)?,
            bottom: hadron_assets::load_system_bottom(rom)?,
            obj_down: hadron_assets::load_system_obj_down(rom)?,
        })
    }
}

/// Où en est l'aiguilleur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// La carte joue (et s'éteint quand un écran est demandé).
    Map,
    /// La carte s'est arrêtée : au prochain tour, System s'installe (son premier dessin).
    SystemStart,
    /// System joue.
    System,
    /// System est fini : au prochain tour, la carte est reprise (son premier dessin).
    MapReturn,
    /// Le combat libre demandé par une partition (EXP-070) : la séance montée, puis jouée.
    FreeBattleStart,
    FreeBattle,
    /// La carte s'est arrêtée vers Notes : au prochain tour, Notes s'installe (premier dessin).
    NotesStart,
    /// Notes joue, une image par tour.
    Notes,
    /// La carte s'est arrêtée vers Items : au prochain tour, Items s'installe et joue son
    /// premier tour.
    ItemsStart,
    /// Items joue.
    Items,
    /// La carte s'est arrêtée vers Battle Data : au prochain tour, Battle Data s'installe et
    /// joue son premier tour.
    BattleStart,
    /// La carte s'est arrêtée vers le Garage : au prochain tour, le Garage s'installe et joue son
    /// premier tour.
    GarageStart,
    /// Le Garage joue.
    Garage,
    /// Le Garage est parti à l'entraînement (*Test Fire*, EXP-067 G3) : au prochain tour, le
    /// combat se monte et joue son premier tour.
    TrialStart,
    /// L'entraînement joue, un tour toutes les deux images ; quitté, le Garage se rouvre.
    Trial,
    /// Battle Data joue.
    Battle,
    /// L'écran-titre s'installe au prochain tour, dans ce mode (`Main` : 0 l'attente de
    /// l'appui, 2 le menu, 3 le sous-menu ; EXP-068).
    TitleStart(i32),
    /// L'écran-titre joue, un tour par image.
    Title,
    /// L'attente du titre expirée sur une démo de combat : au prochain tour, la démo s'installe
    /// et joue son premier tour (EXP-068, partie f-e).
    DemoStart,
    /// La démo joue, un tour toutes les deux images.
    Demo,
    /// L'attente du titre expirée sur une démo du Garage (`grg01` : 0, `grg02` : 1) : au
    /// prochain tour, le Garage de la démo s'installe et joue son premier tour (EXP-067 G7).
    GarageDemoStart(usize),
    /// La démo du Garage joue, un tour toutes les deux images.
    GarageDemo,
    /// Les logos du démarrage, un tour par image (EXP-068, partie g).
    Logos,
    /// *Mission Battle* de Notes (`MissionCheckRun`, état `0x2D`) : s'ouvre, puis joue, un tour
    /// par image.
    MissionCheckStart,
    MissionCheck,
    /// Le générique de fin joue (`EndingCreditsRun`, `PlayMovie 6`), un tour par image.
    Credits,
    /// L'écran « à suivre » joue (`ToBeContinuedScreenRun`, `PlayMovie 7`), un tour par image.
    Tobe,
    /// Un film joue, un tour toutes les quatre images (`FrameEnd(4)`).
    Movie,
    /// Story sans partie (`SaveGameStateGet` = 0) : l'écran du nom s'installe (EXP-073, c1).
    NameEntryStart,
    /// L'écran du nom joue, un tour par image.
    NameEntry,
    /// L'écran d'effacement des données (`DataClearScreenRun(0)`, code 8 du titre) : son
    /// ouverture, puis ses tours.
    DataClearStart,
    DataClear,
    /// L'écran d'erreur (`SystemErrorScreenRun`) : la sauvegarde abîmée au démarrage, puis
    /// l'effacement imposé ; une écriture ratée, puis l'écran d'où elle venait.
    Error,
    /// Exit to Title sans écran-titre branché (`--game --no-title`) : plus rien ne joue.
    Ended,
    /// `ShopOpen` (EXP-073, la boutique du jour 2) : au prochain tour, la boutique demandée
    /// s'installe et joue son premier tour.
    ShopStart,
    /// La boutique joue, un tour toutes les deux images.
    Shop,
    /// `BrushBattle` (12.5, le concours de nettoyage, état du jeu `0x2E`) : au prochain tour, le
    /// Robo est tiré, l'établi s'installe et joue son premier tour.
    BrushStart,
    /// Le concours joue, un tour toutes les deux images.
    Brush,
    /// `ArcadeRun` (12.5, l'arcade, état du jeu `0xC`) : au prochain tour, le choix du
    /// parcours s'installe et joue son premier tour.
    ArcadeStart,
    /// L'arcade joue.
    Arcade,
    /// `SurvivalBattle` (12.5, la survie, état du jeu `0x30`) : au prochain tour, la file est
    /// tirée et le premier palier joue son premier tour.
    SurviveStart,
    /// La survie joue.
    Survive,
    /// `StartRequest11` (12.5, le combat libre de la borne, état du jeu `0x2F`) : au prochain
    /// tour, le choix de l'arène s'installe et joue son premier tour.
    KioskStart,
    /// La borne joue (ses deux écrans, ses combats).
    Kiosk,
}

/// Les boutiques branchées sur la carte (EXP-073) : la ROM (fiches, pièces, dioramas) et les
/// images des deux boutiques.
pub struct ShopAssets {
    pub rom: std::sync::Arc<Rom>,
    pub parts: crate::parts_shop_scene::PartsShopArtSet,
    pub items: crate::item_shop_scene::ItemShopArtSet,
}

impl ShopAssets {
    pub fn load(rom: std::sync::Arc<Rom>) -> anyhow::Result<Self> {
        Ok(Self {
            parts: crate::parts_shop_scene::PartsShopArtSet::load(&rom)?,
            items: crate::item_shop_scene::ItemShopArtSet::load(&rom)?,
            rom,
        })
    }
}

/// La boutique ouverte.
pub enum ShopSession {
    Parts(Box<crate::parts_shop_scene::PartsShopSession>),
    Items(Box<crate::item_shop_scene::ItemShopSession>),
}

impl ShopSession {
    fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        match self {
            Self::Parts(s) => s.images(first),
            Self::Items(s) => s.images(first),
        }
    }

    fn hd_images(&self, first: bool) -> crate::hd::Recipes {
        match self {
            Self::Parts(s) => s.hd_images(first),
            Self::Items(s) => s.hd_images(first),
        }
    }

    /// La boutique au large, sous son HUD (13.6).
    fn wide_shots(&self) -> crate::garage_scene::Shots {
        match self {
            Self::Parts(s) => s.wide_shots(),
            Self::Items(s) => s.wide_shots(),
        }
    }
}

/// Les six films de l'histoire (EXP-073 c3, d4 ; 12.6), dans l'ordre de
/// [`hadron_sim::movie::STORY_FILMS`], les tables du décodeur et l'incrustation des boutons
/// tactiles.
pub struct StoryMovies {
    pub films: Vec<hadron_assets::FilmFiles>,
    pub vx: hadron_formats::VxTables,
    pub overlay: hadron_assets::MovieOverlayArt,
}

impl StoryMovies {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        Ok(Self {
            films: hadron_sim::movie::STORY_FILMS
                .iter()
                .map(|&n| hadron_assets::load_film(rom, n))
                .collect::<Result<_, _>>()?,
            vx: hadron_assets::load_vx_tables(rom)?,
            overlay: hadron_assets::load_movie_overlay(rom)?,
        })
    }
}

/// La carte, l'écran System quand il est ouvert, et le bloc système de la partie.
/// Les cycles de l'ARM9 de la console par image (263 lignes de 2 130 cycles).
const CYCLES_PER_FRAME: u64 = 560_190;

pub struct Adventure {
    pub map: MapScene,
    pub system: Option<SystemScene>,
    pub step: Step,
    /// Le bloc système en mémoire (`0x020C9208`) : les réglages lus à l'ouverture de System,
    /// changés quand il enregistre.
    pub block: SystemBlock,
    /// Vrai au tour où System vient d'enregistrer : le bloc est à écrire sur la puce
    /// (`SaveSystemBlockWrite`) ; remis à faux au tour suivant.
    pub saved: bool,
    /// Vrai au tour où l'écran d'effacement efface la puce : la sauvegarde est à vider.
    pub erased: bool,
    /// L'écran du nom ouvert depuis le titre pour changer de nom (`Main`, code 7), pas pour une
    /// partie neuve.
    renaming: bool,
    /// Le bloc de partie en mémoire (`0x020CB4E8`, Save : EXP-067, partie e3), s'il est donné
    /// ([`Adventure::with_game`]), et le moment de sa dernière lecture ou écriture
    /// (`g_playTimeMark`) ; `game_saved` vrai au tour où Save demande son écriture.
    pub game: Option<(Vec<u8>, std::time::Instant)>,
    pub game_saved: bool,
    /// Vrai au tour de la première sauvegarde d'une partie neuve : le bloc E600 neuf est écrit
    /// avant les blocs système et de partie.
    pub first_save: bool,
    /// Les améliorations PC allumées (ADR-0015) ; toutes éteintes par défaut.
    pub enhancements: crate::enhancements::Enhancements,
    /// La langue des fichiers chargés (13.4) : celle du lancement ou du dernier changement
    /// appliqué (`map_app::relanguage`), pas le réglage, qui attend le premier moment libre.
    /// L'argent s'écrit dans cette langue (`hadron_sim::adventure::scene::set_money_language`).
    pub loaded_language: crate::enhancements::Language,
    /// Le HUD de la carte au large (13.5) : l'interface du liseré montrée (Y la montre et la
    /// cache), son avancée (0 à 1, elle glisse), et Y tenu au tour d'avant.
    map_hud_open: bool,
    map_hud_slide: f32,
    y_held: bool,
    /// L'écran des rangs (13.6) : ouvert, son fondu (0 à 1), le premier rang de sa liste ; les
    /// touches du tour d'avant (ses appuis), et celles qui ne vont pas au jeu tant qu'elles sont
    /// tenues (L qui l'ouvre, L ou B qui le ferme).
    rank_open: bool,
    rank_fade: f32,
    rank_first: usize,
    /// Le rang sous le curseur de la liste, et les tours que haut ou bas sont tenus (la croix
    /// tenue répète, comme dans les listes du jeu).
    rank_cursor: usize,
    rank_held: u16,
    /// La carte du monde (Phase 13) : Select l'ouvre sur la carte libre au large ; la souris sur
    /// l'écran du haut (pixels DS de l'image au large) et le compte de ses clics.
    pub world: crate::world_map::WorldScreen,
    pub world_pointer: Option<(f32, f32)>,
    pub world_clicks: u32,
    keys_before: u16,
    keys_masked: u16,
    /// L'annonce du gain d'étoiles en cours : avant, après, et le compte des cycles à son début.
    gain: Option<(i32, i32, u64)>,
    /// Amélioration PC (`autosave`), hors du jeu : au tour où une copie de la partie est à
    /// écrire à part, son nom et le bloc de partie tel que Save l'écrirait ; `None` dès le
    /// tour suivant. « jour02 » : le premier tour libre du jour 2 ; « jour01.fin » : le dernier
    /// tour libre du jour 1, donné au changement de jour ; « auto » : la copie de la minuterie
    /// (`autosave_minutes`). La partie en mémoire n'est pas
    /// touchée.
    pub autosave: Option<(String, Vec<u8>)>,
    /// Un `SetDay` vient de changer le jour : la copie du nouveau jour est due dès que le
    /// joueur est libre.
    new_day: bool,
    /// La copie du dernier tour où le joueur était libre, refaite à chacun de ces tours.
    last_free: Option<Vec<u8>>,
    /// `frames` à la dernière copie de la minuterie (`autosave_minutes`), ou au premier moment
    /// libre sur la carte (l'arrivée en jeu) ; `None` avant lui, et de retour à l'écran-titre.
    auto_at: Option<u64>,
    /// La puce : les blocs système et de partie tels que l'appli les y a écrits (au lancement, la
    /// sauvegarde lue), que `Main` relit avant chaque écran-titre (`SaveLoadAllOnBoot`).
    chip: (SystemBlock, Option<Vec<u8>>),
    /// Le bloc E600 (les fiches de résultats *Multiplayer* et *Nintendo WFC*) : seuls les combats
    /// sans fil, hors du projet, l'écriraient ; il ne change donc qu'à l'effacement. (Le bloc
    /// BC00, les données de connexion Wi-Fi, n'est jamais lu.)
    pub records: Vec<u8>,
    assets: SystemAssets,
    /// Notes, s'il est donné ([`Adventure::with_notes`]), et sa séance quand il est ouvert.
    notes_assets: Option<NotesAssets>,
    pub notes: Option<NotesSession>,
    /// Items, s'il est donné ([`Adventure::with_items`]), et sa séance quand il est ouvert.
    items_assets: Option<ItemsAssets>,
    pub items: Option<ItemsSession>,
    /// Les pièces de Robo, pour leur annonce ([`Adventure::with_parts`]).
    parts_assets: Option<crate::part_get::PartsAssets>,
    /// L'annonce d'une pièce obtenue, quand la carte montre sa fiche en bas (EXP-071, 12.2 d3).
    pub announcer: crate::part_get::Announcer,
    /// Battle Data, s'il est donné ([`Adventure::with_battle_data`]), et sa séance.
    battle_assets: Option<BattleDataAssets>,
    /// Le Garage, s'il est donné ([`Adventure::with_garage`]), et sa séance.
    garage_assets: Option<Box<GarageAssets>>,
    /// Ce que la souris désigne au Garage au large, pour le tour qui vient (13.6).
    pub garage_pick: Option<hadron_sim::garage::Pick>,
    /// Rangée dans une boîte (sa `Garage` pèse 14 Ko) : l'aiguilleur reste petit.
    pub garage: Option<Box<GarageSession>>,
    /// L'entraînement en cours, puis la fiche avec laquelle le Garage se rouvre.
    pub trial: Option<Box<TestFireSession>>,
    /// Le combat libre (EXP-070) : ce qu'il faut pour le monter (la ROM, notre Robo, la
    /// sauvegarde), et la séance en cours.
    free_battle_assets: Option<FreeBattleAssets>,
    pub free_battle: Option<Box<crate::free_battle_scene::FreeBattleSession>>,
    /// Pour les juges : un réglage posé sur chaque séance de combat dès sa création (les tours
    /// du relevé suivis, les graines du retour, l'aide à 1 PV).
    #[allow(clippy::type_complexity)]
    pub free_battle_setup:
        Option<Box<dyn FnMut(&mut crate::free_battle_scene::FreeBattleSession) + Send>>,
    /// Pour les juges : les deux dernières images du combat qui vient de finir (la fin du fondu
    /// du rêve), gardées après la sortie, et les deux images que montrait la séance.
    pub battle_exit: [Option<(Vec<u8>, Vec<u8>)>; 2],
    pub battle_shown: [(Vec<u8>, Vec<u8>); 2],
    /// Leurs recettes haute définition (13.5).
    pub battle_shown_hd: [crate::hd::Recipes; 2],
    /// Le dessin haute définition demandé au tour d'avant : à un changement, le Robo de la fiche
    /// de la carte (peint une fois) est repeint avec ou sans sa notice.
    hd_before: bool,
    /// Les cycles de la console depuis notre départ (560 190 par image) : le compteur
    /// d'`OS_GetTick` en est le 1/64 (`ReadTickCounter`, la graine posée après un combat).
    // décision : le compteur part de 0 au lancement et ne compte pas les chargements (la console
    // compte le temps réel) ; sa valeur exacte n'est pas imitable.
    pub cycles: u64,
    garage_resume: Option<hadron_sim::garage::TestFireExit>,
    /// Le Garage a écrit dans la partie : ses images et ses pièces sont relues à sa prochaine
    /// ouverture.
    garage_stale: bool,
    pub battle: Option<BattleDataSession>,
    /// Les boutiques ([`Adventure::with_shops`]) et celle qui est ouverte.
    shop_assets: Option<ShopAssets>,
    /// Le concours de nettoyage, s'il est branché ([`Adventure::with_brush`]), et ouvert.
    brush_assets: Option<Box<crate::brush_contest::BrushAssets>>,
    pub brush: Option<Box<crate::brush_contest::BrushSession>>,
    /// L'arcade, si elle est branchée ([`Adventure::with_arcade`]), et ouverte.
    arcade_assets: Option<Box<crate::arcade_session::ArcadeAssets>>,
    pub arcade: Option<Box<crate::arcade_session::ArcadeSession>>,
    /// La survie, si elle est branchée ([`Adventure::with_survive`]), et ouverte.
    survive_assets: Option<Box<crate::survive_session::SurviveAssets>>,
    pub survive: Option<Box<crate::survive_session::SurviveSession>>,
    /// Le combat libre de la borne, ouvert (il lit ce que le combat libre a branché :
    /// [`Adventure::with_free_battle`]).
    pub kiosk: Option<Box<crate::kiosk_session::KioskSession>>,
    pub shop: Option<ShopSession>,
    /// La durée que lit le premier tour de la prochaine boutique (`FramesSinceLastTick` : le
    /// temps de chargement de la console) ; `None` : celle de sa mise en place. Les juges la
    /// posent depuis le relevé ; le client n'imite pas les chargements.
    pub shop_first_frames: Option<u8>,
    /// La boutique demandée (genre, fiche), gardée pendant l'aller-retour de *Test Fire*.
    shop_request: Option<(u8, String)>,
    /// La sortie de la boutique de pièces vers *Test Fire* : les pièces de l'essai, puis la place
    /// à reprendre (`PartsShopResumeAfterTestFire`).
    shop_resume: Option<hadron_sim::shop::parts::Exit>,
    /// Le stylet posé (lu par Notes à chaque fin d'image, par Items à chaque tour), et posé au
    /// tour d'avant (le Garage voit le stylet qui se pose).
    pub touching: bool,
    pub touch_was_down: bool,
    /// La place du stylet sur l'écran du bas (le Garage la lit) : le centre par défaut.
    pub touch_at: (i32, i32),
    /// Son déplacement entre ses deux dernières lectures (`TouchDeltaX`, `TouchDeltaY` ; *Polish
    /// Robo*), s'il est connu ; sinon la séance le prend d'un tour à l'autre.
    pub touch_delta: Option<(i32, i32)>,
    /// L'écran-titre, s'il est donné ([`Adventure::with_title`]), sa scène quand il joue, la
    /// fiche de sortie que `Main` lui repasse (`0x027E3A18` : choix, sous-choix, case du bas),
    /// et où reviennent Battle Data et System.
    title_assets: Option<TitleAssets>,
    pub title: Option<TitleScene>,
    record: [i32; 3],
    back: Back,
    /// Les images jouées depuis le lancement : le compteur de tics de la console en découle
    /// (l'attente de l'écran-titre).
    frames: u64,
    /// Le titre s'ouvre au blanc (après le film d'ouverture, au lancement) ou au noir.
    title_white: bool,
    /// Les démos de combat, si elles sont données ([`Adventure::with_demos`]), la séance de
    /// celle qui joue, la place dans la suite des cinq démos de `Main` (0 à 4) et le rang de
    /// la prochaine démo de combat (`0x020D0BF0` : 0 ou 1).
    demo_assets: Vec<DemoAssets>,
    // Dans une boîte : 49 Ko de moins dans l'`Adventure`, que `--game` déplace plusieurs fois sur
    // la pile du fil principal (1 Mo sous Windows) au démarrage.
    pub demo: Option<Box<DemoSession>>,
    demo_slot: u8,
    demo_rank: usize,
    /// Les démos du Garage ([`Adventure::with_garage_demos`]) et ce que lit celle qui joue.
    garage_demos: Option<Box<GarageDemoAssets>>,
    garage_demo: Option<Box<GarageDemoInput>>,
    /// Les logos et le film en cours (dans une boîte : deux mémoires de fonds de 128 Kio).
    pub logos: Option<Box<LogosScene>>,
    pub movie: Option<Box<MovieScene>>,
    /// La mémoire de Notes (`AdviceState`), gardée pendant un écran que Notes a ouvert (un film, le
    /// générique, un combo, *Mission Battle*) : il finit, Notes se rouvre dessus.
    notes_kept: Option<AdviceState>,
    /// L'écran *Mission Battle* de Notes : ses images (lues à la première ouverture), sa scène, et
    /// la mission qui y a été choisie (groupe, rang, place du curseur), jouée sans rien ranger de
    /// son résultat.
    mission_check_art: Option<Box<crate::mission_check_scene::MissionCheckArtSet>>,
    mission_check: Option<Box<crate::mission_check_scene::MissionCheckScene>>,
    notes_mission: Option<((i32, i32), hadron_sim::mission_check::Kept)>,
    /// L'écran du nom d'une partie neuve, s'il est donné ([`Adventure::with_name_entry`]), et
    /// sa scène quand il joue.
    name_assets: Option<Box<crate::name_entry_scene::NameEntryArt>>,
    /// Les films de l'histoire, s'ils sont donnés ([`Adventure::with_story_movies`]).
    story_movies: Option<Box<StoryMovies>>,
    /// Le générique de fin : ses images, s'il est donné ([`Adventure::with_credits`]), et sa
    /// scène quand il joue.
    credits_assets: Option<Box<crate::credits_scene::CreditsArtSet>>,
    pub credits: Option<Box<crate::credits_scene::CreditsScene>>,
    /// L'écran « à suivre » : ses images, s'il est donné ([`Adventure::with_tobe`]), et sa scène
    /// quand il joue.
    tobe_assets: Option<Box<crate::tobe_scene::TobeArtSet>>,
    pub tobe: Option<Box<crate::tobe_scene::TobeScene>>,
    pub name_entry: Option<Box<crate::name_entry_scene::NameEntryScene>>,
    /// L'écran d'effacement : ses images, s'il est donné, et sa séance quand il est ouvert.
    data_clear_assets: Option<Box<crate::data_clear_scene::DataClearArtSet>>,
    pub data_clear: Option<Box<crate::data_clear_scene::DataClearScene>>,
    /// L'écran d'erreur, s'il est donné ([`Adventure::with_errors`]), en cours, et l'étape qui
    /// suit.
    error_art: Option<Box<crate::error_scene::ErrorArt>>,
    pub error: Option<Box<crate::error_scene::ErrorScene>>,
    after_error: Step,
    /// La sauvegarde lue au lancement est abîmée (`BackupCorruptFlag`) : l'écran d'erreur après
    /// les logos, puis l'effacement imposé.
    pub broken_save: bool,
    /// La puce d'avant la dernière écriture, reprise si elle rate.
    chip_before: Option<(SystemBlock, Option<Vec<u8>>)>,
    /// Pour les juges : l'état du générateur au départ du jour 1 (`AdvDirectorInit`), ou la
    /// graine de `Main` quand Story reprend une partie, relevés ; sinon le compteur de tics, comme
    /// `Main` (`RandSeed(ReadTickCounter())`, après chaque écran-titre).
    pub new_game_seed: Option<u32>,
    /// Les demandes de son du dernier tour, dans l'ordre du jeu (intermède « le son des
    /// écrans ») ; au premier tour, aussi celles du démarrage.
    pub sounds: Vec<SoundRequest>,
    /// Les demandes ont été rendues par un tour : le suivant repart d'une liste vide.
    sounds_done: bool,
    /// Le premier tour n'a pas encore joué (le démarrage du son).
    started: bool,
    /// Le titre suit directement un film (`Main` n'arrête pas les bruitages avant lui).
    after_movie: bool,
    /// Le film en cours vient de l'histoire (`PlayMovie`) : fini, la carte reprend. Le film
    /// n° 3 sert aussi de démo à l'écran-titre.
    story_movie: bool,
    /// La musique de la carte (`AdvMapPlayBgm`, [`hadron_assets::map_music`]) ; −1 : aucune.
    map_music: i32,
    /// Le son du jeu, s'il est donné ([`Adventure::with_sound`]) : un seul pour tous les écrans
    /// et les combats, comme sur la console ; et les points de son du dernier tour.
    pub engine: Option<Box<hadron_assets::BattleSound>>,
    pub points: Vec<[i16; 2]>,
    /// La ROM, pour brancher les pupitres des combats dans le son du jeu.
    sound_rom: Option<std::sync::Arc<Rom>>,
    /// La ROM, pour changer de carte par les passages ([`Adventure::with_maps`]) ; sans elle,
    /// un passage franchi laisse la carte au noir.
    maps: Option<std::sync::Arc<Rom>>,
    /// Les tours déjà passés à changer de carte (`AdvDirectorMapLoadStates`, pas 0 à 5).
    map_loading: u8,
}

/// La musique de l'écran-titre : `SoundBgmPlay(0x34)` dans `Main`, après le film d'ouverture
/// (constante rangée en `[sp + 0xC]`) `[CRA][code lu ; relevé : 52]`.
const TITLE_MUSIC: i32 = 0x34;

/// Ce que lit la démo du Garage qui joue : ses touches enregistrées, le tour (0 le premier), la
/// manette rejouée et l'état du stylet rejoué (`TouchStateUpdate`). Au tour k, la manette de
/// l'enregistrement k, le stylet de l'enregistrement k + 1 `[CRA][CONFIRMÉ EXP-067 G7]`.
/// Ce qu'il faut pour monter le combat libre (EXP-070).
struct FreeBattleAssets {
    rom: std::sync::Arc<Rom>,
    loadout: hadron_assets::Loadout,
    save: Option<std::sync::Arc<hadron_formats::Save>>,
}

pub struct GarageDemoInput {
    replay: hadron_assets::Replay,
    tour: usize,
    pad: hadron_sim::adventure::Pad,
    touch: hadron_sim::garage::TouchState,
}

/// L'état (`+0x14`) de la partie en mémoire ; 0 sans elle.
fn state_of(game: &Option<(Vec<u8>, std::time::Instant)>) -> i32 {
    (game.as_ref())
        .and_then(|(block, _)| block.get(0x14..0x18))
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Adventure {
    pub fn new(map: MapScene, block: SystemBlock, assets: SystemAssets) -> Self {
        Self {
            map,
            system: None,
            step: Step::Map,
            chip: (block.clone(), None),
            records: hadron_formats::new_records(),
            block,
            saved: false,
            renaming: false,
            game: None,
            game_saved: false,
            first_save: false,
            assets,
            notes_assets: None,
            notes: None,
            items_assets: None,
            items: None,
            parts_assets: None,
            announcer: Default::default(),
            battle_assets: None,
            battle: None,
            shop_assets: None,
            brush_assets: None,
            brush: None,
            arcade_assets: None,
            arcade: None,
            survive_assets: None,
            survive: None,
            kiosk: None,
            shop: None,
            shop_first_frames: None,
            shop_request: None,
            shop_resume: None,
            garage_assets: None,
            garage_pick: None,
            garage: None,
            trial: None,
            free_battle_assets: None,
            free_battle: None,
            free_battle_setup: None,
            battle_exit: [None, None],
            battle_shown: Default::default(),
            battle_shown_hd: Default::default(),
            hd_before: false,
            cycles: 0,
            garage_resume: None,
            garage_stale: false,
            touching: false,
            touch_was_down: false,
            touch_at: (128, 96),
            touch_delta: None,
            title_assets: None,
            title: None,
            record: [0, 0, 3],
            back: Back::Map,
            frames: 0,
            title_white: true,
            demo_assets: Vec::new(),
            demo: None,
            demo_slot: 0,
            garage_demos: None,
            garage_demo: None,
            demo_rank: 0,
            logos: None,
            movie: None,
            name_assets: None,
            story_movies: None,
            credits_assets: None,
            credits: None,
            notes_kept: None,
            mission_check_art: None,
            mission_check: None,
            notes_mission: None,
            tobe_assets: None,
            tobe: None,
            name_entry: None,
            data_clear_assets: None,
            data_clear: None,
            error_art: None,
            error: None,
            after_error: Step::Map,
            broken_save: false,
            chip_before: None,
            erased: false,
            new_game_seed: None,
            sounds: Vec::new(),
            sounds_done: false,
            started: false,
            after_movie: false,
            story_movie: false,
            map_music: -1,
            engine: None,
            points: Vec::new(),
            sound_rom: None,
            maps: None,
            map_loading: 0,
            enhancements: crate::enhancements::Enhancements::default(),
            loaded_language: crate::enhancements::Language::English,
            map_hud_open: false,
            map_hud_slide: 0.0,
            y_held: false,
            rank_open: false,
            rank_fade: 0.0,
            rank_first: 0,
            rank_cursor: 0,
            rank_held: 0,
            world: Default::default(),
            world_pointer: None,
            world_clicks: 0,
            keys_before: 0,
            keys_masked: 0,
            gain: None,
            autosave: None,
            new_day: false,
            last_free: None,
            auto_at: None,
        }
    }

    /// La musique de la carte (sans elle, la carte est muette).
    pub fn with_map_music(mut self, seq: i32) -> Self {
        self.map_music = seq;
        // L'entrée sur la carte déjà faite : sa musique retenue (`D + 0x300`).
        self.map.field.scene.music_seq = seq;
        self
    }

    /// Les passages vers les autres cartes (EXP-072 e) : la ROM d'où les lire.
    pub fn with_maps(mut self, rom: std::sync::Arc<Rom>) -> Self {
        self.world.load(rom.clone());
        self.maps = Some(rom);
        self
    }

    /// Le passage franchi, fondu au noir fini ([`hadron_sim::adventure::Field::loading`]) : le
    /// jeu passe 6 tours à défaire l'ancienne carte et charger la nouvelle (la manette seule,
    /// les écrans éteints), puis au 7ᵉ entre sur la nouvelle carte, demande sa musique
    /// (`AdvMapPlayBgm`) et joue ce tour `[CRA][CONFIRMÉ EXP-072]` (le juge `map_visit_frames`).
    /// Rend vrai si ce tour est pris par le chargement.
    fn map_loading_tour(&mut self, keys: u16, frames: u16) -> bool {
        let Some(rom) = self.maps.clone() else {
            return false;
        };
        if self.game.is_none() {
            return false;
        }
        // Un passage franchi, un `ChangeMap` du script ou un `SetDay` (EXP-073 : le jour 1).
        let field = &self.map.field;
        if field.loading().is_none()
            && field.loading_named().is_none()
            && field.loading_day().is_none()
        {
            return false;
        }
        // `SetDay` : le jour écrit dans la partie même (`0x020D0828`).
        if let (Some(day), Some((block, _))) = (field.loading_day(), self.game.as_mut()) {
            hadron_assets::set_game_day(block, day);
            // Au premier tour du chargement : la copie de fin du jour qui s'achève.
            if !self.new_day
                && let Some(copy) = self.last_free.take()
            {
                let name = format!("jour{:02}.fin", hadron_assets::game_day(&copy));
                self.autosave = Some((name, copy));
            }
            self.new_day = true;
        }
        let Some((block, _)) = self.game.as_ref() else {
            return false;
        };
        if self.map_loading < 6 {
            if self.map_loading < 2 {
                self.map.field.loading_footstep();
                self.sounds.extend(self.map.field.sounds.iter().copied());
            }
            self.map.field.pad.read(keys, frames);
            self.map_loading += 1;
            return true;
        }
        self.map_loading = 0;
        // (Celles du tour d'avant sont déjà passées.)
        self.map.field.sounds.clear();
        let entered = hadron_assets::map_table(&rom).and_then(|table| {
            let player = self.map.player_name().to_owned();
            hadron_assets::pass_to_map(&rom, &table, block, &player, &mut self.map.field)?;
            self.map.load_map(&rom)?;
            hadron_assets::map_music(&rom, self.map.field.map as u32)
        });
        match entered {
            Ok(music) => {
                self.map_music = music;
                // Les demandes des événements du chargement, avant la musique de la carte.
                self.sounds.append(&mut self.map.field.sounds);
                if self.map.field.entry_music {
                    self.say_map_entry(false);
                }
            }
            Err(error) => {
                // La carte reste au noir ; plus de passage tenté.
                eprintln!("changement de carte : {error:#}");
                self.maps = None;
            }
        }
        false
    }

    /// Le son du jeu (`BattleSound::screens`) : chaque tour lui passe ses demandes et rend ses
    /// points dans [`Adventure::points`].
    pub fn with_sound(
        mut self,
        engine: hadron_assets::BattleSound,
        rom: std::sync::Arc<Rom>,
    ) -> Self {
        self.engine = Some(Box::new(engine));
        self.sound_rom = Some(rom);
        self.assume_running();
        self
    }

    /// Le son déjà en route au départ (un film relevé depuis une sauvegarde d'état) : pas de
    /// démarrage au premier tour.
    pub fn already_started(mut self) -> Self {
        self.started = true;
        self.assume_running();
        self
    }

    /// Le moteur mis dans l'état d'un jeu déjà en route : le jeu de sons des écrans, et sur la
    /// carte sa musique en cours.
    fn assume_running(&mut self) {
        let bgm = if self.step == Step::Map {
            self.map_music
        } else {
            -1
        };
        if self.started
            && let Some(engine) = self.engine.as_mut()
        {
            engine.assume_running(2, bgm);
        }
    }

    /// Les appels faits à NitroSystem depuis le dernier appel (pour les juges).
    pub fn take_sound_calls(&mut self) -> Vec<hadron_audio::game::NitroCall> {
        self.engine
            .as_mut()
            .map_or_else(Vec::new, |e| e.game.take_calls())
    }

    /// Une demande de son de ce tour.
    fn say(&mut self, request: SoundRequest) {
        self.sounds.push(request);
    }

    /// Les sons communs `sounds` (`SoundCommonSePlay(1, n)`) d'un écran.
    fn say_common(&mut self, sounds: &[u8]) {
        self.sounds
            .extend(sounds.iter().map(|&n| SoundRequest::Screen(n)));
    }

    /// Ce que le script vient de changer, rangé dans la partie : les pièces données ou retirées
    /// (`PartGive` ; une pièce portée qu'on n'a plus est remplacée, `LoadoutReplaceInvalidParts`),
    /// la jauge de Fusion (la variable 0x1C), les drapeaux de `SystemFlagSet`, la saleté, l'argent.
    fn store_gifts(&mut self) {
        use hadron_sim::adventure::director::SYSTEM_SET;
        let scene = &mut self.map.field.scene;
        let gifts = std::mem::take(&mut scene.gifts);
        let gauge = std::mem::take(&mut scene.gauge_set).then_some(scene.gauge);
        let flags = scene.system.keys().any(|k| k & SYSTEM_SET != 0);
        let rom = self
            .free_battle_assets
            .as_ref()
            .map(|a| &a.rom)
            .or(self.sound_rom.as_ref());
        if let Some((block, _)) = self.game.as_mut() {
            if let Some(gauge) = gauge {
                hadron_assets::set_fusion_gauge(block, gauge);
            }
            if flags {
                hadron_assets::store_system_values(block, &scene.system);
                scene.system.retain(|k, _| k & SYSTEM_SET == 0);
            }
            if let Some(rom) = rom
                && !gifts.is_empty()
            {
                for (genre, name, n) in gifts {
                    hadron_assets::give_part(rom, block, genre, &name, n);
                }
                let worn = hadron_assets::worn_parts(block);
                let now =
                    hadron_assets::replace_forbidden_parts(rom, block, &Default::default(), false);
                self.garage_stale = true;
                self.sync_game();
                if now != worn {
                    self.show_worn_robo();
                }
            }
        }
        self.store_dirt_sets();
        // L'argent posé par le script (`SetVar` de destination 4), rendu à la partie.
        if std::mem::take(&mut self.map.field.scene.money_set)
            && let Some((block, _)) = self.game.as_mut()
        {
            hadron_assets::store_money(block, self.map.field.scene.money as u32);
        }
    }

    /// Les niveaux de saleté que le script vient de poser (`PartDirt` mode 1), écrits dans la
    /// partie ; la saleté relue.
    fn store_dirt_sets(&mut self) {
        let sets = std::mem::take(&mut self.map.field.scene.dirt_sets);
        if sets.is_empty() {
            return;
        }
        let rom = self
            .free_battle_assets
            .as_ref()
            .map(|a| &a.rom)
            .or(self.sound_rom.as_ref());
        if let (Some((block, _)), Some(rom)) = (self.game.as_mut(), rom)
            && let Ok(common) = hadron_assets::read_sheet::<hadron_formats::Common>(
                rom,
                hadron_assets::COMMON_FILE,
                hadron_formats::COMMON_SIZE,
            )
        {
            let rules = hadron_assets::dirt_rules(&common);
            for level in sets {
                hadron_assets::store_dirt_level(rom, block, &rules, level);
            }
        }
        self.sync_game();
    }

    /// La fiche du bas de la carte montre le Robo porté de la partie, tel qu'une séance ou un script
    /// vient de le laisser (pièces, saleté).
    fn show_worn_robo(&mut self) {
        let (Some(assets), Some((block, _))) = (self.garage_assets.as_ref(), self.game.as_ref())
        else {
            return;
        };
        match assets.sheet_robo(block) {
            Ok(mut robo) => self.map.show_robo(&mut robo),
            Err(e) => eprintln!("Garage : {e:#}"),
        }
    }

    /// Ce que les scripts lisent dans la partie, relu quand autre chose que la carte l'a changée
    /// (le Garage, un combat, une boutique) : la saleté des pièces possédées (`PartDirt`), puis
    /// [`hadron_assets::read_game`].
    fn sync_game(&mut self) {
        let Some((block, _)) = self.game.as_ref() else {
            return;
        };
        let scene = &mut self.map.field.scene;
        scene.dirt = hadron_assets::owned_dirt(block);
        if let Some(rom) = &self.maps
            && let Err(e) = hadron_assets::read_game(rom, block, scene)
        {
            eprintln!("partie relue : {e:#}");
        }
    }

    /// `AdvMapPlayBgm` : le jeu de sons des écrans et la musique d'entrée
    /// ([`hadron_sim::adventure::Field::entry_bgm`] ; `stored` : un retour sur la carte rangée).
    fn say_map_entry(&mut self, stored: bool) {
        let seq = self.map.field.entry_bgm(stored, self.map_music);
        self.say(SoundRequest::SetLoad(2));
        self.say(SoundRequest::Bgm(seq));
    }

    /// La fin d'un combat (`CombatLoopBack` : tout s'arrête ; le jeu de sons des écrans) puis les
    /// `pops` dépilements (`OverlayModeMenus`, `UpperLoopB`, `GameFlowLoop` pour *Test Fire*).
    fn say_combat_end(&mut self, pops: usize) {
        self.say(SoundRequest::StopEverything);
        self.say(SoundRequest::SetLoad(2));
        for _ in 0..pops {
            self.say(SoundRequest::Music(Music::Resume));
        }
    }

    /// Les pas de son du Garage : la musique des maquettes (le nom écrit dans la fiche du
    /// diorama monté), la pile.
    fn say_garage_steps(&mut self, steps: &[hadron_sim::part_view::SoundStep]) {
        use hadron_sim::part_view::{ModelMusic, SoundStep};
        for &step in steps {
            let request = match step {
                SoundStep::Push => SoundRequest::BgmPush,
                SoundStep::Pop => SoundRequest::Music(Music::Resume),
                SoundStep::Request(r) => r,
                // Traduit par le Garage avant de sortir ; rien à faire ici.
                SoundStep::Unmount => continue,
                SoundStep::Music(m) => {
                    let (Some(session), Some(assets)) = (&self.garage, &self.garage_assets) else {
                        continue;
                    };
                    let parts = &session.garage.parts;
                    let file = match m {
                        ModelMusic::Worn => parts.dioramas.lines[parts.diorama].file.clone(),
                        ModelMusic::Line(n) => parts.dioramas.lines[n].file.clone(),
                        ModelMusic::Parts => "DIO_PARTS".to_owned(),
                        ModelMusic::Brush => "DIO_BRUSH".to_owned(),
                    };
                    match hadron_assets::diorama_music(&assets.rom, &file) {
                        Ok(name) => SoundRequest::Named(hadron_sim::sound::SeqName::new(&name)),
                        Err(e) => {
                            eprintln!("musique du Garage : {e:#}");
                            continue;
                        }
                    }
                }
            };
            self.say(request);
        }
    }

    /// `GameFlowLoop` (Garage) et `UpperLoopB` (démos) : la musique empilée puis arrêtée.
    fn say_push_and_stop(&mut self) {
        self.say(SoundRequest::BgmPush);
        self.say(SoundRequest::Music(Music::Stop { fade: 0 }));
    }

    /// Les ressources du Garage, si elles sont données.
    pub fn garage_assets(&self) -> Option<&GarageAssets> {
        self.garage_assets.as_deref()
    }

    /// Les démos du Garage branchées sur l'écran-titre (il faut aussi le Garage et une partie ;
    /// sans eux, leur place de la suite est sautée).
    pub fn with_garage_demos(mut self, demos: GarageDemoAssets) -> Self {
        self.garage_demos = Some(Box::new(demos));
        self
    }

    /// Les démos de combat branchées sur l'écran-titre (sans elles, l'attente rouvre le titre).
    pub fn with_demos(mut self, demos: Vec<DemoAssets>) -> Self {
        self.demo_assets = demos;
        self
    }

    /// L'attente du titre expirée (code 5) : `Main` joue la démo de la place suivante de sa
    /// suite (0 et 2 : les combats, au rang qui alterne ; 1 et 4 : le Garage, `grg01` puis
    /// `grg02` ; 3 : le film). Une démo sans ses ressources est sautée : la place avance comme
    /// au jeu, puis le film d'ouverture et le titre, comme après une démo allée au bout.
    fn next_demo(&mut self) -> Step {
        let slot = self.demo_slot;
        self.demo_slot = (slot + 1) % 5;
        if matches!(slot, 0 | 2) && self.demo_rank < self.demo_assets.len() {
            return Step::DemoStart;
        }
        let garage_ready =
            self.garage_demos.is_some() && self.garage_assets.is_some() && self.game.is_some();
        if matches!(slot, 1 | 4) && garage_ready {
            return Step::GarageDemoStart(usize::from(slot == 4));
        }
        self.start_movie(if slot == 3 {
            3
        } else {
            hadron_sim::movie::OPENING_FILM
        })
    }

    /// `MoviePlayerRun` : le film `number` (9 l'ouverture, 3 la démo) ; sans lui, le titre sur
    /// « appuie », au blanc, comme après le film d'ouverture.
    fn start_movie(&mut self, number: u32) -> Step {
        self.movie = self.title_assets.as_ref().and_then(|a| {
            let film = if number == 3 {
                &a.demo_film
            } else {
                &a.opening
            };
            // `Main` : la démo (film n° 3) sautable, l'ouverture non.
            MovieScene::new(film, &a.vx, if number == 3 { 2 } else { 0 }).map(Box::new)
        });
        self.story_movie = false;
        if self.movie.is_some() {
            // `Main` : les bruitages arrêtés, `SoundSetLoad(2)`, puis `MoviePlayerRun`.
            self.say(SoundRequest::EffectsStopFade(0));
            self.say(SoundRequest::SetLoad(2));
            Step::Movie
        } else {
            self.title_white = true;
            Step::TitleStart(0)
        }
    }

    /// Un tour du film ; A, B, Start ou le stylet sautent le film n° 3. Fini, `Main` passe à la
    /// suite : après l'ouverture, le titre au blanc ; après le film n° 3 allé au bout,
    /// l'ouverture ; sauté, le titre au noir.
    fn movie_tour(&mut self, keys: u16, frames: u16) {
        let pad = &mut self.map.field.pad;
        let Some(movie) = self.movie.as_mut() else {
            self.step = Step::TitleStart(0);
            return;
        };
        let tour = movie.tour(pad.pressed, self.touching.then_some(self.touch_at));
        pad.read(keys, frames);
        let number = movie.number;
        for cue in &tour.cues {
            self.sounds.push(match *cue {
                hadron_sim::movie::MovieCue::Play(n) => SoundRequest::Cue {
                    mode: 1,
                    arc: 4,
                    index: n.into(),
                },
                hadron_sim::movie::MovieCue::PlayAll(n) => SoundRequest::Cue {
                    mode: 10,
                    arc: 4,
                    index: n.into(),
                },
                hadron_sim::movie::MovieCue::Stop(n) => SoundRequest::CueStop {
                    arc: 4,
                    index: n.into(),
                },
            });
        }
        let Some(result) = tour.done else {
            return;
        };
        // La fin de `MoviePlayerRun` : le jeu de sons des écrans (sauf le film n° 4, qui garde
        // le sien) ; après l'ouverture, `Main` lance la musique du titre, qui suit sans arrêter
        // les bruitages.
        if number != 4 {
            self.sounds.push(SoundRequest::SetLoad(2));
        }
        // Un film de l'histoire : `GameFlowLoop` reprend l'aventure (`AdvDirectorInit`).
        if self.story_movie {
            self.step = self.after_story_screen();
            return;
        }
        if number != 3 {
            self.sounds.push(SoundRequest::Bgm(TITLE_MUSIC));
            self.after_movie = true;
        }
        // La scène du film (au blanc ou au noir) reste montrée jusqu'à l'écran suivant.
        self.step = match (number, result) {
            (3, 0) => self.start_movie(hadron_sim::movie::OPENING_FILM),
            (3, _) => {
                self.title_white = false;
                Step::TitleStart(0)
            }
            _ => {
                self.title_white = true;
                Step::TitleStart(0)
            }
        };
    }

    /// Les PV de notre Robo dans le combat joué (l'histoire, l'arcade, la survie, la borne,
    /// *Test Fire*) ; `None` hors d'un combat et dans les démos (amélioration PC `rumble`).
    pub fn our_hp(&self) -> Option<i32> {
        match self.step {
            Step::FreeBattle | Step::Arcade | Step::Survive => {
                self.free_battle.as_ref().map(|s| s.training.health.hp)
            }
            Step::Trial => self.trial.as_ref().map(|s| s.training.health.hp),
            Step::Kiosk => self.kiosk.as_ref()?.training().map(|t| t.health.hp),
            _ => None,
        }
    }

    /// Le HUD de la carte au large d'un tour (13.5), s'il est choisi et que la carte est
    /// montrée ; rien de dessiné pendant un script (l'écran du haut seul quand même).
    pub fn map_hud(&self) -> Option<crate::map_hud::MapHudValues> {
        let s = &self.enhancements;
        // Le tour où un écran ou un combat s'ouvre montre encore la carte : pas les deux écrans de
        // la DS le temps d'un éclair.
        let opening =
            self.step != Step::Map && self.part() == Some(WidePart::Map) && !self.announcer.posed();
        if !s.wide_in(WidePart::Map) || !(self.map_on_screen() || opening) {
            return None;
        }
        // L'écran des rangs et l'annonce du gain (13.6), aussi sans liseré ni dégradé.
        let rank = crate::rank_screen::RankValues {
            art: self.map.rank_art(),
            thresholds: self.map.panel().class_thresholds,
            stars: self.map.stars(),
            game_badges: s.class_badges_game,
            language: crate::menu_text::menu_language(s),
            level_word: self.map.panel().level_word.clone(),
            screen: self.rank_fade,
            first: self.rank_first,
            cursor: self.rank_cursor,
            gain: (self.gain).map(|(from, to, start)| (from, to, self.gain_seconds(start))),
        };
        let world = self.world.values();
        // La carte libre (état 0) ou la roue ouverte (0xD) ; sinon un script joue.
        let quiet = opening || !matches!(self.map.field.state, 0 | 0xD);
        let robo = s.map_hud_robo && self.map_hud_slide > 0.0;
        let mut values = self.map.hud_values(robo && !quiet);
        values.open = self.map_hud_slide;
        values.quiet = quiet;
        values.rank = Some(rank);
        values.world = world;
        Some(values)
    }

    /// Le Garage ouvert, et ce qu'il lit : celui de la carte, ou celui d'avant un combat (notre
    /// Robo, ou l'adversaire).
    fn garage_shown(
        &self,
    ) -> Option<(
        &crate::garage_scene::GarageSession,
        &crate::garage_scene::GarageAssets,
    )> {
        if let Some(fight) = &self.free_battle {
            return fight.garage_shown();
        }
        if let Some(kiosk) = &self.kiosk {
            return kiosk.garage_shown();
        }
        Some((self.garage.as_ref()?, self.garage_assets.as_deref()?))
    }

    /// Le HUD du Garage au large (13.6) est choisi, à l'écran large.
    fn garage_hud_wanted(&self) -> bool {
        self.wide_here()
    }

    /// L'écran montré, parmi ceux que le joueur met en 16:9 ou garde comme sur la DS
    /// ([`WidePart`]), dans l'ordre de [`Self::screens_hd`] ; `None` : un écran qui n'a pas de
    /// version au large (l'erreur).
    pub fn part(&self) -> Option<WidePart> {
        Some(if self.error.is_some() {
            return None;
        } else if self.items.is_some() {
            WidePart::Items
        } else if self.shop.is_some() {
            WidePart::Shops
        } else if self.brush.is_some() {
            WidePart::Contest
        } else if self.free_battle.is_some() {
            WidePart::Battles
        } else if self.survive.is_some() {
            WidePart::Dungeon
        } else if let Some(kiosk) = &self.kiosk {
            if kiosk.fighting() {
                WidePart::Battles
            } else {
                WidePart::FreeBattle
            }
        } else if self.arcade.is_some() {
            WidePart::Arcade
        } else if self.garage.is_some() {
            WidePart::Garage
        } else if self.trial.is_some() {
            WidePart::Battles
        } else if self.battle.is_some() {
            WidePart::BattleData
        } else if self.notes.is_some() || self.mission_check.is_some() {
            WidePart::Notes
        } else if let Some(movie) = &self.movie {
            if movie.opening() {
                WidePart::Title
            } else {
                WidePart::Films
            }
        } else if self.credits.is_some() || self.tobe.is_some() {
            WidePart::Credits
        } else if self.name_entry.is_some() {
            WidePart::Name
        } else if self.data_clear.is_some() || self.logos.is_some() {
            WidePart::Title
        } else if self.demo.is_some() {
            WidePart::Battles
        } else if self.title.is_some() {
            WidePart::Title
        } else if self.system.is_some() {
            WidePart::System
        } else if matches!(self.step, Step::TitleStart(_)) {
            WidePart::Title
        } else {
            WidePart::Map
        })
    }

    /// L'écran montré est en 16:9.
    pub fn wide_here(&self) -> bool {
        match self.part() {
            Some(part) => self.enhancements.wide_in(part),
            None => self.enhancements.wide(),
        }
    }

    /// Un film au large : ses deux écrans en une image ([`crate::screen::View::FILM`]).
    pub fn film_here(&self) -> bool {
        self.part() == Some(WidePart::Films) && self.wide_here()
    }

    /// Les réglages pour l'écran montré : l'écran large éteint s'il est gardé comme sur la DS.
    pub fn shown_enhancements(&self) -> Cow<'_, crate::enhancements::Enhancements> {
        if self.wide_here() == self.enhancements.wide() {
            return Cow::Borrowed(&self.enhancements);
        }
        Cow::Owned(crate::enhancements::Enhancements {
            widescreen: false,
            ..self.enhancements.clone()
        })
    }

    /// La finesse de la feuille du HUD : ses pixels par pixel DS.
    fn hud_fine(&self) -> f32 {
        f32::from(self.enhancements.resolution.clamp(2, 4))
    }

    /// Le HUD du Garage au large : choisi, et le Garage montré sait le remplir.
    fn garage_hud_on(&self) -> bool {
        self.garage_hud_wanted() && self.garage_shown().is_some_and(|(g, _)| g.hud_ready())
    }

    /// Le HUD au large des logos et de l'écran-titre (13.6), s'ils sont montrés ; une feuille vide
    /// pendant l'écran uni d'avant le titre.
    fn opening_hud(&self) -> Option<crate::garage_hud::GarageHudValues> {
        // Les derniers écrans : le générique, « à suivre », l'effacement des données.
        if let (Some(credits), Some(set)) = (&self.credits, &self.credits_assets) {
            return (self.garage_hud_wanted()).then(|| credits.hud_values(set, self.hud_fine()));
        }
        if let (Some(tobe), Some(set)) = (&self.tobe, &self.tobe_assets) {
            return Some(tobe.hud_values(set));
        }
        if let (Some(clear), Some(set)) = (&self.data_clear, &self.data_clear_assets) {
            return Some(clear.hud_values(set));
        }
        // Le film d'ouverture (les flammes) ; les autres gardent les deux écrans.
        if self.movie.as_ref().is_some_and(|m| m.opening()) {
            return Some(crate::garage_hud::GarageHudValues {
                opening: Some(crate::garage_hud::OpeningValues::Film),
                ..Default::default()
            });
        }
        // (Un film, une démo ou un écran finis restent montrés jusqu'à ce que le titre s'installe.)
        if self.demo.is_some() || self.movie.is_some() {
            return None;
        }
        if let Some(logos) = &self.logos {
            return Some(logos.hud_values());
        }
        if let (Some(title), Some(assets)) = (&self.title, &self.title_assets) {
            return Some(title.hud_values(assets.wide()));
        }
        matches!(self.step, Step::TitleStart(_)).then(|| crate::garage_hud::GarageHudValues {
            opening: Some(crate::garage_hud::OpeningValues::Blank),
            ..Default::default()
        })
    }

    /// Ce que montre le HUD du Garage au large d'un tour ([`crate::garage_hud`]).
    pub fn garage_hud(&self) -> Option<crate::garage_hud::GarageHudValues> {
        if let Some(kiosk) = &self.kiosk {
            return kiosk.garage_hud().filter(|_| self.garage_hud_wanted());
        }
        if let (Some(items), Some(assets)) = (&self.items, &self.items_assets) {
            return (self.garage_hud_wanted()).then(|| items.hud_values(assets.thumbs()));
        }
        if let Some(notes) = &self.notes {
            return self.garage_hud_wanted().then(|| notes.hud_values());
        }
        if let (Some(contest), Some(assets)) = (&self.brush, &self.brush_assets) {
            return self.garage_hud_wanted().then(|| contest.hud_values(assets));
        }
        if let (Some(name), Some(art)) = (&self.name_entry, &self.name_assets) {
            return self.garage_hud_wanted().then(|| name.hud_values(art));
        }
        if let Some(system) = &self.system {
            return self.garage_hud_wanted().then(|| system.hud_values());
        }
        // (L'écran des missions reste rangé pendant la mission qu'il a lancée.)
        if let (Some(scene), Some(set), None) = (
            &self.mission_check,
            &self.mission_check_art,
            &self.free_battle,
        ) {
            return self.garage_hud_wanted().then(|| scene.hud_values(set));
        }
        if let Some(battle) = &self.battle {
            return self.garage_hud_wanted().then(|| battle.hud_values());
        }
        if let (Some(shop), Some(assets)) = (&self.shop, &self.shop_assets) {
            return self.garage_hud_wanted().then(|| match shop {
                ShopSession::Parts(s) => s.scene.hud_values(&assets.parts),
                ShopSession::Items(s) => s.scene.hud_values(&assets.items),
            });
        }
        if let (Some(session), Some(assets), None) =
            (&self.arcade, &self.arcade_assets, &self.free_battle)
            && let Some(ranking) = session.hud_values(assets)
        {
            return self.garage_hud_wanted().then_some(ranking);
        }
        if let (Some(session), Some(assets), None) =
            (&self.survive, &self.survive_assets, &self.free_battle)
            && let Some(stairs) = session.hud_values(assets)
        {
            return self.garage_hud_wanted().then_some(stairs);
        }
        if let Some(opening) = self.opening_hud() {
            return self.garage_hud_wanted().then_some(opening);
        }
        if let Some(ready) = self.free_battle.as_ref().and_then(|f| f.ready_hud()) {
            return self.garage_hud_wanted().then_some(ready);
        }
        if let Some((session, assets)) = self.garage_shown().filter(|_| self.garage_hud_on()) {
            return session.hud_values(assets);
        }
        // Un objet reçu sur la carte.
        (self.announcer.hud_values()).filter(|_| self.part() == Some(WidePart::Map))
    }

    /// Les chiffres du HUD « un seul écran » (13.5) dans un tour de combat joué (l'histoire, l'arcade,
    /// la survie, la borne, *Test Fire*, une démo) ; `None` ailleurs.
    pub fn hud(&self) -> Option<crate::hud_wide::HudValues> {
        match self.step {
            Step::FreeBattle | Step::Arcade | Step::Survive => self.free_battle.as_ref()?.hud(),
            Step::Trial => self.trial.as_ref()?.hud(),
            Step::Kiosk => self.kiosk.as_ref()?.hud(),
            // Une démo finie reste montrée jusqu'à l'écran suivant.
            _ => self.demo.as_ref()?.hud(),
        }
    }

    /// Une scène qui se joue au stylet sur l'écran du bas (amélioration PC `auto_swap`, qui y
    /// met cet écran en grand) : l'écran du nom, le concours de nettoyage, et au Garage
    /// l'établi (*Polish Robo*), le clavier du nom d'un tiroir, *Pose Robo*.
    pub fn stylus_scene(&self) -> bool {
        use hadron_sim::garage::diorama::Screen;
        if matches!(self.step, Step::NameEntry | Step::Brush) {
            return true;
        }
        self.garage_shown().is_some_and(|(session, _)| {
            let g = &session.garage;
            g.polish.is_some()
                || g.rename.is_some()
                || g.dio.as_ref().is_some_and(|d| d.screen == Screen::Pose)
        })
    }

    /// L'écran-titre branché, et le jeu qui commence comme `Main` : les logos, le film
    /// d'ouverture, puis le titre sur « appuie », au blanc.
    pub fn with_title(mut self, assets: TitleAssets) -> Self {
        self.logos = Some(Box::new(LogosScene::new(&assets.logos)));
        self.title_assets = Some(assets);
        self.step = Step::Logos;
        self
    }

    /// Le compteur de tics de la console (`ReadTickCounter`) : 560 190 cycles par image,
    /// 64 cycles par tic.
    // décision : lu au début de l'image ; le jeu le lit plus loin dans l'image, à une place qui
    // varie (H-075) : l'attente peut tomber une image plus tôt qu'au jeu (minutage de la console,
    // non imité).
    fn ticks(&self) -> u64 {
        self.frames * 560_190 / 64
    }

    /// L'écran-titre ouvert dans `mode` (`TitleScreenRun`), la fiche de sortie du titre
    /// d'avant reprise.
    fn open_title(&self, mode: i32) -> Option<TitleScene> {
        let a = self.title_assets.as_ref()?;
        let level = if self.title_white { 16 } else { -16 };
        let screen = hadron_sim::title::TitleScreen::new(hadron_sim::title::Start {
            mode,
            record: self.record,
            // `SaveGameStateGet() > 0` : une partie neuve (état 0) n'allume que Story.
            has_save: self.game_state() > 0,
            bright: [level, level],
            white: self.title_white,
            ticks: self.ticks(),
        });
        Some(TitleScene::new(screen, &a.top, &a.bottom, &a.obj, &a.texts))
    }

    /// La fin d'un écran ouvert : retour à la carte, ou au titre.
    fn back_step(&self) -> Step {
        match self.back {
            Back::Map => Step::MapReturn,
            Back::Title(mode) => Step::TitleStart(mode),
        }
    }

    /// Notes branché sur la carte (sans lui, son icône rend aussitôt la carte).
    pub fn with_notes(mut self, assets: NotesAssets) -> Self {
        self.notes_assets = Some(assets);
        self
    }

    /// Items branché sur la carte (sans lui, son icône rend aussitôt la carte).
    /// Les boutiques branchées sur la carte (sans elles, `ShopOpen` rend aussitôt la carte).
    pub fn with_shops(mut self, assets: ShopAssets) -> Self {
        self.shop_assets = Some(assets);
        self
    }

    pub fn with_brush(mut self, assets: crate::brush_contest::BrushAssets) -> Self {
        self.brush_assets = Some(Box::new(assets));
        self
    }

    pub fn with_arcade(mut self, assets: crate::arcade_session::ArcadeAssets) -> Self {
        self.arcade_assets = Some(Box::new(assets));
        self
    }

    pub fn with_survive(mut self, assets: crate::survive_session::SurviveAssets) -> Self {
        self.survive_assets = Some(Box::new(assets));
        self
    }

    pub fn with_items(mut self, assets: ItemsAssets) -> Self {
        self.items_assets = Some(assets);
        self
    }

    /// Les pièces de Robo branchées sur la carte : leur annonce (sans elles, la vue du Robo
    /// reste en bas pendant qu'une pièce est donnée).
    pub fn with_parts(mut self, assets: crate::part_get::PartsAssets) -> Self {
        self.parts_assets = Some(assets);
        self
    }

    /// Le Garage branché sur la carte (sans lui, son icône rend aussitôt la carte).
    pub fn with_garage(mut self, assets: GarageAssets) -> Self {
        self.garage_assets = Some(Box::new(assets));
        self
    }

    /// Battle Data branché sur la carte (sans lui, son icône rend aussitôt la carte).
    pub fn with_battle_data(mut self, assets: BattleDataAssets) -> Self {
        self.battle_assets = Some(assets);
        self
    }

    /// Une séance d'Items ouverte sur les objets possédés de la partie en mémoire (bit 1 de
    /// leurs drapeaux ; sans partie, aucun), sa mise en place faite.
    fn open_items(&self) -> Option<ItemsSession> {
        let a = self.items_assets.as_ref()?;
        let (at, count) = ITEM_FLAGS;
        let flags = self.game.as_ref().map(|(block, _)| &block[at..at + count]);
        let (rows, setups): (Vec<_>, Vec<_>) = a
            .rows
            .iter()
            .zip(&a.setups)
            .filter(|(row, _)| flags.is_some_and(|f| f[row.line] & 2 != 0))
            .map(|(row, setup)| (row.clone(), setup.clone()))
            .unzip();
        let scene = ItemsScene::new(rows, setups, &a.art, false);
        Some(ItemsSession::new(scene, &a.looks))
    }

    /// Les images que dure le prochain tour : 1 dans Notes, l'écran-titre, les écrans de l'arcade (le
    /// choix du parcours, la page *Score*, le classement : juges `arcade_frames`) et l'escalier de la
    /// survie (`stairs_frames`), mais pas dans leurs combats ; 2 ailleurs.
    pub fn frames_per_tour(&self) -> u16 {
        match self.step {
            Step::NotesStart
            | Step::Notes
            | Step::TitleStart(_)
            | Step::Title
            | Step::Logos
            | Step::NameEntryStart
            | Step::NameEntry
            | Step::DataClearStart
            | Step::DataClear
            | Step::Error
            | Step::MissionCheckStart
            | Step::MissionCheck
            | Step::Credits
            | Step::Tobe => 1,
            Step::Movie => 4,
            Step::ArcadeStart | Step::Arcade | Step::SurviveStart | Step::Survive => {
                match &self.free_battle {
                    Some(fight) if !fight.score_open() => 2,
                    _ => 1,
                }
            }
            _ => 2,
        }
    }

    /// Une séance de Notes ouverte sur l'état `state` (neuf depuis la carte), son premier
    /// dessin fait.
    fn open_notes(&mut self, state: AdviceState) -> Option<NotesSession> {
        let save = self.save_now();
        let a = self.notes_assets.as_mut()?;
        if let (Some(rom), Some(save)) = (&self.maps, save) {
            a.progress = hadron_assets::notes_progress(rom, &save);
            match hadron_assets::hero_sheet_args(rom, &save) {
                Ok(args) => a.args = args,
                Err(e) => eprintln!("Notes : {e:#}"),
            }
        }
        let screen = NotesScreen::new(state, a.tables.clone(), a.progress);
        Some(NotesSession::new(NotesScene::new(
            screen,
            &a.art,
            a.args.clone(),
        )))
    }

    /// La partie en mémoire, variables de la carte comprises, telle qu'un écran la lit.
    fn save_now(&self) -> Option<hadron_formats::Save> {
        let mut block = self.game.as_ref()?.0.clone();
        hadron_assets::store_game_vars(&mut block, &self.map.field.scene.vars);
        Some(hadron_formats::Save {
            system: Some(self.block.clone()),
            game: hadron_formats::GameBlock::from_bytes(&block).ok(),
            records: Some(self.records.clone()),
            broken: false,
        })
    }

    /// Les films de l'histoire que la carte demande (`PlayMovie`).
    pub fn with_story_movies(mut self, movies: StoryMovies) -> Self {
        self.story_movies = Some(Box::new(movies));
        self
    }

    /// Le film de l'histoire de l'état du jeu `state` (`GameFlowLoop` : 0xD + n joue
    /// `MOV00`(n + 1), avec ses boutons tactiles), sinon la carte reprise.
    pub fn start_story_movie(&mut self, state: i32) -> Step {
        let Some(number) = hadron_sim::movie::story_film(state) else {
            return Step::MapReturn;
        };
        self.movie = self.story_movies.as_ref().and_then(|a| {
            let film = a.films.iter().find(|f| f.number == number)?;
            // Depuis l'histoire, jamais sautable ; depuis Notes, toujours (`GameFlowLoop`).
            let skippable = u32::from(self.notes_kept.is_some());
            MovieScene::new(film, &a.vx, skippable).map(|s| Box::new(s.with_overlay(&a.overlay)))
        });
        if self.movie.is_none() {
            return self.after_story_screen();
        }
        self.story_movie = true;
        // `MoviePlayerRun` : le jeu de sons des films (qui arrête tout), sans empiler, sauf pour
        // les films n° 4 et 9, qui jouent sur celui des écrans `[CRA][code lu ; CONFIRMÉ EXP-073 :
        // relevé du son du jour 1, images 10 911 et 20 869]`.
        if number != 4 {
            self.say(SoundRequest::SetLoad(4));
        }
        Step::Movie
    }

    /// Le générique de fin, que la carte demande (`PlayMovie 6`).
    pub fn with_credits(mut self, set: crate::credits_scene::CreditsArtSet) -> Self {
        self.credits_assets = Some(Box::new(set));
        self
    }

    /// La suite d'un film ou du générique (`GameFlowLoop`) : la carte, ou Notes s'il l'a ouvert, sa
    /// musique dépilée.
    fn after_story_screen(&mut self) -> Step {
        if self.notes_kept.is_none() {
            return Step::MapReturn;
        }
        self.say(SoundRequest::Music(Music::Resume));
        Step::NotesStart
    }

    /// Le générique de fin (`GameFlowLoop`, état 0x13 : `EndingCreditsRun`), jamais sautable
    /// depuis l'histoire, toujours depuis Notes.
    pub fn start_credits(&mut self) -> Step {
        let Some(set) = self.credits_assets.as_ref() else {
            return self.after_story_screen();
        };
        self.credits = Some(Box::new(crate::credits_scene::CreditsScene::new(
            set,
            self.notes_kept.is_some(),
        )));
        Step::Credits
    }

    /// Un tour du générique ; fini, `GameFlowLoop` reprend l'aventure (`AdvDirectorInit`).
    fn credits_tour(&mut self, keys: u16, frames: u16) {
        let (Some(scene), Some(set)) = (self.credits.as_mut(), self.credits_assets.as_ref()) else {
            self.step = Step::MapReturn;
            return;
        };
        let pad = &mut self.map.field.pad;
        let going = scene.tour(set, pad, self.touching);
        pad.read(keys, frames);
        self.sounds.extend(scene.credits.sounds.iter().copied());
        if !going {
            self.step = self.after_story_screen();
        }
    }

    /// Un combo de Notes (`GameFlowLoop`, état `0x17` + `value`) : le combat rejoué de la fiche
    /// n° `value` + 1.
    fn start_combo(&mut self, value: i32) -> Step {
        let Some(rom) = self.free_battle_assets.as_ref().map(|a| a.rom.clone()) else {
            return Step::NotesStart;
        };
        let n = usize::try_from(value + 1).unwrap_or(0);
        match DemoAssets::combo(&rom, n) {
            Ok(assets) => {
                self.open_demo(&assets);
                Step::Demo
            }
            Err(e) => {
                eprintln!("combo {n} : {e:#}");
                Step::NotesStart
            }
        }
    }

    /// `MissionCheckRun` : l'écran des missions ouvert d'après la partie, ou rouvert sur la
    /// grille après une mission.
    fn open_mission_check(&mut self) -> anyhow::Result<()> {
        use crate::mission_check_scene::{MissionCheckArtSet, MissionCheckScene};
        let rom = self
            .free_battle_assets
            .as_ref()
            .map(|a| a.rom.clone())
            .ok_or_else(|| anyhow::anyhow!("pas de combats"))?;
        if self.mission_check_art.is_none() {
            self.mission_check_art = Some(Box::new(MissionCheckArtSet::load(&rom)?));
        }
        let set = self.mission_check_art.as_ref().expect("lues");
        let block = self.game.as_ref().map_or(&[][..], |(b, _)| b);
        let cards = hadron_assets::mission_check::mission_cards(&rom, block, &set.system);
        let kept = self.notes_mission.take().map(|(_, kept)| kept);
        self.mission_check = Some(Box::new(MissionCheckScene::new(set, cards, kept)));
        Ok(())
    }

    /// Un tour de l'écran des missions : la mission choisie part au combat ; sinon Notes revient.
    fn mission_check_tour(&mut self, keys: u16, frames: u16) {
        let hud = self.garage_hud_wanted();
        let (Some(scene), Some(set)) =
            (self.mission_check.as_mut(), self.mission_check_art.as_ref())
        else {
            self.step = Step::NotesStart;
            return;
        };
        scene.screen.picked = self.garage_pick.take().filter(|_| hud);
        let pad = &mut self.map.field.pad;
        let done = scene.tour(set, pad, i32::from(frames));
        pad.read(keys, frames);
        let s = &scene.screen;
        self.sounds
            .extend(s.sounds.iter().map(|&n| SoundRequest::Screen(n)));
        if !done {
            return;
        }
        self.step = if s.chosen {
            self.notes_mission = Some(((s.group.into(), s.rank.into()), s.at));
            Step::FreeBattleStart
        } else {
            Step::NotesStart
        };
    }

    /// L'écran « à suivre », que la carte demande (`PlayMovie 7`).
    pub fn with_tobe(mut self, set: crate::tobe_scene::TobeArtSet) -> Self {
        self.tobe_assets = Some(Box::new(set));
        self
    }

    /// L'écran « à suivre » (`GameFlowLoop`, état 0x14 : `ToBeContinuedScreenRun`) : la musique
    /// mise de côté (`SoundBgmStatePush`), l'écran ouvert depuis la luminosité laissée par la
    /// carte (au noir : `PlayMovie` éteint l'écran du haut).
    pub fn start_tobe(&mut self) -> Step {
        let Some(set) = self.tobe_assets.as_ref() else {
            return Step::MapReturn;
        };
        self.tobe = Some(Box::new(crate::tobe_scene::TobeScene::new(set, -16)));
        // `AdvDirectorRun` : la carte rangée en la quittant (`AdvDirectorStateStore`, l'état du
        // directeur du moment) dans la partie en mémoire, que *Yes* écrit : l'après-jeu reprendra
        // la scène de la chambre `[CRA][code lu ; CONFIRMÉ : relevé tobe21_yes, la partie écrite]`.
        if let Some((block, _)) = self.game.as_mut() {
            let field = &self.map.field;
            hadron_assets::store_map_state(block, field, field.state);
        }
        self.say(SoundRequest::BgmPush);
        Step::Tobe
    }

    /// Un tour de l'écran « à suivre » ; *Yes* écrit la partie (`SaveGameStateSet(2)`,
    /// `SaveGameBlockWrite(0)`) ; fini, `GameFlowLoop` rend 0 (`SoundBgmStatePop`,
    /// `SoundStopAll`) et `Main` reprend : le film d'ouverture, puis le titre au blanc (la puce
    /// relue avant lui : [`Adventure::reload_chip`]).
    fn tobe_tour(&mut self, keys: u16, frames: u16) {
        let (Some(scene), Some(set)) = (self.tobe.as_mut(), self.tobe_assets.as_ref()) else {
            self.step = Step::MapReturn;
            return;
        };
        let pad = &mut self.map.field.pad;
        let touch = (self.touching && !self.touch_was_down).then_some(self.touch_at);
        self.touch_was_down = self.touching;
        scene.screen.touch_down = touch;
        scene.screen.touch_held = self.touching;
        let done = scene.tour(set, pad, 1);
        pad.read(keys, frames);
        for sound in &scene.screen.sounds {
            use hadron_sim::tobe::Sound;
            self.sounds.push(match *sound {
                Sound::Common(n) => SoundRequest::Screen(n),
                Sound::TitleBgm => {
                    SoundRequest::Named(hadron_sim::sound::SeqName::new("SEQ_SE_TITLE_BGM"))
                }
                Sound::TitleApp => match set.art.title_app {
                    Some(index) => SoundRequest::Cue {
                        mode: 10,
                        arc: 4,
                        index,
                    },
                    None => continue,
                },
            });
        }
        if scene.screen.save_now
            && let Some((block, mark)) = self.game.as_mut()
        {
            block[0x14..0x18].copy_from_slice(&2i32.to_le_bytes());
            let now = std::time::Instant::now();
            // Le compteur de la console : 33 513 982 / 64 tics par seconde (`save_game`).
            let ticks = (now - *mark).as_secs_f64() * 33_513_982.0 / 64.0;
            hadron_assets::add_play_time(block, ticks as u64);
            *mark = now;
            self.game_saved = true;
        }
        if done {
            self.say(SoundRequest::Music(Music::Resume));
            self.say(SoundRequest::StopEverything);
            self.tobe = None;
            // Sans écran-titre (`--no-title`), rien ne suit : comme *Exit to Title*.
            self.step = if self.title_assets.is_some() {
                self.start_movie(hadron_sim::movie::OPENING_FILM)
            } else {
                Step::Ended
            };
        }
    }

    /// L'écran du nom d'une partie neuve (Story sans partie, `RenameScreenRun(1, nom)`).
    /// L'écran d'effacement des données (code 8 du titre).
    pub fn with_data_clear(mut self, set: crate::data_clear_scene::DataClearArtSet) -> Self {
        self.data_clear_assets = Some(Box::new(set));
        self
    }

    /// Un tour de l'écran d'effacement ; l'effacement demandé, la partie remise à neuf ; fermé,
    /// le titre (mode 3, `Main`).
    fn data_clear_tour(&mut self, keys: u16, frames: u16) {
        let (Some(scene), Some(set)) = (self.data_clear.as_mut(), self.data_clear_assets.as_ref())
        else {
            self.step = Step::TitleStart(3);
            return;
        };
        let pad = &mut self.map.field.pad;
        let touch = (self.touching && !self.touch_was_down).then_some(self.touch_at);
        self.touch_was_down = self.touching;
        let done = scene.tour(set, pad.pressed, touch);
        pad.read(keys, frames);
        self.sounds
            .extend(scene.screen.sounds.iter().map(|&n| SoundRequest::Screen(n)));
        if scene.screen.erase_now {
            self.erase_all();
        }
        if done {
            self.data_clear = None;
            // Imposé au démarrage (`SaveLoadAllOnBoot`) : `Main` continue par le film d'ouverture.
            self.step = if std::mem::take(&mut self.broken_save) {
                self.start_movie(hadron_sim::movie::OPENING_FILM)
            } else {
                Step::TitleStart(3)
            };
        }
    }

    /// L'écran d'erreur du jeu (une écriture ratée, une sauvegarde abîmée).
    pub fn with_errors(mut self, art: crate::error_scene::ErrorArt) -> Self {
        self.error_art = Some(Box::new(art));
        self
    }

    /// Montre l'écran d'erreur, puis reprend à l'étape `next`.
    fn show_error(&mut self, kind: crate::error_scene::ErrorKind, next: Step) {
        self.step = next;
        if let Some(art) = self.error_art.as_ref() {
            self.error = Some(Box::new(crate::error_scene::ErrorScene::new(art, kind)));
            self.after_error = std::mem::replace(&mut self.step, Step::Error);
        }
    }

    /// Un tour de l'écran d'erreur : A le ferme (son commun 7).
    fn error_tour(&mut self, keys: u16, frames: u16) {
        let pad = &mut self.map.field.pad;
        let done = (self.error.as_mut()).is_none_or(|error| error.tour(pad.pressed));
        pad.read(keys, frames);
        if done {
            self.error = None;
            self.step = self.after_error;
            self.say(SoundRequest::Screen(7));
        }
    }

    /// L'appli n'a pas pu écrire la sauvegarde que ce tour demandait (disque plein, fichier
    /// protégé) : la puce reste celle d'avant ; *Save* de la carte dira « Unable to save. » à la
    /// fin de son attente, les autres écrans montrent l'écran d'erreur.
    pub fn write_failed(&mut self) {
        if let Some(chip) = self.chip_before.take() {
            self.chip = chip;
        }
        if self.first_save
            && let Some((block, _)) = self.game.as_mut()
        {
            // Toujours jamais sauvée : la prochaine écrira encore les trois blocs.
            block[0x14..0x18].fill(0);
        }
        if self.game_saved && self.step == Step::Map {
            self.map.field.dialog.write_failed = true;
        } else {
            self.show_error(crate::error_scene::ErrorKind::Unwritten, self.step);
        }
    }

    /// `func_02040e5c(0)` : la puce effacée (`BackupRequest(3, 0x10000…)`, le fichier vidé par
    /// l'appli : [`Adventure::erased`]), puis tout remis à neuf en mémoire (`SaveResetAllDefaults`) :
    /// le bloc système et une partie neuve (état 0 : seul *Story* au titre).
    fn erase_all(&mut self) {
        self.erased = true;
        let Some(rom) = self.maps.clone() else {
            return;
        };
        let blank = hadron_formats::Save {
            system: None,
            game: None,
            records: None,
            broken: false,
        };
        match hadron_assets::complete_save(&rom, blank) {
            Ok(save) => {
                if let Some(system) = save.system {
                    self.block = system;
                }
                self.game = save.game.map(|g| (g.to_bytes(), std::time::Instant::now()));
                self.records = hadron_formats::new_records();
            }
            Err(error) => eprintln!("effacement : {error:#}"),
        }
    }

    /// `SaveLoadAllOnBoot` (`Main`, avant chaque écran-titre) : la mémoire relue dans la puce ;
    /// ce qui n'a pas été enregistré est perdu `[CRA][code lu]`.
    /// (Une puce abîmée ne se voit qu'au lancement, après les logos : ensuite, la copie tenue ici
    /// est bonne.)
    fn reload_chip(&mut self) {
        self.block.clone_from(&self.chip.0);
        if let Some(game) = &self.chip.1 {
            self.game = Some((game.clone(), std::time::Instant::now()));
        }
    }

    /// *Story* sur une partie commencée : la carte remontée d'après le bloc de partie en mémoire
    /// (celui relu dans la puce), comme au lancement ([`resumed_map`]) ; la manette continue, le
    /// générateur semé par `Main` après le titre `[CRA][code lu ; CONFIRMÉ : relevé
    /// reload_quit, rand_seed.lua]`. Sans ROM des cartes (juges du titre seul), la carte d'avant
    /// reste.
    fn remount_map(&mut self) -> anyhow::Result<()> {
        use anyhow::Context;
        let (Some(rom), Some((block, _))) = (self.maps.clone(), self.game.as_ref()) else {
            return Ok(());
        };
        let save = hadron_formats::Save {
            system: Some(self.block.clone()),
            game: Some(hadron_formats::GameBlock::from_bytes(block)?),
            records: None,
            broken: false,
        };
        let saved = hadron_assets::read_saved_game(&rom, &save).context("partie")?;
        let mut scene = resumed_map(&rom, block, &saved)?;
        scene.field.pad = self.map.field.pad.clone();
        // décision : le compteur de tics de la console n'est pas imitable (voir `cycles`).
        let seed = self.new_game_seed.unwrap_or((self.cycles / 64) as u32);
        scene.field.rand = hadron_sim::Rand::from_seed(seed);
        self.map_music = hadron_assets::map_music(&rom, scene.field.map as u32)?;
        self.map = scene;
        self.garage_stale = true;
        Ok(())
    }

    pub fn with_name_entry(mut self, art: crate::name_entry_scene::NameEntryArt) -> Self {
        self.name_assets = Some(Box::new(art));
        self
    }

    /// Story mène-t-elle à l'écran du nom ? La partie n'a jamais été commencée (état du bloc
    /// de partie, `+0x14`, à 0 : `SaveGameStateGet`) `[CRA][code lu : Main]`.
    fn new_game_due(&self) -> bool {
        self.name_assets.is_some()
            && self.maps.is_some()
            && self.game.is_some()
            && self.game_state() == 0
    }

    /// L'état de la partie en mémoire (`SaveGameStateGet` : bloc de partie `+0x14`), 0 sans
    /// partie ou pour une partie neuve.
    fn game_state(&self) -> i32 {
        state_of(&self.game)
    }

    /// Un tour de l'écran du nom ; validé, le départ du jour 1 ; abandonné, le titre.
    fn name_entry_tour(&mut self, keys: u16, frames: u16) {
        let (Some(scene), Some(art)) = (self.name_entry.as_mut(), self.name_assets.as_ref()) else {
            self.step = Step::TitleStart(2);
            return;
        };
        let touch = hadron_sim::garage::Touch {
            was_down: self.touch_was_down,
            down: self.touching,
            x: self.touch_at.0,
            y: self.touch_at.1,
        };
        let pad = &mut self.map.field.pad;
        let tour = scene.tour(art, pad, touch, i32::from(frames));
        pad.read(keys, frames);
        self.sounds
            .extend(tour.sounds.iter().map(|&n| SoundRequest::Screen(n)));
        let Some(result) = tour.done else {
            return;
        };
        self.name_entry = None;
        // `Main`, code 7 : validé, le nom dans le bloc système, écrit sur la puce
        // (`SaveSystemBlockWrite(1)`) ; dans tous les cas `SoundBgmStop(0x3C)`, puis le titre
        // (mode 3) `[CRA][code lu]`.
        if std::mem::take(&mut self.renaming) {
            if let Some(name) = result {
                self.block.player_name = [0; 13];
                let n = name.len().min(12);
                self.block.player_name[..n].copy_from_slice(&name[..n]);
                self.saved = true;
                self.map
                    .set_player_name(&String::from_utf8_lossy(&name[..n]));
            }
            self.say(SoundRequest::Music(Music::Stop { fade: 0x3C }));
            self.step = Step::TitleStart(3);
            return;
        }
        match result {
            // `GameFlowLoop(0)` : le jour 1.
            Some(name) => match self.start_new_game(&name) {
                Ok(()) => self.step = Step::Map,
                Err(error) => {
                    eprintln!("partie neuve : {error:#}");
                    self.step = Step::TitleStart(2);
                }
            },
            // Abandonné : `SoundBgmStop(5)`, le titre rouvert sur son menu.
            None => {
                self.say(SoundRequest::Bgm(-1));
                self.step = Step::TitleStart(2);
            }
        }
    }

    /// Le départ d'une partie neuve au nom `name` (`SaveResetAllDefaults`, le nom posé, puis
    /// `GameFlowLoop(0)` : le jour 1, `AdvDirectorInit`) `[CRA][code lu ; CONFIRMÉ EXP-073
    /// c1]` : la carte montée par le script du jour, la fiche du bas, sa musique.
    fn start_new_game(&mut self, name: &[u8]) -> anyhow::Result<()> {
        use anyhow::Context;
        let rom = self.maps.clone().context("ROM des cartes")?;
        let mut system = self.block.clone();
        system.player_name = [0; 13];
        let n = name.len().min(12);
        system.player_name[..n].copy_from_slice(&name[..n]);
        let save = hadron_assets::complete_save(
            &rom,
            hadron_formats::Save {
                system: Some(system.clone()),
                game: None,
                records: None,
                broken: false,
            },
        )?;
        let mut saved = hadron_assets::read_saved_game(&rom, &save)?;
        let player = String::from_utf8_lossy(name).into_owned();
        saved.player.0 = player.clone();
        let mut block = save.game.clone().context("bloc de partie")?.to_bytes();
        // `Main`, après l'écran du nom : la classe du nom tapé.
        hadron_assets::set_name_class(&mut block, name);
        // décision : le compteur de tics de la console n'est pas imitable (voir `cycles`).
        let seed = self.new_game_seed.unwrap_or((self.cycles / 64) as u32);
        let start = hadron_assets::new_game_map(
            &rom,
            &mut block,
            &player,
            hadron_sim::Rand::from_seed(seed),
        )?;
        let map = start.field.map;
        // Les demandes des événements automatiques du directeur (son `Bgm STOP`), avant
        // l'entrée `[CRA][CONFIRMÉ EXP-073 : relevé du son du jour 1, image 2 082]`.
        self.sounds.extend(start.field.sounds.iter().copied());
        let mut scene = MapScene::new(start, &saved);
        scene.load_map(&rom)?;
        let pose = hadron_assets::plain_file(&rom, crate::garage_robo::POSE_FILE)?;
        let mut robo =
            crate::garage_robo::ShownRobo::load(&rom, &saved.loadout, &saved.dirt, &pose)?;
        scene.show_robo(&mut robo);
        self.map = scene;
        self.map_music = hadron_assets::map_music(&rom, map as u32)?;
        self.block = system;
        self.game = Some((block, std::time::Instant::now()));
        self.back = Back::Map;
        self.say_map_entry(false);
        Ok(())
    }

    /// Le bloc de partie lu sur la puce (0x56B8 octets), son temps de jeu compté depuis
    /// maintenant (`SaveGameBlockRead`).
    pub fn with_game(mut self, block: Vec<u8>) -> Self {
        self.chip.1 = Some(block.clone());
        self.game = Some((block, std::time::Instant::now()));
        self
    }

    /// Save sur la carte (`AdvMainMenuSaveQuitState`) : au tour du rangement, l'état de la carte
    /// rangé dans le bloc (`AdvDirectorStateStore`, l'état du directeur à 0) ; au tour de la
    /// demande d'écriture, le temps de jeu augmenté du temps écoulé (`SaveGameBlockWrite`), le
    /// bloc à écrire ; puis, en mémoire, le drapeau rangé remis à 0 (étape 50).
    fn save_game(&mut self) {
        let dialog = &self.map.field.dialog;
        let Some((block, mark)) = self.game.as_mut() else {
            return;
        };
        if dialog.store_requested {
            hadron_assets::store_map_state(block, &self.map.field, 0);
            self.map.field.dialog.first_save = block[0x14..0x18] == [0; 4];
        }
        let dialog = &self.map.field.dialog;
        if dialog.write_requested {
            // La première sauvegarde (`SaveGameStateGet` = 0) : l'état à 1 (`SaveGameStateSet`),
            // puis les blocs E600, système (le nom) et de partie `[CRA][code lu : ov003
            // 0x02138578]`. Sans elle, le titre ne voit pas la partie et la puce est abîmée.
            if block[0x14..0x18] == [0; 4] {
                block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
                self.first_save = true;
                self.saved = true;
            }
            let now = std::time::Instant::now();
            // Le compteur de la console : 33 513 982 / 64 tics par seconde.
            let ticks = (now - *mark).as_secs_f64() * 33_513_982.0 / 64.0;
            hadron_assets::add_play_time(block, ticks as u64);
            *mark = now;
            self.game_saved = true;
        }
    }

    /// La partie comme *Save* la rangerait, à un tour où le jeu permettrait *Save* (la carte,
    /// joueur libre et à l'arrêt, aucun fondu) : le rangement de la carte et le temps de jeu
    /// (comme [`Self::save_game`]) ; `None` ailleurs, ou sans partie.
    fn free_copy(&self) -> Option<Vec<u8>> {
        let field = &self.map.field;
        let player = &field.actors[field.player];
        let free = self.map_is_free() && player.vel_x == 0 && player.vel_y == 0;
        let (true, Some((block, mark))) = (free, self.game.as_ref()) else {
            return None;
        };
        let mut copy = block.clone();
        hadron_assets::store_map_state(&mut copy, field, 0);
        // Le compteur de la console : 33 513 982 / 64 tics par seconde (`save_game`).
        let ticks = mark.elapsed().as_secs_f64() * 33_513_982.0 / 64.0;
        hadron_assets::add_play_time(&mut copy, ticks as u64);
        Some(copy)
    }

    /// Un moment où refaire le jeu dans une autre langue sans rien perdre (13.4) : l'écran-titre,
    /// ou la carte là où *Save* rangerait la partie (photographiée en mémoire, rien d'écrit) ;
    /// `None` ailleurs (combat, Garage, dialogue…).
    pub fn resume_point(&self) -> Option<Resume> {
        if self.step == Step::Title {
            return Some(Resume::Title);
        }
        let game = hadron_formats::GameBlock::from_bytes(&self.free_copy()?).ok()?;
        Some(Resume::Map(Box::new(hadron_formats::Save {
            system: Some(self.block.clone()),
            game: Some(game),
            records: Some(self.records.clone()),
            broken: false,
        })))
    }

    /// La sauvegarde telle que la puce la garde (ce que l'écran-titre relit).
    pub fn chip_save(&self) -> hadron_formats::Save {
        hadron_formats::Save {
            system: Some(self.chip.0.clone()),
            game: (self.chip.1.as_deref())
                .and_then(|b| hadron_formats::GameBlock::from_bytes(b).ok()),
            records: Some(self.records.clone()),
            broken: false,
        }
    }

    /// Le jeu refait dans une autre langue (13.4) prend la suite de `old` : sa puce (une partie
    /// non enregistrée le reste), puis la carte ou le menu de l'écran-titre.
    pub fn take_over(&mut self, old: &Adventure, resume: &Resume) {
        self.chip = old.chip.clone();
        self.logos = None;
        self.step = match resume {
            Resume::Title => Step::TitleStart(2),
            Resume::Map(_) => Step::Map,
        };
    }

    /// La ROM du jeu (celle des cartes, [`Self::with_maps`]).
    pub fn rom(&self) -> Option<&std::sync::Arc<Rom>> {
        self.maps.as_ref()
    }

    /// L'écran-titre est-il branché (sans lui : `--no-title`) ?
    pub fn has_title(&self) -> bool {
        self.title_assets.is_some()
    }

    /// Amélioration PC (ADR-0015) : les sauvegardes automatiques. À chaque tour où le jeu
    /// ouvrirait son menu, donc permettrait Save (`Field::step` : état 0, joueur libre et à
    /// l'arrêt, aucun fondu), la carte est dans un état que Save sait ranger : on en garde une
    /// **copie** (le rangement de la carte, l'état de la partie, 1 pour une partie jamais
    /// écrite, et le temps de jeu, comme [`Self::save_game`]). Le premier de ces tours dans un
    /// nouveau jour donne la copie « jourNN » ; la dernière gardée avant un `SetDay` donne
    /// « jourNN.fin » ([`Self::map_loading_tour`]).
    fn autosave_tour(&mut self) {
        if !self.enhancements.autosave {
            return;
        }
        let Some(mut copy) = self.free_copy() else {
            return;
        };
        if copy[0x14..0x18] == [0; 4] {
            copy[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
        }
        // La minuterie (`autosave_minutes`) : une seule copie « auto », sans celles des jours
        // (pas de `last_free`, donc pas de « jourNN.fin »). Une minute : 3 600 images de jeu.
        let minutes = u64::from(self.enhancements.autosave_minutes);
        if minutes > 0 {
            let start = *self.auto_at.get_or_insert(self.frames);
            if self.frames - start >= minutes * 3600 {
                self.autosave = Some(("auto".to_owned(), copy));
                self.auto_at = Some(self.frames);
            }
            return;
        }
        if self.new_day {
            let name = format!("jour{:02}", hadron_assets::game_day(&copy));
            self.autosave = Some((name, copy.clone()));
            self.new_day = false;
        }
        self.last_free = Some(copy);
    }

    /// Un tour de la scène en cours ; la manette est lue à sa fin avec `keys`, après `frames`
    /// images (2 sans retard).
    pub fn tour(&mut self, keys: u16, frames: u16) {
        hadron_raster::zone!("tour de l'aventure");
        self.cycles += u64::from(frames) * CYCLES_PER_FRAME;
        // La carte au large (13.5) : ses chibis hors de l'écran du jeu se dessinent à ce tour.
        self.map.wide = self.enhancements.wide_in(WidePart::Map);
        self.map.extend_edges = self.enhancements.map_edges;
        // Le HUD de la carte : Y, appuyé sur la carte libre, montre ou cache l'interface (le jeu
        // ne fait rien de Y sur la carte, EXP-078) ; elle glisse en ≈ 5 tours.
        let y = keys & hadron_sim::Buttons::Y.bits() != 0;
        if y && !self.y_held
            && self.enhancements.wide_in(WidePart::Map)
            && self.map_is_free()
            && !self.rank_open
            && !self.world.open
        {
            self.map_hud_open = !self.map_hud_open;
        }
        self.y_held = y;
        let goal = if self.map_hud_open { 1.0 } else { 0.0 };
        let step = 0.2 * f32::from(frames.max(1)) / 2.0;
        self.map_hud_slide += (goal - self.map_hud_slide).clamp(-step, step);
        // La jauge gardée que la fiche du bas de la carte montre (`ModeRatingGet`).
        if let Some((block, _)) = self.game.as_ref() {
            self.map.soul_gauge = hadron_assets::fusion_gauge(block);
        }
        if self.sounds_done {
            self.sounds.clear();
        }
        self.sounds_done = true;
        // Le dessin haute définition ou les images intermédiaires demandés (13.5) : les scènes
        // fabriquent leurs recettes (la 3D de chaque tour, à glisser ou à redessiner).
        let hd = self.enhancements.hd() || self.enhancements.rate().is_some();
        crate::hd::set_wanted(hd);
        crate::hd::set_detailed(self.enhancements.hd() && self.enhancements.detailed_robos);
        // L'argent écrit dans la langue chargée (USA, ou l'écrit de la ROM Europe : « 638 ¢ »).
        hadron_sim::adventure::scene::set_money_language(self.loaded_language.console_code());
        self.set_drawing();
        if hd != std::mem::replace(&mut self.hd_before, hd) && self.map.has_robo() {
            self.show_worn_robo();
        }
        if !self.started {
            // Le démarrage (`SoundArchiveOpen`, `SoundSetLoad(2)`) ; sans écran-titre, la carte
            // commence tout de suite.
            self.started = true;
            if self.step == Step::Map {
                self.say_map_entry(false);
            } else {
                self.say(SoundRequest::SetLoad(2));
            }
        }
        // L'écran des rangs (13.6) : ouvert, le jeu attend (la carte figée, comme sous la roue) ;
        // les touches qui l'ont ouvert ou fermé ne vont au jeu qu'une fois relâchées.
        // La carte du monde (Phase 13) : de même, ouverte, le jeu attend.
        let keys = self.world_keys(keys, frames);
        let keys = self.rank_keys(keys, frames);
        if !self.rank_open && !self.world.open {
            // Le combat tourne toutes les deux images : la durée du tour pour le son.
            self.tour_step(keys, frames);
        }
        self.take_gain();
        // (Le tour a pu changer d'écran.)
        self.set_drawing();
        // Ce que l'appli écrit sur la puce après ce tour (l'effacement : la puce vide, que `Main`
        // relit comme la mémoire remise à neuf).
        if self.saved || self.game_saved || self.erased {
            self.chip_before = Some(self.chip.clone());
        }
        if self.saved || self.erased {
            self.chip.0.clone_from(&self.block);
        }
        if self.game_saved || self.erased {
            self.chip.1 = self.game.as_ref().map(|(block, _)| block.clone());
        }
        self.points.clear();
        if let Some(engine) = self.engine.as_mut()
            && let Err(e) = engine.turn_frames(&self.sounds, u32::from(frames), &mut self.points)
        {
            eprintln!("son : {e:#}");
            self.engine = None;
        }
    }

    /// La carte du monde (Phase 13, amélioration PC) : Select, appuyé sur la carte libre au large
    /// une fois le premier Robo reçu, l'ouvre ([`crate::world_map`]). Rend les touches du jeu.
    fn world_keys(&mut self, keys: u16, frames: u16) -> u16 {
        let field = &self.map.field;
        let player = &field.actors[field.player];
        let on_screen = self.enhancements.wide_in(WidePart::Map) && self.map_on_screen();
        let cx = crate::world_map::Context {
            allowed: on_screen && self.map_is_free() && self.map.has_robo() && !self.rank_open,
            on_screen,
            day: (self.game.as_ref()).map_or(0, |(block, _)| hadron_assets::game_day(block)),
            map: field.map,
            player: (player.x >> 12, player.y >> 12),
            language: crate::menu_text::menu_language(&self.enhancements),
        };
        let (pointer, clicks) = (self.world_pointer, self.world_clicks);
        self.world.keys(keys, frames, &cx, pointer, clicks)
    }

    /// L'écran des rangs (13.6, amélioration PC) : L, appuyé sur la carte libre au large, l'ouvre
    /// (sur la ligne du rang du joueur) ; L ou B le ferme ; haut et bas font défiler sa liste. Rend
    /// les touches que le jeu reçoit : aucune de celles que l'écran a prises, tant qu'elles restent
    /// tenues.
    fn rank_keys(&mut self, keys: u16, frames: u16) -> u16 {
        use crate::rank_screen::{first_for, follow};
        use hadron_sim::adventure::keys::{B, DOWN, L, UP};
        let pressed = keys & !self.keys_before;
        self.keys_before = keys;
        let wide = self.enhancements.wide_in(WidePart::Map);
        if self.rank_open {
            if pressed & (L | B) != 0 || !wide || !self.map_on_screen() {
                self.rank_open = false;
                self.keys_masked |= keys & (L | B);
            } else {
                // Haut monte vers les rangs plus hauts (la liste les range du dernier au premier) ;
                // tenu, un pas au premier tour, puis un tous les deux tours après huit.
                let dir = keys & (UP | DOWN);
                self.rank_held = if dir != 0 { self.rank_held + 1 } else { 0 };
                let step = pressed & (UP | DOWN) != 0
                    || (self.rank_held > 8 && self.rank_held.is_multiple_of(2));
                if step && dir == UP {
                    self.rank_cursor = (self.rank_cursor + 1).min(15);
                } else if step && dir == DOWN {
                    self.rank_cursor = self.rank_cursor.saturating_sub(1);
                }
                self.rank_first = follow(self.rank_first, self.rank_cursor);
            }
        } else if pressed & L != 0 && wide && self.map_on_screen() && self.map_is_free() {
            self.rank_open = true;
            self.keys_masked |= L;
            let thresholds = self.map.panel().class_thresholds;
            let class = crate::rank_screen::progress(self.map.stars(), &thresholds).class;
            self.rank_first = first_for(class);
            (self.rank_cursor, self.rank_held) = (class, 0);
        }
        let goal = if self.rank_open { 1.0 } else { 0.0 };
        let step = 0.25 * f32::from(frames.max(1)) / 2.0;
        self.rank_fade += (goal - self.rank_fade).clamp(-step, step);
        // Une touche prise reste hors du jeu jusqu'à ce qu'elle soit relâchée.
        self.keys_masked &= keys;
        keys & !self.keys_masked
    }

    /// L'annonce du gain d'étoiles (13.6) : un gain noté par la carte ([`MapScene::add_gains`])
    /// est pris dès qu'elle redevient libre ; annoncé au large si le réglage `gain_notice` le
    /// veut et que le joueur n'était pas déjà au plafond ; l'annonce finie, oubliée.
    fn take_gain(&mut self) {
        if let Some((from, to)) = self.map.gain_pending
            && self.map_on_screen()
            && self.map_is_free()
        {
            self.map.gain_pending = None;
            let thresholds = self.map.panel().class_thresholds;
            let capped = crate::rank_screen::progress(from, &thresholds).max;
            let s = &self.enhancements;
            if s.wide_in(WidePart::Map) && s.gain_notice && !capped {
                self.gain = Some((from, to, self.cycles));
            }
        }
        if let Some((_, _, start)) = self.gain
            && self.gain_seconds(start) > crate::rank_screen::GAIN_SECONDS
        {
            self.gain = None;
        }
    }

    /// Les secondes de jeu depuis le compte de cycles `start`.
    fn gain_seconds(&self, start: u64) -> f32 {
        (self.cycles - start) as f32 / CYCLES_PER_FRAME as f32 / 59.826
    }

    /// Comment dessiner l'écran montré, selon qu'il est en 16:9 ou non.
    fn set_drawing(&self) {
        // L'écran large (13.5) : en haute définition seulement.
        let shown = self.wide_here();
        crate::hd::set_wide(shown);
        // Le recul de la caméra en combat (13.5) : seul le dessin change.
        crate::software::set_camera_pull(self.enhancements.camera_pull);
        // Les étiquettes P1/P2 réduites (13.5) : à l'écran large, dans les combats dont la
        // feuille du HUD les repose ([`Self::hud`]) ; ailleurs, celles du jeu.
        let fight = matches!(
            self.step,
            Step::FreeBattle
                | Step::Arcade
                | Step::Survive
                | Step::Trial
                | Step::Kiosk
                | Step::DemoStart
                | Step::Demo
        );
        let wide = fight && shown;
        let labels = if wide {
            self.enhancements.label_size
        } else {
            100
        };
        crate::software::set_label_size(u16::from(labels));
        // « START Back » et la pendule au coin de l'image large, dans les mêmes combats (13.6).
        crate::software::set_wide_corner(wide);
        // La plaque de la survie prend le coin en haut à gauche au compteur des coups.
        let plate = wide
            && self.step == Step::Survive
            && self.enhancements.hud.has_items()
            && self.enhancements.survive_score;
        crate::software::set_counter_drop(if plate {
            crate::hud_wide::COUNTER_DROP
        } else {
            0
        });
        // Le HUD masqué (13.5) : aucune interface, dans les mêmes combats.
        let hidden = wide && self.enhancements.hud_hidden;
        crate::software::set_hud_hidden(hidden);
    }

    fn tour_step(&mut self, keys: u16, frames: u16) {
        self.frames += u64::from(frames);
        self.saved = false;
        self.erased = false;
        self.first_save = false;
        self.autosave = None;
        // La minuterie des copies ne court qu'en jeu : elle repart à l'arrivée suivante.
        if matches!(self.step, Step::Title | Step::TitleStart(_)) {
            self.auto_at = None;
        }
        if self.game_saved {
            // Écrit au tour d'avant : la mémoire ne garde pas le drapeau rangé.
            if let Some((block, _)) = self.game.as_mut() {
                block[0x3728] = 0;
            }
            self.game_saved = false;
        }
        if self.step == Step::Map && self.map_loading_tour(keys, frames) {
            return;
        }
        let pad = &mut self.map.field.pad;
        match self.step {
            Step::Map => {
                // Pendant l'annonce, la 2D d'avant le tour (sa première image la montre encore).
                let before = self.announcer.before(&self.map);
                // (La manette que le tour lit : celle de la lecture d'avant.)
                let pad = (self.map.field.pad.pressed, self.map.field.pad.held);
                let left = self.map.tour_with(keys, frames);
                // Le stylet, lu comme la manette à la fin du tour.
                let landed = self.touching && !self.touch_was_down;
                self.map.field.pad.pen = landed.then_some(self.touch_at);
                self.touch_was_down = self.touching;
                let assets = crate::part_get::AnnounceAssets {
                    items: self.items_assets.as_ref(),
                    parts: self.parts_assets.as_ref(),
                    rom: self.maps.as_deref(),
                };
                let ready =
                    self.announcer
                        .tour(&mut self.map, assets, pad, i32::from(frames), before);
                // La pièce posée sur le Robo de l'annonce, avant le son de l'annonce
                // `[CRA][CONFIRMÉ EXP-073 : relevé du son du jour 1, 14 annonces]`.
                if ready {
                    self.say(SoundRequest::Screen(
                        crate::battle_data_scene::PART_READY_SOUND,
                    ));
                }
                self.sounds.extend(self.map.field.sounds.iter().copied());
                self.store_gifts();
                self.save_game();
                self.autosave_tour();
                if left {
                    self.step = match self.map.field.leaving {
                        Some(8) => Step::SystemStart,
                        Some(NOTES) if self.notes_assets.is_some() => Step::NotesStart,
                        Some(ITEMS) if self.items_assets.is_some() => Step::ItemsStart,
                        Some(BATTLE_DATA) if self.battle_assets.is_some() => Step::BattleStart,
                        Some(GARAGE) if self.garage_assets.is_some() => Step::GarageStart,
                        // Un combat d'histoire (état du jeu 1) ou une mission (0x15) : la même
                        // séance, demande 1 ou 5 d'`UpperLoopB` (missions.md).
                        Some(hadron_sim::adventure::BATTLE | hadron_sim::adventure::MISSION)
                            if self.free_battle_assets.is_some() =>
                        {
                            Step::FreeBattleStart
                        }
                        // `GameFlowLoop` rend 1 : le titre se rouvre sur le menu, sans le film.
                        Some(EXIT_TO_TITLE) if self.title_assets.is_some() => {
                            self.title_white = false;
                            // `GameFlowLoop` : tout s'arrête.
                            self.say(SoundRequest::StopEverything);
                            Step::TitleStart(2)
                        }
                        Some(EXIT_TO_TITLE) => Step::Ended,
                        Some(state @ 0xD..=0x12) => self.start_story_movie(i32::from(state)),
                        Some(hadron_sim::adventure::CREDITS) if self.credits_assets.is_some() => {
                            self.start_credits()
                        }
                        Some(hadron_sim::adventure::TO_BE_CONTINUED)
                            if self.tobe_assets.is_some() =>
                        {
                            self.start_tobe()
                        }
                        Some(hadron_sim::adventure::SHOP) if self.shop_assets.is_some() => {
                            Step::ShopStart
                        }
                        Some(hadron_sim::adventure::BRUSH) if self.brush_assets.is_some() => {
                            Step::BrushStart
                        }
                        Some(hadron_sim::adventure::ARCADE) if self.arcade_assets.is_some() => {
                            Step::ArcadeStart
                        }
                        Some(hadron_sim::adventure::SURVIVE) if self.survive_assets.is_some() => {
                            Step::SurviveStart
                        }
                        Some(hadron_sim::adventure::KIOSK) if self.free_battle_assets.is_some() => {
                            Step::KioskStart
                        }
                        _ => Step::MapReturn,
                    };
                }
            }
            Step::SystemStart => {
                self.title = None;
                // `OptionsMenuMain` : les réglages du bloc système, l'écran mis en place, son
                // premier dessin (qui finit par la lecture de la manette).
                let b = &self.block;
                let screen = SystemScreen::new(b.key_config, b.garage_hand, b.camera_option, false);
                let a = &self.assets;
                let mut scene = SystemScene::new(
                    screen,
                    &a.top,
                    a.obj.clone(),
                    a.texts.clone(),
                    a.bottom.clone(),
                    a.obj_down.clone(),
                );
                scene.first_draw();
                pad.read(keys, frames);
                self.system = Some(scene);
                self.step = Step::System;
            }
            Step::System => {
                let hud = self.enhancements.wide_in(WidePart::System);
                let scene = self.system.as_mut().expect("System ouvert");
                scene.screen.picked = self.garage_pick.take().filter(|_| hud);
                let tour = scene.tour(pad, i32::from(frames));
                pad.read(keys, frames);
                self.say_common(&tour.sounds);
                if let Some([config, hand, camera]) = tour.saved {
                    let b = &mut self.block;
                    (b.key_config, b.garage_hand, b.camera_option) = (config, hand, camera);
                    self.saved = true;
                }
                if tour.done {
                    self.step = self.back_step();
                }
            }
            Step::NotesStart => {
                // `GameFlowLoop` : un `AdviceState` neuf, mis à zéro ; le premier dessin, puis
                // la fin d'image qui lit la manette.
                // (Au retour d'un écran qu'il a ouvert, sa mémoire gardée.)
                let state = self.notes_kept.take().unwrap_or_default();
                self.notes = self.open_notes(state);
                self.movie = None;
                self.credits = None;
                self.demo = None;
                self.mission_check = None;
                self.map.field.pad.read(keys, 1);
                self.step = Step::Notes;
            }
            Step::Notes => {
                let Some(session) = self.notes.as_mut() else {
                    self.step = Step::MapReturn;
                    return;
                };
                let hud = self.enhancements.wide_in(WidePart::Notes);
                session.scene.screen.picked = self.garage_pick.take().filter(|_| hud);
                let code = session.frame(pad, keys, self.touching, frames);
                self.sounds.extend(session.sounds.iter().copied());
                let Some(session) = self.notes.as_mut() else {
                    return;
                };
                match code {
                    None => {}
                    Some(NOTES_BACK) => {
                        self.notes = None;
                        self.step = Step::MapReturn;
                    }
                    // `GameFlowLoop`, cas 7 : la musique empilée, puis l'état `0xD` + n (un film,
                    // le générique), `0x17` + n (un combo) ou `0x2D` (*Mission Battle*).
                    Some(code) => {
                        let state = session.scene.screen.state;
                        let value = state.exit_value;
                        self.notes_kept = Some(state);
                        self.notes = None;
                        self.say(SoundRequest::BgmPush);
                        self.step = match code {
                            exits::MOVIE_D
                                if 0xD + value == i32::from(hadron_sim::adventure::CREDITS) =>
                            {
                                self.start_credits()
                            }
                            exits::MOVIE_D => self.start_story_movie(0xD + value),
                            exits::MOVIE_C => self.start_combo(value),
                            _ => Step::MissionCheckStart,
                        };
                    }
                }
            }
            Step::MissionCheckStart => {
                self.free_battle = None;
                self.step = match self.open_mission_check() {
                    Ok(()) => Step::MissionCheck,
                    Err(e) => {
                        eprintln!("Mission Battle : {e:#}");
                        Step::NotesStart
                    }
                };
                self.map.field.pad.read(keys, frames);
            }
            Step::MissionCheck => self.mission_check_tour(keys, frames),
            Step::ItemsStart => {
                // `PartsViewerMain(1)` : la mise en place, puis le premier tour de la boucle.
                self.items = self.open_items();
                self.step = Step::Items;
                self.items_tour(keys, frames);
            }
            Step::Items => self.items_tour(keys, frames),
            Step::BattleStart => {
                self.title = None;
                // `PartsViewerMain(0)` : la mise en place, puis le premier tour de la boucle.
                let save = self.save_now();
                if let Some(a) = self.battle_assets.as_mut() {
                    if let (Some(rom), Some(save)) = (&self.maps, save)
                        && let Err(e) = a.refresh(rom, &save)
                    {
                        eprintln!("Battle Data : {e:#}");
                    }
                    let scene = BattleDataScene::new(a.content.clone(), &a.art, false);
                    self.battle = Some(BattleDataSession::new(scene, &mut a.painter));
                }
                self.step = Step::Battle;
                self.battle_tour(keys, frames);
            }
            Step::Battle => self.battle_tour(keys, frames),
            Step::ShopStart => {
                // `GameFlowLoop`, cas 6 : la boutique du genre rangé par `ShopOpen` (1 objets,
                // sinon pièces), mise en place, puis le premier tour de sa boucle.
                self.shop = self.open_shop();
                self.step = Step::Shop;
                self.shop_tour(keys, frames);
            }
            Step::Shop => self.shop_tour(keys, frames),
            Step::BrushStart => {
                // `GameFlowLoop`, état `0x2E` : le tirage (le générateur de la carte), puis
                // `BrushContestRun` : sa mise en place et le premier tour de sa boucle.
                let request = self.map.field.scene.brush.clone();
                self.brush = match (self.brush_assets.as_ref(), self.game.as_mut(), request) {
                    (Some(assets), Some((block, _)), Some(req)) => {
                        crate::brush_contest::BrushSession::open(
                            assets,
                            block,
                            &req.list,
                            crate::garage_scene::is_left_handed(&self.block),
                            &mut self.map.field.rand,
                        )
                        .inspect_err(|e| eprintln!("concours de nettoyage : {e:#}"))
                        .ok()
                        .map(Box::new)
                    }
                    _ => None,
                };
                self.step = Step::Brush;
                self.brush_tour(keys, frames);
            }
            Step::Brush => self.brush_tour(keys, frames),
            Step::ArcadeStart => {
                // `GameFlowLoop`, état `0xC` : `ArcadeModeRun`, le choix du parcours ouvert
                // d'après la partie, et le premier tour de sa boucle.
                self.arcade = match (self.arcade_assets.as_ref(), self.game.as_ref()) {
                    (Some(assets), Some((block, _))) => Some(Box::new(
                        crate::arcade_session::ArcadeSession::open(assets, block),
                    )),
                    _ => None,
                };
                // `ArcadeModeRun` : la musique empilée, le jeu de sons des écrans, la musique
                // de l'arcade (n° 42) `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son]`.
                self.say(SoundRequest::BgmPush);
                self.say(SoundRequest::SetLoad(2));
                self.say(SoundRequest::Bgm(0x2A));
                self.step = Step::Arcade;
                self.arcade_tour(keys, frames);
            }
            Step::Arcade => self.arcade_tour(keys, frames),
            Step::SurviveStart => {
                // `GameFlowLoop`, état `0x30` : `UpperLoopB` en demande 6 ; la file des
                // adversaires tirée dans le générateur commun (`FoeShuffleTableCreate`), puis le
                // premier tour du premier palier.
                self.survive = Some(Box::new(crate::survive_session::SurviveSession::open(
                    &mut self.map.field.rand,
                )));
                // Le son : la musique empilée par `UpperLoopB`, puis la musique d'avant-combat
                // demandée par le palier (`UpperLoopPrebattleMusicSet`), comme la page *Enemy*
                // d'un combat libre `[CRA][CONFIRMÉ EXP-073 : le son de surv_win]`.
                self.say_push_and_stop();
                self.say(SoundRequest::Named(hadron_sim::sound::SeqName::new(
                    "SEQ_PREBATTLE",
                )));
                self.step = Step::Survive;
                self.survive_tour(keys, frames);
            }
            Step::Survive => self.survive_tour(keys, frames),
            Step::KioskStart => {
                // `GameFlowLoop`, état `0x2F` : `UpperLoopB` en demande `0xB` ; les deux écrans
                // lus pour la partie en mémoire, puis le premier tour du choix de l'arène.
                self.kiosk = self.open_kiosk();
                // Le son de l'entrée, comme la survie : la musique empilée par `UpperLoopB`,
                // puis celle d'avant-combat (`UpperLoopPrebattleMusicSet`) `[CRA][CONFIRMÉ
                // EXP-073 : le son de free_custom]`.
                self.say_push_and_stop();
                self.say(SoundRequest::Named(hadron_sim::sound::SeqName::new(
                    "SEQ_PREBATTLE",
                )));
                self.step = Step::Kiosk;
                self.kiosk_tour(keys, frames);
            }
            Step::Kiosk => self.kiosk_tour(keys, frames),
            Step::GarageStart => {
                self.say_push_and_stop();
                // `GarageSceneRun` : la mise en place, puis le premier tour de la boucle.
                // Le générateur du jeu (`g_rand`) passe de la carte au Garage.
                let rand = self.map.field.rand.state();
                let resume = self.garage_resume.take();
                if std::mem::take(&mut self.garage_stale)
                    && let (Some(assets), Some((block, _))) =
                        (self.garage_assets.as_mut(), self.game.as_ref())
                    && let Err(e) = assets.reload(block)
                {
                    eprintln!("Garage : {e:#}");
                }
                // La main du joueur, que *System* a pu changer depuis le chargement.
                if let Some(assets) = self.garage_assets.as_mut() {
                    assets.parts.left_hand = crate::garage_scene::is_left_handed(&self.block);
                }
                self.garage = self.garage_assets.as_mut().and_then(|assets| {
                    match &resume {
                        Some(exit) => GarageSession::resume(assets, rand, exit),
                        None => GarageSession::new(assets, rand),
                    }
                    .inspect_err(|e| eprintln!("Garage : {e:#}"))
                    .ok()
                    .map(Box::new)
                });
                self.step = Step::Garage;
                self.garage_tour(keys, frames);
            }
            Step::Garage => self.garage_tour(keys, frames),
            Step::TrialStart => {
                // `GameFlowLoop` état 2 : `UpperLoopB`, demande 3 ; le combat monté avec les
                // pièces de la fiche, puis son premier tour.
                let exit = self.garage_resume.take();
                // Les pièces : celles de la fiche du Garage, ou l'essai de la boutique (cas 3 de
                // `GameFlowLoop` : argument `+0x57`).
                let ours = match (&exit, self.garage_assets.as_ref(), &self.shop_resume) {
                    (Some(e), Some(a), _) => Some(crate::test_fire_scene::loadout(&a.parts, e)),
                    (None, _, Some(shop)) => shop.test_parts().map(|p| hadron_assets::Loadout {
                        body: p[0].clone(),
                        gun: p[1].clone(),
                        bomb: p[2].clone(),
                        pod: p[3].clone(),
                        legs: p[4].clone(),
                    }),
                    _ => None,
                };
                // `GameFlowLoop`, `UpperLoopB`, `BattleFlowLoop` : la musique empilée (et arrêtée)
                // trois fois ; `FightFlowStepInit` : le jeu de sons du combat.
                self.say_push_and_stop();
                self.say_push_and_stop();
                self.say(SoundRequest::BgmPush);
                self.say(SoundRequest::SetLoad(3));
                if let (Some(ours), Some(engine), Some(rom)) =
                    (ours.as_ref(), self.engine.as_mut(), self.sound_rom.as_ref())
                {
                    let venue = hadron_assets::Venue::garage();
                    let foe = venue.foe_loadout();
                    if let Err(e) = engine.bind_battle(rom, [ours, &foe], &venue.name) {
                        eprintln!("son de Test Fire : {e:#}");
                    }
                }
                // La partie : celle du Garage, ou celle en mémoire (les achats de la boutique).
                let rom = self.garage_assets.as_ref().map(|a| a.rom.clone());
                let rom = rom.or_else(|| self.shop_assets.as_ref().map(|a| a.rom.clone()));
                let game = match (&exit, self.garage_assets.as_ref(), self.game.as_ref()) {
                    (Some(_), Some(a), _) => Some(a.game.clone()),
                    (None, _, Some((block, _))) => {
                        hadron_formats::GameBlock::from_bytes(block).ok()
                    }
                    _ => None,
                };
                self.trial = match (ours, rom, game) {
                    (Some(ours), Some(rom), Some(game)) => {
                        TestFireSession::new(&rom, &ours, &game, &self.block, exit)
                            .inspect_err(|e| eprintln!("Test Fire : {e:#}"))
                            .ok()
                            .map(Box::new)
                    }
                    _ => None,
                };
                self.step = Step::Trial;
                self.trial_tour(keys, frames);
            }
            Step::Trial => self.trial_tour(keys, frames),
            Step::FreeBattleStart => {
                // `GameFlowLoop` état 1 : `UpperLoopB` ; le combat monté, puis son premier tour.
                // Le son (relevés `npc_win`, `npc_lose`) : la musique empilée par la commande
                // `BattleStart` de la carte (la simulation), puis par `UpperLoopStateGarageMode4`,
                // arrêtée, et la musique d'avant-combat.
                // L'adversaire et les règles du `BattleStart` du script.
                let battle = self
                    .map
                    .field
                    .scene
                    .script
                    .as_ref()
                    .and_then(|s| s.battle.clone());
                // Une mission (`GameFlowLoop`, code 0x15) : l'adversaire et les règles viennent de
                // sa ligne dans la table des sujets `[CRA][code lu ; CONFIRMÉ EXP-073]`.
                // (Choisie dans Notes : le script de la carte n'y est pour rien.)
                let mission = match self.notes_mission {
                    Some((mission, _)) => Some(mission),
                    None => battle.as_ref().and_then(|b| b.mission),
                }
                .and_then(|(g, r)| {
                    let rom = &self.free_battle_assets.as_ref()?.rom;
                    hadron_assets::mission(rom, g, r)
                });
                let commander = match (&mission, &battle) {
                    (Some(m), _) => m.commander.clone(),
                    (None, Some(b)) => b.commander.clone(),
                    (None, None) => hadron_assets::BOYC_COMMANDER.to_owned(),
                };
                let rules = self.free_battle_assets.as_ref().and_then(|a| {
                    let name = match (&mission, &battle) {
                        (Some(m), _) => m.rules.as_str(),
                        (None, Some(b)) => b.rules.as_str(),
                        (None, None) => "sys_battle",
                    };
                    hadron_assets::load_battle_rules(&a.rom, name)
                        .inspect_err(|e| eprintln!("règles du combat : {e:#}"))
                        .ok()
                });
                let dream = rules.as_ref().is_some_and(|r| r.dream);
                self.say_push_and_stop();
                // Le rêve n'a pas d'écran d'avant-combat, ni sa musique `[CRA][CONFIRMÉ EXP-073 :
                // relevé du son du jour 1, images 2 105 à 2 110]`.
                if !dream {
                    self.say(SoundRequest::Named(hadron_sim::sound::SeqName::new(
                        "SEQ_PREBATTLE",
                    )));
                }
                self.free_battle = rules.and_then(|rules| self.new_fight(&commander, rules, None));
                // La séance réglée en mission (mode 4, conditions, Robo réécrit) avant tout
                // réglage d'essai.
                if let (Some(session), Some(m)) = (self.free_battle.as_mut(), mission.as_ref()) {
                    session.set_mission(m);
                }
                if let (Some(session), Some(setup)) =
                    (self.free_battle.as_mut(), self.free_battle_setup.as_mut())
                {
                    setup(session);
                }
                self.step = Step::FreeBattle;
                self.free_battle_tour(keys, frames);
            }
            Step::FreeBattle => self.free_battle_tour(keys, frames),
            Step::MapReturn => {
                // `AdvMapPlayBgm` : rien si la variable 0x1D est posée.
                if self.map.field.scene.vars.get(0x1D).is_none_or(|&v| v == 0) {
                    self.say_map_entry(true);
                }
                // (Un film de l'histoire fini : sa dernière image ne reste pas devant la carte.)
                self.movie = None;
                self.credits = None;
                self.title = None;
                self.system = None;
                self.items = None;
                self.battle = None;
                self.shop = None;
                self.back = Back::Map;
                self.sync_game();
                self.map.come_back(keys, frames);
                self.step = Step::Map;
            }
            Step::TitleStart(mode) => {
                if !std::mem::take(&mut self.after_movie) {
                    self.say(SoundRequest::EffectsStopFade(0));
                }
                self.say(SoundRequest::BgmPush);
                self.reload_chip();
                // `TitleScreenRun` : la mise en place, puis le premier tour de la boucle.
                self.system = None;
                self.battle = None;
                self.demo = None;
                self.logos = None;
                self.movie = None;
                self.title = self.open_title(mode);
                self.step = Step::Title;
                self.title_tour(keys, frames);
            }
            Step::Title => self.title_tour(keys, frames),
            Step::NameEntryStart => {
                // `Main` : la partie remise à neuf, `SoundBgmPlay(0x12)`, puis
                // `RenameScreenRun(1, nom)` (le nom par défaut, vide) : son premier tour.
                self.title = None;
                self.say(SoundRequest::Bgm(0x12));
                // Changer de nom : l'écran part du nom du joueur (`PlayerNameGet`).
                let name: Vec<u8> = if self.renaming {
                    let raw = &self.block.player_name;
                    raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())].to_vec()
                } else {
                    Vec::new()
                };
                if let Some(art) = self.name_assets.as_ref() {
                    self.name_entry = Some(Box::new(crate::name_entry_scene::NameEntryScene::new(
                        art, &name,
                    )));
                }
                self.step = Step::NameEntry;
                self.name_entry_tour(keys, frames);
            }
            Step::NameEntry => self.name_entry_tour(keys, frames),
            Step::DataClearStart => {
                // `Main`, code 8 : `DataClearScreenRun(0)`, sa mise en place puis son premier
                // tour.
                self.title = None;
                if let Some(set) = self.data_clear_assets.as_ref() {
                    self.data_clear = Some(Box::new(crate::data_clear_scene::DataClearScene::new(
                        set,
                        self.broken_save,
                    )));
                }
                self.step = Step::DataClear;
                self.data_clear_tour(keys, frames);
            }
            Step::DataClear => self.data_clear_tour(keys, frames),
            Step::Error => self.error_tour(keys, frames),
            Step::DemoStart => {
                // `UpperLoopB` demande `0xC` : le combat de la démo, ouvert neuf.
                let assets = self.demo_assets[self.demo_rank].clone();
                self.title = None;
                self.open_demo(&assets);
                // La touche lue avant le tour 1 le coupe déjà, comme celle de la fin de chaque
                // tour coupe le suivant `[CRA][CONFIRMÉ M6-c0 : relevé demo_cut, A à l'image du
                // tour 1 : coupée au tour 1 ; à celle du tour 2 : au tour 2]`.
                if let Some(demo) = self.demo.as_mut() {
                    let stop = hadron_sim::Buttons::A
                        | hadron_sim::Buttons::B
                        | hadron_sim::Buttons::START;
                    demo.training.demo_live =
                        (hadron_sim::Buttons::from_bits(keys) & stop).bits() != 0;
                }
                self.demo_rank = (self.demo_rank + 1) % 2;
                self.step = Step::Demo;
                self.demo_tour(keys, frames);
            }
            Step::Demo => self.demo_tour(keys, frames),
            Step::GarageDemoStart(rank) => {
                self.say_push_and_stop();
                self.title = None;
                self.start_garage_demo(rank);
                self.step = Step::GarageDemo;
                self.garage_demo_tour(keys, frames);
            }
            Step::GarageDemo => self.garage_demo_tour(keys, frames),
            Step::Logos => {
                // Amélioration PC (`skip_intro`) : ni les logos, ni le film d'ouverture, ni « appuie » :
                // le menu principal (une partie neuve, qui n'y a que *Story*, s'arrête à « appuie »
                // comme au premier lancement).
                let skip = self.enhancements.skip_intro;
                let menu = skip && state_of(&self.game) > 0;
                let done = skip || self.logos.as_mut().is_none_or(|logos| logos.tour());
                pad.read(keys, frames);
                if done {
                    self.logos = None;
                    // `SaveLoadAllOnBoot` : une puce abîmée, l'écran d'erreur (`SoundStopAll`),
                    // puis l'effacement imposé.
                    if self.broken_save && self.data_clear_assets.is_some() {
                        self.say(SoundRequest::StopEverything);
                        let kind = crate::error_scene::ErrorKind::Corrupted;
                        self.show_error(kind, Step::DataClearStart);
                    } else if skip {
                        // Le titre comme à la fin du film d'ouverture (`movie_tour`) : le jeu
                        // de sons des écrans, la musique du titre, au blanc.
                        self.sounds.push(SoundRequest::SetLoad(2));
                        self.sounds.push(SoundRequest::Bgm(TITLE_MUSIC));
                        self.after_movie = true;
                        self.title_white = !menu;
                        self.step = Step::TitleStart(if menu { 2 } else { 0 });
                    } else {
                        self.step = self.start_movie(hadron_sim::movie::OPENING_FILM);
                    }
                }
            }
            Step::Movie => self.movie_tour(keys, frames),
            Step::Credits => self.credits_tour(keys, frames),
            Step::Tobe => self.tobe_tour(keys, frames),
            Step::Ended => {}
        }
    }

    /// Un tour de l'écran-titre, avec la manette de la carte et le stylet ; la manette est lue
    /// à sa fin. Le titre fini, `Main` ouvre ce que rend `TitleScreenResultCode` (EXP-068,
    /// partie e1).
    fn title_tour(&mut self, keys: u16, frames: u16) {
        let ticks = self.ticks();
        let pairs = self.garage_hud_wanted();
        let Some(scene) = self.title.as_mut() else {
            self.step = Step::Ended;
            return;
        };
        scene.screen.pairs = pairs;
        let pad = &mut self.map.field.pad;
        let touch = hadron_sim::title::Touch {
            x: self.touch_at.0,
            y: self.touch_at.1,
            down: self.touching,
            was_down: scene.touch_down,
        };
        scene.touch_down = self.touching;
        let tour = scene.tour(pad, touch, i32::from(frames), [ticks, ticks]);
        pad.read(keys, frames);
        let common = tour.sounds.iter().map(|&n| SoundRequest::Screen(n));
        self.sounds.extend(common);
        if let Some((mode, arc, index)) = tour.cue {
            self.sounds.push(SoundRequest::Cue {
                mode,
                arc,
                index: index.into(),
            });
        }
        if !tour.done {
            return;
        }
        // `TitleScreenRun` sort : la musique dépilée.
        self.sounds.push(SoundRequest::Music(Music::Resume));
        let code = scene.screen.result();
        self.record = scene.screen.record;
        // La scène du titre (ses deux écrans au noir) reste montrée jusqu'à ce que l'écran
        // suivant s'installe, au tour d'après : sinon la carte, derrière, se verrait une image.
        // Tous les écrans quittent le titre au noir.
        self.title_white = false;
        self.step = match code {
            // Story sans partie : l'écran du nom, puis le jour 1 (`Main`).
            0 if self.new_game_due() => Step::NameEntryStart,
            // Story : l'aventure (`GameFlowLoop(0)`), la carte reprise d'après la partie relue
            // (`AdvDirectorInit`).
            0 => {
                if let Err(error) = self.remount_map() {
                    eprintln!("carte de la partie : {error:#}");
                }
                Step::MapReturn
            }
            3 if self.battle_assets.is_some() => {
                self.back = Back::Title(2);
                Step::BattleStart
            }
            6 => {
                self.back = Back::Title(3);
                Step::SystemStart
            }
            5 => self.next_demo(),
            // `Main`, code 7 : l'écran du nom sur le nom du joueur.
            7 if self.name_assets.is_some() => {
                self.renaming = true;
                Step::NameEntryStart
            }
            // `Main`, code 8 : l'écran d'effacement des données.
            8 if self.data_clear_assets.is_some() => Step::DataClearStart,
            7 | 8 => Step::TitleStart(3),
            // Sans fil et Wi-Fi (hors projet), et Battle Data sans ses images.
            _ => Step::TitleStart(2),
        };
    }

    /// Un combat rejoué s'ouvre (`UpperLoopB`) : la musique empilée et arrêtée, empilée par
    /// `BattleFlowLoop`, le jeu de sons du combat ; les pupitres de son son, puis sa séance neuve.
    fn open_demo(&mut self, assets: &DemoAssets) {
        self.say_push_and_stop();
        self.say(SoundRequest::BgmPush);
        self.say(SoundRequest::SetLoad(3));
        if let (Some(engine), Some(rom)) = (self.engine.as_mut(), self.sound_rom.as_ref()) {
            let foe = assets.venue.foe_loadout();
            if let Err(e) = engine.bind_battle(rom, [&assets.ours, &foe], &assets.venue.name) {
                eprintln!("son de la démo : {e:#}");
            }
        }
        self.demo = Some(Box::new(DemoSession::new(assets)));
    }

    /// Un tour de la démo ; les vraies touches `keys` et le stylet, lus à sa fin, ne servent qu'à
    /// l'arrêter. Finie, `Main` rouvre le titre sur « appuie » (mode 0) : après le film
    /// d'ouverture si elle est allée au bout (au blanc, le film sauté), sans lui, au noir, si
    /// elle a été coupée.
    fn demo_tour(&mut self, keys: u16, frames: u16) {
        let Some(session) = self.demo.as_mut() else {
            self.step = Step::TitleStart(0);
            return;
        };
        let end = session.tour(hadron_sim::Buttons::from_bits(keys), self.touching);
        self.sounds.extend(session.training.sounds.iter().copied());
        // Au jeu, `g_pad` suit l'enregistrement pendant la démo, puis relit les vraies touches : une
        // touche qui l'a coupée et reste tenue y est « nouvelle » à cette seule lecture. Sans
        // effet : le titre ne prend un appui qu'après son fondu d'entrée, une lecture par tour
        // `[CRA][code lu]` (test `title::a_key_held_since_before_the_title_is_not_a_press`).
        self.map.field.pad.read(keys, frames);
        let Some(end) = end else {
            return;
        };
        self.say_combat_end(2);
        // Un combo de Notes : coupé ou fini, Notes revient.
        if self.notes_kept.is_some() {
            self.step = Step::NotesStart;
            return;
        }
        // La scène de la démo, au noir, reste montrée jusqu'à l'écran suivant : allée au bout,
        // le film d'ouverture puis le titre au blanc ; coupée, le titre au noir.
        if end == DemoEnd::Played {
            self.step = self.start_movie(hadron_sim::movie::OPENING_FILM);
        } else {
            self.title_white = false;
            self.step = Step::TitleStart(0);
        }
    }

    /// `UpperLoopStateGarageBySeries`, série 7 : le Garage de la démo `rank`, relu d'après la
    /// partie du mode de jeu 9 (`hadron_assets::demo_game`) ; la manette de l'enregistrement 0
    /// lue avant le premier tour (`GarageSceneRun`) ; la minuterie partie aux tics du moment.
    /// Le Garage sera relu d'après la vraie partie à sa prochaine ouverture.
    fn start_garage_demo(&mut self, rank: usize) {
        let ticks = self.ticks();
        let rand = self.map.field.rand.state();
        let (Some(demos), Some(assets), Some((block, _))) = (
            self.garage_demos.as_ref(),
            self.garage_assets.as_mut(),
            self.game.as_ref(),
        ) else {
            return;
        };
        self.garage_stale = true;
        let opened = hadron_formats::GameBlock::from_bytes(block)
            .map_err(anyhow::Error::from)
            .and_then(|game| Ok(hadron_assets::demo_game(&assets.rom, &game, rank)?))
            .and_then(|game| assets.reload(&game.to_bytes()))
            .and_then(|()| {
                GarageSession::demo(
                    assets,
                    rand,
                    (GarageDemoAssets::DELAYS[rank], ticks),
                    demos.to_start.clone(),
                )
            });
        match opened {
            Ok(session) => {
                let replay = demos.replays[rank].clone();
                let mut pad = hadron_sim::adventure::Pad::default();
                pad.read(replay.pad_word(0), 2);
                self.garage = Some(Box::new(session));
                self.garage_demo = Some(Box::new(GarageDemoInput {
                    replay,
                    tour: 0,
                    pad,
                    touch: hadron_sim::garage::TouchState::default(),
                }));
            }
            Err(e) => eprintln!("démo du Garage : {e:#}"),
        }
    }

    /// Un tour de la démo du Garage, avec les touches de l'enregistrement ; les vraies touches
    /// (`keys`, le stylet) ne servent qu'à la couper. Finie : allée au bout (le délai, ou la
    /// sortie par B de l'enregistrement : résultat 9), le film d'ouverture puis le titre au
    /// blanc ; coupée (résultat 10), le titre au noir.
    fn garage_demo_tour(&mut self, keys: u16, frames: u16) {
        let ticks = self.ticks();
        let (Some(session), Some(assets), Some(input)) = (
            self.garage.as_mut(),
            self.garage_assets.as_mut(),
            self.garage_demo.as_mut(),
        ) else {
            self.title_white = true;
            self.step = Step::TitleStart(0);
            return;
        };
        let k = input.tour;
        input.touch.update(input.replay.sample(k + 1));
        if let Some(clock) = session.garage.demo.as_mut() {
            clock.now = ticks;
            // `PadReplayLiveButtons` (A, B, Start), `PadReplayLiveTouchPressed` (après 5
            // enregistrements rejoués) : les vraies touches du tour d'avant.
            clock.live = self.map.field.pad.held & 0xB != 0 || (self.touching && k + 1 >= 5);
        }
        let touch = input.touch.touch();
        let tour = session.tour(assets, &mut input.pad, touch, None, i32::from(frames));
        input.pad.read(input.replay.pad_word(k + 1), frames);
        input.tour += 1;
        // (La manette suit les vraies touches, sans effet : voir `demo_tour`.)
        self.map.field.pad.read(keys, frames);
        let (done, common, steps) = match tour {
            Ok(tour) => (tour.done, tour.sounds, tour.music),
            Err(e) => {
                eprintln!("démo du Garage : {e:#}");
                (true, Vec::new(), Vec::new())
            }
        };
        let cut = session.garage.exit_code == hadron_sim::garage::exits::DEMO_CUT;
        self.say_common(&common);
        self.say_garage_steps(&steps);
        if !done {
            return;
        }
        // `UpperLoopB` : la musique d'avant la démo dépilée.
        self.say(SoundRequest::Music(Music::Resume));
        self.garage = None;
        self.garage_demo = None;
        if cut {
            self.title_white = false;
            self.step = Step::TitleStart(0);
        } else {
            self.step = self.start_movie(hadron_sim::movie::OPENING_FILM);
        }
    }

    /// La boutique demandée par `ShopOpen` (`PartsShopRun` ou `ItemShopRun`), d'après la partie
    /// en mémoire.
    fn open_shop(&mut self) -> Option<ShopSession> {
        // Au retour de *Test Fire*, la même boutique (l'argument de la scène est gardé).
        let (genre, name) = match self.map.field.scene.shop.take() {
            Some(request) => request,
            None => self.shop_request.clone()?,
        };
        self.shop_request = Some((genre, name.clone()));
        let assets = self.shop_assets.as_ref()?;
        let (block, _) = self.game.as_ref()?;
        let opened = hadron_formats::GameBlock::from_bytes(block)
            .map_err(anyhow::Error::from)
            .and_then(|game| match genre {
                1 => crate::item_shop_scene::ItemShopSession::open(
                    &assets.rom,
                    &assets.items,
                    &game,
                    &name,
                )
                .map(|s| ShopSession::Items(Box::new(s))),
                // (Les genres 3 et 4 ouvrent aussi `PartsShopRun` ; 2 rien : aucun script ne les
                // emploie.)
                _ => crate::parts_shop_scene::PartsShopSession::open(
                    &assets.rom,
                    &assets.parts,
                    &game,
                    &name,
                )
                .map(|s| ShopSession::Parts(Box::new(s))),
            });
        let mut opened = opened
            .map_err(|e| eprintln!("boutique {name} : {e:#}"))
            .ok()?;
        if let Some(f) = self.shop_first_frames.take() {
            match &mut opened {
                ShopSession::Parts(s) => s.last = f,
                ShopSession::Items(s) => s.last = f,
            }
        }
        // `PartsShopInit`, l'argument `+0x32` à 2 : la reprise.
        if let (Some(exit), ShopSession::Parts(s)) = (self.shop_resume.take(), &mut opened) {
            s.resume(&assets.parts, &exit);
        }
        Some(opened)
    }

    /// Un tour de la boutique, avec la manette de la carte ; la manette est lue à sa fin. Les
    /// achats passent dans la partie en mémoire au tour où ils se font ; fermée, la carte revient
    /// (`GameFlowLoop` : l'état 0).
    // *Test Fire* (R dans une liste, `+0x32` = 2) : l'entraînement (état 3), puis la boutique
    // rouverte sur la place gardée (EXP-073, film `boutique-testfire`).
    fn shop_tour(&mut self, keys: u16, frames: u16) {
        let hud = self.garage_hud_wanted();
        let pick = self.garage_pick.take().filter(|_| hud);
        let (Some(session), Some(assets)) = (self.shop.as_mut(), self.shop_assets.as_ref()) else {
            self.step = Step::MapReturn;
            return;
        };
        let pad = &mut self.map.field.pad;
        let now = frames.min(u16::from(u8::MAX)) as u8;
        let mut money = None;
        let (done, sounds) = match session {
            ShopSession::Parts(s) => {
                s.scene.shop.picked = pick;
                s.only_wide = hud;
                let exit = s.tour(&assets.parts, pad, now);
                if let Some(e @ hadron_sim::shop::parts::Exit::TestFire { .. }) = &exit {
                    self.shop_resume = Some(e.clone());
                }
                let shop = &s.scene.shop;
                if let Some((block, _)) = self.game.as_mut() {
                    for deal in &shop.deals {
                        hadron_assets::store_deal(&assets.rom, block, deal);
                    }
                }
                if !shop.deals.is_empty() {
                    money = Some(shop.money);
                }
                (exit.is_some(), shop.sounds.clone())
            }
            ShopSession::Items(s) => {
                let rand = &mut self.map.field.rand;
                s.scene.shop.picked = pick;
                s.only_wide = hud;
                let done = s
                    .tour(&assets.rom, &assets.items, pad, rand, now)
                    .map_err(|e| eprintln!("boutique : {e:#}"))
                    .unwrap_or(true);
                let shop = &s.scene.shop;
                if let Some(bought) = &shop.bought {
                    if let Some((block, _)) = self.game.as_mut() {
                        hadron_assets::give_part(&assets.rom, block, 13, &bought.diorama, 1);
                    }
                    money = Some(shop.money);
                }
                (done, shop.sounds.clone())
            }
        };
        self.map.field.pad.read(keys, frames);
        self.say_common(&sounds);
        if let Some(money) = money {
            if let Some((block, _)) = self.game.as_mut() {
                hadron_assets::store_money(block, money);
            }
            self.map.field.scene.money = money as i32;
            self.map.set_money(money);
        }
        if done {
            // `GameFlowLoop` (cas 6) : l'état 3 (`+0x32` = 2) ou la carte.
            self.shop = None;
            self.step = if self.shop_resume.is_some() {
                Step::TrialStart
            } else {
                self.shop_request = None;
                Step::MapReturn
            };
        }
    }

    /// Un tour de l'arcade, avec la manette de la carte, lue à sa fin. À la fin : son résultat
    /// dans la variable de la demande (`GameVarSet`), la carte rangée, puis reprise au tour
    /// suivant.
    fn arcade_tour(&mut self, keys: u16, frames: u16) {
        use crate::arcade_session::ArcadeTour;
        // Un combat de la série en cours : son tour ; à sa sortie, son issue rendue à la séance
        // d'arcade (le combat suivant, le classement ou la fin viennent au tour d'après).
        if self.free_battle.is_some() {
            if !self.fight_tour(keys, frames) {
                return;
            }
            self.map.field.pad.read(keys, frames);
            self.take_fight_game();
            let Some(fight) = self.free_battle.take() else {
                return;
            };
            // Le générateur commun, tel que le combat l'a laissé (resemé à son retour).
            self.map.field.rand = fight.rand.clone();
            self.battle_exit = [fight.exit_images(true), fight.exit_images(false)];
            self.battle_shown = [fight.images(true), fight.images(false)];
            self.battle_shown_hd = [fight.hd_images(true), fight.hd_images(false)];
            let won = fight.won == Some(true) && !fight.quit;
            if let (Some(session), Some(names)) = (self.arcade.as_mut(), fight.loadout_names()) {
                session.fight_done(won, fight.arcade_score(), &names);
                // La saleté de l'arcade, tenue à part de la partie, passe au combat suivant, comme
                // la jauge de la série.
                if fight.arcade_dirt.is_some() {
                    session.dirt.clone_from(&fight.arcade_dirt);
                }
                session.gauge = fight.series_gauge();
            }
            return;
        }
        let (hud, pick) = (self.garage_hud_wanted(), self.garage_pick.take());
        let (Some(session), Some(assets)) = (self.arcade.as_mut(), self.arcade_assets.as_ref())
        else {
            self.step = Step::MapReturn;
            return;
        };
        session.follow_hud(hud, pick);
        let field = &mut self.map.field;
        let tour = session.tour(assets, &mut field.pad, i32::from(frames));
        // La série finie à ce tour (`UpperLoopB` rend la main) : sa musique dépilée, avant les
        // sons du classement `[CRA][code lu ; CONFIRMÉ EXP-073 : relevé du son]`.
        let series_left = session.take_series_left();
        let result = match tour {
            ArcadeTour::Running(sounds) => {
                field.pad.read(keys, frames);
                if series_left {
                    self.say(SoundRequest::Music(Music::Resume));
                }
                self.say_common(&sounds);
                return;
            }
            // `UpperLoopB`, demande 4 : le combat contre l'adversaire suivant de la fiche du
            // parcours, sous les règles `sys_arcade`, et son premier tour.
            ArcadeTour::Fight(commander) => {
                let set = assets.set.clone();
                // Le son : `UpperLoopB` empile la musique à l'ouverture de la série, sans
                // l'arrêter (demande 4) ; la première page *Enemy* demande la musique
                // d'avant-combat (`UpperLoopPrebattleMusicSet`, une fois pour la série : en
                // arcade ce nom rend la musique n° 42 déjà en cours) `[CRA][CONFIRMÉ EXP-073 :
                // relevé du son d'arcade_win]`.
                let first = self
                    .arcade
                    .as_ref()
                    .and_then(|a| a.series())
                    .is_some_and(|(s, _)| s.fought == 0);
                if first {
                    self.say(SoundRequest::BgmPush);
                    self.say(SoundRequest::Named(hadron_sim::sound::SeqName::new(
                        "SEQ_PREBATTLE",
                    )));
                }
                let rules = self.free_battle_assets.as_ref().and_then(|a| {
                    hadron_assets::load_battle_rules(&a.rom, "sys_arcade")
                        .inspect_err(|e| eprintln!("règles de l'arcade : {e:#}"))
                        .ok()
                });
                // La table de saleté de l'arcade : celle des combats d'avant, sinon un jeu de
                // pièces propres (`GameModeSetupStartState`, mode 2 : `PartRecordsResetDirt(0)`
                // à l'ouverture de la série) `[CRA][code lu]`.
                let dirt = self
                    .arcade
                    .as_ref()
                    .and_then(|a| a.dirt.clone())
                    .or_else(|| {
                        let rom = &self.free_battle_assets.as_ref()?.rom;
                        let mut table = self.game.as_ref()?.0.clone();
                        hadron_assets::reset_dirt(rom, &mut table).ok()?;
                        Some(table)
                    });
                self.free_battle =
                    rules.and_then(|rules| self.new_fight(&commander, rules, dirt.as_deref()));
                if let (Some(fight), Some((series, flags))) = (
                    self.free_battle.as_mut(),
                    self.arcade.as_ref().and_then(|a| a.series()),
                ) {
                    let gauge = self.arcade.as_ref().map_or(0x100, |a| a.gauge);
                    fight.set_arcade(set, series, flags, gauge);
                }
                if let (Some(fight), Some(setup)) =
                    (self.free_battle.as_mut(), self.free_battle_setup.as_mut())
                {
                    setup(fight);
                }
                if self.free_battle.is_none() {
                    // Sans combat possible (aucune sauvegarde branchée) : la série est perdue.
                    eprintln!("arcade : le combat contre {commander} ne se monte pas");
                    let names = Default::default();
                    if let Some(session) = self.arcade.as_mut() {
                        session.fight_done(false, None, &names);
                    }
                    return;
                }
                self.fight_tour(keys, frames);
                return;
            }
            ArcadeTour::Done(result) => result,
        };
        // Cinq victoires : le record, les trophées et leur argent dans la partie.
        if result > 0
            && let Some((block, _)) = self.game.as_mut()
        {
            session.store(assets, block);
            let money = u32::from_le_bytes(block[0x18..0x1C].try_into().expect("4 octets"));
            self.map.field.scene.money = money as i32;
            // La fiche du bas de la carte montre le nouvel argent.
            self.map.set_money(money);
        }
        self.arcade = None;
        // La sortie : la musique dépilée par `UpperLoopB` (une série perdue ou quittée finit
        // ici), puis par `ArcadeModeRun`.
        if series_left {
            self.say(SoundRequest::Music(Music::Resume));
        }
        self.say(SoundRequest::Music(Music::Resume));
        if let Some(var) = self
            .map
            .field
            .scene
            .arcade
            .and_then(|v| usize::try_from(v).ok())
        {
            if let Some((block, _)) = self.game.as_mut() {
                let at = hadron_assets::game_var_at(var);
                block[at..at + 4].copy_from_slice(&result.to_le_bytes());
            }
            if let Some(v) = self.map.field.scene.vars.get_mut(var) {
                *v = result;
            }
        }
        // `AdvDirectorStateStore` puis `AdvDirectorInit` : la carte rangée puis reprise au tour
        // suivant (`MapReturn`), son générateur gardé (comme le concours de nettoyage).
        let field = &mut self.map.field;
        let mut block = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut block, field, 0xC);
        let rand = field.rand.clone();
        hadron_assets::restore_map_state(&block, field);
        field.rand = rand;
        field.saved_white = false;
        self.step = Step::MapReturn;
    }

    /// Un tour du concours de nettoyage, avec la manette de la carte et le stylet ; la manette
    /// est lue à sa fin. À la fin : le rang et le gain dans les deux variables de la demande, les
    /// chiffons dans la partie, la carte rangée, puis reprise au tour suivant (comme le juge de
    /// B3 : `come_back_writing_all`).
    fn brush_tour(&mut self, keys: u16, frames: u16) {
        let (Some(session), Some(assets)) = (self.brush.as_mut(), self.brush_assets.as_ref())
        else {
            self.step = Step::MapReturn;
            return;
        };
        let touch = hadron_sim::garage::Touch {
            was_down: self.touch_was_down,
            down: self.touching,
            x: self.touch_at.0,
            y: self.touch_at.1,
        };
        self.touch_was_down = self.touching;
        session.wide = self.enhancements.wide_in(WidePart::Contest);
        let field = &mut self.map.field;
        let tour = session.tour(
            assets,
            &field.pad,
            touch,
            self.touch_delta,
            i32::from(frames),
            &mut field.rand,
        );
        // `BrushScreenOpen` : les touches de la main du joueur, rendues à sa fermeture.
        let left = session.scene.polish.left_hand && !matches!(tour, Ok((_, Some(_))));
        let keys = if left {
            assets.left_keys.game_keys(keys)
        } else {
            keys
        };
        field.pad.read(keys, frames);
        let (sounds, outcome) = tour.unwrap_or_else(|e| {
            eprintln!("concours de nettoyage : {e:#}");
            self.brush = None;
            (Vec::new(), None)
        });
        self.say_common(&sounds);
        let Some(outcome) = outcome else {
            if self.brush.is_none() {
                self.step = Step::MapReturn;
            }
            return;
        };
        self.brush = None;
        let request = self.map.field.scene.brush.clone();
        if let (Some((block, _)), Some(assets)) = (self.game.as_mut(), self.brush_assets.as_ref()) {
            let lines = hadron_assets::cloth_lines(&assets.rom);
            hadron_assets::store_cloths(block, outcome.cloths, outcome.wear, lines);
        }
        // `GameFlowLoop` : `GameVarSet(rang)`, `GameVarSet(gain)` (0 et 0 si pas fini).
        if let Some(req) = request {
            for (var, value) in [(req.rank_var, outcome.rank), (req.gain_var, outcome.gain)] {
                let Ok(var) = usize::try_from(var) else {
                    continue;
                };
                if let Some((block, _)) = self.game.as_mut() {
                    let at = hadron_assets::game_var_at(var);
                    block[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
                if let Some(v) = self.map.field.scene.vars.get_mut(var) {
                    *v = value;
                }
            }
        }
        // `AdvDirectorStateStore` puis `AdvDirectorInit` : la carte rangée puis reprise au tour
        // suivant (`MapReturn`), le générateur du concours gardé.
        let field = &mut self.map.field;
        let mut block = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut block, field, 0xC);
        let rand = field.rand.clone();
        hadron_assets::restore_map_state(&block, field);
        field.rand = rand;
        field.saved_white = false;
        self.step = Step::MapReturn;
    }

    /// Un tour d'Items, avec la manette de la carte et le stylet ; la manette est lue à sa fin.
    fn items_tour(&mut self, keys: u16, frames: u16) {
        let hud = self.garage_hud_wanted();
        let pick = self.garage_pick.take().filter(|_| hud);
        let (Some(session), Some(assets)) = (self.items.as_mut(), self.items_assets.as_ref())
        else {
            self.step = Step::MapReturn;
            return;
        };
        let screen = &mut session.scene.screen;
        screen.grid = hud.then_some(crate::garage_hud::ITEM_COLUMNS as i32);
        screen.picked = pick;
        let pad = &mut self.map.field.pad;
        let tour = session.tour(
            pad.held,
            pad.pressed,
            self.touching,
            i32::from(frames),
            &assets.looks,
        );
        pad.read(keys, frames);
        self.say_common(&tour.sounds);
        if tour.done {
            self.step = Step::MapReturn;
        }
    }

    /// Un tour du Garage, avec la manette de la carte et le stylet ; la manette est lue à sa fin.
    fn garage_tour(&mut self, keys: u16, frames: u16) {
        let hud = self.garage_hud_on();
        let (Some(session), Some(assets)) = (self.garage.as_mut(), self.garage_assets.as_mut())
        else {
            self.step = Step::MapReturn;
            return;
        };
        let pad = &mut self.map.field.pad;
        let touch = hadron_sim::garage::Touch {
            was_down: self.touch_was_down,
            down: self.touching,
            x: self.touch_at.0,
            y: self.touch_at.1,
        };
        self.touch_was_down = self.touching;
        session.follow_hud(hud);
        session.garage.picked = self.garage_pick.take().filter(|_| hud);
        let tour = session.tour(assets, pad, touch, self.touch_delta, i32::from(frames));
        let config = &self.assets.texts.key_configs[session.garage.key_config()];
        pad.read(config.game_keys(keys), frames);
        let done = match tour {
            Ok(tour) => {
                self.say_common(&tour.sounds);
                self.say_garage_steps(&tour.music);
                tour.done
            }
            Err(e) => {
                eprintln!("Garage : {e:#}");
                true
            }
        };
        if done {
            // `GameFlowLoop` : la musique d'avant le Garage dépilée.
            self.say(SoundRequest::Music(Music::Resume));
            let Some(session) = self.garage.as_mut() else {
                return;
            };
            let Some(assets) = self.garage_assets.as_mut() else {
                return;
            };
            // Les tiroirs, leurs noms et le Robo porté rangés dans la partie en mémoire
            // (`GarageSaveSlotWrite`, `LoadoutRecordStoreFromGarage`, la fiche 0 à la sortie) ;
            // la carte les écrit avec *Save*.
            if let Some((block, _)) = self.game.as_mut() {
                crate::garage_scene::store_session(block, &assets.rom, &session.garage);
                self.garage_stale = true;
            }
            // Le générateur revient à la carte avec ce que le Garage a tiré.
            self.map.field.rand = session.garage.rand.clone();
            // *Test Fire* : l'entraînement, puis le Garage rouvert avec cette fiche.
            self.garage_resume = session.garage.test_fire_exit();
            self.step = if self.garage_resume.is_some() {
                Step::TrialStart
            } else {
                Step::MapReturn
            };
            self.garage = None;
            self.show_worn_robo();
        }
    }

    /// Un tour de l'entraînement, avec les touches tenues ; la manette de la carte suit. Quitté,
    /// le générateur que le combat laisse passe au Garage, qui se rouvre.
    fn trial_tour(&mut self, keys: u16, frames: u16) {
        let Some(session) = self.trial.as_mut() else {
            self.step = Step::MapReturn;
            return;
        };
        let left = session.tour(hadron_sim::Buttons::from_bits(keys));
        self.map.field.pad.read(keys, frames);
        self.sounds.extend(session.training.sounds.iter().copied());
        if left {
            self.say_combat_end(3);
            let Some(session) = self.trial.as_mut() else {
                return;
            };
            self.map.field.rand = session.training.rand.clone();
            // `GameFlowLoop` : le Garage (état 4) ou la boutique (état 6) rouvert.
            self.step = match session.exit {
                Some(exit) => {
                    self.garage_resume = Some(exit);
                    Step::GarageStart
                }
                None => Step::ShopStart,
            };
            self.trial = None;
        }
    }

    /// Les gains d'une victoire : dans la partie (bloc `+0x18` l'argent, `+0x1C` l'expérience,
    /// aux plafonds du jeu) et sur la fiche du bas.
    fn add_fight_gains(&mut self, cents: u32, exp: u32) {
        if let Some((block, _)) = self.game.as_mut() {
            let word = |b: &[u8], at: usize| {
                u32::from_le_bytes(b[at..at + 4].try_into().expect("4 octets"))
            };
            let money = word(block, 0x18).saturating_add(cents).min(9_999_999);
            let total = word(block, 0x1C).saturating_add(exp).min(9_999);
            block[0x18..0x1C].copy_from_slice(&money.to_le_bytes());
            block[0x1C..0x20].copy_from_slice(&total.to_le_bytes());
            self.map.field.scene.money = money as i32;
        }
        self.map.add_gains(cents, exp);
    }

    /// Un tour de la survie, avec la manette de la carte, lue à sa fin. À la fin : la récompense,
    /// le record et les trois variables de la demande dans la partie, la carte rangée, puis
    /// reprise au tour suivant.
    fn survive_tour(&mut self, keys: u16, frames: u16) {
        use crate::survive_session::SurviveTour;
        // Un combat de la série en cours : son tour ; à sa sortie, ses gains (une victoire paie
        // comme un combat libre) et son issue rendue à la série (le palier ou la fin viennent
        // au tour d'après).
        if self.free_battle.is_some() {
            if !self.fight_tour(keys, frames) {
                return;
            }
            self.map.field.pad.read(keys, frames);
            self.take_fight_game();
            let Some(fight) = self.free_battle.take() else {
                return;
            };
            // Le générateur commun, tel que le combat l'a laissé (resemé à son retour).
            self.map.field.rand = fight.rand.clone();
            self.battle_exit = [fight.exit_images(true), fight.exit_images(false)];
            self.battle_shown = [fight.images(true), fight.images(false)];
            self.battle_shown_hd = [fight.hd_images(true), fight.hd_images(false)];
            let won = fight.won == Some(true) && !fight.quit;
            if let Some((cents, exp)) = fight.gains.filter(|_| won) {
                self.add_fight_gains(cents, exp);
            }
            if let Some(session) = self.survive.as_mut() {
                session.fight_done(won, fight.quit);
                // La saleté et la jauge de Fusion pure de la série, tenues à part de la partie,
                // passent au combat suivant.
                if fight.arcade_dirt.is_some() {
                    session.dirt.clone_from(&fight.arcade_dirt);
                }
                session.gauge = fight.series_gauge();
            }
            return;
        }
        let (Some(session), Some(assets)) = (self.survive.as_mut(), self.survive_assets.as_ref())
        else {
            self.step = Step::MapReturn;
            return;
        };
        let landed = (self.touching && !self.touch_was_down).then_some(self.touch_at);
        self.touch_was_down = self.touching;
        session.touch(landed, self.touching);
        let field = &mut self.map.field;
        let tour = session.tour(assets, &mut field.pad, i32::from(frames), &mut field.rand);
        let outcome = match tour {
            SurviveTour::Running(sounds) => {
                field.pad.read(keys, frames);
                self.say_common(&sounds);
                return;
            }
            // `UpperLoopB`, demande 6 : le combat contre l'adversaire choisi, sous les règles
            // `sys_survive`, et son premier tour.
            SurviveTour::Fight(commander) => {
                let gauge = session.gauge;
                // Le panneau du bas du combat : le compteur et le lot aux victoires de la série.
                let panel = crate::survive_panel::SurvivePanelScreen::new(
                    assets.hud.clone(),
                    session.series.wins,
                    &assets.tables.rewards,
                    gauge,
                );
                let rules = self.free_battle_assets.as_ref().and_then(|a| {
                    hadron_assets::load_battle_rules(&a.rom, hadron_assets::SURVIVE_RULES)
                        .inspect_err(|e| eprintln!("règles de la survie : {e:#}"))
                        .ok()
                        // La durée du combat : celle de la fiche du scénario de la série.
                        .map(|mut rules| {
                            rules.time_limit = assets.tables.time_limit;
                            rules
                        })
                });
                // La table de saleté de la série : celle des combats d'avant, sinon un jeu de
                // pièces propres (`GameModeSetupStartState`, mode 2 : `PartRecordsResetDirt(0)`
                // à l'entrée) `[CRA][code lu]`.
                let dirt = self
                    .survive
                    .as_ref()
                    .and_then(|s| s.dirt.clone())
                    .or_else(|| {
                        let rom = &self.free_battle_assets.as_ref()?.rom;
                        let mut table = self.game.as_ref()?.0.clone();
                        hadron_assets::reset_dirt(rom, &mut table).ok()?;
                        Some(table)
                    });
                self.free_battle =
                    rules.and_then(|rules| self.new_fight(&commander, rules, dirt.as_deref()));
                if let Some(fight) = self.free_battle.as_mut() {
                    fight.set_survive(gauge, Some(panel));
                }
                if let (Some(fight), Some(setup)) =
                    (self.free_battle.as_mut(), self.free_battle_setup.as_mut())
                {
                    setup(fight);
                }
                if self.free_battle.is_none() {
                    // Sans combat possible (aucune sauvegarde branchée) : la série est quittée.
                    eprintln!("survie : le combat contre {commander} ne se monte pas");
                    if let Some(session) = self.survive.as_mut() {
                        session.fight_done(false, true);
                    }
                    return;
                }
                self.fight_tour(keys, frames);
                return;
            }
            SurviveTour::Done(outcome) => outcome,
        };
        // `UpperLoopShutdownWriteResult`, puis `GameFlowLoop` : la récompense, le record, les
        // trois variables de la demande, dans la partie et sur la carte.
        let request = self.map.field.scene.survive;
        let vars = request.map(|r| [r.result_var, r.money_var, r.wins_var]);
        if let (Some(vars), Some((block, _))) = (vars, self.game.as_mut()) {
            hadron_assets::store_survive_result(block, &outcome, vars.map(|v| v.max(0) as usize));
            let money = u32::from_le_bytes(block[0x18..0x1C].try_into().expect("4 octets"));
            self.map.field.scene.money = money as i32;
            // La fiche du bas de la carte montre le nouvel argent.
            self.map.set_money(money);
        }
        if let Some(vars) = vars {
            for (var, value) in vars
                .into_iter()
                .zip([outcome.result, outcome.money, outcome.wins])
            {
                if let Some(v) = usize::try_from(var)
                    .ok()
                    .and_then(|var| self.map.field.scene.vars.get_mut(var))
                {
                    *v = value;
                }
            }
        }
        self.survive = None;
        // La sortie : la musique dépilée par `UpperLoopB` `[CRA][CONFIRMÉ EXP-073 : le son de
        // surv_win]`.
        self.say(SoundRequest::Music(Music::Resume));
        // `AdvDirectorStateStore` puis `AdvDirectorInit` : la carte rangée puis reprise au tour
        // suivant (`MapReturn`), son générateur gardé (comme l'arcade).
        let field = &mut self.map.field;
        let mut block = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut block, field, 0xC);
        let rand = field.rand.clone();
        hadron_assets::restore_map_state(&block, field);
        field.rand = rand;
        field.saved_white = false;
        self.step = Step::MapReturn;
    }

    /// La borne ouverte pour la partie en mémoire (celle du lancement sinon) ; `None`, et la
    /// raison dite, si rien n'est branché ou si un de ses écrans ne se lit pas.
    fn open_kiosk(&self) -> Option<Box<crate::kiosk_session::KioskSession>> {
        let a = self.free_battle_assets.as_ref()?;
        let mut save = (**a.save.as_ref()?).clone();
        if let Some(game) = self
            .game
            .as_ref()
            .and_then(|(b, _)| hadron_formats::GameBlock::from_bytes(b).ok())
        {
            save.game = Some(game);
        }
        save.system = Some(self.block.clone());
        crate::kiosk_session::KioskSession::open(a.rom.clone(), &save)
            .inspect_err(|e| eprintln!("combat libre de la borne : {e:#}"))
            .ok()
            .map(Box::new)
    }

    /// Un tour de la borne, avec la manette de la carte (lue à sa fin) et le stylet du client.
    /// Ni gain ni résultat (`StartRequest11` n'en demande pas) ; à la sortie, les pièces de MY
    /// ROBO rangées dans la partie, la carte rangée, puis reprise au tour suivant.
    fn kiosk_tour(&mut self, keys: u16, frames: u16) {
        let touch = hadron_sim::garage::Touch {
            was_down: self.touch_was_down,
            down: self.touching,
            x: self.touch_at.0,
            y: self.touch_at.1,
        };
        self.touch_was_down = self.touching;
        let tick = (self.cycles / 64) as u32;
        let (hud, pick) = (self.garage_hud_wanted(), self.garage_pick.take());
        if let Some(session) = self.kiosk.as_mut() {
            (session.garage_hud, session.garage_pick) = (hud, pick);
        }
        let field = &mut self.map.field;
        let left = match self.kiosk.as_mut() {
            Some(session) => session
                .at_tick(tick)
                .tour(
                    &mut field.pad,
                    touch,
                    hadron_sim::Buttons::from_bits(keys),
                    i32::from(frames),
                    &mut field.rand,
                )
                .inspect_err(|e| eprintln!("combat libre de la borne : {e:#}"))
                .unwrap_or(true),
            None => true,
        };
        field.pad.read(keys, frames);
        if let Some(session) = self.kiosk.as_ref() {
            self.sounds.extend(session.sounds.iter().copied());
            // Un combat qui part (le jeu de sons 3) : les pupitres des deux Robos et de l'arène.
            if let (Some(([ours, cpu], arena)), Some(engine), Some(rom)) = (
                session
                    .fighting
                    .as_ref()
                    .filter(|_| session.sounds.contains(&SoundRequest::SetLoad(3))),
                self.engine.as_mut(),
                self.sound_rom.as_ref(),
            ) && let Err(e) = engine.bind_battle(rom, [ours, cpu], arena)
            {
                eprintln!("son du combat libre de la borne : {e:#}");
            }
        }
        if !left {
            return;
        }
        // Les pièces de MY ROBO, rangées dans l'équipement porté ; la fiche du bas de la carte
        // et le Garage suivent.
        if let (Some(session), Some((block, _))) = (self.kiosk.as_ref(), self.game.as_mut())
            && session.store(block)
        {
            self.garage_stale = true;
            self.show_worn_robo();
        }
        self.kiosk = None;
        // La sortie : la musique dépilée par `UpperLoopB` `[CRA][CONFIRMÉ EXP-073 : le son de
        // free_custom]`.
        self.say(SoundRequest::Music(Music::Resume));
        // `AdvDirectorStateStore` puis `AdvDirectorInit` : la carte rangée puis reprise au tour
        // suivant (`MapReturn`), son générateur gardé (comme la survie).
        let field = &mut self.map.field;
        let mut block = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut block, field, 0xC);
        let rand = field.rand.clone();
        hadron_assets::restore_map_state(&block, field);
        field.rand = rand;
        field.saved_white = false;
        self.step = Step::MapReturn;
    }

    /// Une séance de combat contre `commander` selon `rules` (combat libre, mission, combat
    /// d'arcade). Notre Robo et sa saleté : ceux de la partie en mémoire (le Garage de la carte
    /// a pu les changer depuis le lancement), sinon ceux du lancement. Le combat part du
    /// générateur commun, celui de la carte (`UpperLoopSeed` : `RandState`).
    ///
    /// `dirt_table` : la saleté de départ lue ailleurs que dans la partie (l'arcade, qui tient
    /// la sienne à part d'un combat au suivant).
    fn new_fight(
        &self,
        commander: &str,
        rules: hadron_assets::BattleRules,
        dirt_table: Option<&[u8]>,
    ) -> Option<Box<crate::free_battle_scene::FreeBattleSession>> {
        let a = self.free_battle_assets.as_ref()?;
        let block = self.game.as_ref().map(|(b, _)| b.as_slice());
        let save = a.save.as_ref().map(|s| {
            let mut s = (**s).clone();
            if let Some(game) = block.and_then(|b| hadron_formats::GameBlock::from_bytes(b).ok()) {
                s.game = Some(game);
            }
            s.system = Some(self.block.clone());
            std::sync::Arc::new(s)
        });
        let loadout = save
            .as_ref()
            .and_then(|s| hadron_assets::read_saved_game(&a.rom, s).ok())
            .map_or_else(|| a.loadout.clone(), |g| g.loadout);
        let rand = self.map.field.rand.clone();
        let dirt_table = dirt_table.and_then(|table| {
            let mut s = (**save.as_ref()?).clone();
            s.game = Some(hadron_formats::GameBlock::from_bytes(table).ok()?);
            Some(std::sync::Arc::new(s))
        });
        crate::free_battle_scene::FreeBattleSession::with_dirt_table(
            a.rom.clone(),
            commander,
            rules,
            loadout,
            save,
            rand,
            dirt_table,
        )
        .inspect_err(|e| eprintln!("combat libre : {e:#}"))
        .ok()
        .map(Box::new)
    }

    /// Un tour de la séance de combat en cours, avec le stylet du client ; vrai quand elle rend
    /// la main (ou s'il n'y en a pas).
    fn fight_tour(&mut self, keys: u16, frames: u16) -> bool {
        let (hud, pick) = (self.garage_hud_wanted(), self.garage_pick.take());
        let Some(session) = self.free_battle.as_mut() else {
            return true;
        };
        // Le stylet du client, comme au Garage de la carte (un seul point, `touch_at`).
        let touch = hadron_sim::garage::Touch {
            was_down: self.touch_was_down,
            down: self.touching,
            x: self.touch_at.0,
            y: self.touch_at.1,
        };
        self.touch_was_down = self.touching;
        session.tick = (self.cycles / 64) as u32;
        (session.garage_hud, session.garage_pick) = (hud, pick);
        let left = session.tour(hadron_sim::Buttons::from_bits(keys), touch, frames);
        self.sounds.extend(session.sounds.iter().copied());
        // Un combat qui part (le jeu de sons 3) : les pupitres des deux Robos et de l'arène.
        if session.sounds.contains(&SoundRequest::SetLoad(3))
            && let (Some(engine), Some(rom)) = (self.engine.as_mut(), self.sound_rom.as_ref())
            && let Err(e) = engine.bind_battle(rom, session.robos(), session.arena())
        {
            eprintln!("son du combat libre : {e:#}");
        }
        if !left {
            self.map.field.pad.read(keys, frames);
        }
        left
    }

    /// Ce que la séance de combat a rangé dans sa copie de la partie (le Garage d'avant-combat,
    /// la fiche *Story*, la saleté : EXP-070), repris dans la nôtre ; la fiche du bas suit.
    fn take_fight_game(&mut self) {
        let changed = self.free_battle.as_ref().and_then(|s| s.game_block());
        if let (Some(changed), Some((block, _))) = (changed, self.game.as_mut()) {
            *block = changed;
            self.garage_stale = true;
            self.show_worn_robo();
        }
    }

    /// Le combat libre (EXP-070) : à sa sortie, la carte reprend depuis son état rangé, avec la
    /// partition d'après le combat (victoire ou défaite).
    fn free_battle_tour(&mut self, keys: u16, frames: u16) {
        if self.free_battle.is_none() {
            self.step = Step::MapReturn;
            return;
        }
        if !self.fight_tour(keys, frames) {
            return;
        }
        self.take_fight_game();
        let Some(session) = self.free_battle.as_ref() else {
            return;
        };
        // Une mission rejouée depuis Notes (`MissionCheckRun`) : ses gains, mais ni variable ni
        // octet d'état ; l'écran des missions se rouvre sur elle `[CRA][code lu]`.
        if self.notes_mission.is_some() {
            let (gains, rand) = (session.gains, session.rand.clone());
            self.battle_exit = [session.exit_images(true), session.exit_images(false)];
            if let Some((cents, exp)) = gains {
                self.add_fight_gains(cents, exp);
            }
            self.map.field.rand = rand;
            self.step = Step::MissionCheckStart;
            return;
        }
        let won = session.won.unwrap_or(false);
        // `GameFlowLoop` : le résultat du combat dans la variable de `BattleStart` (1 victoire,
        // 2 défaite ; après *Quit*, *Yes* : 0 `[CRA][CONFIRMÉ EXP-070 : relevé npc_quit]`), que
        // la partition du retour lit.
        // Le rêve (`UpperLoopB`, demande 2) ne rend pas de résultat : 0 `[CRA][CONFIRMÉ EXP-073 :
        // la variable 0x72 des photos]`.
        let result: i32 = match (session.quit || session.rules.dream, won) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        // La variable du résultat : celle du `BattleStart` du script, dans la partie et sur la
        // carte, toujours écrite, 0 compris (`GameFlowLoop`, cas 1 : `GameVarSet(variable,
        // résultat 0 à 3)` `[CRA][code lu]`) : après *Quit*, la partition prend sa branche du
        // 0 au lieu de lire le résultat du combat d'avant (défaut de l'essai du jour 1).
        let battle = self
            .map
            .field
            .scene
            .script
            .as_ref()
            .and_then(|s| s.battle.clone());
        let result_var = battle.as_ref().map(|b| b.result_var);
        // Une mission (`GameFlowLoop`, code 0x15) : en plus, l'octet d'état de son sujet dans la
        // partie (3 gagnée, sinon 1), que les `SubjectBattle` mode 1 suivants de la carte lisent
        // `[CRA][code lu ; CONFIRMÉ EXP-073 : photos de la partie des relevés mis_*]`.
        if let Some((g, r)) = battle.as_ref().and_then(|b| b.mission)
            && let Some(rom) = self.free_battle_assets.as_ref().map(|a| &a.rom)
            && let Some(m) = hadron_assets::mission(rom, g, r)
            && let Some(var) = result_var.and_then(|v| usize::try_from(v).ok())
            && let Some((block, _)) = self.game.as_mut()
        {
            hadron_assets::store_mission_result(block, &m, var, result);
        }
        if let Some(var) = result_var.and_then(|v| usize::try_from(v).ok()) {
            if let Some((block, _)) = self.game.as_mut() {
                let at = hadron_assets::game_var_at(var);
                block[at..at + 4].copy_from_slice(&result.to_le_bytes());
            }
            if let Some(v) = self.map.field.scene.vars.get_mut(var) {
                *v = result;
            }
        }
        // Les gains d'une victoire : dans la partie (bloc `+0x18` l'argent, `+0x1C`
        // l'expérience, aux plafonds du jeu) et sur la fiche du bas.
        let gains = session.gains;
        let rand = session.rand.clone();
        let dream = session.rules.dream;
        self.battle_exit = [session.exit_images(true), session.exit_images(false)];
        self.battle_shown = [session.images(true), session.images(false)];
        self.battle_shown_hd = [session.hd_images(true), session.hd_images(false)];
        self.free_battle = None;
        if let Some((cents, exp)) = gains {
            self.add_fight_gains(cents, exp);
        }
        // `AdvDirectorStateStore` puis `AdvDirectorInit` : la carte reprise depuis son état rangé.
        let field = &mut self.map.field;
        let mut block = vec![0u8; 0x56B8];
        hadron_assets::store_map_state(&mut block, field, 0xC);
        hadron_assets::restore_map_state(&block, field);
        // Le générateur commun, tel que le combat libre l'a laissé (resemé après chaque combat).
        field.rand = rand;
        // La luminosité gardée : le rêve finit au blanc (la fin de son fondu, sans scène de fin),
        // la carte entre alors depuis le blanc (`GetSavedBrightnessA` = +16) ; une scène de fin
        // finit au noir `[CRA][CONFIRMÉ EXP-073 : captures du retour du rêve]`.
        field.saved_white = dream;
        self.sync_game();
        // Le script reprend après `BattleStart`, là où il s'était arrêté ; le dessin de la
        // reprise aussi (la luminosité de départ des fondus d'entrée).
        self.map.come_back(keys, frames);
        self.say_map_entry(true);
        self.step = Step::Map;
    }

    /// Le combat libre de la ville du parc (EXP-070) : notre Robo et la sauvegarde.
    pub fn with_free_battle(
        mut self,
        rom: std::sync::Arc<Rom>,
        loadout: hadron_assets::Loadout,
        save: Option<std::sync::Arc<hadron_formats::Save>>,
    ) -> Self {
        self.free_battle_assets = Some(FreeBattleAssets { rom, loadout, save });
        self
    }

    /// Un tour de Battle Data, avec la manette de la carte ; la manette est lue à sa fin.
    fn battle_tour(&mut self, keys: u16, frames: u16) {
        let hud = self.garage_hud_wanted();
        let pick = self.garage_pick.take().filter(|_| hud);
        let (Some(session), Some(assets)) = (self.battle.as_mut(), self.battle_assets.as_mut())
        else {
            self.step = Step::MapReturn;
            return;
        };
        session.scene.screen.picked = pick;
        session.only_wide = hud;
        let pad = &mut self.map.field.pad;
        let tour = session.tour(
            pad.held,
            pad.pressed,
            i32::from(frames),
            &mut assets.painter,
        );
        pad.read(keys, frames);
        self.say_common(&tour.sounds);
        if tour.done {
            self.step = self.back_step();
        }
    }

    /// Les deux écrans du dernier tour (RGBA, 256 × 192) : le haut, puis le bas.
    pub fn screens(&self) -> (Vec<u8>, Vec<u8>) {
        self.screens_at(false)
    }

    /// Comme [`Adventure::screens`] ; `first` : la première image du tour (Items y montre la 2D
    /// du tour d'avant avec l'objet du nouveau).
    /// Le joueur se promène-t-il librement sur la carte (aucun écran ouvert, aucun script en
    /// cours, aucun fondu) ? Le jeu n'y regarde ni Start ni Select : le PC peut s'en servir
    /// (Start ouvre le menu des réglages, Phase 13).
    pub fn map_is_free(&self) -> bool {
        let field = &self.map.field;
        let player = &field.actors[field.player];
        self.step == Step::Map
            && field.state == 0
            && player.free != 0
            && !field.fades.iter().any(|f| f.active)
    }

    /// La carte est-elle l'écran du haut montré ([`Self::screens_hd`] la rend en dernier
    /// recours) ? Prudent : la moindre autre scène ouverte, et ce n'est plus elle.
    fn map_on_screen(&self) -> bool {
        self.step == Step::Map
            && self.error.is_none()
            && self.items.is_none()
            && self.shop.is_none()
            && self.brush.is_none()
            && self.free_battle.is_none()
            && self.survive.is_none()
            && self.kiosk.is_none()
            && self.arcade.is_none()
            && self.garage.is_none()
            && self.trial.is_none()
            && self.battle.is_none()
            && self.notes.is_none()
            && self.mission_check.is_none()
            && self.movie.is_none()
            && self.credits.is_none()
            && self.tobe.is_none()
            && self.name_entry.is_none()
            && self.data_clear.is_none()
            && self.logos.is_none()
            && self.demo.is_none()
            && self.title.is_none()
            && self.system.is_none()
            && !self.announcer.has_first_image()
            && !self.announcer.posed()
    }

    /// Ce que les images intermédiaires glissent sur la carte, si elle est montrée (13.5).
    pub fn map_pose(&self) -> Option<crate::map_scene::MapPose> {
        self.map_on_screen().then(|| self.map.pose())
    }

    /// L'écran du haut de la carte glissé depuis la pose `from`, au moment `t` (13.5) ; `None`
    /// si la carte n'est pas montrée ou a changé.
    pub fn map_top_between(&self, from: &crate::map_scene::MapPose, t: f32) -> Option<Vec<u8>> {
        self.map_on_screen()
            .then(|| self.map.top_between(from, t))
            .flatten()
    }

    pub fn screens_at(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.screens_hd(first).0
    }

    /// Comme [`Self::screens_at`], avec les recettes haute définition (haut, bas) des écrans
    /// (13.5) : une scène qui n'en fait pas n'en rend aucune.
    pub fn screens_hd(&self, first: bool) -> crate::garage_scene::Shots {
        // L'écran d'erreur passe devant celui qu'il interrompt.
        if let Some(scene) = &self.error {
            return (scene.images(), [None, None]);
        }
        if let Some(session) = &self.items {
            if self.garage_hud_wanted() {
                return session.wide_shots();
            }
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.shop {
            if self.garage_hud_wanted() {
                return session.wide_shots();
            }
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.brush {
            if self.garage_hud_wanted()
                && let Some(shots) = session.wide_shots(first)
            {
                return shots;
            }
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.free_battle {
            return (session.images(first), session.hd_images(first));
        }
        // La survie : son palier ; avant le premier, la dernière image de la carte.
        if self.garage_hud_wanted()
            && let Some(shots) = self.survive.as_ref().and_then(|s| s.wide_shots())
        {
            return shots;
        }
        if let Some(images) = self.survive.as_ref().and_then(|s| s.images()) {
            return (images, [None, None]);
        }
        // La borne : ses écrans et ses combats ; avant le premier tour, la carte.
        if let Some(session) = &self.kiosk {
            // L'écran FREE BATTLE et ses listes au large, sous le HUD du Garage (13.6).
            if self.garage_hud_wanted()
                && let Some(shots) = session.wide_shots(first)
            {
                return shots;
            }
            if let Some(shots) = session.images_hd(first) {
                return shots;
            }
        }
        // L'arcade : ses écrans ; entre deux combats, la dernière image du combat.
        if let Some(session) = &self.arcade {
            // Le choix du parcours et le classement au large, sous leur HUD (13.6).
            if self.garage_hud_wanted()
                && let Some(assets) = self.arcade_assets.as_deref()
                && let Some(shots) = session.wide_shots(assets)
            {
                return shots;
            }
            return session.images_hd().unwrap_or_else(|| {
                let k = usize::from(!first);
                (
                    self.battle_shown[k].clone(),
                    self.battle_shown_hd[k].clone(),
                )
            });
        }
        if let Some(session) = &self.garage {
            // Au large, le HUD du Garage (13.6) : l'écran de la 3D seul, élargi.
            if self.garage_hud_on()
                && let Some(shots) = session.wide_shots(first)
            {
                return shots;
            }
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.trial {
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.battle {
            if self.garage_hud_wanted() {
                return session.wide_shots();
            }
            return (session.images(first), session.hd_images(first));
        }
        if let Some(session) = &self.notes {
            if self.garage_hud_wanted() {
                return session.wide_shots();
            }
            return (session.images(), [None, None]);
        }
        if let Some(scene) = &self.mission_check {
            if self.garage_hud_wanted() {
                return scene.wide_shots();
            }
            return (scene.images(), [None, None]);
        }
        if let Some(movie) = &self.movie {
            if movie.opening() && self.garage_hud_wanted() {
                return movie.wide_shots();
            }
            if self.film_here() {
                return (movie.joined(), [None, None]);
            }
            return (movie.images(), [None, None]);
        }
        if let Some(scene) = &self.credits {
            if self.garage_hud_wanted()
                && let Some(set) = &self.credits_assets
            {
                return scene.wide_shots(set, self.hud_fine());
            }
            return (scene.images(), [None, None]);
        }
        if let Some(scene) = &self.tobe {
            if self.garage_hud_wanted() {
                return scene.wide_shots();
            }
            return (scene.images(), [None, None]);
        }
        if let Some(scene) = &self.name_entry {
            if self.garage_hud_wanted() {
                return scene.wide_shots();
            }
            return (scene.images(), [None, None]);
        }
        if let Some(scene) = &self.data_clear {
            if self.garage_hud_wanted() {
                return scene.wide_shots();
            }
            return (scene.images(), [None, None]);
        }
        if let Some(logos) = &self.logos {
            if self.garage_hud_wanted() {
                return logos.wide_shots();
            }
            return (logos.images(), [None, None]);
        }
        if let Some(session) = &self.demo {
            return (session.images(first), session.hd_images(first));
        }
        if let Some(scene) = &self.title {
            if self.garage_hud_wanted()
                && let Some(assets) = &self.title_assets
            {
                return scene.wide_shots(assets.wide());
            }
            let [top, bottom] = scene.screen.bright;
            return (
                (
                    scene.top.image(i32::from(top)),
                    scene.bottom.image(i32::from(bottom)),
                ),
                [None, None],
            );
        }
        if let Step::TitleStart(_) = self.step
            && self.system.is_none()
        {
            // Le titre pas encore installé (au lancement) : l'écran uni où il va apparaître,
            // blanc après le film d'ouverture, noir sinon ; jamais la carte qui attend derrière.
            let level = if self.title_white { 0xFF } else { 0 };
            let mut blank = vec![level; 256 * 192 * 4];
            blank.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0xFF);
            return ((blank.clone(), blank), [None, None]);
        }
        match &self.system {
            Some(scene) if self.garage_hud_wanted() => scene.wide_shots(),
            Some(scene) => ((scene.top_image(), scene.bottom_image()), [None, None]),
            None => (self.announcer.wide_shots(&self.map))
                .unwrap_or_else(|| self.announcer.screens_hd(&self.map, first)),
        }
    }

    /// Le dernier tour de la carte a-t-il une première image à part (l'annonce et son objet
    /// en 3D) ?
    pub fn has_first_image(&self) -> bool {
        self.announcer.has_first_image()
    }
}
