//! L'écran Items dans le client (EXP-067, Items, partie d) : la logique de
//! `hadron_sim::parts_viewer` et le dessin des deux écrans, comme le jeu.
//!
//! Image : la simulation dit ce qui a changé à chaque tour (lignes redessinées) ; la scène refait
//! les mêmes gestes sur sa mémoire vidéo que le jeu sur la sienne : fermer la case de texte de la
//! liste, en rouvrir une neuve, y écrire les lignes visibles, poser le curseur et les cellules.
//!
//! Fiche : `docs/re/systems/parts-viewer.md`.

use hadron_assets::{AssetError, InfoObjArt, ItemRow, ItemsBottomArt, ItemsTopArt, ViewerObjArt};
use hadron_formats::Font;
use hadron_rom::Rom;
use hadron_sim::item_view::{ItemScene, ItemSetup};
use hadron_sim::parts_viewer::{ItemsScreen, Tour};

use crate::hud2d::Oam;
use crate::system_scene::master_bright;
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};
use crate::viewer_top::{self, ViewerTop};

/// Le système de texte de la liste (écran du haut, moteur B) : celui du curseur de l'écran
/// System en mode visionneuse (`SystemScreenSetupDisplay(…, 1)` :
/// `TextSysCreateBitmapMode(…, 1, 0, 0x5A, 0x10000, 0xD, 1, 5, 0x10280)`) : cases d'OAM 0 à
/// 89, cases de texte dès la tuile `0x205` (`0x10280` / 128), palette 13 `[CRA][code lu ;
/// CONFIRMÉ EXP-067]`.
pub mod top_text {
    pub const FIRST_OAM: usize = 0;
    pub const OAM_COUNT: usize = 0x5A;
    pub const FIRST_TILE: usize = 0x10280 / 128;
    /// La première tuile des icônes en ligne (5 au plus) `[CRA][code lu :
    /// SystemScreenSetupDisplay]`.
    pub const ICON_TILE: usize = 0x10000 / 128;
    pub const PALETTE: u16 = 13;
    /// La fenêtre de la liste en mode objets (`ListMenuSetWindowRect(0x36, 0x3C, 0xB0, 0x70)`)
    /// et l'écart de deux lignes (police de 12, `ListMenuSetRowSpacing(8)`).
    pub const LIST_BOX: super::TextBox = super::TextBox {
        x: 0x36,
        y: 0x3C,
        width: 0xB0,
        height: 0x70,
    };
    pub const ROW_STEP: u32 = 12 + 8;
    /// L'encre de la ligne du curseur et des autres (`ListMenuDrawRows`).
    pub const INK_CURSOR: u8 = 8;
    pub const INK_OTHER: u8 = 9;
}

/// Le système de texte de l'écran du bas (moteur A ; `MessageBoxTextSysInitUpper(0xD, …)` :
/// cases d'OAM `0x20` à `0x7F`, tuiles dès `0x368`, palette 13) et le texte de la pièce
/// (`GarageInfoWritePartText`) : le nom dans sa plaque, d'un coup ; la description dans la
/// boîte du bas, 3 caractères par tour (`TextSetTypeDelay(-3)`, `TextUpperUpdate`), encre 8
/// `[CRA][code lu]`.
pub mod bottom_text {
    use super::TextBox;
    pub const FIRST_OAM: usize = 0x20;
    pub const OAM_COUNT: usize = 0x60;
    pub const FIRST_TILE: usize = 0x368;
    pub const PALETTE: u16 = 13;
    pub const INK: u8 = 8;
    pub const TYPED_PER_TOUR: usize = 3;
    pub const NAME_BOX: TextBox = TextBox {
        x: 0x28,
        y: 8,
        width: 0x90,
        height: 0x10,
    };
    pub const DESCRIPTION_BOX: TextBox = TextBox {
        x: 0xE,
        y: 0x88,
        width: 0xE4,
        height: 0x30,
    };
}

/// Le panneau du bas en caméra libre (`RoboViewerModeInfoWait`) `[CRA][code lu ; CONFIRMÉ
/// EXP-067]` : BG2 (la plaque du nom) défile vers y = 32 et BG3 (la boîte de texte) vers
/// y = −64 (`GarageInfoBg2Transition`, `GarageInfoBg3Transition` : `BgEffectStartScroll`, 5,
/// avancé de 2 à chaque tour par `BgEffectStepA(2)` dès le tour suivant ; poids `EaseSine`,
/// place gardée en 20.12, le registre en prend la partie entière) ; le badge (cellule 7 de
/// `obj_m_256`, case d'OAM 0, palette 14, priorité 1) glisse de (16, 16) vers (−16, −16)
/// (`GarageInfoBadgeStartEffect(0x800)` : `SpriteTweenStepMove`, 10 images, l'horloge avançant
/// des images écoulées), puis se cache.
pub mod panel {
    pub const SCROLL_TOURS: i32 = 5;
    pub const SCROLL_STEP: i32 = 2;
    pub const BG2_TO: i32 = 0x20000;
    pub const BG3_TO: i32 = -0x40000;
    pub const BADGE_CELL: usize = 7;
    pub const BADGE_FRAMES: i32 = 10;
    pub const BADGE_FROM: i32 = 0x10000;
    pub const BADGE_TO: i32 = -0x10000;
    pub const BADGE_PALETTE: u16 = 14;
    pub const BADGE_PRIORITY: u16 = 1;
    /// Le gestionnaire d'OAM du panneau (`+0x18A4`) : les cases avant celles du texte.
    pub const OAM: (usize, usize) = (0, 0x20);
}

