//! La boutique de dioramas dans le client (12.4, jour 2, EXP-073) : la logique
//! `hadron_sim::shop::items::ItemShop` et le dessin de l'écran du haut (moteur B : la grille de
//! huit boîtes, le curseur, la question, le texte) `[CRA][code lu ; CONFIRMÉ états 2D et
//! captures, traces/shop/boutique-dioramas/]`.
//!
//! Image : une vitrine de magasin vue de face, deux étagères de quatre boîtes ; la simulation dit
//! quelle case est montrée et où en est l'achat, ici on refait chaque tour les gestes de dessin
//! du jeu dans son ordre (`ItemShopDraw`) : chaque cellule posée prend la case d'OAM suivante.
//!
//! Le moteur B : BG0 le fond vert qui défile en diagonale, BG1 le cadre des étagères mélangé à
//! moitié, les sprites (`Cell0` : cases d'OAM 0 à 0x40, `CellsToOam(…, 0, 0x41, …)`) et le texte
//! (`TextSysCreateBitmapMode(…, 1, 0x42, 0x3E, 0x10000, 0xF, …)` : cases 0x42 à 0x7F, tuiles dès
//! `0x11000`, palette 15).

use hadron_assets::{ItemRow, ItemShopArt};
use hadron_formats::{Cell, Font};
use hadron_raster::engine2d::{Registers, Unit};
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::item_view::{ItemScene, ItemSetup};
use hadron_sim::part_view::PartView;
use hadron_sim::shop::items::{BOXES, ItemShop};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::EngineMemory;
use crate::hud2d::Oam;
use crate::items_scene::{ItemsArt, ItemsBottom, type_description, write_part_text};
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};

/// Les registres du moteur B, relevés (`traces/shop/boutique-dioramas-probe/`, image 801).
mod registers {
    pub const DISPCNT: u32 = 0x0021_1310;
    pub const BGCNT: [u16; 4] = [0x0087, 0x0396, 0x0195, 0x0394];
    pub const BLD: (u16, u16) = (0x0142, 0x0808);
}

/// Les places de la mémoire des fonds (relevées) : le fond vert (tuiles en `0x4000`, carte en
/// 0), le cadre (tuiles en `0x14000`, carte en `0x1800`).
mod vram {
    pub const BACK_TILES: usize = 0x4000;
    pub const BACK_MAP: usize = 0;
    pub const FRAME_TILES: usize = 0x14000;
    pub const FRAME_MAP: usize = 0x1800;
}

const CELLS_OAM: (usize, usize) = (0, 0x41);
/// Le badge de l'écran des dioramas (`GarageInfoBadgeShow(1, 5)`).
const DIORAMA_BADGE: usize = 5;
const TEXT_OAM: (usize, usize) = (0x42, 0x3E);
const TEXT_TILE: usize = 0x11000 / 128;
const TEXT_PALETTE: u16 = 15;
const INK: u8 = 8;

/// La couleur qui pulse (`PalColorPulseTick(+0x16, 0x18, 0x1E, +0x14)`) : les couleurs 12 à 15
/// de la palette des sprites (octet `0x18`).
const PULSE_AT: usize = 0x18;

/// Les places des huit cases (`0x021563E0`, `0x021563E8`), les mêmes pour le curseur.
const BOX_X: [i32; BOXES] = [45, 100, 155, 210, 45, 100, 155, 210];
const BOX_Y: [i32; BOXES] = [55, 55, 55, 55, 105, 105, 105, 105];

/// Les cases du texte (`TextSetBox`).
const MESSAGE_BOX: TextBox = TextBox {
    x: 0xC,
    y: 0x90,
    width: 0x80,
    height: 0x20,
};
const COST_BOX: TextBox = TextBox {
    x: 0xAF,
    y: 0x91,
    width: 0x48,
    height: 0x20,
};
const CASH_BOX: TextBox = TextBox {
    x: 0xAF,
    y: 0xA2,
    width: 0x48,
    height: 0x20,
};

/// Le bas (moteur A), relevé (image 801) : celui d'Items (`HubScene`), BG2 éteint (pas de
/// plaque du nom), la carte de BG1 en 256 × 256.
mod lower {
    pub const DISPCNT: u32 = 0x8021_1B19;
    pub const BG_CONTROL: [u16; 4] = [0x3882, 0x1D83, 0x1F8D, 0x5C0C];
    /// `bg0_down` : tuiles au bloc 0, carte en `0xE800`, palette en 0.
    pub const BACK_TILES: usize = 0;
    pub const BACK_MAP: usize = 0xE800;
    /// `GarageInfoQueuePaletteVariant` en mode 1 : la variante 1 de `bg_m_ex` (`0x100` octets
    /// depuis `0x300`) en `0x100`, après la palette du fond.
    pub const PANEL_PALETTE: (usize, usize, usize) = (0x300, 0x100, 0x100);
}

/// Un diorama du catalogue, pour la vitrine.
pub struct DioramaEntry {
    pub file: String,
    pub row: Option<ItemRow>,
    pub frame: (i32, i32),
    pub back: Option<hadron_assets::GarageBottomArt>,
}

