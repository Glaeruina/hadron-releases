//! L'écran Battle Data dans le client (EXP-067, Battle Data, partie d) : la logique de
//! `hadron_sim::parts_viewer::BattleDataScreen` et le dessin des deux écrans, comme le jeu.
//!
//! Image : comme Items, la simulation dit ce qui a changé à chaque tour (liste redessinée,
//! onglet ou fiche changés) et la scène refait les gestes du jeu sur sa mémoire vidéo : la fiche
//! de joueur réécrite, la case de la liste fermée puis rouverte, le curseur et les cellules.
//!
//! Fiche : `docs/re/systems/parts-viewer.md` (mode pièces).

use hadron_assets::{
    AssetError, BattleDataBottomArt, InfoObjArt, ItemRow, ItemsTopArt, PlayRecord, StageBackground,
    ViewerObjArt,
};
use hadron_formats::Font;
use hadron_rom::Rom;
use hadron_sim::part_view::{
    Framing, Part, PartView, Turntable, arena_framing, body_framing, legs_framing, part_framing,
};
use hadron_sim::parts_viewer::{BattleDataScreen, TAB_GENRES, Tour};

use crate::hud2d::Oam;
use crate::items_scene::{
    bottom_registers, bottom_text, type_description, write_part_text_with_icons,
};
use crate::part_view::{PartViewLook, TableLook, robo_names};
use crate::system_scene::master_bright;
use crate::text_layer::{TextBox, TextLayer};
use crate::viewer_top::{self, ViewerTop};

/// La fiche de joueur sur l'écran du haut (`PartsViewerDrawPlayerInfo`) : les cases, dans
/// l'ordre où le jeu les ouvre `[CRA][code lu]`.
pub mod player_info {
    use super::TextBox;
    const fn area(x: i32, y: i32, width: u32) -> TextBox {
        TextBox {
            x,
            y,
            width,
            height: 0x10,
        }
    }
    pub const WINS_LABEL: TextBox = area(0x84, 0x23, 0x60);
    pub const LOSSES_LABEL: TextBox = area(0x84, 0x2F, 0x60);
    pub const WINS_COLON: TextBox = area(0xB4, 0x23, 0x60);
    pub const LOSSES_COLON: TextBox = area(0xB4, 0x2F, 0x60);
    pub const TIMES_USED: TextBox = area(0xF, 0x49, 0x48);
    pub const SHEET: TextBox = area(0x28, 0x29, 0x50);
    pub const WINS: TextBox = area(0xC4, 0x24, 0x60);
    pub const LOSSES: TextBox = area(0xC4, 0x30, 0x60);
    /// L'encre des textes de la fiche `[CRA][CONFIRMÉ EXP-067]`.
    pub const INK: u8 = 8;
}

/// Ce que l'écran Battle Data lit dans la ROM (en plus de ce qu'Items lit).
#[derive(Clone)]
pub struct BattleDataArt {
    pub font: Font,
    pub colors: [u16; 32],
    pub obj: ViewerObjArt,
    pub top: ItemsTopArt,
    pub bottom: BattleDataBottomArt,
    pub info_obj: InfoObjArt,
    /// Les icônes en ligne des noms.
    pub icons: Vec<u8>,
    /// Les textes communs (`msg_system`) : les noms des trois fiches (`0x16` à `0x18`),
    /// *Wins* (`0x19`), *Losses* (`0x1A`), *Times Used* (`0x1B`).
    pub sheets: [String; 3],
    pub wins: String,
    pub losses: String,
    pub times_used: String,
    /// La valeur de la ligne « NO DATA » : le rang d'`item_nd` dans le catalogue des objets
    /// (`PartInfoGetByName(0xE, 0, "item_nd")`).
    pub no_data: i32,
}

impl BattleDataArt {
    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        let items = crate::items_scene::ItemsArt::load(rom)?;
        let path = "msg/msg_system.cbmg";
        let messages = hadron_formats::read_messages(&hadron_assets::plain_file(rom, path)?)
            .map_err(|source| AssetError::Format {
                path: path.to_owned(),
                source,
            })?;
        let text = |n: usize| messages.get(n).map(|m| m.text.clone()).unwrap_or_default();
        Ok(Self {
            font: items.font,
            colors: items.colors,
            obj: items.obj,
            top: hadron_assets::load_battle_data_top(rom)?,
            bottom: hadron_assets::load_battle_data_bottom(rom)?,
            info_obj: items.info_obj,
            icons: hadron_assets::load_text_icons(rom)?,
            sheets: [text(0x16), text(0x17), text(0x18)],
            wins: text(0x19),
            losses: text(0x1A),
            times_used: text(0x1B),
            no_data: hadron_assets::catalog_line(rom, 0xE, "item_nd").map_or(0, |k| k as i32),
        })
    }
}

/// La liste d'un onglet : ses lignes (catalogue) ; les trois fiches de résultats ; le fond de
/// chaque arène de la liste (décodés au lancement, ADR-0008).
#[derive(Clone, Debug)]
pub struct BattleDataContent {
    pub rows: [Vec<ItemRow>; 6],
    pub records: [PlayRecord; 3],
    pub arenas: Vec<StageBackground>,
    /// Les valeurs du panneau de chaque ligne, lues dans sa fiche `perform` : corps `+0x2A`,
    /// `+0x2C`, `+0x2E`, `+0x30` (les 4 jauges), `+0x32` (l'attaque chargée), `+0x28` (le style) ;
    /// gun, bombe, pod `+0x20` à `+0x28` (les 5 jauges) ; rien pour les jambes et les arènes.
    pub stats: [Vec<[i32; 6]>; 6],
    /// Le présentoir de chaque ligne (`hadron_sim::part_view`).
    pub setups: [Vec<RowSetup>; 6],
}

/// Ce que le présentoir montre pour une ligne : les fiches du Robo d'exposition, les tailles de
/// ses modèles (la lecture par tranches), le cadrage de la caméra ; pour une arène, sa fiche et
/// les bornes du balancement.
#[derive(Clone, Debug)]
pub struct RowSetup {
    pub names: [String; 5],
    pub sizes: [u32; 5],
    pub framing: Framing,
    pub stage: String,
    pub bounds: (i16, i16),
}

/// La taille du corps `body` (`perform/body +0x24`).
fn body_size(rom: &Rom, body: &str) -> Result<i32, AssetError> {
    let sheet = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin"))?;
    Ok(sheet
        .get(0x24..0x28)
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])))
}