/// `VEC_Lerp2D` sur une composante : `a·(1 − w) + b·w`, chaque produit arrondi.
fn lerp(a: i32, b: i32, w: i32) -> i32 {
    let product = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
    product(a, 0x1000 - w) + product(b, w)
}

/// Les cellules du haut en mode objets (`PartsViewerDrawListCells`, `SystemScreenLoadAssets`
/// avec 7) `[CRA][code lu]`.
pub mod cells {
    /// Le curseur du texte (`TextSysCursorDrawToOamManager` : les cases qui suivent celles du
    /// texte, jusqu'au gestionnaire des cellules), séquence 5 (`TextCurSetCursorAnimSeq(5)`) ;
    /// sa place au départ (`TextSysSetCursorPos(…, (6 × 5 + 4) × 8, 0x28)` : hors de l'écran),
    /// puis devant la ligne du curseur à chaque pas de la liste (la fenêtre − 12, + 2).
    pub const CURSOR_OAM: (usize, usize) = (0x5A, 6);
    pub const CURSOR_SEQUENCE: usize = 5;
    pub const CURSOR_START: (i32, i32) = (0x110, 0x28);
    /// Le gestionnaire d'OAM des cellules (`+0x3A88` : `CellsToOam(…, 0x60, 0x20)`).
    pub const OAM: (usize, usize) = (0x60, 0x20);
    /// Les 5 animations (`+0x3A2C`, séquences 7 à 11, 2,0 par tour) : flèche haut (0, en
    /// (`0x80`, `0x2E`)), flèche bas (1, en (`0x80`, `0xAA`)), « B Back » (2, en (`0xE6`,
    /// `0xBB`)) ; 3 et 4 ne servent qu'en mode pièces.
    pub const FIRST_SEQUENCE: usize = 7;
    pub const UP: (i32, i32) = (0x80, 0x2E);
    pub const DOWN: (i32, i32) = (0x80, 0xAA);
    pub const BACK: (i32, i32) = (0xE6, 0xBB);
    /// La barre de défilement : cellule 10 (9 + mode) en x = `0xE8`, sur `0x7E` pixels depuis
    /// y = `0x2D`, étirée.
    pub const BAR: (usize, i32, i32, i32) = (10, 0xE8, 0x2D, 0x7E);
    /// L'icône d'une ligne (cellule 8 en (`0x26`, `0x3C` + `0x14` × ligne), sauf celle du
    /// curseur), l'icône de l'écran (`0xC` en (`0x14`, `0x14`)), le titre « ITEM » (`0xB` en
    /// (`0x80`, 0)).
    pub const ROW: (usize, i32, i32, i32) = (8, 0x26, 0x3C, 0x14);
    pub const ICON: (usize, i32, i32) = (0xC, 0x14, 0x14);
    pub const TITLE: (usize, i32, i32) = (0xB, 0x80, 0);
    /// La couleur qui pulse : les couleurs `0x1C` à `0x1F` de la palette étendue 0 des sprites
    /// (comme System).
    pub const PULSE_FIRST: usize = 0x1C;
}

/// Les registres du moteur B (l'écran du haut) pendant Items, relevés `[CRA][CONFIRMÉ EXP-067]` :
/// BG1 (`item_up`), BG3 (`up_bg3`) et les sprites (disposition 7) ; mélange de BG0 à BG2 sur
/// BG3 et les sprites, 8/16 et 8/16 (comme System).
pub mod top_registers {
    pub const DISPCNT: u32 = 0xC021_1A10;
    pub const BG_CONTROL: [u16; 4] = [0x091C, 0x0185, 0xC48A, 0x068F];
    pub const BLDCNT: u16 = 0x1847;
    pub const BLDALPHA: u16 = 0x0808;
    pub const WININ: u16 = 0x3F3F;
    pub const WINOUT: u16 = 0x0020;
}

/// Les registres du moteur A (l'écran du bas) pendant Items, relevés `[CRA][CONFIRMÉ EXP-067]` :
/// mode 1, BG0 en 3D (l'objet), BG0 à BG3 et les sprites ; BG3 tourné (la boîte de texte) ;
/// mélange de BG2, BG3 et des sprites sur BG0 et BG1, 8/16 et 8/16. Le défilement de BG2 et la
/// place de BG3 suivent le panneau ([`panel`]).
pub mod bottom_registers {
    pub const DISPCNT: u32 = 0x8021_1F19;
    pub const BG_CONTROL: [u16; 4] = [0x3882, 0x5D83, 0x1F8D, 0x5C0C];
    pub const BLDCNT: u16 = 0x334C;
    pub const BLDALPHA: u16 = 0x0808;
}