impl DioramaEntry {
    /// Le diorama `file`, sa ligne prise dans `rows` (le catalogue du genre 13).
    pub fn load(rom: &hadron_rom::Rom, rows: &[ItemRow], file: String) -> Self {
        let sheet = hadron_assets::plain_file(rom, &format!("perform/diorama/{file}.bin"));
        let w = |b: &[u8], at: usize| {
            b.get(at..at + 4)
                .map_or(0, |v| i32::from_le_bytes([v[0], v[1], v[2], v[3]]))
        };
        let frame = sheet.map_or((0, 0), |b| (w(&b, 0x1F4), w(&b, 0x1F8)));
        Self {
            row: rows.iter().find(|r| r.file == file).cloned(),
            back: hadron_assets::load_garage_bottom(rom, &file).ok(),
            frame,
            file,
        }
    }
}

/// Ce que la boutique lit dans la ROM.
pub struct ItemShopArtSet {
    pub art: ItemShopArt,
    /// L'écran du bas d'Items (fonds du panneau, police et ses couleurs).
    pub items: ItemsArt,
    /// Les cinq boîtes (`ITM20` à `ITM24`, genres de boîte 1 à 5) : leur ligne du catalogue
    /// (nom, description) et les réglages de leur objet.
    pub boxes: Vec<(ItemRow, ItemSetup)>,
    /// Les longueurs des animations de l'effet d'ouverture (`OPEN_EFF`).
    pub effect_lengths: [Option<u16>; 4],
    /// Le catalogue des dioramas (genre 13) : fichier, ligne (nom, description), cadrage
    /// (distance et hauteur de la fiche `perform/diorama`, `+0x1F4`, `+0x1F8`), fond du bas.
    pub dioramas: Vec<DioramaEntry>,
    pub font: Font,
    /// Les messages de `msg_system`, développés (`CommonMsgGetText(1, n)`).
    pub system: Vec<String>,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
}

impl ItemShopArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let system =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?
                .iter()
                .map(|m| hadron_assets::expand_message_codes(&m.raw))
                .collect();
        let catalog = hadron_assets::catalog_rows(rom, 0xE, &[0x0F; 0x100])?;
        let boxes = (0..5)
            .map(|k| {
                let file = format!("ITM2{k}");
                let row = catalog
                    .iter()
                    .find(|r| r.file == file)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("{file} absent du catalogue"))?;
                let setup = hadron_assets::load_item(rom, &file)?.setup();
                Ok((row, setup))
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Self {
            items: ItemsArt::load(rom)?,
            boxes,
            effect_lengths: hadron_assets::load_open_effect(rom)?.lengths(),
            dioramas: {
                let rows = hadron_assets::catalog_rows(rom, 0xD, &[0x0F; 0x100])?;
                hadron_assets::diorama_files(rom)
                    .into_iter()
                    .map(|file| DioramaEntry::load(rom, &rows, file))
                    .collect()
            },
            art: hadron_assets::load_item_shop_art(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            system,
            font_colors: hadron_formats::read_palette(&hadron_assets::plain_file(
                rom,
                "msg/font.lz/font.NCLR",
            )?)?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect(),
        })
    }
}

/// La boutique en cours.
pub struct ItemShopScene {
    pub shop: ItemShop,
    pub top: EngineMemory,
    text: TextLayer,
    anims: Vec<CellAnimation>,
    /// Le défilement du fond vert (flottants `+0x553C`, `+0x5540`), et celui que montrent les
    /// registres (`SetBgScrollB` range la valeur, écrite au retour de balayage suivant).
    scroll: (f32, f32),
    shown_scroll: (f32, f32),
    /// La couleur qui pulse : quatre couleurs, la phase, les couleurs en attente du VBlank.
    pulse: [u16; 4],
    phase: i32,
    queued_pulse: Option<[u16; 4]>,
    /// L'OAM de ce tour, posée au début du tour suivant (`ItemShopVBlankStep`).
    pending_oam: Option<Oam>,
    /// La durée relue après `FrameStart`, celle de la couleur qui pulse.
    real_frames: u8,
    /// L'écran du bas : la mémoire du moteur A, son OAM du tour en attente, la vitrine (la
    /// boîte en 3D).
    pub lower: ItemsBottom,
    lower_oam: Option<Oam>,
    pub object: ItemScene,
    /// La luminosité A que montre l'écran au début du tour : celle d'avant le pas du fondu
    /// (`ItemShopFadeStep`, après `FrameStart`).
    bright_a_shown: i8,
    /// Le registre de la luminosité A : la dernière valeur écrite, par la boutique (ses fondus)
    /// ou par la vitrine (les fondus de l'ouverture, l'éclair).
    register_a: i8,
    /// La frappe de la description à finir d'un coup au tour suivant.
    fast: bool,
    /// Le diorama révélé (`BoxOpenSkip`) : la maquette menée par le présentoir des pièces, et
    /// la ligne du catalogue montrée ; le genre de la boîte ouverte.
    pub dio: PartView,
    pub revealed: Option<usize>,
    /// Le défilement de BG1 du bas demandé par la rotation de la maquette, écrit au début du
    /// tour suivant.
    pending_bg1_x: Option<u16>,
    opened_kind: u8,
    drawn: String,
}

