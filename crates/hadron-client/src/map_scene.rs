//! La carte de l'aventure dans le client (Phase 11, étape 11.1, EXP-065, parties c4c et d) : la
//! marche (`hadron_sim::adventure`), les chibis, le menu et l'écran du haut dessiné par le
//! moteur 2D (`hadron_raster::engine2d`), comme le jeu le compose.
//!
//! Image : à chaque tour, on fait marcher tout le monde, on colle les autocollants des
//! personnages (et la couronne du menu quand elle se montre) et on règle le défilement ; le
//! moteur 2D peint ensuite l'écran du haut à partir de la même mémoire que la console. L'écran
//! du bas (la fiche du joueur, moteur A) est posé une fois (partie e1), son Robo en 3D peint une
//! fois sur BG0 (partie e2 : `hadron_client::garage_robo`).
//!
//! L'étiquette du menu (« Garage »…) est écrite par le système de texte du jeu dans deux
//! sprites de 64 × 32 (partie d3).

use std::sync::Arc;

use hadron_assets::{
    CHIBI_MOSAIC, CHIBI_TILES_AT, ChibiFrame, ChibiSprites, CommanderPanelArt, MapCellArt,
    MapStart, MapTop, MessageWindowArt, SavedGame, SeaArt, map_sea, map_top, menu_top,
    panel_bottom, window_top,
};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_sim::Buttons;
use hadron_sim::adventure::{Chibi, Field};

use crate::cell_anim::CellAnimation;
use crate::garage_robo::ShownRobo;
use crate::hud2d::{Oam, affine_matrices};
use crate::map_menu::MenuDrawer;
use crate::text::{Align, Pitch};
use crate::text_layer::{TextBox, TextLayer};
use hadron_sim::adventure::Shown;

/// La boîte de la fenêtre du message (`TextSetBox(0xC, 0x8A, 0xD8, 0x30)` : le départ
/// d'`AdvDirectorRun`, puis les messages du menu) `[CRA][code lu ; CONFIRMÉ EXP-067]` ; celle
/// de la liste de choix vient de la simulation (`ChoiceList::area`).
const MESSAGE_BOX: TextBox = TextBox {
    x: 0xC,
    y: 0x8A,
    width: 0xD8,
    height: 0x30,
};
/// Le calque de texte du haut : ses cases d'OAM (depuis 97 ; la 127 est au curseur) et ses
/// tuiles (depuis `0x3C1`), palette 13.
const TEXT_OAM_COUNT: usize = 30;

/// Pendant l'annonce d'une pièce : les registres `r` sans la petite fenêtre (BG0 éteint, la fenêtre
/// 0 de la carte).
fn map_window(r: &mut Registers) {
    r.dispcnt &= !0x0100;
    (r.win_h[0], r.win_v[0]) = (map_top::WIN0H, map_top::WIN0V);
    (r.winin, r.winout) = (map_top::WININ, map_top::WINOUT);
}

/// La petite fenêtre de l'annonce d'une pièce obtenue (`AdvDirectorPartGetState`) `[CRA][code
/// lu ; CONFIRMÉ EXP-071 : mémoire et captures relevées]` : la boîte de son texte
/// (`TextSetBox(0x38, 0x50, 0x90, 0x20)`, écrit d'un coup dans la case 1, décalée de 2 vers le
/// bas et suivant le défilement) ; son cadre (`func_ov003_02136F4C(…, 0)` : les 24 premières
/// rangées de la carte de BG0 vidées, puis les cases de la table `0x02156CAC`), rangées 9 à 14,
/// colonnes 6 à 25 : (rangée, case de gauche, du milieu, de droite).
const PART_BOX: TextBox = TextBox {
    x: 0x38,
    y: 0x50,
    width: 0x90,
    height: 0x20,
};
const PART_FRAME: [(usize, [u16; 3]); 6] = [
    (9, [0x01, 0x02, 0x03]),
    (10, [0x0C, 0x06, 0x12]),
    (11, [0x07, 0x06, 0x09]),
    (12, [0x07, 0x06, 0x09]),
    (13, [0x07, 0x06, 0x09]),
    (14, [0x13, 0x14, 0x15]),
];

/// La mémoire du moteur A (l'écran du bas), comme la console la range : fonds (64 Kio, banque
/// E), palettes étendues des fonds (32 Kio), sprites (128 Kio), palette standard (1 Kio : fonds
/// puis sprites), OAM.
#[derive(Clone)]
pub struct LowerMemory {
    pub bg: Vec<u8>,
    pub bg_ext: Vec<u8>,
    pub obj: Vec<u8>,
    pub palette: Vec<u8>,
    pub oam: Oam,
}

/// Un saut de la carte (en pixels, par axe) qui ne glisse pas entre deux tours : bien plus que
/// le pas d'un personnage qui court.
const MAP_JUMP: i32 = 32;

/// Ce que les images intermédiaires glissent sur la carte ([`MapScene::pose`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapPose {
    map: usize,
    camera: (i32, i32),
    shown: Vec<hadron_sim::adventure::Shown>,
    wheel: Option<hadron_sim::adventure::WheelPose>,
    /// Les chibis au large de ce tour (vide hors du large).
    shown_wide: Vec<hadron_sim::adventure::Shown>,
}

/// La carte en jeu et ce qu'elle montre.
pub struct MapScene {
    pub field: Field,
    pub chibis: ChibiSprites,
    pub menu: MenuDrawer,
    /// La mémoire des fonds du haut (la carte posée une fois), les palettes étendues des fonds
    /// et des sprites.
    bg: Vec<u8>,
    bg_ext: Vec<u8>,
    obj_ext: Vec<u8>,
    /// La palette standard du haut (fonds puis sprites : les icônes du menu), et la mémoire des
    /// sprites sans les chibis (les tuiles du menu).
    palette: Vec<u8>,
    obj_base: Vec<u8>,
    /// L'OAM du haut, gardée d'un tour à l'autre (les cases inutilisées du menu gardent leurs
    /// anciens attributs 1 et 2, comme dans le jeu).
    oam: Oam,
    /// Ce que le dernier tour a préparé : les chibis et la caméra.
    shown: ChibiFrame,
    camera: (i32, i32),
    /// L'étiquette écrite dans la mémoire des sprites (le choix dont elle porte le nom).
    label: Option<i8>,
    /// Le nom de la plaque chargée (vide : celle du héros) ; la page de réplique écrite.
    plate_name: String,
    /// La fiche du bas : nom, argent (centièmes), expérience.
    player: (String, u32, i32),
    /// Un gain d'étoiles pas encore annoncé (avant, après), pour l'annonce de la carte au large
    /// ([`crate::rank_screen`]) : noté par [`Self::add_gains`], pris par l'aventure quand la
    /// carte redevient libre.
    pub gain_pending: Option<(i32, i32)>,
    /// Les images de l'écran des rangs, tirées de la fiche.
    rank_art: std::sync::Arc<crate::rank_screen::RankArt>,
    typed: Vec<char>,
    /// Le calque de texte du haut : l'étiquette, puis les textes de la fenêtre (Save).
    text: TextLayer,
    /// Le curseur du texte (`TextCurLoadCursorRes` : 0 `cursor6`, 1 `cursor4`), son animation
    /// (avancée de 2,0 par tour après l'envoi de l'OAM, `TextSysCursorAnimStep`) et sa place.
    cursor: (usize, CellAnimation, (i32, i32)),
    /// L'écran du bas : la fiche du joueur, ses images, et le lecteur du bouton « Open/Close
    /// Menu ».
    pub lower: LowerMemory,
    panel: CommanderPanelArt,
    button: CellAnimation,
    /// La variable de partie 0x1B lue au dernier chargement du panneau (`CommanderPanelLoad` ;
    /// au départ `SavedGame::panel_stage`) : nulle, le Robo en 3D n'est pas montré (les plans
    /// `0x1A`, sans BG0) ; le bouton la lit en direct dans les variables de la carte, celle-ci
    /// quand aucun script ne les a chargées.
    panel_stage: i32,
    /// `BG1HOFS` du bas : le dernier défilement du plateau d'une arène annoncée, que le retour à
    /// la vue du Robo ne remet pas à zéro (`AdvDirectorPartGetState` : l'emblème décalé,
    /// `[CRA][CONFIRMÉ : relevé rival_guide_yes, AJ6]`).
    pub panel_bg1_hofs: u16,
    /// La jauge gardée de la partie (`ModeRatingGet`, bloc + `0xB18`, 0 à 256), que la fiche du
    /// bas montre quand la variable `0x1B` dépasse 1 ; la boucle la pose à chaque tour.
    pub soul_gauge: i32,
    /// Le compteur du clignotement de la jauge pleine (`CommanderPanel + 0xBC`).
    soul_blink: i32,
    /// Les icônes permises dont les palettes sont en mémoire.
    icons_enabled: [bool; 7],
    /// Le Robo de la fiche en 3D (immobile : peint une fois), `None` tant qu'il n'est pas
    /// donné ([`MapScene::show_robo`]).
    robo: Option<crate::hd::Painted>,
    /// La luminosité que le dernier tour a écrite dans les registres : l'écran du bas
    /// (`fade_a`), puis du haut (`fade_b`).
    brightness: [i32; 2],
    /// La fenêtre du message (Save, EXP-067, partie d1) : ses images, la carte de travail du
    /// jeu (`+0x2C` de la fenêtre : `window8` au départ), et la transparence posée dès qu'elle
    /// a bougé.
    window: MessageWindowArt,
    window_map: Vec<u16>,
    blend: bool,
    /// La pièce dont l'annonce montre la fiche (son cadre est posé dans BG0).
    part_shown: Option<(u32, String)>,
    /// La carte posée par [`MapScene::set_map`] : ses cellules animées (leurs tuiles envoyées à
    /// chaque tour) et la mer (BG3, son écran envoyé à chaque tour) ; `None` : la ville du parc
    /// de [`MapScene::new`], sans cellules, BG3 éteint.
    cells: Option<MapCellArt>,
    sea: Option<SeaArt>,
    /// Les bandes de cinémascope (EXP-073, d3).
    cinesco: crate::map_cinesco::CinescoBars,
    /// L'annonce du combat (état 0x23).
    dive: crate::map_dive::Dive,
    /// Les portraits du script de la carte (lus à la pose de la carte), et celui dont les
    /// tuiles et la palette sont en mémoire (EXP-073, d3).
    portraits: std::collections::HashMap<String, hadron_assets::PortraitArt>,
    portrait_placed: String,
    /// Les palettes étendues claires (fonds, sprites), d'où l'assombrissement recalcule, et le
    /// niveau appliqué (0x1F : claires, rien d'appliqué).
    bright: (Vec<u8>, Vec<u8>),
    darken_applied: u8,
    /// L'argent que le script vient de poser, à écrire sur la fiche du bas au tour suivant.
    money_due: Option<u32>,
    /// Le tour qui finit le chargement de la carte reste à jouer : son envoi de l'écran de mer
    /// n'atteint pas la mémoire, qui garde `sea7` (mesuré sur la visite 71, EXP-072 d3 ; ses
    /// cellules, elles, sont envoyées).
    loading_tour: bool,
    /// La carte au large (13.5, amélioration PC) : l'écran du haut montre [`WIDE_MARGIN`]
    /// pixels de plus de chaque côté ([`MapScene::top_shown`]). Posé par le jeu avant chaque
    /// tour (réglage `widescreen`, avec la haute définition).
    pub wide: bool,
    /// Au large (amélioration PC, réglage `map_edges`) : les côtés que la DS ne montre jamais,
    /// prolongés par le plan de la carte ([`MapScene::edges`]). Posé par le jeu avant chaque tour.
    pub extend_edges: bool,
    /// Le plan des côtés de la carte posée (`hadron_assets::EdgePlan`), s'il y en a un.
    edges: Option<hadron_assets::EdgePlan>,
    /// Au large, les chibis gardés jusqu'à [`WIDE_MARGIN`] pixels hors de l'écran (places
    /// comptées depuis l'écran du jeu) et leur dessin, dans une mémoire des sprites à part : le
    /// dessin fidèle du centre n'en est pas touché.
    wide_chibis: Option<(Vec<hadron_sim::adventure::Shown>, ChibiFrame)>,
}