/// Ce que l'écran Items lit dans la ROM.
#[derive(Clone)]
pub struct ItemsArt {
    /// `msg/nitro_font_latin_L.lz`, et ses couleurs (`msg/font.lz/font.NCLR`).
    pub font: Font,
    /// Les deux palettes de la police : la 13 et la 14 des sprites (le système de texte pose
    /// les deux `[CRA][CONFIRMÉ EXP-067]`).
    pub colors: [u16; 32],
    pub obj: ViewerObjArt,
    pub top: ItemsTopArt,
    pub bottom: ItemsBottomArt,
    pub info_obj: InfoObjArt,
}

impl ItemsArt {
    pub fn load(rom: &Rom) -> Result<Self, AssetError> {
        let invalid = |path: &str| {
            let path = path.to_owned();
            move |source| AssetError::Format { path, source }
        };
        let path = "msg/font.lz/font.NCLR";
        let colors = hadron_formats::read_palette(&hadron_assets::plain_file(rom, path)?)
            .map_err(invalid(path))?
            .colors;
        let path = hadron_assets::END_FONT;
        let font = hadron_formats::read_font(&hadron_assets::plain_file(rom, path)?)
            .map_err(invalid(path))?;
        Ok(Self {
            font,
            colors: std::array::from_fn(|k| colors.get(k).copied().unwrap_or(0)),
            obj: hadron_assets::load_viewer_obj(rom)?,
            top: hadron_assets::load_items_top(rom)?,
            bottom: hadron_assets::load_items_bottom(rom)?,
            info_obj: hadron_assets::load_info_obj(rom)?,
        })
    }
}

/// La mémoire 2D de l'écran du bas (moteur A) que la scène écrit, et son système de texte.
#[derive(Clone)]
pub struct ItemsBottom {
    /// Les fonds (64 Kio), les palettes standard (fonds puis sprites), la mémoire des sprites
    /// (128 Kio), ses palettes étendues (8 Kio) et l'OAM.
    pub bg: Vec<u8>,
    pub palette: Vec<u8>,
    pub obj: Vec<u8>,
    pub obj_ext: Vec<u8>,
    pub oam: Oam,
    /// Le défilement de BG2 (y) et la place de BG3 (y), en pixels.
    pub bg2_y: i32,
    pub bg3_y: i32,
    /// Les réglages des fonds (ceux d'Items ; l'annonce d'une pièce obtenue a son BG1).
    pub bg_control: [u16; 4],
    /// `DISPCNT` (celui d'Items ; la boutique de dioramas éteint BG2).
    pub dispcnt: u32,
    /// Le défilement horizontal de BG1 (la maquette qui tourne dans la boutique de dioramas).
    pub bg1_x: u16,
    /// Le panneau qui glisse : le compteur des fonds (sur 5), l'horloge du badge (sur 10
    /// images) ; `None` avant la caméra libre ; le badge montré.
    scroll: Option<i32>,
    /// Le badge : son horloge (sur 10 images ; `None` à l'arrêt), son interpolation demandée
    /// mais pas encore partie (`SpriteObjStartEffect`), sa place de départ et d'arrivée (20.12,
    /// la même en x et en y), montré ou non, sa place.
    badge_clock: Option<i32>,
    badge_pending: bool,
    badge_from: i32,
    badge_to: i32,
    badge_shown: bool,
    badge_at: (i32, i32),
    pub(crate) text: TextLayer,
    /// La description qui s'écrit, et ses caractères déjà écrits.
    pub(crate) description: String,
    pub(crate) typed: usize,
}