/// La taille compressée du modèle « hi » de la fiche `sheet` de la pièce `part`.
fn model_size(rom: &Rom, part: Part, sheet: &str) -> Result<u32, AssetError> {
    use hadron_assets::PartKind;
    let path = match part {
        Part::Body => hadron_assets::hi_body_model_path(rom, sheet)?,
        Part::Gun => hadron_assets::hi_part_model_path(rom, PartKind::Gun, sheet)?,
        Part::Bomb => hadron_assets::hi_part_model_path(rom, PartKind::Bomb, sheet)?,
        Part::Pod => hadron_assets::hi_part_model_path(rom, PartKind::Pod, sheet)?,
        Part::Legs => hadron_assets::hi_part_model_path(rom, PartKind::Legs, sheet)?,
    };
    Ok(rom.file(&path).map_or(0, |f| f.data.len() as u32))
}

/// Les réglages du présentoir de chaque ligne de `rows` `[CRA][CONFIRMÉ EXP-067]` : le Robo
/// d'exposition du gun, de la bombe et du pod est toujours `SP_05` dans la pose du genre,
/// d'où trois points visés seulement (`PartViewLook::joint_target`).
fn row_setups(rom: &Rom, rows: &[Vec<ItemRow>; 6]) -> anyhow::Result<[Vec<RowSetup>; 6]> {
    let empty = robo_names(Part::Body, "SP_05");
    let shown = PartViewLook::load(rom, [&empty[0], &empty[1], &empty[2], &empty[3], &empty[4]])?;
    let robo_size = body_size(rom, "SP_05")?;
    let mut out: [Vec<RowSetup>; 6] = Default::default();
    for (tab, list) in rows.iter().enumerate() {
        for row in list {
            let setup = match Part::of_screen(TAB_GENRES[tab]) {
                Some(part) => {
                    let names = robo_names(part, &row.file);
                    let mut sizes = [0; 5];
                    for p in Part::ALL {
                        sizes[p as usize] = model_size(rom, p, &names[p as usize])?;
                    }
                    let framing = match part {
                        Part::Body => body_framing(body_size(rom, &row.file)?),
                        Part::Legs => legs_framing(robo_size),
                        _ => part_framing(
                            part,
                            shown.joint_target(part, part.pose()).unwrap_or([0; 3]),
                        ),
                    };
                    RowSetup {
                        names,
                        sizes,
                        framing,
                        stage: String::new(),
                        bounds: (0, 0),
                    }
                }
                None => {
                    let sheet =
                        hadron_assets::plain_file(rom, &format!("perform/stage/{}.bin", row.file))?;
                    let half = |at: usize| sheet.get(at..at + 2).map_or([0; 2], |b| [b[0], b[1]]);
                    RowSetup {
                        names: empty.clone(),
                        sizes: [0; 5],
                        framing: arena_framing(),
                        stage: row.file.clone(),
                        bounds: Turntable::bounds_of(
                            u16::from_le_bytes(half(0x168)),
                            i16::from_le_bytes(half(0x16A)),
                        ),
                    }
                }
            };
            out[tab].push(setup);
        }
    }
    Ok(out)
}

/// Les valeurs du panneau de chaque ligne de `rows`, lues dans sa fiche `perform`.
fn row_stats(rom: &Rom, rows: &[Vec<ItemRow>; 6]) -> Result<[Vec<[i32; 6]>; 6], AssetError> {
    let mut stats: [Vec<[i32; 6]>; 6] = Default::default();
    for (tab, (folder, at)) in SHEETS.iter().enumerate() {
        stats[tab] = rows[tab]
            .iter()
            .map(|r| {
                let path = format!("perform/{folder}/{}.bin", r.file);
                let sheet = hadron_assets::plain_file(rom, &path)?;
                let word = |a: usize| {
                    sheet
                        .get(a..a + 2)
                        .map_or(0, |b| i32::from(i16::from_le_bytes([b[0], b[1]])))
                };
                Ok(at.map(word))
            })
            .collect::<Result<_, AssetError>>()?;
    }
    Ok(stats)
}

/// Toutes les pièces des cinq genres et toutes les arènes, comme une liste de Battle Data où
/// tout serait débloqué (l'annonce d'une pièce obtenue, EXP-073 ; d'une arène, AJ6) : lignes,
/// valeurs du panneau, présentoirs.
#[derive(Clone, Debug)]
pub struct AllParts {
    pub rows: [Vec<ItemRow>; 6],
    pub stats: [Vec<[i32; 6]>; 6],
    pub setups: [Vec<RowSetup>; 6],
}

impl AllParts {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        let mut rows: [Vec<ItemRow>; 6] = Default::default();
        for (k, genre) in TAB_GENRES.iter().enumerate() {
            rows[k] = hadron_assets::catalog_rows(rom, *genre, &[0x0F; 0x100])?;
        }
        Ok(Self {
            stats: row_stats(rom, &rows)?,
            setups: row_setups(rom, &rows)?,
            rows,
        })
    }

    /// L'onglet et le rang de la pièce de genre `genre` (5, 8 à 12) au fichier `file`.
    pub fn find(&self, genre: u32, file: &str) -> Option<(usize, usize)> {
        let tab = TAB_GENRES.iter().position(|&g| g == genre)?;
        let row = self.rows[tab].iter().position(|r| r.file == file)?;
        Some((tab, row))
    }
}