impl ItemShopScene {
    /// La boutique ouverte (`ItemShopInit`) : le fond vert et le cadre posés, les cellules
    /// créées, la police en palette 15.
    pub fn new(set: &ItemShopArtSet, shop: ItemShop) -> Self {
        let art = &set.art;
        let mut top = EngineMemory::new(0x20000);
        put(&mut top.bg, vram::BACK_TILES, &art.back_tiles);
        put(&mut top.bg, vram::BACK_MAP, &art.back_map);
        put(&mut top.bg, vram::FRAME_TILES, &art.frame_tiles);
        put(&mut top.bg, vram::FRAME_MAP, &art.frame_map);
        put(&mut top.palette, 0, &art.back_palette);
        put(&mut top.obj, 0, &art.cells.tiles);
        put(&mut top.palette, 0x200, &art.obj_palette);
        // La police (`TextLoadFontPalette(0)`, après les cellules) : palette 15 des sprites.
        let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        top.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        let anims = art
            .cells
            .sequences
            .iter()
            .map(|s| {
                let mut a = CellAnimation::new(s);
                a.start(0x1000);
                a
            })
            .collect();
        // Les couleurs qui pulsent (`+0x16` à `+0x1C`), lues dans la palette des cellules.
        let mut pulse = [0u16; 4];
        for (k, c) in pulse.iter_mut().enumerate() {
            let at = PULSE_AT + 2 * k;
            *c = u16::from_le_bytes([art.obj_palette[at], art.obj_palette[at + 1]]);
        }
        let mut lower_mem = ItemsBottom::new(&set.items);
        lower_mem.dispcnt = lower::DISPCNT;
        lower_mem.bg_control = lower::BG_CONTROL;
        put(&mut lower_mem.bg, lower::BACK_TILES, &art.lower_tiles);
        put(&mut lower_mem.bg, lower::BACK_MAP, &art.lower_map);
        put(&mut lower_mem.palette, 0, &art.lower_palette);
        let (from, len, to) = lower::PANEL_PALETTE;
        put(
            &mut lower_mem.palette,
            to,
            &set.items.bottom.panel_palette[from..from + len],
        );
        let mut scene = Self {
            shop,
            top,
            text: TextLayer::new(TEXT_OAM.0, TEXT_OAM.1, TEXT_TILE, TEXT_PALETTE),
            anims,
            scroll: (0.0, 0.0),
            shown_scroll: (0.0, 0.0),
            pulse,
            phase: 0,
            queued_pulse: None,
            pending_oam: None,
            real_frames: 0,
            lower: lower_mem,
            lower_oam: None,
            object: ItemScene::default(),
            bright_a_shown: -16,
            register_a: -16,
            fast: false,
            dio: PartView::default(),
            revealed: None,
            pending_bg1_x: None,
            opened_kind: 0,
            drawn: String::new(),
        };
        // `HubSceneOpenScreenFresh` sur la boîte de la case 0, puis le texte de la pièce.
        // L'OAM du texte ne se bâtit qu'en fin de tour (`TextUpperUpdate`) : rien au premier.
        scene.object.effect = hadron_sim::item_view::OpenEffect::new(set.effect_lengths);
        scene.show_box(set, true);
        scene
    }

    /// La boîte de la case du curseur dans la vitrine (`ItemShopShowBox`) : ouverte
    /// (`HubSceneOpenScreenFresh`) ou échangée (`HubSceneSwapShownPartReset`) ; une case vendue
    /// éteint l'objet et efface le texte (`GarageInfoAbortIfNoPart`).
    fn show_box(&mut self, set: &ItemShopArtSet, opened: bool) {
        let kind = usize::from(self.shop.boxes[usize::from(self.shop.cursor)]);
        let Some((row, setup)) = kind.checked_sub(1).and_then(|k| set.boxes.get(k)) else {
            self.object.stop();
            while self.lower.text.close_last() {}
            self.lower.description.clear();
            return;
        };
        if opened {
            // L'effet d'ouverture appartient à la scène (`OpenEffectInit` une fois) : gardé.
            let effect = std::mem::take(&mut self.object.effect);
            self.object = ItemScene::open_shop(setup.clone());
            self.object.effect = effect;
        } else {
            self.object.show_shop(setup.clone());
        }
        let lower = &mut self.lower;
        write_part_text(&mut lower.text, &mut lower.obj, &set.items.font, &row.name);
        lower.description = row.description.clone();
        lower.typed = 0;
    }