impl ItemsBottom {
    /// La mémoire du bas posée comme la fiche d'informations la laisse à son ouverture : les
    /// fonds d'Items, les sprites du panneau, les couleurs du texte, l'OAM vide.
    pub fn new(art: &ItemsArt) -> Self {
        let mut bottom = ItemsBottom {
            bg: vec![0; 0x10000],
            palette: vec![0; 0x400],
            obj: vec![0; 0x20000],
            obj_ext: vec![0; 0x2000],
            oam: Oam::default(),
            bg2_y: 0,
            bg3_y: 0,
            bg_control: bottom_registers::BG_CONTROL,
            dispcnt: bottom_registers::DISPCNT,
            bg1_x: 0,
            scroll: None,
            badge_clock: None,
            badge_pending: false,
            badge_from: panel::BADGE_FROM,
            badge_to: panel::BADGE_FROM,
            badge_shown: true,
            badge_at: (panel::BADGE_FROM, panel::BADGE_FROM),
            text: TextLayer::new(
                bottom_text::FIRST_OAM,
                bottom_text::OAM_COUNT,
                bottom_text::FIRST_TILE,
                bottom_text::PALETTE,
            ),
            description: String::new(),
            typed: 0,
        };
        art.bottom.place(&mut bottom.bg, &mut bottom.palette);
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

    /// Le badge du panneau (`GarageInfoSpritesDraw`, cases du panneau) : sa place arrondie, sa
    /// cellule `cell` en 256 couleurs, décalée du caractère 600, palette 14, priorité 1.
    pub(crate) fn draw_badge(&mut self, cell: Option<&hadron_formats::Cell>) {
        self.oam.begin(panel::OAM.0, panel::OAM.1);
        if self.badge_shown
            && let Some(cell) = cell
        {
            let round = |v: i32| (v + 0x800) >> 12;
            let first = self.oam.next_free();
            self.oam
                .draw_cell(cell, round(self.badge_at.0), round(self.badge_at.1));
            let end = self.oam.next_free();
            for entry in &mut self.oam.entries[first..end] {
                let tile = (entry[2] & 0x3FF) + hadron_assets::info_obj::CHAR_256;
                entry[2] = tile | panel::BADGE_PRIORITY << 10 | panel::BADGE_PALETTE << 12;
            }
        }
        self.oam.finish();
    }

    /// L'écran du bas en RGBA (256 × 192), comme les captures de BizHawk, avec la luminosité
    /// `brightness` et l'objet `layer3d` (BG0).
    pub fn image(
        &self,
        brightness: i32,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        use hadron_raster::engine2d::{Affine, Engine, Memory, Registers, Unit};
        let bottom = self;
        let oam = bottom.oam.to_bytes();
        let identity = Affine {
            pa: 0x100,
            pd: 0x100,
            ..Affine::default()
        };
        let mut vofs = [0u16; 4];
        vofs[2] = bottom.bg2_y as u16;
        let mut hofs = [0u16; 4];
        hofs[1] = bottom.bg1_x;
        let engine = Engine {
            unit: Unit::A,
            enabled: true,
            registers: Registers {
                dispcnt: bottom.dispcnt,
                bgcnt: bottom.bg_control,
                hofs,
                vofs,
                affine: [
                    identity,
                    Affine {
                        y: bottom.bg3_y << 8,
                        ..identity
                    },
                ],
                bldcnt: bottom_registers::BLDCNT,
                bldalpha: bottom_registers::BLDALPHA,
                master_bright: master_bright(brightness),
                ..Registers::default()
            },
            memory: Memory {
                palette: &bottom.palette,
                oam: &oam,
                bg_vram: &bottom.bg,
                obj_vram: &bottom.obj,
                bg_ext_palettes: &[],
                obj_ext_palettes: &bottom.obj_ext,
            },
            layer3d: None,
        };
        crate::hd::shot(engine, layer3d)
    }
}

/// L'écran Items : la logique et ce que le client en dessine.
pub struct ItemsScene {
    pub screen: ItemsScreen,
    /// La scène de l'objet en 3D (le présentoir de la scène commune, mode 2).
    pub item: ItemScene,
    /// La scène de l'objet au moment de son dessin (`HubSceneUpdate`, au début du tour) :
    /// avant un changement d'objet du même tour, l'ancien objet est encore dessiné
    /// `[CRA][code lu ; CONFIRMÉ EXP-067]`. C'est elle que peint `ItemPainter`.
    pub item_drawn: ItemScene,
    pub top: ViewerTop,
    pub bottom: ItemsBottom,
    /// Les lignes de la liste (`hadron_assets::item_rows`) et les réglages de leur objet.
    rows: Vec<ItemRow>,
    setups: Vec<ItemSetup>,
    /// Le badge du panneau (cellule 7 de `obj_m_256`).
    badge_cell: Option<hadron_formats::Cell>,
    font: Font,
    /// La luminosité que le dernier tour a écrite dans le registre de l'écran du haut, puis
    /// du bas.
    brightness: i32,
    bottom_brightness: i32,
    /// Les noms des lignes, tels que la liste les écrit.
    names: Vec<String>,
}

impl ItemsScene {
    /// L'écran ouvert sur la liste `rows`, dont les objets ont les réglages `setups` (fondus
    /// d'entrée depuis le blanc si `white`) : fonds et sprites posés, la liste ouverte écrit ses
    /// lignes (`ListMenuOpen`), puis la première montre (`HubSceneOpenScreenFresh` : l'objet en
    /// chargement, le texte de la pièce).
    pub fn new(rows: Vec<ItemRow>, setups: Vec<ItemSetup>, art: &ItemsArt, white: bool) -> Self {
        let screen = ItemsScreen::new(rows.len() as i32, white);
        let top = ViewerTop::new(
            viewer_top::ITEMS,
            &art.top,
            &art.colors,
            &art.obj,
            &art.font,
        );
        let bottom = ItemsBottom::new(art);
        let badge_cell = art.info_obj.cells_256.cells.get(panel::BADGE_CELL).cloned();
        let mut item = ItemScene::default();
        if let Some(setup) = setups.first() {
            item.open(setup.clone());
        }
        let mut scene = Self {
            screen,
            item_drawn: item.clone(),
            item,
            top,
            bottom,
            names: rows.iter().map(|r| r.name.clone()).collect(),
            rows,
            setups,
            badge_cell,
            font: art.font.clone(),
            // `SystemScreenSetupDisplay` : noir (−16) dès la mise en place.
            brightness: -16,
            bottom_brightness: -16,
        };
        scene.top.draw_rows(&scene.screen.list, &scene.names, &[]);
        scene.top.text.build_oam(&mut scene.top.memory.oam);
        scene.write_part_text(0);
        scene.bottom.text.build_oam(&mut scene.bottom.oam);
        scene
    }