/// Ce que la carte au large montre de plus de chaque côté de l'écran du jeu, en pixels DS :
/// (342 − 256) / 2.
pub const WIDE_MARGIN: i32 = 43;
/// La largeur de l'écran du haut de la carte au large ([`crate::screen::WIDE_WIDTH`]).
const WIDE: usize = 256 + 2 * WIDE_MARGIN as usize;

impl MapScene {
    /// La ville du parc, prête : la carte, le menu et les palettes posés en mémoire ; la fiche
    /// du bas et les icônes permises d'après la sauvegarde `saved`.
    /// Les gains d'un combat ajoutés à la fiche du bas (`CommanderPanelDrawStats` les réécrit
    /// au retour sur la carte) : argent au plus 9 999 999, expérience au plus 9 999.
    pub fn add_gains(&mut self, cents: u32, exp: u32) {
        let (name, money, total) = &mut self.player;
        let before = *total;
        *money = money.saturating_add(cents).min(9_999_999);
        *total = total.saturating_add(exp as i32).min(9_999);
        if *total > before {
            let from = self.gain_pending.map_or(before, |(from, _)| from);
            self.gain_pending = Some((from, *total));
        }
        crate::map_panel::write_stats(&mut self.lower, &self.panel, (name, *money, *total));
    }

    /// L'argent de la fiche du bas après une dépense (la boutique).
    pub fn set_money(&mut self, money: u32) {
        let (name, now, total) = &mut self.player;
        *now = money;
        crate::map_panel::write_stats(&mut self.lower, &self.panel, (name, *now, *total));
    }

    /// L'argent et l'expérience de la fiche du bas réécrits (la classe suit l'expérience).
    pub fn set_stats(&mut self, money: u32, exp: i32) {
        let (name, now, total) = &mut self.player;
        (*now, *total) = (money, exp);
        crate::map_panel::write_stats(&mut self.lower, &self.panel, (name, *now, *total));
    }