    /// Le début d'un tour (`ItemShopVBlankStep`) : ce que le tour d'avant a laissé en attente
    /// (OAM, couleur qui pulse), puis le défilement du fond vert (0,375 × la durée du tour).
    pub fn begin(&mut self, frames: u8) {
        if let Some(oam) = self.pending_oam.take() {
            self.top.oam = oam;
        }
        if let Some(oam) = self.lower_oam.take() {
            self.lower.oam = oam;
        }
        if let Some(colors) = self.queued_pulse.take() {
            for (k, c) in colors.iter().enumerate() {
                let at = 0x200 + PULSE_AT + 2 * k;
                self.top.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        self.shown_scroll = self.scroll;
        self.bright_a_shown = self.register_a;
        if let Some(x) = self.pending_bg1_x.take() {
            self.lower.bg1_x = x;
        }
        let step = 0.375 * f32::from(frames);
        self.scroll.0 -= step;
        self.scroll.1 += step;
        let before = self.shop.bright_a;
        self.shop.begin(frames);
        // `ItemShopFadeStep` écrit le registre à chaque tour des états 0 et 7.
        if matches!(self.shop.state, 0 | 7) || self.shop.bright_a != before {
            self.register_a = self.shop.bright_a;
        }
    }

    /// La logique (`ItemShopStep`) puis le dessin (`ItemShopDraw`), après
    /// [`ItemShopScene::begin`] ; `now` : la durée relue après `FrameStart` (la couleur qui
    /// pulse). Rend vrai à la fin de la boutique.
    pub fn finish(
        &mut self,
        set: &ItemShopArtSet,
        pad: &mut Pad,
        rand: &mut Rand,
        now: u8,
    ) -> bool {
        let (state, mode) = (self.shop.state, self.shop.viewer.mode);
        let before = self.shop.bright_a;
        let kind_before = self.shop.boxes[usize::from(self.shop.cursor)];
        if self.shop.finish(pad, rand) {
            return true;
        }
        // La boutique écrit le registre (la grille : son fondu à chaque tour ; un pas de sa
        // luminosité), puis la vitrine (`HubSceneUpdate`, après), qui l'emporte.
        if state == 1 || self.shop.bright_a != before {
            self.register_a = self.shop.bright_a;
        }
        if let Some(v) = self.shop.viewer.written_a {
            self.register_a = v;
        }
        self.real_frames = now;
        if self.shop.box_shown {
            self.show_box(set, false);
        }
        self.draw(set);
        // L'ouverture d'une boîte : `BoxOpenStart` (fin de l'état 4) redresse la boîte ; au
        // mode 2 (`BoxOpenModeLanded`, mouvement fini), ses animations partent.
        if let Some(b) = &self.shop.bought {
            self.opened_kind = kind_before;
            self.drawn = b.diorama.clone();
        }
        if state == 4 && self.shop.state == 5 {
            self.object.box_rotate();
        }
        if mode < 6 && self.shop.viewer.mode == 6 {
            self.reveal(set);
        }
        if state == 5 && self.shop.state == 6 {
            self.close_reveal(set);
        }
        match (mode, self.shop.viewer.mode) {
            (1, 2) => {
                debug_assert!(self.object.motion_done(), "la boîte redressée");
                self.object.box_open_anims();
            }
            // `BoxOpenModeOpening` : la caméra en orbite 0x4000, son point visé posé sur
            // `+0x19DC` (nul ici), l'effet allumé.
            (2, 3) => {
                debug_assert!(self.object.anims_finished(), "la boîte ouverte");
                self.object.box_orbit(800, Some([0; 3]));
                let effect = &mut self.object.effect;
                effect.set_active(true);
                effect.position = [0; 3];
                effect.set_mode(0x400);
            }
            // `BoxOpenModeSpin` : l'orbite 0x8000, l'effet accéléré.
            (3, 4) => {
                self.object.box_orbit(0x340, None);
                self.object.effect.set_mode(0x800);
            }
            _ => {}
        }
        // `HubSceneUpdate` (à la fin d'`ItemShopDraw`) : une tâche, la maquette
        // (`MenuModelUpdateDraw`), un pas de l'objet.
        if self.shop.state != 8 {
            if self.revealed.is_some() {
                let ran = self.dio.tour(i32::from(self.shop.frames)).ran;
                self.dio.model.draw_step(0);
                if self.dio.model.spin {
                    // `MenuModelScrollBgByYaw` → `SetBg1ScrollA` : la valeur rangée, écrite au
                    // retour de balayage suivant (comme `SetBgScrollB`, d1).
                    self.pending_bg1_x =
                        Some(hadron_sim::garage::diorama::bg1_scroll(self.dio.model.yaw));
                }
                // `PartViewJobDioramaBg` : le fond du diorama sur BG1.
                if ran == Some((hadron_sim::part_view::Job::DioramaBg, true))
                    && let Some(back) = self
                        .revealed
                        .and_then(|k| set.dioramas.get(k))
                        .and_then(|d| d.back.as_ref())
                {
                    back.place_back(&mut self.lower.bg, &mut self.lower.palette[..0x200]);
                    self.lower.bg1_x = 0;
                }
            }
            self.object.frames = i32::from(self.shop.frames);
            self.object.tour(0, 0, false, false);
        }
        // `TextUpperUpdate` : trois lettres de plus de la description ; A ou B appuyée, ou L
        // tenue, pendant la frappe : le reste écrit d'un coup au tour suivant (comme la boutique
        // de pièces). L'OAM du bas (le panneau sans sprite en mode 1, puis le texte) part au
        // début du tour suivant.
        let lower = &mut self.lower;
        let length = lower.description.chars().count();
        if std::mem::take(&mut self.fast) {
            lower.typed = lower
                .typed
                .max(length.saturating_sub(crate::items_scene::bottom_text::TYPED_PER_TOUR));
        }
        let typing = lower.typed < length;
        use hadron_sim::shop::keys;
        self.fast = typing && (pad.pressed & (keys::A | keys::B) != 0 || pad.held & 0x0200 != 0);
        type_description(
            &mut lower.text,
            &mut lower.obj,
            &set.items.font,
            &lower.description,
            &mut lower.typed,
        );
        let saved = lower.oam.clone();
        lower.text.build_oam(&mut lower.oam);
        let badge = self
            .revealed
            .and_then(|_| set.items.info_obj.cells_256.cells.get(DIORAMA_BADGE));
        lower.draw_badge(badge);
        self.lower_oam = Some(std::mem::replace(&mut lower.oam, saved));
        false
    }

    /// `BoxOpenSkip` : la caméra remise (`ViewCamReset`), la vitrine fermée (`HubSceneCloseScreen`,
    /// mode 1 : la boîte et l'effet éteints) puis rouverte sur le diorama tiré
    /// (`HubSceneOpenScreenFresh`, genre 13 : la caméra cadrée sur lui, la maquette en tâches, le
    /// texte de la pièce).
    fn reveal(&mut self, set: &ItemShopArtSet) {
        let Some(line) = set.dioramas.iter().position(|d| d.file == self.drawn) else {
            return;
        };
        let entry = &set.dioramas[line];
        self.object.stop();
        self.object.effect.set_active(false);
        self.object.box_orbit(0, None);
        self.object.camera = Default::default();
        self.object.frame_diorama(entry.frame.0, entry.frame.1);
        self.dio.open_diorama_shop(line);
        self.revealed = Some(line);
        // `GarageInfoPanelShow(1, 2, 5, 1)` à l'écran 13 : la plaque du nom (BG2, catégorie 2)
        // montrée, la boîte de texte (BG3) cachée (`GarageInfoBg3ShowForScreen`), le badge en
        // case 5.
        self.lower.dispcnt = (self.lower.dispcnt & !0x0800) | 0x0400;
        let (title, description) = entry
            .row
            .as_ref()
            .map(|r| (r.name.clone(), r.description.clone()))
            .unwrap_or_default();
        let lower = &mut self.lower;
        write_part_text(&mut lower.text, &mut lower.obj, &set.items.font, &title);
        lower.description = description;
        lower.typed = 0;
    }

    /// La fin de l'ouverture (`ItemShopOpenBox`, A au diorama montré, fondu au noir fini) : la
    /// vitrine fermée (la maquette éteinte) puis rouverte sur la boîte achetée
    /// (`HubSceneOpenScreenFresh`, sa fiche) ; le fond du bas recopié (`bg0_down`, `0x100`
    /// octets de palette).
    fn close_reveal(&mut self, set: &ItemShopArtSet) {
        self.revealed = None;
        // La vitrine refermée puis rouverte sur la boîte : BG2 caché, BG3 remontré (comme à
        // l'ouverture de la boutique) `[CRA][CONFIRMÉ EXP-073 : captures du retour]`.
        self.lower.dispcnt = lower::DISPCNT;
        self.dio = PartView::default();
        let art = &set.art;
        put(&mut self.lower.bg, lower::BACK_TILES, &art.lower_tiles);
        put(&mut self.lower.bg, lower::BACK_MAP, &art.lower_map);
        put(&mut self.lower.palette, 0, &art.lower_palette[..0x100]);
        let kind = usize::from(self.opened_kind);
        if let Some((row, setup)) = kind.checked_sub(1).and_then(|k| set.boxes.get(k)) {
            let effect = std::mem::take(&mut self.object.effect);
            self.object = ItemScene::open_shop(setup.clone());
            self.object.effect = effect;
            let lower = &mut self.lower;
            write_part_text(&mut lower.text, &mut lower.obj, &set.items.font, &row.name);
            lower.description = row.description.clone();
            lower.typed = 0;
        }
    }

    /// La maquette à peindre à la fin du tour (le diorama révélé), et sa pose.
    pub fn shown_diorama(
        &self,
        set: &ItemShopArtSet,
    ) -> Option<(String, crate::garage_robo::FloorPose)> {
        let line = self.revealed?;
        let model = &self.dio.model;
        let shown = model.line.is_some() && model.active;
        Some((
            set.dioramas.get(line)?.file.clone(),
            crate::garage_robo::FloorPose {
                clock: model.clock,
                yaw: model.yaw,
                mode: if shown { 0 } else { 1 },
            },
        ))
    }

    /// La caméra de la vitrine, pour la maquette.
    pub fn camera(&self) -> hadron_sim::part_view::MenuCamera {
        let c = &self.object.camera;
        let mut camera = hadron_sim::part_view::MenuCamera::default();
        camera.eye = c.eye;
        camera.target = c.target;
        camera.up = c.up;
        camera
    }

    /// La vitrine à peindre à la fin du tour : aucune à la fin de la boutique (état 8,
    /// `ItemShopDraw` s'arrête avant `HubSceneUpdate` : la 3D envoyée est vide).
    pub fn shown_object(&self) -> Option<&ItemScene> {
        (self.shop.state != 8).then_some(&self.object)
    }

    /// La luminosité A montrée au début du tour.
    pub fn bottom_brightness(&self) -> i8 {
        self.bright_a_shown
    }

    /// L'écran du bas (RGBA), à la luminosité A, avec la 3D `layer3d` (la vitrine).
    pub fn bottom_image(
        &self,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        self.lower.image(i32::from(self.bright_a_shown), layer3d)
    }

    /// Un tour entier.
    pub fn tour(
        &mut self,
        set: &ItemShopArtSet,
        pad: &mut Pad,
        rand: &mut Rand,
        frames: u8,
        now: u8,
    ) -> bool {
        self.begin(frames);
        self.finish(set, pad, rand, now)
    }

    /// `AnimCellStep` à la vitesse du tour.
    fn anim(&mut self, k: usize) {
        let speed = i32::from(self.shop.frames) << 12;
        if let Some(a) = self.anims.get_mut(k) {
            a.step(speed);
        }
    }

    /// `ShopCellAnimDraw` : l'animation `k` posée en `(x, y)` (plus la translation de sa page).
    fn draw_anim(&self, oam: &mut Oam, cells: &[Cell], k: usize, (x, y): (i32, i32)) {
        if let Some(a) = self.anims.get(k) {
            let p = &a.placement;
            if let Some(c) = cells.get(usize::from(p.cell)) {
                oam.draw_cell(c, x + i32::from(p.x), y + i32::from(p.y));
            }
        }
    }

    /// `PalColorPulseTick` (comme la boutique de pièces : la phase est un mot de 32 bits dont la
    /// moitié haute est la première couleur).
    fn pulse_tick(&mut self, frames: u8) {
        let mut word = i32::from(self.phase as u16) | i32::from(self.pulse[0]) << 16;
        word += i32::from(frames) * 4;
        if word > 199 {
            word = 0;
        }
        self.phase = word & 0xFFFF;
        self.pulse[0] = (word >> 16) as u16;
        let rate = (word - 100).abs();
        self.pulse[3] = crate::system_scene::pulse_color(self.pulse[1], self.pulse[2], rate);
        self.queued_pulse = Some(self.pulse);
    }

    /// `ItemShopDraw` : les cellules de l'état, puis le texte s'il a changé.
    fn draw(&mut self, set: &ItemShopArtSet) {
        let state = self.shop.state;
        if state == 8 {
            return;
        }
        let cells = &set.art.cells.cells.cells;
        let mut oam = Oam::default();
        oam.begin(CELLS_OAM.0, CELLS_OAM.1);
        let cell = |oam: &mut Oam, n: usize, (x, y): (i32, i32)| {
            if let Some(c) = cells.get(n) {
                oam.draw_cell(c, x, y);
            }
        };
        // `ItemShopDrawBoxes` : pendant la question et l'ouverture (états 2 à 6), seule la case
        // du curseur reste allumée.
        for k in 0..BOXES {
            let kind = usize::from(self.shop.boxes[k]);
            if kind == 0 {
                continue;
            }
            let lit = !(2..=6).contains(&state) || k == usize::from(self.shop.cursor);
            let first = 0xE + 0x10 * (kind - 1) + if lit { 0 } else { 8 };
            cell(&mut oam, first + k, (BOX_X[k], BOX_Y[k]));
        }
        match state {
            0 | 1 | 7 => {
                let c = usize::from(self.shop.cursor);
                self.draw_anim(&mut oam, cells, 0, (BOX_X[c], BOX_Y[c]));
                self.anim(0);
            }
            2 | 4 | 5 => {
                let y = if self.shop.answer == 0 { 0x90 } else { 0xA0 };
                self.draw_anim(&mut oam, cells, 1, (0xC, y));
                self.anim(1);
                self.pulse_tick(self.real_frames);
            }
            _ => {}
        }
        cell(&mut oam, 4, (0x80, 0x4B));
        cell(&mut oam, 5, (0x80, 0x7D));
        cell(&mut oam, 0xD, (0x80, 9));
        cell(&mut oam, 9, (0x9C, 0xA9));
        cell(&mut oam, 8, (0x9C, 0x97));
        // `ItemShopDrawArrows` (pas pendant l'ouverture) : la flèche de droite s'il reste une
        // boîte, puis celle de gauche.
        if state != 6 {
            if self.shop.boxes.iter().any(|&b| b != 0) {
                self.draw_anim(&mut oam, cells, 3, (0xD8, 0xBA));
                self.anim(3);
            }
            self.draw_anim(&mut oam, cells, 2, (0x9E, 0xBA));
            self.anim(2);
        }
        oam.finish();
        if self.shop.dirty {
            self.refresh_text(set);
            self.shop.dirty = false;
        }
        self.text.build_oam(&mut oam);
        self.pending_oam = Some(oam);
    }

    /// Le message de l'état (`msg_system`).
    fn message(&self) -> usize {
        let left = self.shop.boxes.iter().any(|&b| b != 0);
        match self.shop.state {
            0 | 1 if !left => 0x15A,
            0 | 1 | 7 => 0x15C,
            2 | 4 | 5 => 0x15E,
            3 => 0x159,
            _ => 0x15A,
        }
    }

    /// Ce que le HUD au large montre (13.6, [`crate::garage_hud`]).
    pub fn hud_values(&self, set: &ItemShopArtSet) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{GarageHudValues, ShopValues, ShopView};
        let s = &self.shop;
        let text = |n: usize| set.system.get(n).cloned().unwrap_or_default();
        let cursor = usize::from(s.cursor);
        let kind = usize::from(s.boxes[cursor]);
        let (a, b) = (f32::from(self.register_a), f32::from(s.bright_b));
        let (view, light) = if s.state == 5 {
            let name = self
                .revealed
                .and_then(|k| set.dioramas.get(k)?.row.as_ref())
                .map(|r| r.name.clone());
            let ready = s.viewer.ready;
            // L'éclair blanc, puis le fondu au noir du retour.
            (ShopView::Opened { name, ready }, 1.0 - a.abs() / 16.0)
        } else {
            let shown = kind.checked_sub(1).and_then(|k| set.boxes.get(k));
            let view = ShopView::Boxes {
                kinds: s.boxes,
                cursor,
                text: shown.map_or(String::new(), |(row, _)| row.description.clone()),
            };
            // À l'achat, l'écran du haut ne s'assombrit qu'à −10 ; ici, la vitrine prend sa place.
            let deep = if s.state == 4 { 10.0 } else { 16.0 };
            (view, 1.0 - (-b / deep).max(-a / 16.0))
        };
        GarageHudValues {
            shop: Some(ShopValues {
                dioramas: true,
                view,
                message: text(self.message()),
                question: (s.state == 2).then(|| {
                    let choices = crate::parts_shop_scene::shop_choices(&text(0x15E));
                    (choices, usize::from(s.answer))
                }),
                price: (kind != 0).then(|| s.prices[cursor]),
                cash: s.money,
            }),
            light: light.clamp(0.0, 1.0),
            ..Default::default()
        }
    }

    /// `ItemShopTextRefresh` : la page effacée, puis le message de l'état, l'argent, le prix
    /// de la case (0 si elle est vendue).
    fn refresh_text(&mut self, set: &ItemShopArtSet) {
        let s = &self.shop;
        let message = self.message();
        let cursor = usize::from(s.cursor);
        let price = if s.boxes[cursor] == 0 {
            0
        } else {
            s.prices[cursor]
        };
        let writes = [
            (
                MESSAGE_BOX,
                set.system.get(message).cloned().unwrap_or_default(),
            ),
            (CASH_BOX, format!("\u{8}RA{}", crate::text::money(s.money))),
            (COST_BOX, format!("\u{8}RA{}", crate::text::money(price))),
        ];
        // `ShopLowerTextClear` (`TextClearPage`), puis `TextSlotCloseAll`.
        self.text.clear_page(&mut self.top.obj);
        while self.text.close_last() {}
        for (area, body) in writes {
            self.text.set_box(area);
            self.text.open_next(&mut self.top.obj);
            if let Some(canvas) = self.text.current(INK) {
                canvas.print(&mut self.top.obj, &set.font, &body, Pitch::Proportional);
            }
        }
    }

    /// Le défilement du fond vert (registres BG0HOFS, BG0VOFS ; `FloatToInt` : vers zéro).
    pub fn scroll_registers(&self) -> (u16, u16) {
        (
            (self.shown_scroll.0 as i32 as u16) & 0x1FF,
            (self.shown_scroll.1 as i32 as u16) & 0x1FF,
        )
    }

    /// L'écran du haut (RGBA), à la luminosité B de la boutique.
    pub fn top_image(&self) -> Vec<u8> {
        let mut registers = Registers {
            dispcnt: registers::DISPCNT,
            bgcnt: registers::BGCNT,
            bldcnt: registers::BLD.0,
            bldalpha: registers::BLD.1,
            ..Registers::default()
        };
        (registers.hofs[0], registers.vofs[0]) = self.scroll_registers();
        self.top
            .image_with(Unit::B, registers, i32::from(self.shop.bright_b), None)
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// La boutique de dioramas ouverte par `ShopOpen` dans la boucle du client (12.4, jour 2, d4) :
/// la scène, sa 3D (la boîte, ou le diorama révélé), et les deux images du dernier tour.
pub struct ItemShopSession {
    pub scene: ItemShopScene,
    painter: crate::item_view::ItemPainter,
    floor: Option<crate::garage_robo::FloorLook>,
    renderer: hadron_raster::render::Renderer,
    layer: Option<crate::hd::Painted>,
    images: [crate::garage_scene::Shots; 2],
    /// Au large (13.6), la fenêtre de la vitrine agrandie pour une ouverture : de 0 (sa place) à 1
    /// (tout l'écran).
    grown: f32,
    /// Au large (13.6) : le papier peint, le fond de la vitrine, et l'écran de ce tour, fait à la
    /// première demande (le même pour ses deux images).
    wallpaper: crate::shop_wide::Wallpaper,
    showcase: std::cell::RefCell<crate::shop_wide::ShowcaseBack>,
    wide: std::cell::OnceCell<crate::garage_scene::Shots>,
    /// Le HUD au large est choisi : la première image du tour, pour les écrans de la DS, n'est pas
    /// préparée.
    pub only_wide: bool,
    /// La durée relevée au début du tour d'avant, lue par ce tour avant son `FrameStart` ; 1 au
    /// premier tour.
    pub last: u8,
}

impl ItemShopSession {
    /// `ItemShopRun` : la boutique de la fiche `sheet` (`perform/shop`), d'après la partie
    /// `game` (argent, classe du nom).
    pub fn open(
        rom: &hadron_rom::Rom,
        set: &ItemShopArtSet,
        game: &hadron_formats::GameBlock,
        sheet: &str,
    ) -> anyhow::Result<Self> {
        let sheet = hadron_assets::load_shop_sheet(rom, sheet)?;
        let (boxes, prices) = hadron_assets::item_shop_boxes(&sheet);
        let money = game.money.max(0) as u32;
        let name_class = game.bytes(0x28, 1)[0];
        let table = hadron_assets::diorama_chances(rom);
        let shop = ItemShop::new(boxes, prices, money, name_class, table);
        let scene = ItemShopScene::new(set, shop);
        Ok(Self {
            wallpaper: crate::shop_wide::Wallpaper::new(&scene.top),
            showcase: Default::default(),
            wide: Default::default(),
            only_wide: false,
            scene,
            painter: crate::item_view::ItemPainter::for_shop(),
            floor: None,
            renderer: hadron_raster::render::Renderer::new(),
            layer: None,
            images: Default::default(),
            grown: 0.0,
            last: 1,
        })
    }

    /// La boutique au large, sous son HUD (13.6) : le décor, la vitrine dans sa fenêtre, ou en
    /// plein écran pendant une ouverture ([`crate::shop_wide`]).
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        self.wide.get_or_init(|| self.wide_shot()).clone()
    }

    fn wide_shot(&self) -> crate::garage_scene::Shots {
        use crate::shop_wide::{DIORAMAS, shot};
        let ((_, bottom), recipes) = &self.images[1];
        let scene = &self.scene;
        let bright = i32::from(scene.shop.bright_b);
        let wall = self.wallpaper.shown(scene.scroll_registers(), bright);
        let b = &scene.lower;
        let mut showcase = self.showcase.borrow_mut();
        let back = showcase.shown(&b.bg, &b.palette, b.bg_control, b.bg1_x, 512);
        let model = recipes[1].as_ref().map(|r| &r.scene);
        let window = DIORAMAS.grown(self.grown);
        let bright = i32::from(scene.bottom_brightness());
        let (top, recipe) = shot(&wall, &window, &back, model, bright);
        ((top, bottom.clone()), [recipe, None])
    }

    /// Un tour (`now` : la durée mesurée par son `FrameStart`), avec le générateur du jeu ; vrai
    /// à la fin. Comme le juge `item_shop_frames` : la 2D du bas du début du tour, avec la 3D du
    /// tour d'avant (première image) puis celle peinte à la fin de ce tour (seconde).
    pub fn tour(
        &mut self,
        rom: &hadron_rom::Rom,
        set: &ItemShopArtSet,
        pad: &mut Pad,
        rand: &mut Rand,
        now: u8,
    ) -> anyhow::Result<bool> {
        let frames = std::mem::replace(&mut self.last, now);
        self.wide = Default::default();
        let scene = &mut self.scene;
        scene.begin(frames);
        let top = scene.top_image();
        let bright = scene.bottom_brightness();
        let begin = scene.lower.clone();
        let done = scene.finish(set, pad, rand, now);
        // La boîte se redresse en 11 tours : la fenêtre s'ouvre avec elle ; refermée au noir.
        self.grown = if scene.shop.state == 5 {
            (self.grown + 1.0 / hadron_sim::shop::items::BOX_MOTION_STEPS as f32).min(1.0)
        } else {
            0.0
        };
        let old = self.layer.take();
        self.layer = match (scene.shown_diorama(set), scene.shown_object()) {
            (Some((name, pose)), _) => {
                if self.floor.as_ref().is_none_or(|f| f.name != name) {
                    self.floor = Some(crate::garage_robo::FloorLook::load(rom, &name)?);
                }
                let f = self.floor.as_ref().expect("chargé");
                Some(f.render_with(&mut self.renderer, &scene.camera(), pose))
            }
            (None, Some(object)) => self.painter.paint(rom, object)?,
            _ => None,
        };
        let with = |l: &Option<crate::hd::Painted>| {
            let mut m = scene.lower.clone();
            m.oam = begin.oam.clone();
            m.bg = begin.bg.clone();
            m.obj = begin.obj.clone();
            m.image(i32::from(bright), l.as_ref())
        };
        let (late, late_hd) = with(&self.layer);
        let (early, early_hd) = if self.only_wide {
            (late.clone(), late_hd.clone())
        } else {
            with(&old)
        };
        self.images = [
            ((top.clone(), early), [None, early_hd]),
            ((top, late), [None, late_hd]),
        ];
        Ok(done)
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