    /// Les réglages des objets des lignes `rows`, lus dans la ROM.
    pub fn setups(rom: &Rom, rows: &[ItemRow]) -> Result<Vec<ItemSetup>, AssetError> {
        rows.iter()
            .map(|r| Ok(hadron_assets::load_item(rom, &r.file)?.setup()))
            .collect()
    }

    /// `GarageInfoWritePartText` pour la ligne `row` ([`write_part_text`]).
    fn write_part_text(&mut self, row: usize) {
        let (name, description) = self
            .rows
            .get(row)
            .map(|r| (r.name.clone(), r.description.clone()))
            .unwrap_or_default();
        let bottom = &mut self.bottom;
        write_part_text(&mut bottom.text, &mut bottom.obj, &self.font, &name);
        bottom.description = description;
        bottom.typed = 0;
    }

    /// `TextUpperUpdate` ([`type_description`]).
    fn type_description(&mut self) {
        let bottom = &mut self.bottom;
        type_description(
            &mut bottom.text,
            &mut bottom.obj,
            &self.font,
            &bottom.description,
            &mut bottom.typed,
        );
    }

    /// La luminosité de l'écran du haut (−16 à +16), celle du registre.
    pub fn brightness(&self) -> i32 {
        self.brightness
    }

    /// La luminosité de l'écran du bas (−16 à +16), celle du registre (le fondu 0).
    pub fn bottom_brightness(&self) -> i32 {
        self.bottom_brightness
    }

    /// L'écran du bas du dernier tour en RGBA (256 × 192), comme les captures de BizHawk, avec
    /// l'objet `layer3d` (BG0 : l'image de `ItemPainter::paint`, `None` pendant le chargement).
    pub fn bottom_image(
        &self,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        self.bottom.image(self.bottom_brightness, layer3d)
    }

    /// L'écran du haut du dernier tour en RGBA (256 × 192), comme les captures de BizHawk.
    pub fn top_image(&self) -> Vec<u8> {
        self.top.image(self.brightness)
    }