    pub fn new(town: MapStart, saved: &SavedGame) -> Self {
        let mut town = town;
        town.field.menu.enabled = saved.menu_enabled;
        let mut bg = vec![0u8; 0x20000];
        let mut bg_ext = vec![0u8; 0x8000];
        town.picture.place(&mut bg, &mut bg_ext);
        let mut obj_ext = vec![0u8; 0x2000];
        town.chibis.place_palettes(&mut obj_ext);
        let mut palette = vec![0u8; 0x400];
        put_icon_palettes(&mut palette, &town.menu, saved.menu_enabled);
        // La palette du texte (n° 13 des sprites) : les couleurs de la police.
        let at = 0x200 + 32 * usize::from(menu_top::LABEL_PALETTE);
        for (k, c) in town.menu.text_colors.iter().enumerate() {
            palette[at + 2 * k..at + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        // Celle des icônes en ligne (n° 14 : le diamant de Carat… de l'annonce d'une pièce).
        for (k, c) in town.panel.text_palettes[1].iter().enumerate() {
            palette[at + 32 + 2 * k..at + 34 + 2 * k].copy_from_slice(&c.to_le_bytes());
        }
        // La fenêtre du message (`AdvMsgWindowLoad`) : ses tuiles et sa palette (la palette
        // standard des fonds, depuis la couleur 0), BG0 = `window0`, la carte de travail =
        // `window8`.
        let window = town.window;
        let tiles_end = window_top::TILES_AT + window.tiles.len();
        bg[window_top::TILES_AT..tiles_end].copy_from_slice(&window.tiles);
        for (k, c) in window.palette.iter().take(256).enumerate() {
            palette[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        for (k, e) in window.screens[0].iter().take(0x400).enumerate() {
            let at = window_top::MAP_AT + 2 * k;
            bg[at..at + 2].copy_from_slice(&e.to_le_bytes());
        }
        let window_map = window.screens[8].clone();
        let text_cursor = (0, cursor_animation(&window, 0, 0), (0, 0x100));
        let mut obj_base = vec![0u8; 0x20000];
        let tiles = &town.menu.tiles;
        let end = (menu_top::TILES_AT + tiles.len()).min(obj_base.len());
        obj_base[menu_top::TILES_AT..end].copy_from_slice(&tiles[..end - menu_top::TILES_AT]);
        let cursor = Chibi {
            tracks: Arc::from(town.menu.tracks.clone()),
            fixed_speed: false,
            fixed_file: false,
            sequence: menu_top::CURSOR_SEQUENCE,
            page: 0,
            time: 0,
            speed: 0x1000,
            active: true,
            once: false,
        };
        let mut lower = LowerMemory {
            bg: vec![0u8; 0x10000],
            bg_ext: vec![0u8; 0x8000],
            obj: vec![0u8; 0x20000],
            palette: vec![0u8; 0x400],
            oam: Oam::default(),
        };
        town.panel.place(
            &mut lower.bg,
            &mut lower.bg_ext,
            &mut lower.obj,
            &mut lower.palette,
        );
        let (name, money, exp) = &saved.player;
        crate::map_panel::write_stats(&mut lower, &town.panel, (name, *money, *exp));
        // Le bouton : la séquence d'ouverture posée sur sa première page, à l'arrêt
        // (`CommanderPanelAnimStart(0, 4, 0)`).
        let button = CellAnimation::new(&town.panel.sequences[panel_bottom::OPEN_SEQUENCE]);
        let camera = (town.field.camera.x, town.field.camera.y);
        let mut chibis = town.chibis;
        let shown = chibis.draw(&town.field.shown, CHIBI_MOSAIC);
        load_cursor(&window, 0, &mut obj_base, &mut palette);
        let cinesco = crate::map_cinesco::CinescoBars::new(town.cinesco);
        cinesco.place(&mut obj_base);
        Self {
            field: town.field,
            chibis,
            menu: MenuDrawer {
                art: town.menu,
                cursor,
                center: 0,
            },
            bg,
            bg_ext,
            obj_ext,
            palette,
            obj_base,
            oam: Oam::default(),
            shown,
            camera,
            label: None,
            plate_name: String::new(),
            player: saved.player.clone(),
            gain_pending: None,
            rank_art: std::sync::Arc::new(crate::rank_screen::RankArt::new(&town.panel)),
            typed: Vec::new(),
            cursor: text_cursor,
            text: {
                let mut t = TextLayer::new(
                    menu_top::LABEL_OAM,
                    TEXT_OAM_COUNT,
                    menu_top::LABEL_FIRST_TILE,
                    menu_top::LABEL_PALETTE,
                );
                t.set_box(MESSAGE_BOX);
                t
            },
            lower,
            panel: town.panel,
            button,
            panel_stage: saved.panel_stage,
            panel_bg1_hofs: 0,
            soul_gauge: 0,
            soul_blink: 0,
            icons_enabled: saved.menu_enabled,
            robo: None,
            brightness: [0, 0],
            window,
            window_map,
            blend: false,
            part_shown: None,
            cells: None,
            sea: None,
            loading_tour: false,
            cinesco,
            dive: crate::map_dive::Dive::new(town.dive),
            portraits: std::collections::HashMap::new(),
            portrait_placed: String::new(),
            bright: (Vec::new(), Vec::new()),
            darken_applied: 0x1F,
            money_due: None,
            wide: false,
            wide_chibis: None,
            extend_edges: false,
            edges: None,
        }
        .with_button()
        .with_bright()
    }

    /// Pose une autre carte (EXP-072, étape 12.3 d3) : son image, ses cellules et sa mer dans la
    /// mémoire des fonds du haut (`AdvMapLoad`), ses chibis et leurs palettes
    /// (`AdvActorsLoadChibiSprites`). Ce qui n'est pas réécrit reste (les autres palettes, les
    /// tuiles des chibis au-delà du flux, l'OAM) ; le terrain est [`MapScene::field`].
    /// Le nom du joueur (la fiche du bas).
    pub fn player_name(&self) -> &str {
        &self.player.0
    }

    /// Le nom du joueur changé (l'écran du nom du titre) : la fiche du bas réécrite.
    pub fn set_player_name(&mut self, name: &str) {
        self.player.0 = name.to_owned();
        let (name, money, total) = &self.player;
        crate::map_panel::write_stats(&mut self.lower, &self.panel, (name, *money, *total));
    }

    /// Pose la carte de [`MapScene::field`] (`field.map`) : son écran du haut, dans la variante
    /// de palette de la variable 9, et ses chibis ([`MapScene::set_map`]).
    pub fn load_map(&mut self, rom: &hadron_rom::Rom) -> Result<(), hadron_assets::AssetError> {
        let table = hadron_assets::map_table(rom)?;
        let var9 = self.field.scene.vars.get(9).copied().unwrap_or(0);
        let picture = table[self.field.map].picture();
        let top = hadron_assets::load_map_top(rom, picture, var9)?;
        let chibis = hadron_assets::map_chibis(rom, &self.field)?;
        // Le plan des côtés (au large) : ce que la DS montre, depuis les passages de toutes les
        // cartes de cette image.
        self.edges = match hadron_assets::edge_rule(picture) {
            Some(rule) => {
                let grid = hadron_assets::load_map_grid(rom, picture)?;
                let warps: Vec<hadron_assets::Warp> = (table.iter())
                    .filter(|e| e.picture() == picture)
                    .flat_map(|e| e.warps.iter().cloned())
                    .collect();
                let seen = hadron_assets::seen_rows(&grid, &warps);
                let (high, low) = (&top.picture.high, &top.picture.low);
                let bounds = grid.camera_bounds();
                Some(hadron_assets::EdgePlan::new(high, low, &seen, bounds, rule))
            }
            None => None,
        };
        self.set_map(top, chibis);
        let names: Vec<String> = self
            .field
            .scene
            .program
            .as_ref()
            .map(|p| p.portraits.keys().cloned().collect())
            .unwrap_or_default();
        for name in names {
            if !self.portraits.contains_key(&name) {
                self.portraits
                    .insert(name.clone(), hadron_assets::load_portrait(rom, &name)?);
            }
        }
        Ok(())
    }

    pub fn set_map(&mut self, top: MapTop, chibis: ChibiSprites) {
        let put = |to: &mut [u8], at: usize, from: &[u8]| {
            to[at..at + from.len()].copy_from_slice(from);
        };
        top.picture.place(&mut self.bg, &mut self.bg_ext);
        put(&mut self.bg, map_sea::TILES_AT, &top.sea.tiles);
        let colors: Vec<u8> = top
            .sea
            .palette
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        put(&mut self.bg_ext, map_sea::EXT_PALETTE_AT, &colors);
        put(&mut self.bg_ext, map_sea::FADE_PALETTE_AT, &colors);
        chibis.place_palettes(&mut self.obj_ext);
        self.chibis = chibis;
        self.bright = (self.bg_ext.clone(), self.obj_ext.clone());
        self.cells = top.cells;
        self.sea = Some(top.sea);
        // L'écran de mer du chargement : le dernier des 8 décompressés (`sea7`), qu'envoie
        // `NNS_G2dBGSetup` à la fin de `MapSeaBgLoad` ; les cellules sont déjà à leur page 0.
        if let Some(sea) = &self.sea {
            put(&mut self.bg, map_sea::SCREEN_AT, &sea.screens[7]);
        }
        self.loading_tour = true;
    }

    /// Ce qu'un tour envoie à la mémoire des fonds de la carte : les tuiles des cellules à leurs
    /// pages `pages` ; l'écran de mer n° `clock / 10`, seulement quand le compteur `clock` (celui
    /// d'avant son pas de 2) est un multiple de 10 (`AdvDirectorFrameDraw`,
    /// `MapBgAnimUploadFrame`) : entre deux envois, la mémoire garde l'écran d'avant (après un
    /// chargement, `sea7`) `[CRA][code lu ; CONFIRMÉ EXP-072]`.
    fn send_map_memory(&mut self, pages: &[usize], clock: i32, sea: bool) {
        if let Some(cells) = &self.cells {
            cells.upload(&mut self.bg[map_top::TILES_AT..], pages);
        }
        if let Some(sea) = self
            .sea
            .as_ref()
            .filter(|_| sea && clock.rem_euclid(10) == 0)
        {
            let screen = &sea.screens[(clock.rem_euclid(80) / 10) as usize];
            self.bg[map_sea::SCREEN_AT..map_sea::SCREEN_AT + screen.len()].copy_from_slice(screen);
        }
    }

    /// Les palettes claires retenues (après la pose d'une carte et de ses chibis).
    fn with_bright(mut self) -> Self {
        self.bright = (self.bg_ext.clone(), self.obj_ext.clone());
        self
    }

    /// `AdvMapDarkenStep` : `MapPaletteSetBrightness` (la palette de la carte, aux palettes
    /// étendues `0x2000` et `0x4000`, et celle de la mer, `0x6200`) et `AdvChibisPaletteFade`
    /// (chaque feuille de chibi), au niveau `level`, recalculées des palettes claires
    /// (`PaletteBlend` mode 0 : `((8c + 16) × niveau) >> 8`) `[CRA][code lu ; hypothèse vérifiée
    /// EXP-073]` (l'état 2D de l'image 4 361 : la palette claire au niveau 27, non cumulée).
    fn darken(&mut self, level: u8) {
        self.repaint(Some(level));
        self.darken_applied = level;
    }

    /// Les palettes de la carte refaites depuis les claires, comme le jeu à chaque tour :
    /// d'abord les tâches de fondu de palette (`AdvPalFadesStep`, la teinte de la commande
    /// `PalFade` : la carte, la mer, les chibis, chacune à son niveau), puis l'assombrissement
    /// `darken` par-dessus, dans le même tampon (`AdvMapDarkenStep`). Sans assombrissement à
    /// ce tour, seules les familles dont le niveau bouge sont refaites, sans lui : un fondu
    /// lancé sur une carte sombre l'éclaircit d'abord `[CRA][code lu ; EXP-073]`.
    // Le portrait, le texte et le panneau (niveaux 2 à 4, groupes 1 et 3) ne sont pas teints :
    // les scripts n'emploient que les groupes 0 et 2, test
    // `content::every_script_command_form_is_one_we_play`.
    fn repaint(&mut self, darken: Option<u8>) {
        use hadron_sim::adventure::pal_fade;
        let fades = self.field.scene.pal_fades;
        let paint = |to: &mut [u8], from: &[u8], at: usize, colors: usize, family: usize| {
            let fade = fades.levels[family];
            if darken.is_none() && !fade.applies() {
                return;
            }
            for k in 0..colors {
                let i = at + 2 * k;
                if let (Some(t), Some(f)) = (to.get_mut(i..i + 2), from.get(i..i + 2)) {
                    let mut c = u16::from_le_bytes([f[0], f[1]]);
                    // `PalFadeJobApply` : à la force pleine, la palette recopiée telle quelle.
                    if fade.strength() != 0x1F {
                        c = crate::hud2d::palette_blend(c, fade.strength(), fade.blend_mode);
                    }
                    if let Some(level) = darken {
                        c = crate::hud2d::fade_from_black(c, i32::from(level));
                    }
                    t.copy_from_slice(&c.to_le_bytes());
                }
            }
        };
        // La palette du fond 2 (`0x4000`, tampon `D + 0x4B04`, dont l'écriture n'a pas été
        // trouvée) suit celle du fond 1, comme pendant l'assombrissement (vérifié : EXP-073,
        // juge `teleport_frames::the_hotel_room_fade_draws`, 1 139 captures sur 1 139 ; sans
        // cette palette, 178 à 533 images différentes).
        for at in [map_top::BG1_EXT_PALETTE_AT, map_top::BG2_EXT_PALETTE_AT] {
            paint(&mut self.bg_ext, &self.bright.0, at, 256, pal_fade::MAP);
        }
        paint(
            &mut self.bg_ext,
            &self.bright.0,
            map_sea::FADE_PALETTE_AT,
            16,
            pal_fade::SEA,
        );
        for sheet in &self.chibis.sheets {
            paint(
                &mut self.obj_ext,
                &self.bright.1,
                usize::from(sheet.code) * 0x80 + 0x200,
                64,
                pal_fade::CHIBIS,
            );
        }
    }

    /// Le portrait des répliques (`AdvPortraitDraw`, cases 0x3D à 0x4C) : s'il est allumé, ses
    /// tuiles au début de la mémoire des sprites et sa palette à la palette étendue 0
    /// (`AdvPortraitQueueGfx`), puis ses nœuds à sa place, semi-transparents pendant un fondu,
    /// mosaïque permise (l'OAM relevée à l'image 4 361).
    fn draw_portrait(&mut self) {
        const FIRST: usize = 0x3D;
        let p = &self.field.scene.portrait;
        self.oam.begin(FIRST, crate::portrait::MAX_OBJS);
        let shown = self.field.portrait_shown.clone();
        if let (Some((multi, pages)), Some(art)) = (shown, self.portraits.get(&p.loaded)) {
            if self.portrait_placed != p.loaded {
                let n = art.tiles.len().min(self.obj_base.len());
                self.obj_base[..n].copy_from_slice(&art.tiles[..n]);
                let n = art.palette.len().min(hadron_assets::PORTRAIT_PALETTE_BYTES);
                self.obj_ext[..n].copy_from_slice(&art.palette[..n]);
                self.portrait_placed = p.loaded.clone();
            }
            if let Some(mc) = art.multi_cells.multi_cells.get(multi) {
                for node in &mc.nodes {
                    let Some(&(seq, page)) = pages.get(usize::from(node.cell_animation())) else {
                        continue;
                    };
                    let Some(frame) = art.sequences.get(seq).and_then(|s| s.frames.get(page))
                    else {
                        continue;
                    };
                    let (cell, dx, dy) = match frame.element {
                        hadron_formats::FrameElement::Translation { cell, x, y } => (cell, x, y),
                        other => (other.cell(), 0, 0),
                    };
                    let Some(c) = art.cells.cells.get(usize::from(cell)) else {
                        continue;
                    };
                    let x = i32::from(dx.wrapping_add(node.x));
                    let y = i32::from(dy.wrapping_add(node.y));
                    self.oam.draw_cell(c, p.x + x, 0x60 + y);
                }
            }
            let end = self.oam.next_free();
            for entry in &mut self.oam.entries[FIRST..end] {
                if p.semi {
                    entry[0] = (entry[0] & !0x0C00) | 0x0400;
                }
                if p.behind {
                    entry[2] = (entry[2] & !0x0C00) | 0x0800;
                }
                entry[0] |= 0x1000;
            }
        }
        self.oam.finish();
    }

    /// Colle le bouton du bas à la fin de la création, comme le premier dessin du jeu.
    fn with_button(mut self) -> Self {
        self.draw_button();
        self
    }

    /// Un tour du jeu, la manette lue à sa fin avec les touches `held` (le jeu sans retard : deux
    /// images par tour) ; vrai au tour où la carte s'arrête ([`Field::leaving`]).
    pub fn tour(&mut self, held: Buttons) -> bool {
        self.tour_with(held.bits(), 2)
    }

    /// Un tour, la manette lue à sa fin avec `keys` après `frames` images (les rejeux de
    /// relevés : les images que le jeu a vraiment prises) ; vrai au tour où la carte s'arrête,
    /// qui ne dessine rien (les écrans gardent le dessin d'avant, éteints).
    pub fn tour_with(&mut self, keys: u16, frames: u16) -> bool {
        let flag = self.field.menu.flag;
        let before = self.field.fades;
        // Ce qu'un tour voit envoyé à la mémoire au retour de balayage : les pages des cellules
        // d'avant son avance, la mer d'avant son pas (EXP-072 d1).
        let pages: Vec<usize> = self
            .field
            .cells
            .iter()
            .map(|c| c.player.page.max(0) as usize)
            .collect();
        let clock = self.field.sea_clock;
        let bars = (self.field.scene.bars, self.field.scene.bars_anim);
        let intro = self.field.scene.battle_intro;
        let done = self.field.tour(keys, frames);
        if self.field.state == 0x23 {
            self.dive.follow(
                (intro, self.field.scene.battle_intro),
                &mut self.bg,
                &mut self.bg_ext,
                &mut self.obj_base,
                &mut self.palette,
            );
        }
        self.cinesco
            .follow(bars, (self.field.scene.bars, self.field.scene.bars_anim));
        // L'argent posé par le script (`SetVar` de destination 4, `D + 0x110B` levé) : la fiche
        // du bas le réécrit au tour suivant `[CRA][hypothèse vérifiée EXP-073 : les captures du
        // nettoyeur ANDRO et du vendeur de chiffons]`.
        if let Some(money) = self.money_due.take() {
            self.set_money(money);
        }
        let money = self.field.scene.money as u32;
        if self.field.scene.money_set && self.player.1 != money {
            self.money_due = Some(money);
        }
        let level = self.field.scene.portrait.darken.level;
        if level != self.darken_applied {
            self.darken(level);
        } else if self
            .field
            .scene
            .pal_fades
            .levels
            .iter()
            .any(|l| l.applies())
        {
            self.repaint(None);
        }
        let sea = !std::mem::take(&mut self.loading_tour);
        // Le décor de l'annonce recouvre la mémoire de la carte, que le jeu n'envoie plus (la
        // carte au noir).
        if !self.dive.loaded() {
            self.send_map_memory(&pages, clock, sea);
        }
        // `ScreenFadeStep` écrit le registre avec le niveau d'avant son pas, et 0 au tour qui
        // finit une entrée (la règle de System, EXP-067).
        let after = self.field.fades;
        self.brightness = std::array::from_fn(|k| {
            if before[k].active && !after[k].active && !after[k].out {
                0
            } else {
                before[k].brightness()
            }
        });
        if done {
            return true;
        }
        // L'ouverture de la roue a relu les icônes permises (`AdvMenuIconsResetPalettes`).
        if self.field.menu.enabled != self.icons_enabled {
            self.icons_enabled = self.field.menu.enabled;
            self.write_icon_palettes();
        }
        self.fade_icons();
        self.draw_window();
        // X ou B a ouvert (drapeau à 1) ou fermé (à 2) le menu : le bouton repart sur la
        // première page de sa séquence (`CommanderPanelToggleInput`, au début du tour) ; il est
        // collé (`CommanderPanelDraw`), puis avance de 2,0 après l'envoi de l'OAM, à la fin du
        // tour (`CommanderPanelAnimStep`).
        if self.field.toggled {
            let k = if flag == 1 {
                panel_bottom::CLOSE_SEQUENCE
            } else {
                panel_bottom::OPEN_SEQUENCE
            };
            self.button = CellAnimation::new(&self.panel.sequences[k]);
            // `AnimCellStep(…, 2,0)` sur un lecteur à la vitesse 1,0 : comme une vitesse de 2,0.
            self.button.start(0x2000);
        }
        self.draw_tour();
        false
    }

    /// La carte reprise au retour d'un écran (EXP-067, System, parties e2 et e4a) :
    /// [`Field::come_back`] ; la fiche du bas rechargée, son bouton posé à l'arrêt sur la
    /// séquence de fermeture si le menu est ouvert (`CommanderPanelAnimStart(0, 5 ou 4, 0)`) ;
    /// la cellule du centre de la roue sur sa première page ; puis le premier dessin
    /// (`AdvDirectorFrameDraw`), les deux écrans noirs (−16, `AdvDirectorInit`) ou blancs.
    pub fn come_back(&mut self, keys: u16, frames: u16) {
        self.field.come_back(keys, frames);
        self.came_back();
    }

    /// La carte d'une photo prise en pleine carte (les juges qui repartent d'une photo,
    /// EXP-073) : le tour du chargement est passé, et la mémoire tient l'écran de mer du dernier
    /// envoi (le compteur d'avant ce tour, ramené au multiple de 10 du dessous).
    pub fn assume_running(&mut self) {
        self.loading_tour = false;
        let last = (self.field.sea_clock - 2).rem_euclid(80) / 10;
        if let Some(screen) = self.sea.as_ref().and_then(|s| s.screens.get(last as usize)) {
            let at = map_sea::SCREEN_AT;
            if let Some(to) = self.bg.get_mut(at..at + screen.len()) {
                to.copy_from_slice(screen);
            }
        }
    }

    /// La carte d'une photo prise après un assombrissement (une réplique à portrait depuis le
    /// chargement) : ses palettes étendues sont passées par `darken` au niveau courant, qui n'est
    /// pas l'identité au niveau 0x1F (les juges qui repartent d'une photo, EXP-073).
    pub fn assume_darkened(&mut self) {
        self.darken(self.field.scene.portrait.darken.level);
    }

    /// Le dessin de la reprise, la logique déjà reprise ([`Field::come_back`] fait à part : les
    /// juges qui cherchent le générateur du retour).
    pub fn came_back(&mut self) {
        // `AdvDirectorInit` : `CommanderPanelLoad` relit la variable 0x1B.
        self.reload_panel_stage();
        // `AdvDirectorInit` : les bandes de cinémascope rechargées, cachées, comme la logique
        // (`Field::come_back`) `[CRA][code lu ; CONFIRMÉ EXP-073 : movie9, après le film]`.
        self.cinesco.reload();
        // `AdvDirectorInit` recharge aussi la carte : ses palettes étendues repartent brutes,
        // pas passées par `darken(0x1F)` (relevé `map2d_k`, images 23 450 à 23 482).
        self.dive
            .restore(&mut self.bg, &mut self.obj_base, &mut self.palette);
        self.bg_ext.clone_from(&self.bright.0);
        self.obj_ext.clone_from(&self.bright.1);
        // La palette étendue 0 du portrait vient d'être effacée : le portrait sera reposé (tuiles
        // et palette) à son prochain dessin, sinon il paraît en silhouette noire `[CRA][CONFIRMÉ
        // EXP-073 : movie9, image 4 903 ; le père du jour 7]`.
        self.portrait_placed.clear();
        self.darken_applied = 0x1F;
        // La mer rechargée (`MapSeaBgLoad`) : son dernier écran, `sea7`, en mémoire.
        if let Some(screen) = self.sea.as_ref().map(|s| &s.screens[7]) {
            let at = map_sea::SCREEN_AT;
            self.bg[at..at + screen.len()].copy_from_slice(screen);
        }
        let k = if self.field.menu.flag == 1 {
            panel_bottom::CLOSE_SEQUENCE
        } else {
            panel_bottom::OPEN_SEQUENCE
        };
        self.button = CellAnimation::new(&self.panel.sequences[k]);
        self.menu.cursor.page = 0;
        self.menu.cursor.time = 0;
        self.draw_tour();
        // Les deux écrans noirs, ou blancs si la luminosité gardée l'est (le retour du rêve,
        // `GetSavedBrightnessA` = 16) `[CRA][CONFIRMÉ EXP-073 : captures des images 3 250 à
        // 3 252]`.
        // (le départ des fondus d'entrée que `Field::come_back` vient de lancer).
        self.brightness = std::array::from_fn(|k| self.field.fades[k].brightness());
    }

    /// La luminosité des registres après le dernier tour : l'écran du bas, puis du haut.
    pub fn brightness(&self) -> [i32; 2] {
        self.brightness
    }

    /// Le dessin d'un tour (`AdvDirectorFrameDraw`), après sa logique.
    fn draw_tour(&mut self) {
        self.draw_button();
        self.button.tick();
        self.draw_portrait();
        let before = std::mem::take(&mut self.shown.tiles);
        let previous = std::mem::take(&mut self.shown.oam);
        self.shown = self.chibis.draw(&self.field.shown, CHIBI_MOSAIC);
        self.shown.keep_stale(&previous);
        // Le flux des chibis s'écrit par-dessus celui d'avant : ce qui dépasse d'un flux plus
        // long reste dans la mémoire des sprites (le cube caché), et la mosaïque verticale, qui
        // lit au-dessus d'un sprite, peut le montrer `[CRA][CONFIRMÉ EXP-070 : état 2D relevé]`.
        let n = self.shown.tiles.len();
        if before.len() > n {
            self.shown.tiles.extend_from_slice(&before[n..]);
        }
        // Au large : les chibis aussi un peu hors de l'écran, dessinés à part (après ceux du jeu :
        // le passage d'une feuille à sa variante de couleur, au premier usage, est le même).
        self.wide_chibis = self.wide.then(|| {
            let list = self.field.compute_shown_with(WIDE_MARGIN);
            let frame = self.chibis.draw(&list, CHIBI_MOSAIC);
            (list, frame)
        });
        // La carte au noir et l'annonce chargée : ses sprites à la place des chibis.
        if self.dive.loaded() && self.field.scene.portrait.darken.level == 0 {
            self.dive.draw(&self.field.scene.sparks, &mut self.oam);
            self.dive.tick();
        }
        match self.field.wheel {
            Some(pose) => self.menu.draw(&pose, &mut self.oam),
            // Sans la roue, le jeu pose à cette place les bandes de cinémascope.
            None => self
                .cinesco
                .draw(&mut self.oam, menu_top::OAM_FIRST, menu_top::OAM_COUNT),
        }
        // `AdvCinescoAnimStep`, après la fin d'image, roue montrée ou non.
        self.cinesco.tick();
        self.draw_part_get();
        self.write_texts();
        self.camera = (self.field.camera.x, self.field.camera.y);
    }

    /// L'annonce d'une pièce obtenue sur l'écran du haut (`AdvDirectorPartGetState`) : quand la
    /// fiche paraît, les cases du texte fermées et le cadre de la petite fenêtre posé dans BG0
    /// (le texte vient de [`MapScene::write_part_text`]) ; quand la vue du Robo revient, les
    /// cases fermées et la boîte du message remise ; à chaque tour, la case du texte suit le
    /// défilement (`AdvLowerPanelWindowUpdate`).
    fn draw_part_get(&mut self) {
        let part_get = &self.field.scene.part_get;
        // Une autre pièce (les pièces données à la suite) refait aussi la petite fenêtre.
        if part_get.shown != self.part_shown {
            self.part_shown = part_get.shown.clone();
            let shown = part_get.shown.is_some();
            while self.text.close_last() {}
            // `func_ov003_02136F4C` : les 24 premières rangées de BG0 vidées, le cadre posé
            // pour la fiche, rien pour le Robo.
            let map = &mut self.bg[window_top::MAP_AT..window_top::MAP_AT + 0x600];
            map.fill(0);
            if shown {
                for (row, [left, middle, right]) in PART_FRAME {
                    for col in 6..=25 {
                        let tile = match col {
                            6 => left,
                            25 => right,
                            _ => middle,
                        };
                        let at = 2 * (32 * row + col);
                        map[at..at + 2].copy_from_slice(&tile.to_le_bytes());
                    }
                }
                self.blend = true;
            } else {
                self.text.set_box(MESSAGE_BOX);
                // La vue du Robo revenue : `CommanderPanelLoad(…, 0, 0)` relit la variable 0x1B
                // ([`MapScene::reload_panel_stage`] ; `part_get` emprunte encore `field`).
                if let Some(&v) = self.field.scene.vars.get(0x1B) {
                    self.panel_stage = v;
                }
            }
        }
        if part_get.window.is_some() {
            self.text.set_offset(1, -part_get.hofs, 2);
        }
    }

    /// Le texte de l'annonce (`text`, déjà développé) écrit d'un coup dans une case neuve de la
    /// petite fenêtre, encre 8 ; l'OAM du calque refaite.
    pub fn write_part_text(&mut self, text: &str) {
        let vram = &mut self.obj_base;
        self.text.set_box(PART_BOX);
        self.text.open_next(vram);
        let icons = match self.text.current(menu_top::LABEL_INK) {
            Some(canvas) => canvas.print(vram, &self.menu.art.font, text, Pitch::Proportional),
            None => Vec::new(),
        };
        // Les icônes du nom (le diamant de Carat…, `TextDrawInlineIcon`).
        self.text.forget_icons();
        self.text.place_icons(vram, &self.panel.icons, &icons);
        self.text.set_offset(1, -self.field.scene.part_get.hofs, 2);
        self.text.build_oam(&mut self.oam);
    }

    /// `CommanderPanelLoad` : la variable 0x1B relue (le Robo en 3D montré si elle n'est pas
    /// nulle) `[CRA][code lu ; CONFIRMÉ EXP-073 : DISPCNT 0x1A18 à l'image 4 841, 0x1B18 à
    /// 5 791, après le retour de la vue du Robo]`.
    ///
    /// Le panneau rechargé remet aussi le clignotement de la jauge à 0 (`+0xBC`) et ses deux
    /// couleurs à celles de `plt_obj` `[CRA][code lu ; CONFIRMÉ EXP-074 : hadron_lv4, retour du
    /// combat]`.
    fn reload_panel_stage(&mut self) {
        if let Some(&v) = self.field.scene.vars.get(0x1B) {
            self.panel_stage = v;
        }
        self.soul_blink = 0;
        for k in [0x1F, 0x2F] {
            if let Some(c) = self.panel.obj_palette.get(k) {
                let at = 0x200 + 2 * k;
                self.lower.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
    }

    /// Les images de la fiche du joueur (la variante « objet » de BG1 sert à l'annonce).
    /// Ce que la fiche de l'écran du bas montre, pour le HUD de la carte au large (13.5) : nom,
    /// argent (dans la langue chargée), rang et niveau, étoiles, la jauge de la Fusion pure si
    /// la fiche la montre (variable `0x1B` au-delà de 1), le nom du rang découpé de son insigne,
    /// et avec `robo`, le Robo de la fiche s'il est montré (son image et sa boîte).
    pub fn hud_values(&self, robo: bool) -> crate::map_hud::MapHudValues {
        let (name, cents, exp) = &self.player;
        let (class, level) = hadron_sim::adventure::class_level(*exp, &self.panel.class_thresholds)
            .unwrap_or((0, 0));
        let stage = (self.field.scene.vars.get(0x1B).copied()).unwrap_or(self.panel_stage);
        let robo = (self.robo.as_ref())
            .filter(|_| robo && self.panel_stage != 0)
            .and_then(|painted| {
                let rgba = painted.image.to_rgba8();
                let lit = |x: usize, y: usize| rgba[4 * (y * 256 + x) + 3] != 0;
                let xs: Vec<usize> = (0..256).filter(|&x| (0..192).any(|y| lit(x, y))).collect();
                let ys: Vec<usize> = (0..192).filter(|&y| (0..256).any(|x| lit(x, y))).collect();
                let (x0, x1, y0, y1) = (*xs.first()?, *xs.last()?, *ys.first()?, *ys.last()?);
                let bbox = [x0, y0, x1 - x0 + 1, y1 - y0 + 1].map(|v| v as u32);
                Some((rgba, bbox))
            });
        crate::map_hud::MapHudValues {
            name: name.clone(),
            money: crate::text::money(*cents),
            class,
            level: (class != 15).then_some(level),
            level_word: self.panel.level_word.clone(),
            stars: *exp,
            fusion: (stage > 1).then(|| self.soul_gauge as f32 / 256.0),
            badge: crate::map_hud::badge(&self.panel, class),
            robo,
            open: 0.0,
            quiet: false,
            rank: None,
            world: None,
        }
    }

    pub fn panel(&self) -> &CommanderPanelArt {
        &self.panel
    }

    /// Les étoiles de la fiche (l'expérience).
    pub fn stars(&self) -> i32 {
        self.player.2
    }

    /// Les images de l'écran des rangs.
    pub fn rank_art(&self) -> std::sync::Arc<crate::rank_screen::RankArt> {
        self.rank_art.clone()
    }

    /// Les palettes des icônes remises d'après les icônes permises.
    fn write_icon_palettes(&mut self) {
        put_icon_palettes(&mut self.palette, &self.menu.art, self.icons_enabled);
    }

    /// Le fondu des icônes du menu (`AdvMenuIconFadeStep`, s'il est en cours après son pas) : la
    /// palette de chaque icône mélangée entre la normale et la grise (palette + 7) au niveau du
    /// fondu ; l'icône choisie reste normale, une icône interdite grise.
    fn fade_icons(&mut self) {
        let menu = &self.field.menu;
        if !menu.icon_fade.active {
            return;
        }
        let palettes = &self.menu.art.palettes;
        for (icon, &slot) in menu_top::ICON_PALETTES.iter().enumerate() {
            // Le choix 8 (la seconde question d'Exit to Title) garde l'icône 5 claire.
            let chosen = icon as i8 == menu.choice || (menu.choice == 8 && icon == 5);
            let colors: [u16; 16] = if chosen {
                palettes[slot]
            } else if !menu.enabled[icon] {
                palettes[slot + 7]
            } else {
                std::array::from_fn(|k| {
                    rgb555_lerp(
                        palettes[slot][k],
                        palettes[slot + 7][k],
                        menu.icon_fade.level,
                    )
                })
            };
            for (k, c) in colors.iter().enumerate() {
                let at = 0x200 + 32 * slot + 2 * k;
                self.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
    }

    /// Ce que le tour a demandé à la fenêtre du message, dans l'ordre du tour : la tranche d'un
    /// morceau recopiée (`AdvNameTagCopyMapPart`), le cadre de la liste puis la plaque (chargés :
    /// dessinés dans la carte de travail, qui part entière vers BG0 ; à chaque page, redessinés
    /// et leurs tuiles recopiées).
    ///
    /// Les envois de la carte (`QueueVramCopy`) ne copient qu'au retour de balayage, en fin de
    /// tour, depuis la carte de travail **de ce moment** : une tranche demandée avant que la
    /// plaque se redessine part avec la plaque `[CRA][CONFIRMÉ EXP-067]`.
    fn draw_window(&mut self) {
        let d = self.field.dialog.draws;
        let mut sent: Option<std::ops::Range<usize>> = None;
        let mut send = |range: std::ops::Range<usize>| {
            sent = Some(match sent.take() {
                Some(r) => r.start.min(range.start)..r.end.max(range.end),
                None => range,
            });
        };
        if let Some(n) = d.window_part {
            self.blend = true;
            let range = MessageWindowArt::part_range(n);
            let source = &self.window.screens[usize::from(n)];
            self.window_map[range.clone()].copy_from_slice(&source[range.clone()]);
            send(range);
        }
        // La plaque de l'orateur : celle du nom posé au chargement (gardée pendant qu'elle
        // disparaît, son nom déjà effacé).
        if d.plate_loaded {
            self.plate_name = self.field.dialog.name_tag.name.clone();
        }
        let plate = self
            .window
            .script_plates
            .iter()
            .find(|(name, _)| *name == self.plate_name)
            .map_or(&self.window.plate, |(_, art)| art);
        for (art, loaded, page) in [
            (
                if self.field.dialog.three {
                    &self.window.list_frame3
                } else {
                    &self.window.list_frame
                },
                d.list_loaded,
                d.list_page,
            ),
            (plate, d.plate_loaded, d.plate_page),
        ] {
            if loaded {
                art.draw_to_map(0, 0, &mut self.window_map);
                send(0..0x400);
            }
            if let Some(p) = page {
                let p = usize::try_from(p).expect("page");
                art.draw_to_map(p, 0, &mut self.window_map);
                art.copy_tiles(p, 0, &mut self.bg, window_top::TILES_AT);
            }
        }
        if let Some(range) = sent {
            send_window_map(&self.window_map, &mut self.bg, range);
        }
    }

    /// Cale le compteur du clignotement de la jauge pleine (`CommanderPanel + 0xBC`) : les juges
    /// y mettent celui du jeu à la photo de départ d'un relevé téléporté (le panneau dessine
    /// déjà pendant l'arrivée, avant la photo, qui ne le contient pas).
    pub fn set_soul_blink(&mut self, counter: i32) {
        self.soul_blink = counter;
    }

    /// Le bouton « ⓧ Open/Close Menu » (`CommanderPanelDraw`) : la cellule de la page ouverte en
    /// (212, 11), tournée et agrandie selon la page (`AffineMatrices` : l'inverse dans le groupe
    /// 0, la directe place les OBJ), dans les cases 0 à 27 de l'OAM du bas.
    /// Variable de partie 0x1B nulle : aucun bouton (l'OAM reste vide).
    ///
    /// Avant le bouton, la variable au-delà de 1 (la Fusion débloquée) : la jauge gardée
    /// (`DrawGauge(cadre 12, pointe 13, segments dès 14)` : la pointe à 256 seulement, puis le cadre) en (0, 162) ; à 256,
    /// elle clignote : un compteur de 1 à 31, puis de −30 à 31, dont la valeur absolue mêle la
    /// couleur 15 des palettes de sprites 1 et 2 du noir vers le blanc (`PaletteBlend`, mode 0) ;
    /// la jauge retombée, ces couleurs passent au noir `[CRA][code lu ; CONFIRMÉ EXP-074 :
    /// hadron_lv4]`.
    fn draw_button(&mut self) {
        let p = self.button.placement;
        // La variable lue à chaque dessin : le script la pose en jouant (jour 1, image 5 413).
        let stage = self.field.scene.vars.get(0x1B).copied();
        let shown = stage.unwrap_or(self.panel_stage) != 0;
        let gauge = self.soul_gauge;
        let oam = &mut self.lower.oam;
        oam.begin(0, panel_bottom::BUTTON_OAM);
        if stage.unwrap_or(self.panel_stage) > 1 {
            let cell = |n: usize| self.panel.cells.cells.get(n);
            if gauge == 0x100
                && let Some(c) = cell(13)
            {
                oam.draw_cell(c, 0, 162);
            }
            if let Some(c) = cell(12) {
                oam.draw_cell(c, 0, 162);
            }
            for (i, n) in crate::hud2d::gauge_segments(14, gauge)
                .into_iter()
                .enumerate()
            {
                if let Some(c) = cell(n) {
                    oam.draw_cell(c, 72 + 16 * i as i32, 162);
                }
            }
        }
        let blink = if gauge == 0x100 {
            self.soul_blink += 1;
            if self.soul_blink > 31 {
                self.soul_blink = -30;
            }
            true
        } else {
            std::mem::take(&mut self.soul_blink) != 0
        };
        if blink {
            let color = crate::hud2d::palette_blend(0x7FFF, self.soul_blink.abs(), 0);
            for at in [0x200 + 0x3E, 0x200 + 0x5E] {
                self.lower.palette[at..at + 2].copy_from_slice(&color.to_le_bytes());
            }
        }
        let oam = &mut self.lower.oam;
        let (inverse, direct) = affine_matrices(p.rotation, p.scale_x, p.scale_y);
        let group = oam.add_group(inverse);
        if let Some(cell) = self
            .panel
            .cells
            .cells
            .get(usize::from(p.cell))
            .filter(|_| shown)
        {
            let (x, y) = panel_bottom::BUTTON_AT;
            oam.draw_cell_matrix(cell, x, y, direct, group);
        }
        oam.finish();
    }

    /// Les textes du haut (le calque de texte), dans l'ordre du tour : ceux de la fenêtre du
    /// message (Save, [`hadron_sim::adventure::DialogDraws`]), puis l'étiquette de la roue
    /// (`AdvMainMenuLabelDraw` quand le choix change : la page effacée, la boîte de l'étiquette,
    /// la dernière case remplacée, le nom centré, couleur 8 ; effacée : la case fermée, et la
    /// boîte de la fenêtre remise si la roue se ferme) ; puis l'OAM du calque.
    fn write_texts(&mut self) {
        let d = self.field.dialog.draws;
        let vram = &mut self.obj_base;
        let font = &self.menu.art.font;
        let text = &mut self.text;
        if d.window_opened {
            text.open_next(vram);
        }
        if d.text_cleared {
            // Exit to Title : `AdvMsgMenuChoiceOpen` sans question efface la page et ferme la
            // case.
            text.clear_page(vram);
            text.close_last();
        }
        if d.page_cleared {
            text.clear_page(vram);
            self.typed.clear();
        }
        if let Some(n) = d.message {
            text.clear_page(vram);
            text.close_last();
            text.set_box(MESSAGE_BOX);
            text.open_next(vram);
            if let Some(canvas) = text.current(menu_top::LABEL_INK) {
                canvas.print(vram, font, self.window.text(n), Pitch::Proportional);
            }
        }
        // La réplique d'une partition (EXP-070) : la page tapée réécrite dans la case ouverte de
        // la fenêtre quand elle change (`TextPrintf`, couleur 8 : `TextSetColor(8)`).
        let page = self
            .field
            .scene
            .script
            .as_ref()
            .and_then(|s| s.typer.as_ref())
            // Une réplique qui n'a encore rien écrit laisse la page d'avant : le jeu ne l'efface
            // qu'au premier appel de `TextPrintf` (`TextApplyPendingPageReset`), celui qui écrit
            // sa première lettre `[CRA][code lu ; CONFIRMÉ EXP-071]`.
            .filter(|t| t.pos > 0 || t.done)
            .map(|t| t.page());
        if let Some(page) = page
            && page != self.typed
        {
            if let Some(canvas) = text.current(menu_top::LABEL_INK) {
                let line: String = page.iter().collect();
                canvas.print_typed(vram, font, &line, Pitch::Proportional, usize::MAX);
            }
            self.typed = page;
        }
        if d.list_opened || d.list_redrawn {
            // `ListMenuDrawRows` : une case neuve (après `TextBoxResetCurrent` qui ferme la
            // précédente), les lignes visibles, couleur 8 sous le curseur, 9 sinon, 12 + 4 px
            // l'une sous l'autre.
            // La liste sans question (Exit to Title) remplace la dernière case
            // (`TextSlotCloseLast`) ; sa boîte est celle de `ListMenuSetWindowRect`.
            let list = self.field.dialog.list;
            if d.list_redrawn || d.list_replaces_slot {
                text.close_last();
            }
            if d.list_opened {
                let (x, y, width, height) = list.area;
                text.set_box(TextBox {
                    x,
                    y,
                    width,
                    height,
                });
            }
            text.open_next(vram);
            for row in list.top..list.top + list.visible {
                let ink = if row == list.cursor { 8 } else { 9 };
                let line = match &self.field.dialog.answers[row as usize] {
                    Some(answer) => answer.as_str(),
                    None => self.window.text(list.items[row as usize]),
                };
                if let Some(canvas) = text.current(ink) {
                    let y = 16 * (row - list.top) as u32;
                    canvas.draw_line(vram, font, line, Pitch::Proportional, Align::Left, y);
                }
            }
        }
        if d.list_closed {
            text.close_last();
            text.set_box(MESSAGE_BOX);
        }
        if d.slot_reopened {
            text.open_next(vram);
        }
        if d.slot_closed {
            text.close_last();
        }
        if d.window_closing {
            text.clear_page(vram);
            text.close_last();
        }
        let label = self.field.menu.label;
        if label != self.label {
            match label {
                Some(choice) => {
                    let (x, y, width, height) = menu_top::LABEL_BOX;
                    text.clear_page(vram);
                    text.set_box(TextBox {
                        x,
                        y,
                        width,
                        height,
                    });
                    text.close_last();
                    text.open_next(vram);
                    let name = self.menu.art.labels.get(choice as usize);
                    if let Some(canvas) = text.current(menu_top::LABEL_INK) {
                        let name = name.map_or("", String::as_str);
                        canvas.write(vram, font, name, Pitch::Proportional, Align::Center);
                    }
                }
                None => {
                    text.close_last();
                    // A sur Save (état 0xE) ne ferme que la case ; la roue qui se ferme remet
                    // aussi la boîte de la fenêtre.
                    if self.field.state != 0xE {
                        text.set_box(MESSAGE_BOX);
                    }
                }
            }
            self.label = label;
        }
        // `AdvDirectorFrameDraw` : la secousse en cours (trajet n° 6 actif, la carte pas tout à
        // fait noire) pose la position du trajet n° 0 aux cases 0 à 3 ; arrêtée, elles gardent
        // leur dernier décalage `[CRA][code lu]`.
        let shake = &self.field.scene.bg_scroll;
        if shake.active && self.field.scene.portrait.darken.level != 0 {
            let (x, y) = shake.pixels();
            (0..4).for_each(|n| text.set_offset(n, x, y));
        }
        text.build_oam(&mut self.oam);
        self.draw_cursor();
    }

    /// Le curseur du texte, dans l'ordre du tour (ses images, sa place, sa séquence), puis son
    /// dessin en case 127 (`TextSysCursorDrawToOamManager` : sa cellule à sa place + celle de
    /// la page, s'il est à l'écran ; tuiles depuis `0x3F3`, palette 12) ; enfin le pas de son
    /// animation, après l'envoi de l'OAM.
    fn draw_cursor(&mut self) {
        let d = self.field.dialog.draws;
        if let Some(res) = d.cursor_res {
            let res = usize::from(res);
            load_cursor(&self.window, res, &mut self.obj_base, &mut self.palette);
            self.cursor.0 = res;
            self.cursor.1 = cursor_animation(&self.window, res, 0);
        }
        if let Some(pos) = d.cursor_pos {
            self.cursor.2 = pos;
        }
        if let Some(seq) = d.cursor_seq {
            self.cursor.1 = cursor_animation(&self.window, self.cursor.0, usize::from(seq));
        }
        let (res, anim, (px, py)) = &self.cursor;
        let p = anim.placement;
        // Pendant l'annonce d'une pièce obtenue, le curseur suit la petite fenêtre.
        let slide = match self.field.scene.part_get.window {
            Some(_) => self.field.scene.part_get.hofs,
            None => 0,
        };
        let (x, y) = (px + i32::from(p.x) - slide, py + i32::from(p.y));
        let oam = &mut self.oam;
        oam.begin(window_top::CURSOR_OAM, 1);
        let cells = &self.window.cursors[*res].cells.cells;
        if (-16..256).contains(&x)
            && (-16..192).contains(&y)
            && let Some(cell) = cells.get(usize::from(p.cell))
        {
            for obj in &cell.objs {
                let [a0, a1, a2] = obj.attributes;
                let tile = (a2 & 0x3FF) + window_top::CURSOR_TILE;
                oam.push_raw([
                    (a0 & 0xFF00) | ((y + obj.y()) as u16 & 0xFF),
                    (a1 & 0xFE00) | ((x + obj.x()) as u16 & 0x1FF),
                    (a2 & 0x0C00) | (tile & 0x3FF) | window_top::CURSOR_PALETTE << 12,
                    0,
                ]);
            }
        }
        oam.finish();
        self.cursor.1.tick();
    }

    /// L'OAM du haut du dernier tour (1 024 octets) : les chibis (cases 0 à 35), le menu (77 à
    /// 96, groupes affines 4 à 10), le reste caché.
    pub fn oam_bytes(&self) -> Vec<u8> {
        self.oam_bytes_with(&self.shown.oam)
    }

    /// Comme [`Self::oam_bytes`], avec les cases des chibis `chibis`.
    fn oam_bytes_with(&self, chibis: &[[u16; 3]]) -> Vec<u8> {
        self.oam_with(self.oam.clone(), chibis)
    }

    /// L'OAM `oam` (celle du tour, ou avec la roue glissée), les cases des chibis `chibis`.
    fn oam_with(&self, mut oam: Oam, chibis: &[[u16; 3]]) -> Vec<u8> {
        if !self.dive.loaded() {
            for (i, entry) in chibis.iter().enumerate() {
                oam.entries[i][..3].copy_from_slice(entry);
            }
        }
        oam.to_bytes()
    }

    /// Ce que les images intermédiaires glissent sur la carte (13.5) : la carte, la caméra et
    /// les chibis dessinés à ce tour.
    pub fn pose(&self) -> MapPose {
        MapPose {
            map: self.field.map,
            camera: self.camera,
            shown: self.field.shown.clone(),
            wheel: self.field.wheel,
            shown_wide: (self.wide_chibis.as_ref()).map_or_else(Vec::new, |(list, _)| list.clone()),
        }
    }

    /// L'écran du haut entre la pose `from` (le tour d'avant) et ce tour, au moment `t` (0 :
    /// `from`, 1 : ce tour) ; `None` sur une autre carte.
    ///
    /// Image : le décor défile et chaque personnage glisse entre ses deux places ; ce qu'il
    /// montre (son pas, son visage, les fenêtres) est celui de ce tour. Détail : un chibi est
    /// reconnu par son n° de sprite (s'il n'y en a qu'un) ; un saut de plus de [`MAP_JUMP`]
    /// pixels (un passage, la caméra posée ailleurs) ne glisse pas.
    pub fn top_between(&self, from: &MapPose, t: f32) -> Option<Vec<u8>> {
        if from.map != self.field.map {
            return None;
        }
        let slide = |a: (i32, i32), b: (i32, i32)| -> (i32, i32) {
            if (a.0 - b.0).abs() > MAP_JUMP || (a.1 - b.1).abs() > MAP_JUMP {
                return b;
            }
            let mix = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
            (mix(a.0, b.0), mix(a.1, b.1))
        };
        let camera = slide(from.camera, self.camera);
        // Les cases d'OAM `frame` des chibis `now` glissées depuis leurs places `then`.
        let glide = |frame: &ChibiFrame, now: &[Shown], then: &[Shown]| {
            let mut chibis = frame.oam.clone();
            for (case, &k) in chibis.iter_mut().zip(&frame.owners) {
                let now = now[k];
                let mut then = then.iter().filter(|s| s.sprite == now.sprite);
                let (Some(then), None) = (then.next(), then.next()) else {
                    continue;
                };
                let (x, y) = slide((then.x, then.y), (now.x, now.y));
                // Les places de l'OAM bouclent : y sur 8 bits, x sur 9.
                let y0 = i32::from(case[0] & 0xFF) + y - now.y;
                let x1 = i32::from(case[1] & 0x1FF) + x - now.x;
                case[0] = (case[0] & !0xFF) | (y0 as u16 & 0xFF);
                case[1] = (case[1] & !0x1FF) | (x1 as u16 & 0x1FF);
            }
            chibis
        };
        let chibis = glide(&self.shown, &self.field.shown, &from.shown);
        // La roue : son angle, son rayon et son échelle glissés (l'angle par le plus court
        // chemin ; plus d'un demi-tour : pas de glissement), le reste de ce tour.
        let mut oam = self.oam.clone();
        if let (Some(a), Some(b)) = (from.wheel, self.field.wheel) {
            let mix =
                |a: i32, b: i32| a.wrapping_add((b.wrapping_sub(a) as f32 * t).round() as i32);
            let turn = b.angle.wrapping_sub(a.angle);
            let pose = hadron_sim::adventure::WheelPose {
                angle: if turn.abs() < 0x80000 {
                    mix(a.angle, b.angle)
                } else {
                    b.angle
                },
                radius: mix(a.radius, b.radius),
                scale: mix(a.scale, b.scale),
                ..b
            };
            self.menu.draw_pose(&pose, &mut oam);
        }
        if self.wide && self.wide_chibis.is_some() {
            oam = self.centered_wheel(oam, camera.0);
        }
        let center = self.top_with(camera, self.oam_with(oam, &chibis));
        Some(match &self.wide_chibis {
            Some((list, frame)) if self.wide => {
                let chibis = glide(frame, list, &from.shown_wide);
                self.widen(camera, center, &chibis, &frame.tiles)
            }
            _ => center,
        })
    }

    /// La mémoire des sprites du haut du dernier tour (128 Kio).
    pub fn obj_vram(&self) -> Vec<u8> {
        let mut obj = self.obj_base.clone();
        if !self.dive.loaded() {
            obj[CHIBI_TILES_AT..CHIBI_TILES_AT + self.shown.tiles.len()]
                .copy_from_slice(&self.shown.tiles);
        }
        obj
    }

    /// La mémoire des fonds du haut du dernier tour (128 Kio).
    pub fn bg_vram(&self) -> &[u8] {
        &self.bg
    }

    /// Les palettes étendues des fonds du haut (`0x8000` octets).
    pub fn bg_ext(&self) -> &[u8] {
        &self.bg_ext
    }

    /// `BLDCNT` et `BLDALPHA` du haut après le dernier tour.
    pub fn blend_registers(&self) -> (u16, u16) {
        let p = &self.field.scene.portrait;
        if p.semi {
            // `G2x_SetBlendAlpha(…, 0, 0x3F, compteur, 16 − compteur)`.
            return (
                0x3F40,
                u16::from(p.counter) | u16::from(16 - p.counter.min(16)) << 8,
            );
        }
        if self.blend {
            (window_top::BLDCNT, window_top::BLDALPHA)
        } else {
            (0, map_top::BLDALPHA)
        }
    }

    /// La palette standard du haut (1 Kio : fonds, puis sprites).
    pub fn palette(&self) -> &[u8] {
        &self.palette
    }

    /// L'écran du haut du dernier tour, en RGBA (256 × 192), comme les captures de BizHawk.
    pub fn top(&self) -> Vec<u8> {
        self.top_with(self.camera, self.oam_bytes())
    }

    /// L'écran du haut montré : au large ([`Self::wide`], 13.5), [`WIDE`] pixels de large, la
    /// carte et ses chibis de chaque côté de l'écran du jeu (intact au milieu) ; sinon
    /// [`Self::top`].
    pub fn top_shown(&self) -> Vec<u8> {
        match &self.wide_chibis {
            Some((_, frame)) if self.wide => {
                let oam = self.centered_wheel(self.oam.clone(), self.camera.0);
                let center = self.top_with(self.camera, self.oam_with(oam, &self.shown.oam));
                self.widen(self.camera, center, &frame.oam, &frame.tiles)
            }
            _ => self.top(),
        }
    }

    /// Au large, l'écran du haut sans la petite fenêtre de l'annonce d'une pièce ni son texte : le
    /// fond de la fiche redessinée ([`crate::part_get::Announcer::wide_shots`]). `None` hors du
    /// large.
    pub fn top_behind_part(&self) -> Option<Vec<u8>> {
        let (_, frame) = self.wide_chibis.as_ref().filter(|_| self.wide)?;
        let mut registers = self.top_registers(self.camera);
        if self.field.scene.part_get.window.is_some() {
            map_window(&mut registers);
        }
        let mut oam = self.oam.clone();
        for entry in &mut oam.entries[menu_top::LABEL_OAM..menu_top::LABEL_OAM + TEXT_OAM_COUNT] {
            // Une case cachée (attribut 0, bits 8 et 9 : `10`).
            entry[0] = 0x0200;
        }
        let oam = self.oam_with(oam, &self.shown.oam);
        let center = self.draw_top(registers, &oam, &self.obj_vram());
        Some(self.widen(self.camera, center, &frame.oam, &frame.tiles))
    }

    /// Au large : l'OAM `oam` avec la roue (les cases du menu) et son étiquette (la dernière
    /// case du calque de texte) décalées pour tomber au milieu de l'image, pour la caméra
    /// `camera_x`. Seulement au dessin : l'état du jeu ne bouge pas.
    ///
    /// Image : près d'un bord de la carte, l'écran du jeu glisse vers ce bord dans l'image large
    /// ([`Self::wide_window`]) ; la roue, collée au milieu de l'écran du jeu, glissait avec. On la
    /// pousse d'autant dans l'autre sens (au plus 43 pixels : elle reste dans l'écran du jeu).
    fn centered_wheel(&self, mut oam: Oam, camera_x: i32) -> Oam {
        let dx = WIDE_MARGIN - self.wide_window(camera_x).1 as i32;
        if self.field.wheel.is_none() || dx == 0 {
            return oam;
        }
        let menu = menu_top::OAM_FIRST..menu_top::OAM_FIRST + menu_top::OAM_COUNT;
        for entry in &mut oam.entries[menu] {
            // L'abscisse : les 9 bits bas de l'attribut 1 (elle boucle sur 512).
            let x = (i32::from(entry[1] & 0x1FF) + dx) as u16 & 0x1FF;
            entry[1] = (entry[1] & !0x1FF) | x;
        }
        if self.label.is_some() {
            let mut text = self.text.clone();
            text.nudge_last(dx);
            text.build_oam(&mut oam);
        }
        oam
    }

    /// Au large : la colonne de la carte où commence l'image de [`WIDE`] pixels, et la place de
    /// l'écran du jeu dedans (0 à 2 × [`WIDE_MARGIN`]), pour la caméra `camera_x`.
    ///
    /// Image : une carte assez large garde l'image dans ses bornes (près d'un bord, l'écran du
    /// jeu glisse vers ce bord, comme le jeu fait pour le personnage) ; une carte plus étroite
    /// est centrée, et ce qui dépasse de ses bornes est l'image de la carte elle-même (EXP-078).
    fn wide_window(&self, camera_x: i32) -> (i32, usize) {
        let [min_x, _, max_x, _] = self.field.camera.bounds;
        let (w, width) = (WIDE as i32, max_x - min_x);
        let left = if width < w {
            min_x - (w - width) / 2
        } else {
            (camera_x - WIDE_MARGIN).clamp(min_x, max_x - w)
        };
        let off = (camera_x - left).clamp(0, 2 * WIDE_MARGIN);
        (camera_x - off, off as usize)
    }

    /// L'image au large autour de `center` (l'écran du jeu vu par la caméra `camera`) : à gauche
    /// et à droite, la carte et les chibis `chibis` (cases d'OAM, places comptées depuis l'écran
    /// du jeu, leurs tuiles `tiles`), dessinés par deux passes décalées du moteur du haut.
    ///
    /// Image : on photographie la carte une fois un peu à gauche, une fois un peu à droite, et
    /// on colle les deux bords autour de la photo du jeu. Ce qui appartient à l'écran du jeu
    /// (textes et fenêtres de BG0, roue, portraits, curseur) n'est que sur la photo du milieu ;
    /// les bandes de cinémascope, qui couvrent toute sa largeur, couvrent aussi les bords.
    fn widen(
        &self,
        camera: (i32, i32),
        center: Vec<u8>,
        chibis: &[[u16; 3]],
        tiles: &[u8],
    ) -> Vec<u8> {
        let (left, off) = self.wide_window(camera.0);
        // La seconde passe commence 87 pixels plus loin : sa colonne 255 (noire, la fenêtre 0
        // du jeu s'arrête avant) tombe hors de l'image.
        let right_shift = WIDE as i32 - 255;
        // Le volet (`WindowRect`) : dehors, rien (le noir). Les bords ne sont dehors que s'il
        // coupe l'écran en largeur ; au repos (tout l'écran, 0 à 255), écrit ou non, ils se
        // voient (une hauteur coupée, elle, s'applique aussi aux bords : mêmes registres).
        let scene = &self.field.scene;
        let [left_edge, _, right_edge, _] = scene.win_rect.pixels();
        let shut = scene.win_rect.written
            && !self.field.dialog.talk_windows
            && scene.part_get.window.is_none()
            && (left_edge > 0 || right_edge < 255);
        // Les côtés prolongés (réglage `map_edges`) : une copie de la mémoire des fonds où le plan
        // de la carte est appliqué ; l'écran du jeu, au milieu, garde la sienne.
        let edged = (self.edges.as_ref())
            .filter(|_| self.extend_edges)
            .map(|plan| {
                use hadron_assets::map_top::{HIGH_AT, LOW_AT};
                let mut bg = self.bg.clone();
                let (high, low) = bg.split_at_mut(LOW_AT);
                plan.apply(&mut high[HIGH_AT..HIGH_AT + 0x2000], &mut low[..0x2000]);
                bg
            });
        let bg = edged.as_deref().unwrap_or(&self.bg);
        let mut obj = self.obj_base.clone();
        let end = (CHIBI_TILES_AT + tiles.len()).min(obj.len());
        obj[CHIBI_TILES_AT..end].copy_from_slice(&tiles[..end - CHIBI_TILES_AT]);
        let band = |shift: i32| -> Vec<u8> {
            if shut {
                return [0, 0, 0, 0xFF].repeat(256 * 192);
            }
            let mut r = self.top_registers((left + shift, camera.1));
            // BG0 (textes, fenêtres) reste sur l'écran du jeu ; la fenêtre de l'annonce d'une
            // pièce aussi : les bords prennent la fenêtre de la carte.
            r.dispcnt &= !0x0100;
            if scene.part_get.window.is_some() {
                map_window(&mut r);
            }
            let mut oam = Oam::default();
            if !self.dive.loaded() {
                // Les places de l'OAM bouclent sur 9 bits : décaler modulo 512 suffit.
                let dx = off as i32 - shift;
                for (entry, c) in oam.entries.iter_mut().zip(chibis) {
                    entry[0] = c[0];
                    entry[1] = (c[1] & !0x1FF) | ((i32::from(c[1] & 0x1FF) + dx) as u16 & 0x1FF);
                    entry[2] = c[2];
                }
                if self.field.wheel.is_none() {
                    let cinesco = menu_top::OAM_FIRST..menu_top::OAM_FIRST + menu_top::OAM_COUNT;
                    oam.entries[cinesco.clone()].copy_from_slice(&self.oam.entries[cinesco]);
                }
            }
            self.draw_top_on(bg, r, &oam.to_bytes(), &obj)
        };
        let (l, r) = (band(0), band(right_shift));
        let mut out = Vec::with_capacity(WIDE * 192 * 4);
        for y in 0..192 {
            let row = |from: usize, to: usize| (y * 256 + from) * 4..(y * 256 + to) * 4;
            out.extend_from_slice(&l[row(0, off)]);
            out.extend_from_slice(&center[row(0, 255)]);
            out.extend_from_slice(&r[row(off + 255 - right_shift as usize, 255)]);
        }
        out
    }

    /// L'écran du haut avec la caméra `camera` et l'OAM `oam` (ceux du tour, ou glissés).
    fn top_with(&self, camera: (i32, i32), oam: Vec<u8>) -> Vec<u8> {
        self.draw_top(self.top_registers(camera), &oam, &self.obj_vram())
    }

    /// Les registres du moteur du haut pour la caméra `camera`.
    fn top_registers(&self, camera: (i32, i32)) -> Registers {
        let (sx, sy) = ((camera.0 as u16) & 0x1FF, (camera.1 as u16) & 0x1FF);
        let talk = self.field.dialog.talk_windows;
        let mosaic = self.field.scene.mosaic;
        // L'annonce d'une pièce obtenue : WIN0 suit la petite fenêtre, BG0 n'est montré que
        // dedans (ou nulle part), sur toute la hauteur (`AdvLowerPanelWindowUpdate`).
        let part = self.field.scene.part_get.window;
        let part_hofs = (self.field.scene.part_get.hofs as u16) & 0x1FF;
        // La secousse de la fenêtre : BG0 défile de (−x, −y) (`AdvCameraUpdate`).
        let (shake_x, shake_y) = self.field.scene.bg_scroll.pixels();
        let (sway_x, sway_y) = self.field.scene.map_scroll.pixels();
        let (bg0_h, bg0_v) = match part {
            Some(_) => (part_hofs, 0),
            None => ((-shake_x) as u16 & 0x1FF, (-shake_y) as u16 & 0x1FF),
        };
        // `WindowRect` (`WinRectAnimStep`) : WIN0 = le rectangle, dedans tous les plans (aucun
        // sous 3 pixels), dehors aucun (le noir) `[CRA][code lu ; CONFIRMÉ EXP-073]` (image
        // 15 011 : le volet de la classe).
        let rect = &self.field.scene.win_rect;
        let rect = (rect.written && !talk && part.is_none()).then(|| rect.pixels());
        let registers = Registers {
            // BG3 (la mer, sous un sol opaque) ne se voit pas (EXP-065, partie c3) : éteint. BG0
            // porte la fenêtre du message (Save, EXP-067).
            // Avec une carte posée par `set_map`, la mer est allumée comme dans le jeu.
            dispcnt: map_top::DISPCNT & 0xC0B1_FFF7 & if self.sea.is_some() { !0 } else { !0x0800 },
            bgcnt: [
                map_top::BG0_CONTROL,
                map_top::BG1_CONTROL,
                map_top::BG2_CONTROL,
                map_top::BG3_CONTROL,
            ]
            .map(|c| c | if mosaic.backgrounds { 0x40 } else { 0 }),
            mosaic: mosaic.register,
            // La mer (BG3) : le décalage de `Bg3AutoScroll` en plus (`AdvCameraUpdate`).
            // Les fonds 1 et 2 : le tangage de la carte en plus (trajets n° 1 et 2).
            hofs: [
                bg0_h,
                (i32::from(sx) + sway_x) as u16 & 0x1FF,
                (i32::from(sx) + sway_x) as u16 & 0x1FF,
                (i32::from(sx) + self.field.scene.sea_draw_x) as u16 & 0x1FF,
            ],
            vofs: [
                bg0_v,
                (i32::from(sy) + sway_y) as u16 & 0x1FF,
                (i32::from(sy) + sway_y) as u16 & 0x1FF,
                sy,
            ],
            // Après une réplique, la fenêtre 0 couvre toutes les lignes et rien n'est caché
            // dehors (`AdvScriptCmdTalk`) : la dernière colonne et la dernière ligne se voient.
            win_h: [
                match (part, rect) {
                    (Some(((l, r), _)), _) => ((l << 8) | r) as u16,
                    (None, Some([l, _, r, _])) => ((l << 8) | r) as u16,
                    (None, None) => map_top::WIN0H,
                },
                0,
            ],
            win_v: [
                match rect {
                    Some([_, t, _, b]) => ((t << 8) | b) as u16,
                    None if talk || part.is_some() => 0x00C0,
                    None => map_top::WIN0V,
                },
                0,
            ],
            winin: match (part, rect) {
                (Some((_, false)), _) => 0x3F3E,
                (None, Some([l, t, r, b])) if r - l < 3 || b - t < 3 => 0x3F20,
                _ => map_top::WININ,
            },
            winout: match part {
                Some(_) => 0x003E,
                None if talk => 0x003F,
                None => map_top::WINOUT,
            },
            bldcnt: if self.blend { window_top::BLDCNT } else { 0 },
            bldalpha: if self.blend {
                window_top::BLDALPHA
            } else {
                map_top::BLDALPHA
            },
            master_bright: crate::system_scene::master_bright(self.brightness[1]),
            ..Registers::default()
        };
        if self.dive.started() {
            self.dive.registers(registers)
        } else {
            registers
        }
    }

    /// L'écran du haut que dessine le moteur avec `registers`, l'OAM `oam` et la mémoire des
    /// sprites `obj`.
    fn draw_top(&self, registers: Registers, oam: &[u8], obj: &[u8]) -> Vec<u8> {
        self.draw_top_on(&self.bg, registers, oam, obj)
    }

    /// Le même, avec la mémoire des fonds `bg` (celle des côtés prolongés, au large).
    fn draw_top_on(&self, bg: &[u8], registers: Registers, oam: &[u8], obj: &[u8]) -> Vec<u8> {
        Engine {
            unit: Unit::B,
            enabled: true,
            registers,
            memory: Memory {
                palette: &self.palette,
                oam,
                bg_vram: bg,
                obj_vram: obj,
                bg_ext_palettes: &self.bg_ext,
                obj_ext_palettes: &self.obj_ext,
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// La fiche montre-t-elle un Robo ?
    pub fn has_robo(&self) -> bool {
        self.robo.is_some()
    }

    /// Pose le Robo de la fiche (`hadron_client::garage_robo::ShownRobo`), peint une fois :
    /// il ne bouge pas sur la carte (EXP-065, partie e2a).
    pub fn show_robo(&mut self, robo: &mut ShownRobo) {
        let list = crate::part_get::adventure(robo.draw_list());
        self.robo = Some(robo.render_list(&list));
    }

    /// L'écran du bas du dernier tour, en RGBA (256 × 192) : la fiche, et le Robo en 3D sur
    /// BG0 s'il a été donné et que le panneau a été chargé la variable 0x1B non nulle (sinon
    /// BG0 éteint).
    pub fn bottom(&self) -> Vec<u8> {
        self.bottom_shot().0
    }

    /// Comme [`Self::bottom`], avec la recette haute définition de l'écran (13.5).
    pub fn bottom_shot(&self) -> (Vec<u8>, crate::hd::Recipe) {
        let oam = self.lower.oam.to_bytes();
        let registers = Registers {
            dispcnt: if self.robo.is_some() && self.panel_stage != 0 {
                panel_bottom::DISPCNT
            } else {
                panel_bottom::DISPCNT & !0x0100
            },
            bgcnt: panel_bottom::BG_CONTROL,
            master_bright: crate::system_scene::master_bright(self.brightness[0]),
            hofs: [0, self.panel_bg1_hofs, 0, 0],
            ..Registers::default()
        };
        let engine = Engine {
            unit: Unit::A,
            enabled: true,
            registers,
            memory: Memory {
                palette: &self.lower.palette,
                oam: &oam,
                bg_vram: &self.lower.bg,
                obj_vram: &self.lower.obj,
                bg_ext_palettes: &self.lower.bg_ext,
                obj_ext_palettes: &[],
            },
            layer3d: None,
        };
        crate::hd::shot(engine, self.robo.as_ref())
    }
}

/// La carte de travail de la fenêtre envoyée vers la carte de BG0 (`QueueVramCopy(0x18, …)`),
/// sur les cases `range`. Une fonction libre : elle ne prête que les deux champs qu'elle touche.
fn send_window_map(map: &[u16], bg: &mut [u8], range: std::ops::Range<usize>) {
    for k in range {
        let at = window_top::MAP_AT + 2 * k;
        bg[at..at + 2].copy_from_slice(&map[k].to_le_bytes());
    }
}

/// `Rgb555Lerp32(a, b, n)` : chaque canal, en virgule fixe sur 8 bits, `b + ((a − b) / 32) × n`
/// (division tronquée vers zéro) ; `n` = 32 donne presque `a`, 0 donne `b`.
pub(crate) fn rgb555_lerp(a: u16, b: u16, n: i32) -> u16 {
    [0, 5, 10].iter().fold(0, |out, &shift| {
        let ca = i32::from((a >> shift) & 0x1F) << 8;
        let cb = i32::from((b >> shift) & 0x1F) << 8;
        let v = (n * ((ca - cb) / 32) + cb) >> 8;
        out | ((v as u16) << shift)
    })
}

/// `TextCurLoadCursorRes(res)` : les tuiles du curseur dans la mémoire des sprites, sa palette
/// dans la palette 12 des sprites.
fn load_cursor(window: &MessageWindowArt, res: usize, obj: &mut [u8], palette: &mut [u8]) {
    let art = &window.cursors[res];
    let at = window_top::CURSOR_TILES_AT;
    let end = (at + art.tiles.len()).min(obj.len());
    obj[at..end].copy_from_slice(&art.tiles[..end - at]);
    for (k, c) in art.palette.iter().enumerate() {
        let at = 0x200 + 32 * usize::from(window_top::CURSOR_PALETTE) + 2 * k;
        palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
    }
}

/// `TextCurSetCursorAnimSeq(seq)` : la séquence depuis sa première page, allumée ; elle avance
/// de 2,0 par tour (`AnimCellStep(…, 0x2000)` à la vitesse 1,0).
fn cursor_animation(window: &MessageWindowArt, res: usize, seq: usize) -> CellAnimation {
    let mut anim = CellAnimation::new(&window.cursors[res].sequences[seq]);
    anim.start(0x2000);
    anim
}

/// `AdvMenuIconsResetPalettes` : les 7 premières palettes standard des sprites du haut.
fn put_icon_palettes(palette: &mut [u8], art: &hadron_assets::MainMenuArt, enabled: [bool; 7]) {
    for (k, c) in art.icon_palettes(enabled).iter().enumerate() {
        palette[0x200 + 2 * k..0x200 + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
    }
}