/// Les dossiers des fiches de chaque onglet, et la place des valeurs du panneau.
const SHEETS: [(&str, [usize; 6]); 4] = [
    ("body", [0x2A, 0x2C, 0x2E, 0x30, 0x32, 0x28]),
    ("gun", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
    ("bomb", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
    ("pod", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
];

/// Les lignes des six onglets d'après la partie `game`, les drapeaux de chaque genre passés par
/// `owned`.
fn rows_where(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
    owned: impl Fn(&[u8]) -> Vec<u8>,
) -> anyhow::Result<[Vec<ItemRow>; 6]> {
    let mut rows: [Vec<ItemRow>; 6] = Default::default();
    for (k, genre) in TAB_GENRES.iter().enumerate() {
        let flags = owned(hadron_assets::part_flags(game, *genre));
        rows[k] = hadron_assets::catalog_rows(rom, *genre, &flags)?;
    }
    Ok(rows)
}

/// Les lignes des six onglets : les pièces possédées de la partie `game`.
pub fn owned_rows(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
) -> anyhow::Result<[Vec<ItemRow>; 6]> {
    rows_where(rom, game, <[u8]>::to_vec)
}

impl BattleDataContent {
    /// Les lignes et les fiches de la partie `game` (bloc E600 `records`), les drapeaux de
    /// chaque genre passés par `owned` (le déblocage des relevés).
    pub fn read(
        rom: &Rom,
        game: &hadron_formats::GameBlock,
        records: Option<&[u8]>,
        owned: impl Fn(&[u8]) -> Vec<u8>,
    ) -> anyhow::Result<Self> {
        let rows = rows_where(rom, game, owned)?;
        Self::from_rows(rom, game, records, rows)
    }

    /// Les trois fiches de résultats relues dans la partie.
    pub fn read_records(&mut self, game: &hadron_formats::GameBlock, records: Option<&[u8]>) {
        self.records = std::array::from_fn(|s| PlayRecord::read(game, records, s));
    }

    /// Les lignes `rows` données (la boutique de pièces : ses rayons, 12.4 jour 2), avec les
    /// fiches de résultats de la partie `game` : valeurs du panneau, fonds des arènes,
    /// présentoirs.
    pub fn from_rows(
        rom: &Rom,
        game: &hadron_formats::GameBlock,
        records: Option<&[u8]>,
        rows: [Vec<ItemRow>; 6],
    ) -> anyhow::Result<Self> {
        let stats = row_stats(rom, &rows)?;
        let arenas = rows[5]
            .iter()
            .map(|r| hadron_assets::load_stage_background(rom, &r.file))
            .collect::<Result<_, _>>()?;
        let setups = row_setups(rom, &rows)?;
        Ok(Self {
            rows,
            records: std::array::from_fn(|s| PlayRecord::read(game, records, s)),
            arenas,
            stats,
            setups,
        })
    }

    /// Le nombre de lignes de chaque onglet.
    pub fn counts(&self) -> [i32; 6] {
        std::array::from_fn(|k| self.rows[k].len() as i32)
    }
}

/// La mémoire 2D de l'écran du bas (moteur A) que la scène écrit : les fonds (64 Kio), les
/// palettes standard (fonds puis sprites), les sprites (128 Kio), leurs palettes étendues, l'OAM,
/// le système de texte et la description qui s'écrit.
#[derive(Clone)]
pub struct BattleDataBottom {
    pub bg: Vec<u8>,
    pub palette: Vec<u8>,
    pub obj: Vec<u8>,
    pub obj_ext: Vec<u8>,
    pub oam: Oam,
    pub text: TextLayer,
    description: String,
    typed: usize,
    /// L'onglet dont les fonds sont posés.
    back_tab: Option<usize>,
    panel: Panel,
    /// `BG0CNT` à `BG3CNT` (ceux d'Items ; l'annonce d'une pièce change BG1).
    pub bg_control: [u16; 4],
    /// La boîte de texte (BG3) cachée : l'écran des dioramas (`GarageInfoBg3ShowForScreen`).
    pub hide_bg3: bool,
}

/// Le panneau de l'écran d'informations (`GarageInfoSprites*`) `[CRA][code lu]` : l'icône du
/// genre (cellules 16 couleurs 0 à 3, en (8, 32) : corps, gun, bombe, pod), les 5 jauges (en
/// (`0x4C`, `0x24` + `0x12` × i), case = niveau + 4, un cran par tour vers la cible),
/// l'étiquette du style (cellule 256 couleurs style + 8, en (`0xC4`, 16) : corps), le badge
/// (cellule 256 couleurs du genre, en (16, 16)) ; priorité 1, décalages de caractère 448 (16
/// couleurs, palette de la cellule) et 600 (256 couleurs, palette étendue 14).
pub mod panel {
    pub const ICON_AT: (i32, i32) = (8, 0x20);
    pub const GAUGE_X: i32 = 0x4C;
    pub const GAUGE_Y: i32 = 0x24;
    pub const GAUGE_STEP_Y: i32 = 0x12;
    pub const TAG_AT: (i32, i32) = (0xC4, 0x10);
    pub const BADGE_AT: (i32, i32) = (0x10, 0x10);
    /// La case du badge de chaque onglet (choisie par `HubSceneOpenScreen`).
    pub const BADGE: [usize; 6] = [0, 1, 2, 3, 4, 6];
    pub const CHAR_16: u16 = 448;
    pub const CHAR_256: u16 = 600;
    pub const PRIORITY: u16 = 1;
    pub const PALETTE_256: u16 = 14;
    /// Le gestionnaire d'OAM du panneau (`+0x18A4`) : les cases avant celles du texte.
    pub const OAM: (usize, usize) = (0, 0x20);
}

/// Une jauge (`SpriteObj` : `+0x2C` case, `+0x30` niveau, `+0x34` cible, `+0x38` pas ; bit 3
/// des drapeaux : en mouvement ; bit 2 : montrée).
#[derive(Clone, Copy, Debug, Default)]
struct Gauge {
    shown: bool,
    moving: bool,
    cell: i32,
    level: i32,
    target: i32,
    step: i32,
}

/// Les sprites du panneau (aussi celui de la liste du Garage, EXP-067 G2).
#[derive(Clone, Debug, Default)]
pub struct Panel {
    icon: Option<usize>,
    gauges: [Gauge; 5],
    tag: Option<usize>,
    badge: Option<usize>,
}

impl Panel {
    /// `GarageInfoPanelShow(1)` : le badge (sa case) et l'icône du genre (corps, gun, bombe,
    /// pod).
    pub fn open(&mut self, badge: usize, icon: Option<usize>) {
        self.badge = Some(badge);
        self.icon = icon;
    }

    /// `GarageInfoGaugesRefresh` : les jauges montrées (`shown`), puis leurs cibles : les
    /// `count` premières valeurs de `values` (un cran par tour vers chacune), et la 5ᵉ case
    /// fixe `fifth` (l'attaque chargée d'un corps) ; sans valeurs, rien ne bouge.
    pub fn gauges(
        &mut self,
        shown: bool,
        values: Option<[i32; 6]>,
        count: usize,
        fifth: Option<i32>,
    ) {
        for g in &mut self.gauges {
            g.shown = shown;
            g.moving = false;
        }
        if let (true, Some(values)) = (shown, values) {
            for (k, g) in self.gauges.iter_mut().take(count).enumerate() {
                g.moving = true;
                g.step = if values[k] < g.cell - 4 { -1 } else { 1 };
                g.target = values[k];
            }
            if let Some(cell) = fifth {
                self.gauges[4].cell = cell;
            }
        }
    }

    /// `GarageInfoGaugesClear` : toutes les jauges vides (case 4, niveau 0).
    pub fn clear_gauges(&mut self) {
        for g in &mut self.gauges {
            g.cell = 4;
            g.level = 0;
        }
    }

    /// `GarageInfoTagShow` : l'étiquette du style (corps), ou aucune.
    pub fn set_tag(&mut self, tag: Option<usize>) {
        self.tag = tag;
    }

    /// `GarageInfoGaugesAnimate` puis `GarageInfoSpritesDraw` : l'icône, les jauges,
    /// l'étiquette, le badge, dans le gestionnaire d'OAM du panneau.
    pub fn step_draw(&mut self, info: &hadron_assets::InfoObjArt, oam: &mut Oam) {
        self.step();
        self.draw(info, oam);
    }

    /// `GarageInfoGaugesAnimate` : chaque jauge en mouvement glisse d'un cran vers sa cible.
    pub fn step(&mut self) {
        for g in &mut self.gauges {
            if g.moving {
                g.level += g.step;
                if (g.step < 0 && g.level <= g.target) || (g.step >= 0 && g.level >= g.target) {
                    g.level = g.target;
                    g.moving = false;
                }
                g.cell = g.level + 4;
            }
        }
    }

    /// `GarageInfoSpritesDraw` : l'icône, les jauges, l'étiquette, le badge.
    pub fn draw(&self, info: &hadron_assets::InfoObjArt, oam: &mut Oam) {
        let p = self;
        let mut draws: Vec<(bool, i32, (i32, i32))> = Vec::new();
        if let Some(c) = p.icon {
            draws.push((false, c as i32, panel::ICON_AT));
        }
        for (k, g) in p.gauges.iter().enumerate() {
            if g.shown {
                let y = panel::GAUGE_Y + panel::GAUGE_STEP_Y * k as i32;
                draws.push((false, g.cell, (panel::GAUGE_X, y)));
            }
        }
        if let Some(c) = p.tag {
            draws.push((true, c as i32, panel::TAG_AT));
        }
        if let Some(c) = p.badge {
            draws.push((true, c as i32, panel::BADGE_AT));
        }
        oam.begin(panel::OAM.0, panel::OAM.1);
        for (wide, cell, (x, y)) in draws {
            let bank = if wide {
                &info.cells_256
            } else {
                &info.cells_16
            };
            let Some(cell) = bank.cells.get(cell as usize) else {
                continue;
            };
            let first = oam.next_free();
            oam.draw_cell(cell, x, y);
            let end = oam.next_free();
            for entry in &mut oam.entries[first..end] {
                let tile = entry[2] & 0x3FF;
                entry[2] = if wide {
                    (tile + panel::CHAR_256) | panel::PRIORITY << 10 | panel::PALETTE_256 << 12
                } else {
                    (tile + panel::CHAR_16) | panel::PRIORITY << 10 | (entry[2] & 0xF000)
                };
            }
        }
        oam.finish();
    }
}

impl BattleDataBottom {
    /// Le bas vide : les sprites du panneau et les couleurs du texte posés, l'OAM cachée.
    pub fn new(art: &BattleDataArt) -> Self {
        let mut bottom = BattleDataBottom {
            bg: vec![0; 0x10000],
            palette: vec![0; 0x400],
            obj: vec![0; 0x20000],
            obj_ext: vec![0; 0x2000],
            oam: Oam::default(),
            text: TextLayer::new(
                bottom_text::FIRST_OAM,
                bottom_text::OAM_COUNT,
                bottom_text::FIRST_TILE,
                bottom_text::PALETTE,
            ),
            description: String::new(),
            typed: 0,
            back_tab: None,
            panel: Panel::default(),
            bg_control: bottom_registers::BG_CONTROL,
            hide_bg3: false,
        };
        art.info_obj
            .place(&mut bottom.obj, &mut bottom.palette, &mut bottom.obj_ext);
        for (k, c) in art.colors.iter().enumerate() {
            let at = 0x200 + 32 * usize::from(bottom_text::PALETTE) + 2 * k;
            bottom.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        for entry in &mut bottom.oam.entries {
            entry[..3].fill(0x00C0);
        }
        bottom
    }

    /// La pièce de l'onglet `tab` montrée (`opened` : à l'ouverture de l'onglet), ses valeurs
    /// `stats`, son nom et sa description : le panneau, les fonds si l'onglet change, le texte.
    pub fn show(
        &mut self,
        art: &BattleDataArt,
        tab: usize,
        opened: bool,
        stats: Option<[i32; 6]>,
        (name, description): (&str, &str),
    ) {
        let panel = &mut self.panel;
        if opened {
            // `HubSceneStepScreen` cache le panneau (`GarageInfoPanelShow(0)`), puis
            // `HubSceneOpenScreen` le montre : le badge du genre, l'icône (corps, gun, bombe,
            // pod).
            panel.open(panel::BADGE[tab], (tab < 4).then_some(tab));
        }
        // `GarageInfoGaugesShow(1)` (`GarageInfoGaugesRefresh`) et `GarageInfoTagShow(1)`.
        let count = if tab == 0 { 4 } else { 5 };
        // La cinquième case du corps : son attaque chargée (`+0x32` + 15), fixe.
        let fifth = stats.filter(|_| tab == 0).map(|v| v[4] + 0xF);
        panel.gauges(tab < 4, stats, count, fifth);
        panel.set_tag(match (tab, stats) {
            (0, Some(values)) => Some((values[5] + 8) as usize),
            _ => None,
        });
        // Le fond d'une arène vient avec sa tâche (`TurntableJobLoadBg`, [`BattleDataScene::tour`]) ;
        // celui du socle tout de suite (`MenuModelLoadPartsDiorama` dans `HubSceneOpenScreen`).
        if tab != 5 && self.back_tab.is_none_or(|t| t == 5) {
            art.bottom.place_back(&mut self.bg, &mut self.palette);
        }
        art.bottom.place_panel(
            &mut self.bg,
            &mut self.palette,
            PANEL_CATEGORY[tab],
            PANEL_VARIANT,
        );
        self.back_tab = Some(tab);
        write_part_text_with_icons(&mut self.text, &mut self.obj, &art.font, &art.icons, name);
        self.description = description.to_owned();
        self.typed = 0;
    }

    /// L'écran 13, un diorama (`HubSceneOpenScreen` : `GarageInfoPanelShow(1, 2, 5, 1)`) : le
    /// badge en case 5, la plaque de catégorie 2 et son nom `name`, la boîte de texte (BG3)
    /// cachée, ni icône, ni jauges, ni description ; son fond vient avec sa tâche.
    pub fn show_diorama(&mut self, art: &BattleDataArt, name: &str) {
        self.panel.open(5, None);
        self.panel.gauges(false, None, 5, None);
        self.panel.set_tag(None);
        art.bottom
            .place_panel(&mut self.bg, &mut self.palette, 2, 1);
        self.back_tab = None;
        self.hide_bg3 = true;
        write_part_text_with_icons(&mut self.text, &mut self.obj, &art.font, &art.icons, name);
        self.description.clear();
        self.typed = 0;
    }

    /// `GarageInfoSpritesSetup` (une ouverture sans écran précédent, `HubSceneOpenScreenFresh`) :
    /// les sprites du panneau refaits, les jauges à 0 (`GarageInfoGaugesInit`) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073 : boutique de pièces, rayons rouverts]`.
    pub fn fresh_panel(&mut self) {
        self.panel.clear_gauges();
    }

    /// `GarageInfoGaugesAnimate` puis `GarageInfoSpritesDraw` : l'icône, les jauges,
    /// l'étiquette, le badge, dans le gestionnaire d'OAM du panneau.
    pub fn panel_step(&mut self, art: &BattleDataArt) {
        self.panel.step_draw(&art.info_obj, &mut self.oam);
    }

    /// Les lettres de la description déjà écrites.
    pub fn typed(&self) -> usize {
        self.typed
    }

    /// La description est-elle encore en train de s'écrire ?
    pub fn typing(&self) -> bool {
        self.typed < self.description.chars().count()
    }

    /// Le reste de la description écrit d'un coup au prochain pas (`TextPrintf` interrompu) ;
    /// rend le nombre de lettres qui restaient.
    pub fn type_rest(&mut self) -> usize {
        let length = self.description.chars().count();
        let left = length.saturating_sub(self.typed);
        self.typed = self
            .typed
            .max(length.saturating_sub(crate::items_scene::bottom_text::TYPED_PER_TOUR));
        left
    }

    /// La fin du tour : trois lettres de plus de la description, puis l'OAM du texte.
    pub fn type_step(&mut self, art: &BattleDataArt) {
        type_description(
            &mut self.text,
            &mut self.obj,
            &art.font,
            &self.description,
            &mut self.typed,
        );
        self.text.build_oam(&mut self.oam);
    }

    /// L'écran du bas en RGBA (256 × 192), comme les captures de BizHawk, avec la luminosité
    /// `brightness`, BG1 décalé de `bg1_x` pixels et la 3D `layer3d` (BG0) ; les registres du
    /// moteur A sont ceux d'Items (relevés).
    pub fn image(
        &self,
        brightness: i32,
        bg1_x: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use hadron_raster::engine2d::{Affine, Engine, Memory, Registers, Unit};
        let oam = self.oam.to_bytes();
        let identity = Affine {
            pa: 0x100,
            pd: 0x100,
            ..Affine::default()
        };
        let mut hofs = [0u16; 4];
        hofs[1] = bg1_x as u16;
        let engine = Engine {
            unit: Unit::A,
            enabled: true,
            registers: Registers {
                dispcnt: if self.hide_bg3 {
                    bottom_registers::DISPCNT & !0x0800
                } else {
                    bottom_registers::DISPCNT
                },
                bgcnt: self.bg_control,
                hofs,
                affine: [identity, identity],
                bldcnt: bottom_registers::BLDCNT,
                bldalpha: bottom_registers::BLDALPHA,
                master_bright: master_bright(brightness),
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.bg,
                obj_vram: &self.obj,
                bg_ext_palettes: &[],
                obj_ext_palettes: &self.obj_ext,
            },
            layer3d: None,
        };
        crate::hd::shot(engine, layer3d)
    }
}

/// La catégorie de la plaque (BG2) de chaque onglet (`GarageInfoBg2ShowForCategory` : 0 corps,
/// 1 gun, 2 jambes) et la variante de la palette du panneau `[CRA][CONFIRMÉ EXP-067]`.
pub const PANEL_CATEGORY: [usize; 6] = [0, 1, 1, 1, 2, 2];
pub const PANEL_VARIANT: usize = 0;

/// L'écran Battle Data : la logique et ce que le client en dessine.
pub struct BattleDataScene {
    pub screen: BattleDataScreen,
    pub top: ViewerTop,
    pub bottom: BattleDataBottom,
    /// Le présentoir du bas (Robo d'exposition, plateau tournant), et la ligne qu'il montre
    /// (onglet, rang).
    pub view: PartView,
    pub shown: (usize, usize),
    /// Le présentoir et la ligne montrée au moment du dessin 3D (`HubSceneUpdate`, au début du
    /// tour) : avant un changement de pièce ou d'onglet du même tour, l'ancien est encore
    /// dessiné.
    pub view_drawn: PartView,
    pub shown_drawn: (usize, usize),
    pub content: BattleDataContent,
    art: BattleDataArt,
    /// Les lignes de l'onglet et de la fiche courants, telles que la liste les écrit.
    names: Vec<String>,
    /// La luminosité que le dernier tour a écrite dans le registre de l'écran du haut, puis
    /// du bas.
    brightness: i32,
    bottom_brightness: i32,
}

impl BattleDataScene {
    /// L'écran ouvert sur les corps et la fiche *Story* (fondus d'entrée depuis le blanc si
    /// `white`) : la fiche de joueur écrite, la liste ouverte.
    pub fn new(content: BattleDataContent, art: &BattleDataArt, white: bool) -> Self {
        let screen = BattleDataScreen::new(content.counts(), art.no_data, white);
        let top = ViewerTop::new(
            viewer_top::PARTS,
            &art.top,
            &art.colors,
            &art.obj,
            &art.font,
        );
        let bottom = BattleDataBottom::new(art);
        let mut scene = Self {
            screen,
            top,
            bottom,
            view: PartView::default(),
            shown: (0, 0),
            view_drawn: PartView::default(),
            shown_drawn: (0, 0),
            content,
            art: art.clone(),
            names: Vec::new(),
            brightness: -16,
            bottom_brightness: -16,
        };
        // `PartsViewerMain(0)` : la fiche écrite deux fois (chaque fois après une case ouverte
        // puis refermée par `TextSlotCloseAll` : sans effet ici), puis la liste ouverte.
        scene.write_player_info();
        scene.write_player_info();
        scene.open_list();
        scene.top.text.build_oam(&mut scene.top.memory.oam);
        // La première montre (`HubSceneOpenScreenFresh`) : les fonds, le panneau, le texte.
        scene.show(scene.screen.selected, true);
        scene.bottom.text.build_oam(&mut scene.bottom.oam);
        scene
    }

    /// La montre de la ligne `row` de l'onglet : les fonds du bas si l'onglet ou l'arène change
    /// (`DioramaBgLoad`, le fond de l'arène, la plaque et la palette du panneau), puis le texte
    /// de la pièce (`GarageInfoWritePartText`).
    // décision : les fonds sont posés au tour de la montre ; le jeu les copie par sa file de tâches
    // (l'arène) et au VBlank (copies différées de la console, non imitées) : le minutage se juge
    // sur les captures (d2d).
    // La ligne « NO DATA » (un onglet vide) n'arrive jamais : une partie possède toujours une
    // pièce de chaque onglet (`no_tab_of_battle_data_can_be_empty`).
    fn show(&mut self, row: i32, opened: bool) {
        let tab = self.screen.tab;
        // Le présentoir (`HubSceneOpenScreen`, `HubSceneSwapShownPart`).
        if let Some(s) = self.content.setups[tab].get(row as usize) {
            self.shown = (tab, row as usize);
            match (Part::of_screen(TAB_GENRES[tab]), opened) {
                (None, true) => self.view.open_arena(s.bounds),
                (None, false) => self.view.swap_arena(s.bounds),
                (Some(part), true) => self.view.open(part, s.sizes, s.framing),
                (Some(part), false) => self.view.swap(part, s.sizes[part as usize], s.framing),
            }
        }
        let stats = self.content.stats[tab].get(row as usize).copied();
        let (name, description) = self.content.rows[tab]
            .get(row as usize)
            .map(|r| (r.name.clone(), r.description.clone()))
            .unwrap_or_default();
        self.bottom
            .show(&self.art, tab, opened, stats, (&name, &description));
    }

    /// `PartsViewerDrawPlayerInfo` : toutes les cases fermées, puis les libellés, les « : »,
    /// *Times Used*, le nom de la fiche centré, les victoires et les défaites (`%4d`).
    fn write_player_info(&mut self) {
        use player_info::*;
        while self.top.text.close_last() {}
        let record = &self.content.records[self.screen.sheet];
        let art = &self.art;
        let lines = [
            (WINS_LABEL, art.wins.clone()),
            (LOSSES_LABEL, art.losses.clone()),
            (WINS_COLON, ":".to_owned()),
            (LOSSES_COLON, ":".to_owned()),
            (TIMES_USED, art.times_used.clone()),
            (SHEET, format!("\u{8}CT{}", art.sheets[self.screen.sheet])),
            (WINS, format!("{:4}", record.wins())),
            (LOSSES, format!("{:4}", record.losses())),
        ];
        for (area, line) in lines {
            self.top.write(area, &line, INK);
        }
    }

    /// `PartsViewerBuildPartList` puis `ListMenuOpen` : les lignes de l'onglet (le nom, puis
    /// *Times Used* de la fiche calé à droite, `\x08RA\x084-%3d`), le curseur devant la
    /// ligne du curseur.
    fn open_list(&mut self) {
        let genre = self.screen.genre();
        let record = &self.content.records[self.screen.sheet];
        let rows = &self.content.rows[self.screen.tab];
        self.names = if rows.is_empty() {
            vec!["NO DATA".to_owned()]
        } else {
            rows.iter()
                .map(|r| {
                    format!(
                        "{}\u{8}RA\u{8}4-{:3}",
                        r.name,
                        record.times_used(genre, r.line)
                    )
                })
                .collect()
        };
        self.top
            .draw_rows(&self.screen.list, &self.names, &self.art.icons);
        self.top.place_cursor(&self.screen.list);
    }

    /// L'écran du haut du dernier tour en RGBA (256 × 192), comme les captures de BizHawk.
    pub fn top_image(&self) -> Vec<u8> {
        self.top.image(self.brightness)
    }

    /// `GarageInfoGaugesAnimate` puis `GarageInfoSpritesDraw` : l'icône, les jauges,
    /// l'étiquette, le badge, dans le gestionnaire d'OAM du panneau.
    fn panel_step(&mut self) {
        self.bottom.panel_step(&self.art);
    }

    /// Les fiches du Robo d'exposition et l'arène de la ligne montrée au moment du dessin 3D.
    pub fn shown_setup(&self) -> Option<&RowSetup> {
        self.content.setups[self.shown_drawn.0].get(self.shown_drawn.1)
    }

    /// Le fond de l'arène n° `row` sur BG1 (`TurntableJobLoadBg`).
    fn place_arena_back(&mut self, row: usize) {
        if let Some(back) = self.content.arenas.get(row) {
            let colors: Vec<u8> = back.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
            let bottom = &mut self.bottom;
            hadron_assets::place_back(
                &mut bottom.bg,
                &mut bottom.palette,
                &back.tiles,
                &back.map,
                &colors,
            );
        }
    }

    /// L'écran du bas du dernier tour en RGBA (256 × 192), comme les captures de BizHawk, avec
    /// la 3D `layer3d` (BG0) ; BG1 défile avec le plateau tournant (`TurntableScrollBg`).
    pub fn bottom_image(
        &self,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        self.bottom
            .image(self.bottom_brightness, self.view.table.bg_scroll(), layer3d)
    }

    /// La luminosité de l'écran du haut (−16 à +16), celle du registre.
    pub fn brightness(&self) -> i32 {
        self.brightness
    }

    /// La luminosité de l'écran du bas (−16 à +16), celle du registre (le fondu 0).
    pub fn bottom_brightness(&self) -> i32 {
        self.bottom_brightness
    }

    /// Un tour, qui a duré `frames` images (`FramesSinceLastTick`) : la logique, les gestes du
    /// texte qu'elle demande, la couleur qui pulse, puis le dessin (`PartsViewerFrameEnd`).
    pub fn tour(&mut self, held: u16, pressed: u16, frames: i32) -> Tour {
        // `HubSceneUpdate`, au début du tour : le présentoir (sa file, la caméra, la 3D ; le son
        // 23 d'une pièce animée prête), les jauges avancent, puis le panneau est versé.
        let presenter = self.view.tour(frames);
        let ready = presenter.sound;
        if presenter.ran == Some((hadron_sim::part_view::Job::TableBg, true)) {
            self.place_arena_back(self.shown.1);
        }
        self.view_drawn = self.view.clone();
        self.shown_drawn = self.shown;
        self.panel_step();
        let fading = self.screen.fades.iter().any(|f| f.active);
        let listed = !fading && !self.screen.exiting && self.screen.exit_code >= 0;
        let before = self.screen.fades;
        let sheet = self.screen.sheet;
        // Le pas de la liste d'abord : ses lignes redessinées avant un changement d'onglet.
        let mut tour = self.screen.tour(held, pressed);
        if ready {
            tour.sounds.insert(0, PART_READY_SOUND);
        }
        // `ScreenFadeStep` écrit le registre avec le niveau d'avant son pas, et 0 au tour qui
        // finit une entrée (comme System) ; le fondu 1 mène l'écran du haut.
        let register = |k: usize| {
            let after = self.screen.fades[k];
            if before[k].active && !after.active && !after.out {
                0
            } else {
                before[k].brightness()
            }
        };
        self.brightness = register(1);
        self.bottom_brightness = register(0);
        if self.screen.list.redrawn {
            // `ListMenuUpdate` : un pas de haut ou bas redessine les lignes.
            self.top.text.close_last();
            self.top
                .draw_rows(&self.screen.list, &self.names, &self.art.icons);
        }
        if listed && !tour.rebuilt {
            self.top.place_cursor(&self.screen.list);
        }
        if tour.rebuilt {
            // `ListMenuHideCursorClearText` (la case de la liste fermée), la fiche réécrite
            // pour R, puis la nouvelle liste.
            self.top.text.close_last();
            if self.screen.sheet != sheet {
                self.write_player_info();
            }
            self.open_list();
        }
        if let Some(row) = tour.shown {
            self.show(row, tour.stepped);
        }
        self.top.pulse_tick(frames);
        // `PartsViewerFrameEnd` : le texte du bas, puis le haut.
        self.bottom.type_step(&self.art);
        self.top.draw_frame(&self.screen.list, self.screen.tab);
        tour
    }
}

/// Le son de la pièce animée prête (`EndRoboPartsMarkReady`).
pub(crate) const PART_READY_SOUND: u8 = 23;

/// La 3D du bas de Battle Data, préparée au démarrage (ADR-0008) : le Robo d'exposition de
/// chaque ligne et l'arène de chaque ligne des arènes ; le rastériseur.
pub struct BattleDataPainter {
    robos: std::collections::HashMap<[String; 5], PartViewLook>,
    tables: std::collections::HashMap<String, TableLook>,
    renderer: hadron_raster::render::Renderer,
}

impl BattleDataPainter {
    /// Tous les modèles que la liste de `content` peut montrer.
    pub fn load(rom: &Rom, content: &BattleDataContent) -> anyhow::Result<Self> {
        let mut painter = Self {
            robos: Default::default(),
            tables: Default::default(),
            renderer: hadron_raster::render::Renderer::new(),
        };
        painter.extend(rom, content)?;
        Ok(painter)
    }

    /// Les modèles de `content` qui manquent encore.
    pub fn extend(&mut self, rom: &Rom, content: &BattleDataContent) -> anyhow::Result<()> {
        let Self { robos, tables, .. } = self;
        for s in content.setups.iter().flatten() {
            if !s.stage.is_empty() {
                if !tables.contains_key(&s.stage) {
                    tables.insert(s.stage.clone(), TableLook::load(rom, &s.stage)?);
                }
            } else if !robos.contains_key(&s.names) {
                let n = &s.names;
                let look = PartViewLook::load(rom, [&n[0], &n[1], &n[2], &n[3], &n[4]])?;
                robos.insert(s.names.clone(), look);
            }
        }
        Ok(())
    }

    /// Les polygones du bas au tour de `scene` : le plateau s'il est actif, sinon le socle et
    /// le Robo d'exposition de la ligne montrée.
    pub fn draw_list(&self, scene: &BattleDataScene) -> Option<crate::software::DrawList> {
        self.draw_list_of(&scene.view_drawn, scene.shown_setup()?)
    }

    /// Les polygones du présentoir `view` montrant la ligne réglée par `setup`.
    pub fn draw_list_of(
        &self,
        view: &PartView,
        setup: &RowSetup,
    ) -> Option<crate::software::DrawList> {
        if view.table.flags & 4 != 0 {
            Some(self.tables.get(&setup.stage)?.draw_list(view))
        } else {
            Some(self.robos.get(&setup.names)?.draw_list(view))
        }
    }

    /// La couche 3D du bas au tour de `scene`.
    pub fn paint(&mut self, scene: &BattleDataScene) -> Option<crate::hd::Painted> {
        let setup = scene.shown_setup()?.clone();
        self.paint_view(&scene.view_drawn, &setup)
    }

    /// La couche 3D du présentoir `view` montrant la ligne réglée par `setup`.
    pub fn paint_view(&mut self, view: &PartView, setup: &RowSetup) -> Option<crate::hd::Painted> {
        let list = self.draw_list_of(view, setup)?;
        if view.table.flags & 4 != 0 {
            Some(
                self.tables
                    .get(&setup.stage)?
                    .render(&mut self.renderer, &list),
            )
        } else {
            Some(
                self.robos
                    .get(&setup.names)?
                    .render(&mut self.renderer, &list),
            )
        }
    }
}

/// Une séance de Battle Data menée tour par tour dans le client : la scène, et les deux images
/// de chaque tour (EXP-067, Battle Data, partie e).
///
/// La puce 3D montre le dessin d'un tour deux images après la prise d'effet de son échange (au
/// retour de balayage de son image, ou de la suivante s'il tombe après la ligne 192), la 2D
/// deux images après la fin d'image du tour `[CRA][CONFIRMÉ EXP-067]`. La séance ne connaît pas
/// la ligne de balayage : elle suppose l'échange avant la ligne 192 (le cas courant), d'où la
/// 3D d'un tour une image avant sa 2D : pendant la première image d'un tour, la 2D est encore
/// celle du tour d'avant et la 3D déjà la nouvelle.
pub struct BattleDataSession {
    pub scene: BattleDataScene,
    /// La 3D du dernier tour, et les deux images (haut, bas) : la première, puis la seconde.
    layer: Option<crate::hd::Painted>,
    images: [crate::garage_scene::Shots; 2],
    /// Au large (13.6, maquette D1) : le fond de l'écran du bas, le cadrage du moment (il glisse
    /// d'un onglet à l'autre avec la caméra du jeu), et l'écran de ce tour, fait à la première
    /// demande.
    showcase: std::cell::RefCell<crate::shop_wide::ShowcaseBack>,
    framing: crate::shop_wide::Window,
    /// La ligne de l'arène que suit le cadrage.
    framed_arena: Option<usize>,
    wide: std::cell::OnceCell<crate::garage_scene::Shots>,
    /// Le HUD au large est choisi : la première image du tour, pour les écrans de la DS, n'est pas
    /// préparée.
    pub only_wide: bool,
}

impl BattleDataSession {
    /// La séance ouverte sur la scène `scene` (sa mise en place faite).
    pub fn new(scene: BattleDataScene, painter: &mut BattleDataPainter) -> Self {
        let mut session = Self {
            scene,
            layer: None,
            images: Default::default(),
            showcase: Default::default(),
            framing: crate::shop_wide::RECORD_PARTS,
            framed_arena: None,
            wide: Default::default(),
            only_wide: false,
        };
        session.layer = painter.paint(&session.scene);
        let shown = session.current();
        session.images = [shown.clone(), shown];
        session
    }

    /// Les deux écrans du dernier tour, avec sa 3D.
    fn current(&self) -> crate::garage_scene::Shots {
        let (bottom, hd) = self.scene.bottom_image(self.layer.as_ref());
        ((self.scene.top_image(), bottom), [None, hd])
    }

    /// Un tour, avec les touches tenues et appuyées et les images qu'il a duré.
    pub fn tour(
        &mut self,
        held: u16,
        pressed: u16,
        frames: i32,
        painter: &mut BattleDataPainter,
    ) -> Tour {
        // La 2D du tour d'avant, gardée pour la première image de celui-ci.
        let top = self.scene.top_image();
        let bottom = self.scene.bottom.clone();
        let (brightness, scroll) = (
            self.scene.bottom_brightness(),
            self.scene.view.table.bg_scroll(),
        );
        let tour = self.scene.tour(held, pressed, frames);
        let layer = painter.paint(&self.scene);
        // Une 3D vide prend effet comme une autre (contrairement à Items) `[CRA][CONFIRMÉ
        // EXP-067]`.
        let early = (!self.only_wide).then(|| bottom.image(brightness, scroll, layer.as_ref()));
        self.layer = layer;
        self.images[1] = self.current();
        self.images[0] = match early {
            Some((early, early_hd)) => ((top, early), [None, early_hd]),
            None => self.images[1].clone(),
        };
        self.wide = Default::default();
        self.follow_framing(painter);
        tour
    }

    /// Le cadrage au large de ce tour : d'un Robo à l'autre, il glisse avec la caméra ; une arène
    /// prend le sien à son premier dessin (la vitrine se vide avant).
    fn follow_framing(&mut self, painter: &BattleDataPainter) {
        use crate::shop_wide::{RECORD_LEGS, RECORD_LOW, RECORD_PARTS, record_arena};
        let (tab, row) = self.scene.shown_drawn;
        if tab == 5 {
            if self.framed_arena != Some(row)
                && self.scene.view_drawn.table.flags & 4 != 0
                && let Some(list) = painter.draw_list(&self.scene)
                && let Some(seen) = crate::items_scene::seen_box(&list)
            {
                self.framing = record_arena(seen);
                self.framed_arena = Some(row);
            }
            return;
        }
        let to = match tab {
            4 => RECORD_LEGS,
            2 | 3 => RECORD_LOW,
            _ => RECORD_PARTS,
        };
        self.framing = match self.framed_arena.take() {
            Some(_) => to,
            None => self.framing.toward(&to, 0.35),
        };
    }

    /// Battle Data au large, sous son HUD (13.6, maquette D1) : la pièce ou l'arène sur toute la
    /// largeur, à droite de la liste.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        self.wide.get_or_init(|| self.wide_shot()).clone()
    }

    fn wide_shot(&self) -> crate::garage_scene::Shots {
        let ((_, bottom), recipes) = &self.images[1];
        let b = &self.scene.bottom;
        let scroll = self.scene.view.table.bg_scroll() as u16;
        let mut showcase = self.showcase.borrow_mut();
        let back = showcase.shown(&b.bg, &b.palette, b.bg_control, scroll, 512);
        let model = recipes[1].as_ref().map(|r| &r.scene);
        let bright = self.scene.bottom_brightness();
        let (top, recipe) = crate::shop_wide::shot(&[], &self.framing, &back, model, bright);
        ((top, bottom.clone()), [recipe, None])
    }

    /// Ce que le HUD au large montre de ce tour.
    pub fn hud_values(&self) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{GAUGES, PartCard, RecordsValues};
        let scene = &self.scene;
        let (screen, content, art) = (&scene.screen, &scene.content, &scene.art);
        let (tab, line) = (screen.tab, screen.list.cursor.max(0) as usize);
        let record = &content.records[screen.sheet];
        let row = content.rows[tab].get(line);
        let stats = content.stats[tab].get(line);
        // L'attaque chargée et le style : d'un corps seulement.
        let word = |at: usize| {
            let values = stats.filter(|_| tab == 0)?;
            usize::try_from(values[at]).ok()
        };
        let gauges = GAUGES.get(tab).map_or(0, |g| g.len());
        crate::garage_hud::GarageHudValues {
            records: Some(RecordsValues {
                tab,
                sheet: art.sheets[screen.sheet].clone(),
                wins: (art.wins.clone(), record.wins()),
                losses: (art.losses.clone(), record.losses()),
                used: art.times_used.clone(),
                rows: (content.rows[tab].iter())
                    .map(|r| (r.name.clone(), record.times_used(screen.genre(), r.line)))
                    .collect(),
                line,
                card: PartCard {
                    name: row.map(|r| r.name.clone()).unwrap_or_default(),
                    style: word(5),
                    charge: word(4),
                    gauges: stats.map_or(Vec::new(), |v| v[..gauges].to_vec()),
                    description: row.map(|r| r.description.clone()).unwrap_or_default(),
                },
            }),
            light: 1.0 - scene.bottom_brightness().unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (RGBA, 256 × 192) de la première image du dernier tour (`first`), ou de
    /// la seconde.
    pub fn images(&self, first: bool) -> (Vec<u8>, Vec<u8>) {
        self.images[usize::from(!first)].0.clone()
    }

    /// Les recettes haute définition (haut, bas) des écrans de [`Self::images`] (13.5).
    pub fn hd_images(&self, first: bool) -> crate::hd::Recipes {
        self.images[usize::from(!first)].1.clone()
    }
}