    /// Un tour, qui a duré `frames` images (`FramesSinceLastTick`), le stylet venant de toucher
    /// l'écran (`touched`) ou posé (`touching`) : le présentoir (`HubSceneUpdate`), la logique de
    /// la liste, les gestes du texte qu'elle demande, la couleur qui pulse, puis le dessin
    /// (`PartsViewerFrameEnd`).
    pub fn tour(
        &mut self,
        held: u16,
        pressed: u16,
        touched: bool,
        touching: bool,
        frames: i32,
    ) -> Tour {
        // Au large (13.6), B en caméra libre ramène à la collection, cachée jusque-là (sur la DS, la
        // liste reste visible en haut : B y quitte l'écran).
        let back = self.screen.grid.is_some()
            && self.item.free_cam
            && !self.item.list_frozen(held)
            && !self.screen.leaving
            && pressed & hadron_sim::adventure::keys::B != 0;
        let pressed = if back {
            self.item.leave_free_cam();
            self.panel_return();
            self.write_part_text(self.screen.selected.max(0) as usize);
            pressed & !hadron_sim::adventure::keys::B
        } else {
            pressed
        };
        let item = self.item.tour(held, pressed, touched, touching);
        self.item_drawn = self.item.clone();
        self.panel_step(item.free_cam_started, frames);
        let free_cam_held = self.item.list_frozen(held);
        let fading = self.screen.fades.iter().any(|f| f.active);
        // La liste fait son pas (et place le curseur du texte) seulement si le pas de l'écran
        // joue et que la sortie n'est pas demandée.
        let listed = !fading && !free_cam_held && !self.screen.leaving;
        let before = self.screen.fades;
        let mut tour = self.screen.tour(held, pressed, free_cam_held);
        if back {
            tour.sounds.push(hadron_sim::parts_viewer::sounds::BACK);
        }
        if let Some(row) = tour.shown {
            // `PartsViewerShowSelected` : `HubSceneSwapShownPartReset`, puis le texte de la pièce.
            if let Some(setup) = self.setups.get(row as usize) {
                self.item.show(setup.clone());
            }
            self.panel_return();
            self.write_part_text(row as usize);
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
        if listed {
            self.top.place_cursor(&self.screen.list);
        }
        if self.screen.list.redrawn {
            // `ListMenuUpdate` : un pas de haut ou bas redessine les lignes (`TextBoxResetCurrent`
            // ferme la case, `ListMenuDrawRows` en ouvre une neuve).
            self.top.text.close_last();
            self.top.draw_rows(&self.screen.list, &self.names, &[]);
        }
        self.top.pulse_tick(frames);
        self.draw_frame();
        tour
    }

    /// Le panneau du bas, un tour du présentoir (`RoboViewerModeInfoWait`, `BgEffectStepA(2)`,
    /// `GarageInfoSpritesAnimate`) : à l'entrée en caméra libre, les textes du bas effacés et
    /// les glissements lancés ; aux tours suivants, ils avancent.
    fn panel_step(&mut self, started: bool, frames: i32) {
        let bottom = &mut self.bottom;
        // 1. Le présentoir (`RoboViewerModeInfoWait`, puis `RoboViewerModeFreeCam`) : un pas
        // des effets de fond (`BgEffectStepA(2)`) ; l'effet s'éteint au pas qui suit celui qui
        // atteint la fin (il ne réécrit plus la place des fonds).
        if let Some(count) = bottom.scroll {
            if count >= panel::SCROLL_TOURS {
                bottom.scroll = None;
            } else {
                let count = (count + panel::SCROLL_STEP).min(panel::SCROLL_TOURS);
                bottom.scroll = Some(count);
                let w = hadron_sim::ending::ease(count, panel::SCROLL_TOURS);
                bottom.bg2_y = lerp(0, panel::BG2_TO, w) >> 12;
                bottom.bg3_y = lerp(0, panel::BG3_TO, w) >> 12;
            }
        }
        if started {
            // `TextUpperScreenResetAll` : les textes du bas effacés ; les fonds et le badge
            // s'en vont (`GarageInfoBg2Transition(0x800)`, `GarageInfoBadgeStartEffect(0x800)`).
            while bottom.text.close_last() {}
            bottom.description.clear();
            bottom.scroll = Some(0);
            bottom.badge_pending = true;
            bottom.badge_to = panel::BADGE_TO;
        }
        // 2. Les sprites (`GarageInfoBadgeAnimate`) : une interpolation demandée part de la
        // place courante (sans bouger ce tour) ; sinon, elle avance des images écoulées. Au
        // bout, le départ (`0x800`) cache le badge, l'arrivée (`0x400`) le laisse montré.
        if std::mem::take(&mut bottom.badge_pending) {
            bottom.badge_from = bottom.badge_at.0;
            bottom.badge_clock = Some(0);
        } else if let Some(clock) = bottom.badge_clock.as_mut() {
            *clock += frames;
            let w = if *clock >= panel::BADGE_FRAMES {
                bottom.badge_clock = None;
                bottom.badge_shown = bottom.badge_to != panel::BADGE_TO;
                0x1000
            } else {
                hadron_sim::ending::ease(*clock, panel::BADGE_FRAMES)
            };
            let at = lerp(bottom.badge_from, bottom.badge_to, w);
            bottom.badge_at = (at, at);
        }
    }

    /// Un autre objet montré (`HubSceneSwapShownPartReset`, mode 2) `[CRA][code lu]` : le
    /// présentoir revient au mode 9 ; BG2 et BG3 reviennent en place d'un coup
    /// (`GarageInfoBg2Transition(0x400)`, `GarageInfoBg3Transition(0x400)` : un effet encore en
    /// cours continue) ; le badge, montré, repart vers sa place (`GarageInfoBadgeStartEffect(0x400)`,
    /// au tour suivant) ; puis le texte de la pièce.
    fn panel_return(&mut self) {
        let bottom = &mut self.bottom;
        bottom.bg2_y = 0;
        bottom.bg3_y = 0;
        bottom.badge_shown = true;
        bottom.badge_pending = true;
        bottom.badge_to = panel::BADGE_FROM;
    }

    /// `PartsViewerFrameEnd` : les sprites du texte, le curseur, les cellules
    /// (`PartsViewerDrawListCells`), puis les animations avancent (après l'envoi de l'OAM).
    fn draw_frame(&mut self) {
        self.type_description();
        self.bottom.text.build_oam(&mut self.bottom.oam);
        self.bottom.draw_badge(self.badge_cell.as_ref());
        self.top.draw_frame(&self.screen.list, 0);
    }
}

/// `GarageInfoWritePartText` (écran d'informations du bas, Items, Battle Data, Garage) : les
/// textes du bas remis à zéro (`TextUpperScreenResetAll`), le nom écrit d'un coup dans sa plaque,
/// la case de la description ouverte (elle s'écrira au fil des tours, [`type_description`]).
pub fn write_part_text(text: &mut TextLayer, obj: &mut [u8], font: &Font, name: &str) {
    write_part_text_with_icons(text, obj, font, &[], name);
}

/// Comme [`write_part_text`], pour un nom qui peut porter des icônes en ligne (la tête de mort des
/// pièces « Illegal », le diamant de Carat…), prises dans la planche `icon_art`
/// (`hadron_assets::load_text_icons`), en palette du texte + 1 `[CRA][CONFIRMÉ AJ3 : « Carat◆ »,
/// relevé rival_cat_yes ; EXP-074, lot g]`.
pub fn write_part_text_with_icons(
    text: &mut TextLayer,
    obj: &mut [u8],
    font: &Font,
    icon_art: &[u8],
    name: &str,
) {
    while text.close_last() {}
    text.set_box(bottom_text::NAME_BOX);
    text.open_next(obj);
    // Un nom vide (les boîtes de la boutique de dioramas) n'écrit rien : la case garde la
    // palette 0 `[CRA][CONFIRMÉ EXP-073]`.
    if !name.is_empty() {
        text.print(obj, font, icon_art, bottom_text::INK, name);
    }
    text.set_box(bottom_text::DESCRIPTION_BOX);
    text.open_next(obj);
}

/// `TextUpperUpdate` : 3 caractères de plus de la description (tant qu'elle n'est pas finie),
/// dès le premier passage après `TextSetMessage` (contrairement à la fiche de Notes)
/// `[CRA][CONFIRMÉ EXP-067]`.
pub fn type_description(
    text: &mut TextLayer,
    obj: &mut [u8],
    font: &Font,
    description: &str,
    typed: &mut usize,
) {
    if *typed > description.chars().count() {
        return;
    }
    *typed += bottom_text::TYPED_PER_TOUR;
    if let Some(canvas) = text.current(bottom_text::INK) {
        canvas.print_typed(obj, font, description, Pitch::Proportional, *typed);
    }
}

/// Les modèles des objets du catalogue, par nom de fiche (`ITM04`), décodés une fois au
/// lancement (ADR-0008).
pub type ItemLooks = std::collections::HashMap<String, crate::item_view::ItemLook>;

/// Une séance d'Items menée tour par tour dans le client : la scène, le rastériseur de l'objet,
/// et les deux images de chaque tour (EXP-067, Items, partie e).
///
/// Image : deux calques qui ne partent pas au même moment. La puce 3D montre l'objet d'un tour
/// dès l'image qui suit l'échange de ses tampons, la 2D une image plus tard : pendant la
/// première image d'un tour, la 2D est encore celle du tour d'avant, et l'objet déjà le nouveau
/// (s'il en dessine un ; une image vide n'a pas d'avance) `[CRA][CONFIRMÉ EXP-067]`.
pub struct ItemsSession {
    pub scene: ItemsScene,
    renderer: hadron_raster::render::Renderer,
    /// Le stylet posé au tour d'avant (pour savoir s'il vient de toucher).
    touching: bool,
    /// L'objet du dernier tour, et les deux images (haut, bas) : la première, puis la seconde.
    layer: Option<crate::hd::Painted>,
    images: [crate::garage_scene::Shots; 2],
    /// Au large (13.6, maquette I4) : le fond de l'écran du bas, le cadrage de l'objet montré (d'après
    /// la place de son premier dessin), et l'écran de ce tour, fait à la première demande.
    showcase: std::cell::RefCell<crate::shop_wide::ShowcaseBack>,
    framing: Option<(String, crate::shop_wide::Window)>,
    wide: std::cell::OnceCell<crate::garage_scene::Shots>,
    /// De la collection (0) à la caméra libre (1), où l'objet a tout l'écran.
    free: f32,
}

/// La place de l'objet au large, entre la collection et son texte (pixels DS).
const STAGE: [f32; 4] = [123.0, 7.0, 212.0, 124.0];
/// L'objet au large : 1,15 fois la taille de la DS au plus.
const LARGEST: f32 = 1.15;
/// Les tours que met la collection à s'effacer.
const FREE_TOURS: f32 = 8.0;

/// Les petites images des objets, par nom de fiche.
pub type ItemThumbs = std::collections::HashMap<String, crate::hud_wide::HudSheet>;

/// La petite image de chaque objet : lui-même, tel que l'écran le montre au repos, rogné et réduit
/// à la case de la collection (21 × 19 pixels DS, quatre fois plus fins).
pub fn item_thumbs(looks: &ItemLooks, setups: &[ItemSetup]) -> ItemThumbs {
    const CELL: (f32, f32) = (84.0, 76.0);
    let mut renderer = hadron_raster::render::Renderer::new();
    let mut thumbs = ItemThumbs::new();
    for setup in setups {
        let Some(look) = looks.get(&setup.name) else {
            continue;
        };
        let mut scene = ItemScene::default();
        scene.open(setup.clone());
        // (Il se montre au sixième tour.)
        for _ in 0..8 {
            scene.tour(0, 0, false, false);
        }
        let list = look.draw_list(&scene);
        let image =
            crate::software::render_list(&mut renderer, look.video_memory(), &list).to_rgba8();
        let sheet = crate::hud_wide::HudSheet::trimmed(&image, 256).reduced(CELL);
        thumbs.insert(setup.name.clone(), sheet);
    }
    thumbs
}

/// Le cercle du décor (son milieu à la colonne 36) sort de 8 pixels à gauche de l'écran de la DS :
/// dans le décor répété `back`, il serait coupé. Son bord perdu est le miroir de son bord droit.
fn close_circle(back: &mut [u8]) {
    use crate::hd::{BACK_BAND, BACK_WIDTH};
    const ROW: usize = 4 * BACK_WIDTH as usize;
    for row in back.as_chunks_mut::<ROW>().0 {
        for x in (1..=8).flat_map(|k| [-k, 256 - k]) {
            let column = |x: i32| 4 * (BACK_BAND as i32 + x) as usize;
            let (to, from) = (column(x), column(72 - (x + 8).rem_euclid(256) + 8));
            for c in 0..3 {
                row[to + c] = row[to + c].max(row[from + c]);
            }
        }
    }
}

/// Le rectangle (x0, y0, x1, y1) que les polygones de `list` couvrent sur l'image de la DS, même
/// au-delà de ses bords.
pub(crate) fn seen_box(list: &crate::software::DrawList) -> Option<[f32; 4]> {
    // Réduite de moitié, une image deux fois plus large tient à l'écran.
    let half = list.reframed(0.5, (0.0, 0.0));
    let points = (half.polygons.iter())
        .flat_map(|p| &p.polygon.vertices)
        .map(|v| (2.0 * v.x as f32 - 128.0, 2.0 * v.y as f32 - 96.0));
    points.fold(None, |seen: Option<[f32; 4]>, (x, y)| {
        let [x0, y0, x1, y1] = seen.unwrap_or([x, y, x, y]);
        Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)])
    })
}

impl ItemsSession {
    /// La séance ouverte sur la scène `scene` (sa mise en place faite).
    pub fn new(scene: ItemsScene, looks: &ItemLooks) -> Self {
        let mut session = Self {
            scene,
            renderer: hadron_raster::render::Renderer::new(),
            touching: false,
            layer: None,
            images: Default::default(),
            showcase: Default::default(),
            framing: None,
            wide: Default::default(),
            free: 0.0,
        };
        session.layer = session.paint(looks);
        let shown = session.current();
        session.images = [shown.clone(), shown];
        session
    }

    /// L'objet que la scène dessine (au début de son dernier tour), s'il y en a un.
    fn paint(&mut self, looks: &ItemLooks) -> Option<crate::hd::Painted> {
        let item = &self.scene.item_drawn;
        let look = item
            .model()
            .filter(|_| item.drawn())
            .and_then(|name| looks.get(name))?;
        Some(look.render_with(&mut self.renderer, item))
    }

    /// Les deux écrans du dernier tour, avec son objet.
    fn current(&self) -> crate::garage_scene::Shots {
        let (bottom, hd) = self.scene.bottom_image(self.layer.as_ref());
        ((self.scene.top_image(), bottom), [None, hd])
    }

    /// Un tour, avec les touches tenues et appuyées, le stylet, et les images qu'il a duré.
    pub fn tour(
        &mut self,
        held: u16,
        pressed: u16,
        touching: bool,
        frames: i32,
        looks: &ItemLooks,
    ) -> Tour {
        // La 2D du tour d'avant, gardée pour la première image de celui-ci.
        let top = self.scene.top_image();
        let bottom = self.scene.bottom.clone();
        let brightness = self.scene.bottom_brightness();
        let touched = touching && !self.touching;
        self.touching = touching;
        let tour = self.scene.tour(held, pressed, touched, touching, frames);
        let layer = self.paint(looks);
        let early = layer.as_ref().or(self.layer.as_ref());
        let (early_bottom, early_hd) = bottom.image(brightness, early);
        self.images[0] = ((top, early_bottom), [None, early_hd]);
        self.layer = layer;
        self.images[1] = self.current();
        self.wide = Default::default();
        let item = &self.scene.item_drawn;
        let step = if self.scene.item.free_cam { 1.0 } else { -1.0 } / FREE_TOURS;
        self.free = (self.free + step).clamp(0.0, 1.0);
        // Un autre objet se montre : son cadrage, d'après son premier dessin.
        if let Some(name) = item.model().filter(|_| item.drawn())
            && self.framing.as_ref().is_none_or(|(n, _)| n != name)
            && let Some(seen) = looks
                .get(name)
                .and_then(|look| seen_box(&look.draw_list(item)))
        {
            let window = crate::shop_wide::Window::fitted(seen, STAGE, LARGEST);
            self.framing = Some((name.to_owned(), window));
        }
        tour
    }

    /// Items au large, sous son HUD (13.6, maquette I4) : l'objet sur le décor du jeu, sans cadre,
    /// à droite de la collection ; en caméra libre, comme sur la DS, élargi.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        self.wide.get_or_init(|| self.wide_shot()).clone()
    }

    fn wide_shot(&self) -> crate::garage_scene::Shots {
        use crate::shop_wide::{FULL, shot};
        let ((_, bottom), recipes) = &self.images[1];
        let b = &self.scene.bottom;
        let mut showcase = self.showcase.borrow_mut();
        let mut back = showcase.shown(&b.bg, &b.palette, b.bg_control, b.bg1_x, 256);
        close_circle(&mut back);
        let window = (self.framing.as_ref()).map_or(FULL, |(_, w)| w.grown(self.free));
        let model = recipes[1].as_ref().map(|r| &r.scene);
        // (Aucun décor autour : la fenêtre est toute l'image.)
        let (top, recipe) = shot(&[], &window, &back, model, self.scene.bottom_brightness());
        ((top, bottom.clone()), [recipe, None])
    }

    /// Ce que le HUD au large montre de ce tour, avec les petites images `thumbs`.
    pub fn hud_values(
        &self,
        thumbs: &std::sync::Arc<ItemThumbs>,
    ) -> crate::garage_hud::GarageHudValues {
        let scene = &self.scene;
        let line = scene.screen.selected.max(0) as usize;
        let shown = scene.rows.get(line);
        let text = |f: fn(&ItemRow) -> &String| shown.map(f).cloned().unwrap_or_default();
        crate::garage_hud::GarageHudValues {
            items: Some(crate::garage_hud::ItemsValues {
                files: scene.rows.iter().map(|r| r.file.clone()).collect(),
                line,
                name: text(|r| &r.name),
                description: text(|r| &r.description),
                free: crate::shop_wide::eased(self.free),
                thumbs: thumbs.clone(),
            }),
            light: 1.0 - scene.bottom_brightness().unsigned_abs() as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Le dernier tour dessine-t-il un objet ?
    pub fn has_object(&self) -> bool {
        self.layer.is_some()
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
