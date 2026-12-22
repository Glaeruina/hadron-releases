//! La boutique de pièces dans le client (12.4, jour 2, EXP-073) : la logique
//! `hadron_sim::shop::parts::PartsShop` et le dessin de l'écran du haut (moteur B : les rayons,
//! la liste, le texte) `[CRA][code lu ; CONFIRMÉ états 2D et captures, traces/shop/]`.
//!
//! Image : la simulation dit où l'on est (rayon, ligne, question…) ; ici on refait, à chaque
//! tour, les gestes de dessin du jeu dans le même ordre : chaque cellule posée prend la case
//! d'OAM suivante, chaque texte la case de texte suivante.
//!
//! Le moteur B : BG0 le fond rose qui défile, BG1 le cadre (rayons ou liste) mélangé à moitié,
//! les sprites (cellules `Cell1` aux rayons, `Cell2` dans une liste ; cases d'OAM 0 à 0x33) et
//! le texte (`PartsShopTextSysCreate` : `TextSysCreateBitmapMode(…, 1, 0x35, 0x4B, 0x10000,
//! 0xE, …)` : cases 0x35 à 0x7F, tuiles dès `0x11000`, palette 14).

use hadron_assets::PartsShopArt;
use hadron_formats::{Cell, Font};
use hadron_raster::engine2d::{Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::part_view::{Part, PartView};
use hadron_sim::shop::parts::{Exit, LEGS_SHELF, PartsShop, SHELF_GENRES, STAGE_SHELF, VISIBLE};

use crate::battle_data_scene::{BattleDataArt, BattleDataBottom, BattleDataContent};
use crate::cell_anim::CellAnimation;
use crate::garage_scene::EngineMemory;
use crate::hud2d::{Oam, affine_matrices};
use crate::text_layer::{TextBox, TextLayer};

/// Les registres du moteur B, relevés (`traces/shop/boutique-pieces-probe/`).
mod registers {
    pub const DISPCNT: u32 = 0x0021_1310;
    pub const BGCNT: [u16; 4] = [0x0087, 0x0196, 0x0195, 0x0394];
    pub const BLD: (u16, u16) = (0x0142, 0x0808);
}

/// Les places de la mémoire des fonds (comme l'écran d'effacement) : le fond rose (tuiles en
/// `0x4000`, carte en 0), le cadre (tuiles en `0x14000`, carte en `0x800`).
mod vram {
    pub const BACK_TILES: usize = 0x4000;
    pub const BACK_MAP: usize = 0;
    pub const FRAME_TILES: usize = 0x14000;
    pub const FRAME_MAP: usize = 0x800;
}

const CELLS_OAM: (usize, usize) = (0, 0x34);
const TEXT_OAM: (usize, usize) = (0x35, 0x4B);
const TEXT_TILE: usize = 0x11000 / 128;
/// La première tuile des icônes en ligne (4 au plus : une par ligne) `[CRA][code lu :
/// PartsShopTextSysCreate]`.
const ICON_TILE: usize = 0x10000 / 128;
const TEXT_PALETTE: u16 = 14;
const INK: u8 = 8;
const INK_OWNED: u8 = 9;

/// La couleur qui pulse (`PalColorPulseTick(+0x54C2, 0x18, 0x1E, +0x54C0)`) : les couleurs 12 à
/// 15 de la palette des sprites (octet `0x18`).
const PULSE_AT: usize = 0x18;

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
const GROUP_BOX: TextBox = TextBox {
    x: 0x6F,
    y: 0x75,
    width: 0x100,
    height: 0x20,
};
/// Les lignes de la liste (`0x0215640C`) : x 0x54, hauteur 0x10.
const LINE_Y: [i32; 4] = [24, 45, 66, 87];

/// Ce que la boutique lit dans la ROM.
pub struct PartsShopArtSet {
    pub art: PartsShopArt,
    pub font: Font,
    /// Les messages de `msg_system`, développés (`CommonMsgGetText(1, n)`).
    pub system: Vec<String>,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// L'écran du bas d'une liste : celui de *Battle Data* (la vitrine en mode 0 suit le chemin
    /// du cas 3 de `HubSceneUpdate` ; mêmes registres du moteur A, relevés).
    pub viewer: BattleDataArt,
}

impl PartsShopArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let system =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?
                .iter()
                .map(|m| hadron_assets::expand_message_codes(&m.raw))
                .collect();
        Ok(Self {
            art: hadron_assets::load_parts_shop_art(rom)?,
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
            viewer: BattleDataArt::load(rom)?,
        })
    }
}

/// Le contenu de la vitrine pour les rayons de `shop` : chaque ligne comme une ligne de *Battle
/// Data* (nom, description, valeurs du panneau, Robo d'exposition ou arène).
pub fn shop_content(
    rom: &hadron_rom::Rom,
    game: &hadron_formats::GameBlock,
    shop: &PartsShop,
) -> anyhow::Result<BattleDataContent> {
    let mut rows: [Vec<hadron_assets::ItemRow>; 6] = Default::default();
    for (k, lines) in shop.shelves.iter().enumerate() {
        let all = hadron_assets::catalog_rows(rom, SHELF_GENRES[k], &[0x0F; 0x100])?;
        rows[k] = lines
            .iter()
            .filter_map(|l| all.iter().find(|r| r.file == l.name).cloned())
            .collect();
    }
    BattleDataContent::from_rows(rom, game, None, rows)
}

/// Les textes des lignes de chaque rayon, dans l'ordre des rayons de la boutique : le nom affiché
/// (`PartDisplayName`) et l'intitulé du groupe (`PartGroupLabel`).
#[derive(Clone, Debug, Default)]
pub struct ShelfTexts {
    pub names: [Vec<String>; 6],
    pub groups: [Vec<String>; 6],
}

impl ShelfTexts {
    /// Les textes des lignes `shop` (rayons de la simulation).
    pub fn load(rom: &hadron_rom::Rom, shop: &PartsShop) -> anyhow::Result<Self> {
        let list = hadron_assets::load_garage_list_texts(rom)?;
        let mut out = Self::default();
        for (k, lines) in shop.shelves.iter().enumerate() {
            let genre = SHELF_GENRES[k];
            for line in lines {
                out.names[k].push(
                    hadron_assets::part_display_name(rom, genre, &line.name).unwrap_or_default(),
                );
                let group = (k < 5)
                    .then(|| hadron_assets::part_group(rom, genre, &line.name))
                    .flatten()
                    .and_then(|g| list.labels[k].get(g as usize).cloned());
                out.groups[k].push(group.unwrap_or_default());
            }
        }
        Ok(out)
    }
}

/// La boutique en cours.
pub struct PartsShopScene {
    pub shop: PartsShop,
    pub texts: ShelfTexts,
    pub top: EngineMemory,
    text: TextLayer,
    /// Les animations du jeu de cellules ouvert (rayons ou liste) et lequel.
    anims: Vec<CellAnimation>,
    list_open: bool,
    /// Le défilement du fond rose (flottants, `+0x5580`, `+0x5584`), et celui que montrent les
    /// registres : `SetBgScrollB` range la valeur, écrite au retour de balayage suivant.
    scroll: (f32, f32),
    shown_scroll: (f32, f32),
    /// La couleur qui pulse : quatre couleurs, la phase, les couleurs en attente du VBlank.
    pulse: [u16; 4],
    phase: i32,
    queued_pulse: Option<[u16; 4]>,
    /// L'OAM des cellules et du texte de ce tour, posée au début du tour suivant
    /// (`NNS_G2dApplyOamManagerToHW`, `TextLowerFlushOam` dans `PartsShopVBlankStep`).
    pending_oam: Option<Oam>,
    /// Le dernier état dessiné (le jeu de cellules change aux ouvertures).
    drawn_state: u8,
    /// La durée relue après `FrameStart`, celle de la couleur qui pulse.
    real_frames: u8,
    /// L'écran du bas : aux rayons, le fond rose (BG1 du moteur A) ; dans une liste garnie, la
    /// vitrine (`BattleDataBottom` et le présentoir), et la ligne montrée (rayon, rang).
    pub lower: EngineMemory,
    pub content: BattleDataContent,
    pub bottom: BattleDataBottom,
    pub view: PartView,
    pub shown: Option<(usize, usize)>,
    /// La frappe de la description à finir d'un coup au tour suivant.
    fast: bool,
}

impl PartsShopScene {
    /// La boutique ouverte (`PartsShopInit`) : le fond rose et le cadre des rayons posés, les
    /// cellules des rayons créées.
    pub fn new(
        set: &PartsShopArtSet,
        shop: PartsShop,
        texts: ShelfTexts,
        content: BattleDataContent,
    ) -> Self {
        let art = &set.art;
        // Le bas aux rayons (`PartsShopLoadTopBg` : BG1 du moteur A) : le fond rose aux mêmes
        // places que celui du haut.
        let mut lower = EngineMemory::new(0x80000);
        put(&mut lower.bg, vram::BACK_TILES, &art.back_tiles);
        put(&mut lower.bg, vram::BACK_MAP, &art.back_map);
        put(&mut lower.palette, 0, &art.back_palette);
        let mut top = EngineMemory::new(0x20000);
        put(&mut top.bg, vram::BACK_TILES, &art.back_tiles);
        put(&mut top.bg, vram::BACK_MAP, &art.back_map);
        put(&mut top.palette, 0, &art.back_palette);
        // La police (`TextLoadFontPalette(0)`) : palettes 14 et 15 des sprites.
        let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
        let n = set.font_colors.len().min(0x40);
        top.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        let mut text = TextLayer::new(TEXT_OAM.0, TEXT_OAM.1, TEXT_TILE, TEXT_PALETTE);
        text.icon_tile = ICON_TILE;
        let mut scene = Self {
            shop,
            texts,
            top,
            text,
            anims: Vec::new(),
            list_open: true,
            scroll: (0.0, 0.0),
            shown_scroll: (0.0, 0.0),
            pulse: [0; 4],
            phase: 0,
            queued_pulse: None,
            pending_oam: None,
            drawn_state: 0,
            real_frames: 0,
            lower,
            content,
            bottom: BattleDataBottom::new(&set.viewer),
            view: PartView::default(),
            shown: None,
            fast: false,
        };
        scene.open_cells(set, false);
        scene
    }

    /// `CellSetCreate` : le jeu de cellules des rayons (`Cell1`, `obj1`) ou de la liste
    /// (`Cell2`, `obj2`), ses animations lancées, son cadre de fond (`scr1A`, `scr1B`), et les
    /// couleurs qui pulsent relues dans la palette.
    fn open_cells(&mut self, set: &PartsShopArtSet, list: bool) {
        let art = &set.art;
        if list == self.list_open && !self.anims.is_empty() {
            return;
        }
        self.list_open = list;
        let (cells, tiles, map) = if list {
            (&art.list, &art.list_tiles, &art.list_map)
        } else {
            (&art.shelves, &art.shelves_tiles, &art.shelves_map)
        };
        put(&mut self.top.obj, 0, &cells.tiles);
        put(&mut self.top.bg, vram::FRAME_TILES, tiles);
        put(&mut self.top.bg, vram::FRAME_MAP, map);
        // `CellSetCreate` : toute la palette des sprites ; la police reste en palette 14.
        let font = self.top.palette[0x3C0..0x400].to_vec();
        put(&mut self.top.palette, 0x200, &art.obj_palette);
        self.top.palette[0x3C0..0x400].copy_from_slice(&font);
        self.anims = cells
            .sequences
            .iter()
            .map(|s| {
                let mut a = CellAnimation::new(s);
                a.start(0x1000);
                a
            })
            .collect();
        // `PartsShopOpenShelves` (aux rayons seulement) : les couleurs qui pulsent relues.
        if !list {
            for (k, c) in self.pulse.iter_mut().enumerate() {
                let at = PULSE_AT + 2 * k;
                *c = u16::from_le_bytes([art.obj_palette[at], art.obj_palette[at + 1]]);
            }
        }
        // Le texte repart d'une page vide (`TextLoadFontPalette`, drapeau du texte posé).
        self.shop.dirty = true;
    }

    /// Le début d'un tour (`PartsShopVBlankStep`) : ce que le tour d'avant a laissé en attente
    /// (OAM, couleur qui pulse), puis le défilement du fond rose.
    fn vblank(&mut self, frames: u8) {
        if let Some(oam) = self.pending_oam.take() {
            self.top.oam = oam;
        }
        if let Some(colors) = self.queued_pulse.take() {
            for (k, c) in colors.iter().enumerate() {
                let at = 0x200 + PULSE_AT + 2 * k;
                self.top.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        self.shown_scroll = self.scroll;
        let step = 0.375 * f32::from(frames);
        self.scroll.0 -= step;
        self.scroll.1 += step;
    }

    /// Le début du tour seul (`PartsShopVBlankStep`) : ce que l'écran montre au moment où le
    /// jeu fait son pas. [`PartsShopScene::tour`] le fait d'abord lui-même ; `begin` permet de
    /// prendre l'image entre les deux, puis `finish` fait la logique et le dessin.
    pub fn begin(&mut self, frames: u8) {
        self.vblank(frames);
    }

    /// La logique puis le dessin, après [`PartsShopScene::begin`].
    pub fn finish(
        &mut self,
        set: &PartsShopArtSet,
        pad: &mut Pad,
        frames: u8,
        now: u8,
    ) -> Option<Exit> {
        let before = self.shop.state;
        let line_before = (self.shop.shelf, self.shop.top + self.shop.cursor);
        let exit = self.shop.tour(pad, frames);
        let after = self.shop.state;
        // `PartsShopResetRoboAnims` : un autre rayon, les six pièces allumées du Robo reprises à
        // leur première image `[CRA][code lu ; CONFIRMÉ EXP-074 : icons_shop]`.
        if before == 1 && self.shop.shelf != line_before.0 {
            for a in &mut self.anims[1..=6] {
                a.start(0x1000);
            }
        }
        let opened = matches!((before, after), (2, 3) | (4, 1));
        // La vitrine (`PartsShopOpenShelf`, `PartsShopShowListPart`, `PartsShopOpenShelves`).
        match (before, after) {
            (2, 3) => self.show_line(set, true),
            (4, 1) => {
                self.view.close();
                self.shown = None;
            }
            (3, 3) if (self.shop.shelf, self.shop.top + self.shop.cursor) != line_before => {
                self.show_line(set, false);
            }
            _ => {}
        }
        if exit.is_none() {
            self.real_frames = now;
            let frames = if opened { 1 } else { frames };
            self.draw(set, frames);
            // `HubSceneUpdate` à la fin du dessin : le présentoir, les jauges, le panneau ; puis
            // `TextUpperUpdate` : trois lettres de plus de la description.
            if self.shown.is_some() {
                // `HubSceneUpdate` relit `FramesSinceLastTick` après `FrameStart`.
                let presenter = self.view.tour(i32::from(now));
                // Le fond de l'arène montrée, avec sa tâche (`TurntableJobLoadBg`).
                if presenter.ran == Some((hadron_sim::part_view::Job::TableBg, true))
                    && let Some((_, row)) = self.shown
                    && let Some(back) = self.content.arenas.get(row)
                {
                    let colors: Vec<u8> =
                        back.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
                    let b = &mut self.bottom;
                    hadron_assets::place_back(
                        &mut b.bg,
                        &mut b.palette,
                        &back.tiles,
                        &back.map,
                        &colors,
                    );
                }
                self.bottom.panel_step(&set.viewer);
                // A ou B appuyée, ou L tenue, pendant la frappe : le reste de la description
                // écrit d'un coup au tour suivant (comme l'annonce d'une pièce, `part_get`).
                if std::mem::take(&mut self.fast) {
                    self.bottom.type_rest();
                }
                let typing = self.bottom.typing();
                self.bottom.type_step(&set.viewer);
                use hadron_sim::shop::keys;
                self.fast =
                    typing && (pad.pressed & (keys::A | keys::B) != 0 || pad.held & 0x0200 != 0);
            }
        }
        exit
    }

    /// Le retour de *Test Fire* (`PartsShopResumeAfterTestFire`) : le rayon ouvert, la place
    /// gardée remise, sa ligne montrée dans la vitrine (la pièce de la ligne gardée, pas celle de
    /// la ligne 0 : `PartsShopOpenShelf` ne fait que demander le panneau) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073 : film boutique-testfire, image 1 440]`.
    pub fn resume(&mut self, set: &PartsShopArtSet, exit: &Exit) {
        self.shop.resume(exit);
        self.show_line(set, true);
    }

    /// La ligne du curseur montrée dans la vitrine : ouverte (`HubSceneOpenScreenFresh`) ou
    /// échangée (`HubSceneSwapShownPart`) ; un rayon vide ne l'ouvre pas.
    fn show_line(&mut self, set: &PartsShopArtSet, opened: bool) {
        let tab = usize::from(self.shop.shelf);
        let row = usize::from(self.shop.top + self.shop.cursor);
        let Some(setup) = self.content.setups[tab].get(row).cloned() else {
            return;
        };
        match (Part::of_screen(SHELF_GENRES[tab]), opened) {
            (None, true) => self.view.open_arena(setup.bounds),
            (None, false) => self.view.swap_arena(setup.bounds),
            (Some(part), true) => self.view.open(part, setup.sizes, setup.framing),
            (Some(part), false) => self
                .view
                .swap(part, setup.sizes[part as usize], setup.framing),
        }
        self.shown = Some((tab, row));
        let stats = self.content.stats[tab].get(row).copied();
        let (name, description) = self.content.rows[tab]
            .get(row)
            .map(|r| (r.name.clone(), r.description.clone()))
            .unwrap_or_default();
        if opened {
            self.bottom.fresh_panel();
        }
        self.bottom
            .show(&set.viewer, tab, opened, stats, (&name, &description));
    }

    /// Le réglage de la ligne montrée (pour la 3D).
    pub fn shown_setup(&self) -> Option<&crate::battle_data_scene::RowSetup> {
        let (tab, row) = self.shown?;
        self.content.setups[tab].get(row)
    }

    /// Le défilement de BG1 du bas dans une liste garnie : `PartsShopVBlankStep` l'écrit à 0 à
    /// chaque début de tour, et seul le plateau qui tourne le réécrit ensuite d'après son angle
    /// `[CRA][code lu ; CONFIRMÉ EXP-073 : échanges d'arène]`.
    pub fn list_bg_scroll(&self) -> i32 {
        if self.view.table.turning() {
            self.view.table.bg_scroll()
        } else {
            0
        }
    }

    /// L'écran du bas (RGBA), à la luminosité A : la vitrine avec la 3D `layer3d`, ou le fond
    /// rose.
    pub fn bottom_image(
        &self,
        layer3d: Option<&crate::hd::Painted>,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        let bright = i32::from(self.shop.bright_a);
        if self.shown.is_some() {
            return self.bottom.image(bright, self.list_bg_scroll(), layer3d);
        }
        let mut registers = Registers {
            dispcnt: 0x8011_1318,
            bgcnt: [0x3882, 0x0087, 0x1F8D, 0x0084],
            bldcnt: 0x334C,
            bldalpha: 0x0808,
            ..Registers::default()
        };
        (registers.hofs[1], registers.vofs[1]) = self.scroll_registers();
        (
            self.lower.image_with(Unit::A, registers, bright, None),
            None,
        )
    }

    /// Un tour : le début (VBlank), la logique, puis le dessin ; rend la sortie de la boutique.
    /// `frames` : la durée lue au début du tour (`PartsShopVBlankStep`, la vitesse de la scène :
    /// fondus, animations) ; `now` : la durée relue après `FrameStart` (qui l'a remise à jour),
    /// que lit la couleur qui pulse : c'est la vitesse que la scène prendra au tour suivant.
    pub fn tour(
        &mut self,
        set: &PartsShopArtSet,
        pad: &mut Pad,
        frames: u8,
        now: u8,
    ) -> Option<Exit> {
        self.begin(frames);
        // Une ouverture de rayon ou le retour aux rayons (`PartsShopSetSpeed(1)`) : le dessin
        // de ce tour avance d'une seule image (dans `finish`).
        self.finish(set, pad, frames, now)
    }

    fn anim(&mut self, k: usize, frames: u8) {
        if let Some(a) = self.anims.get_mut(k) {
            a.step(i32::from(frames) << 12);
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

    /// `PalColorPulseTick` : la phase avance de 4 par image, la 4ᵉ couleur refaite, en file.
    /// La phase est un mot de 32 bits en `+0x54C0`, dont la moitié haute **est** la première
    /// couleur (`+0x54C2`) : tant qu'elle n'est pas nulle, le mot dépasse 199 et retombe à 0,
    /// ce qui efface aussi cette couleur `[CRA][code lu]`.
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

    /// Le dessin de l'état (`PartsShopDraw`).
    fn draw(&mut self, set: &PartsShopArtSet, frames: u8) {
        let state = self.shop.state;
        let list = !matches!(state, 0 | 1 | 2 | 10 | 11);
        if list != self.list_open || self.anims.is_empty() {
            self.open_cells(set, list);
        }
        self.drawn_state = state;
        let art = &set.art;
        let cells = if list {
            &art.list.cells.cells
        } else {
            &art.shelves.cells.cells
        };
        let mut oam = Oam::default();
        oam.begin(CELLS_OAM.0, CELLS_OAM.1);
        if list {
            self.draw_list(&mut oam, cells, frames);
        } else {
            self.draw_shelves(&mut oam, cells, frames);
        }
        oam.finish();
        if self.shop.dirty {
            self.refresh_text(set);
            self.shop.dirty = false;
        }
        // Le texte dans ses cases (`build_oam` cache lui-même les cases restantes).
        self.text.build_oam(&mut oam);
        self.pending_oam = Some(oam);
    }

    /// `PartsShopDrawShelves` : les planches, les six icônes, le titre, le bouton, le Robo et
    /// sa pièce allumée, *Back* et *Confirm*, le curseur.
    fn draw_shelves(&mut self, oam: &mut Oam, cells: &[Cell], frames: u8) {
        let cell = |oam: &mut Oam, n: usize, (x, y): (i32, i32)| {
            if let Some(c) = cells.get(n) {
                oam.draw_cell(c, x, y);
            }
        };
        cell(oam, 0x1D, (0x64, 0x76));
        cell(oam, 0x1E, (0x64, 0x46));
        const ICON_AT: [(i32, i32); 6] = [
            (0x34, 0x34),
            (0x64, 0x34),
            (0x94, 0x34),
            (0x34, 0x64),
            (0x64, 0x64),
            (0x94, 0x64),
        ];
        for (k, &at) in ICON_AT.iter().enumerate() {
            let stocked = !self.shop.shelves[k].is_empty();
            cell(oam, if stocked { 0xE + k } else { 0x14 + k }, at);
        }
        cell(oam, 0x21, (0x80, 0xC));
        cell(oam, 0x20, (0x9A, 0xA9));
        self.draw_anim(oam, cells, 0, (0xD7, 0x50));
        const ROBO_AT: [(i32, i32); 6] = [
            (0xD7, 0x50),
            (0xC7, 0x50),
            (0xE7, 0x50),
            (0xD7, 0x30),
            (0xD7, 0x68),
            (0xD7, 0x78),
        ];
        let shelf = usize::from(self.shop.shelf);
        self.draw_anim(oam, cells, shelf + 1, ROBO_AT[shelf]);
        self.anim(shelf + 1, frames);
        for (k, at) in [(9, (0x9E, 0xBA)), (10, (0xD8, 0xBA))] {
            self.draw_anim(oam, cells, k, at);
            self.anim(k, frames);
        }
        let at = ICON_AT[shelf];
        self.draw_anim(oam, cells, 0x11, at);
        self.anim(0x11, frames);
    }

    /// `PartsShopDrawList`, `…Question`, `…Message` : la liste et ses cellules.
    fn draw_list(&mut self, oam: &mut Oam, cells: &[Cell], frames: u8) {
        let s = &self.shop;
        let (state, shelf, cursor, top, lines) = (
            s.state,
            usize::from(s.shelf),
            s.cursor,
            s.top,
            usize::from(s.lines),
        );
        let count = s.shelves[shelf].len();
        let cell = |oam: &mut Oam, n: usize, (x, y): (i32, i32)| {
            if let Some(c) = cells.get(n) {
                oam.draw_cell(c, x, y);
            }
        };
        let back_confirm = |me: &mut Self, oam: &mut Oam| {
            for (k, at) in [(4, (0x9E, 0xBA)), (3, (0xD8, 0xBA))] {
                me.draw_anim(oam, cells, k, at);
                me.anim(k, frames);
            }
        };
        match state {
            5 | 6 => {
                back_confirm(self, oam);
                cell(oam, 0x16, (0x9A, 0xA9));
                cell(oam, 0x15, (0x9A, 0x97));
                cell(oam, 0xF + shelf, (0x1E, 0x20));
                let y = if self.shop.answer == 0 { 0x90 } else { 0xA0 };
                self.draw_anim(oam, cells, 0x11, (0xC, y));
                self.anim(0x11, frames);
                self.pulse_tick(self.real_frames);
            }
            8 | 9 => {
                cell(oam, 0x16, (0x9A, 0xA9));
                cell(oam, 0x15, (0x9A, 0x97));
                cell(oam, 0xF + shelf, (0x1E, 0x20));
            }
            _ => {
                // Les étiquettes NEW des lignes visibles ni vues ni possédées.
                for (k, y) in LINE_Y.iter().enumerate().take(lines) {
                    let line = &self.shop.shelves[shelf][usize::from(top) + k];
                    if !line.seen && !line.owned {
                        self.draw_anim(oam, cells, 0xD + k, (0x3A, y + 8));
                    }
                }
                for k in 0xD..=0x10 {
                    self.anim(k, frames);
                }
                back_confirm(self, oam);
                if count != 0 {
                    if self.shop.shelf != STAGE_SHELF {
                        cell(oam, 6, (0xDA, 6));
                    }
                    cell(oam, 0x15, (0x9A, 0x97));
                    self.draw_anim(oam, cells, 0, (0x54, 0x18 + 0x15 * i32::from(cursor)));
                    self.anim(0, frames);
                    self.pulse_tick(self.real_frames);
                }
                if top != 0 {
                    self.draw_anim(oam, cells, 1, (0xA0, 0x10));
                }
                if usize::from(top) + usize::from(VISIBLE) < count {
                    self.draw_anim(oam, cells, 2, (0xA0, 0x70));
                }
                self.anim(1, frames);
                self.anim(2, frames);
                cell(oam, 0x16, (0x9A, 0xA9));
                cell(oam, 0xF + shelf, (0x1E, 0x20));
            }
        }
        // La barre de défilement (cellule 0xE, à l'échelle verticale 4 / n au-delà de 4 lignes).
        if let Some(c) = cells.get(0xE) {
            let y = (12.0 + (0.5 + 104.0 / count.max(1) as f32 * f32::from(top))) as i32;
            let scale_y = if count < 5 {
                0x1000
            } else {
                (4.0 / count as f32 * 4096.0) as i32
            };
            let (inverse, direct) = affine_matrices(0, 0x1000, scale_y);
            let group = oam.add_group(inverse);
            oam.draw_cell_matrix_normal_size(c, 0xF0, y, direct, group);
        }
        // Les cadres des lignes (cellules 9 à 0xC ; celle du curseur : 0xD).
        for (k, &y) in LINE_Y.iter().enumerate().take(lines) {
            let n = if k == usize::from(cursor) { 0xD } else { 9 + k };
            cell(oam, n, (0x54, y));
        }
    }

    /// Le message de l'état (`msg_system`).
    fn message(&self) -> usize {
        let s = &self.shop;
        let shelf = usize::from(s.shelf);
        let count = s.shelves[shelf].len();
        match s.state {
            0..=2 if count != 0 => 0x15F + shelf,
            0..=2 => 0x157,
            3 if count == 0 => 0x15D,
            3 if s.line_owned => 0x15B,
            3 => 0x165,
            4 | 10 => 0x165,
            5 | 7 => 0x15E,
            6 => 0x15F,
            8 => 0x159,
            9 => 0x15A,
            _ => 0x157,
        }
    }

    /// Le rayon ouvert pour le HUD au large.
    fn hud_list(&self) -> crate::garage_hud::ShopList {
        use crate::garage_hud::{GAUGES, PartCard, ShopList, ShopRow};
        let s = &self.shop;
        let shelf = usize::from(s.shelf);
        let line = usize::from(s.top) + usize::from(s.cursor);
        let text = |texts: &[Vec<String>; 6], k: usize| texts[shelf].get(k).cloned();
        let stats = self.content.stats[shelf].get(line);
        // L'attaque chargée et le style : d'un corps seulement.
        let word = |at: usize| {
            let values = stats.filter(|_| shelf == 0)?;
            usize::try_from(values[at]).ok()
        };
        let gauges = GAUGES.get(shelf).map_or(0, |g| g.len());
        let row = self.content.rows[shelf].get(line);
        ShopList {
            shelf,
            rows: (s.shelves[shelf].iter().enumerate())
                .map(|(k, l)| ShopRow {
                    name: text(&self.texts.names, k).unwrap_or_default(),
                    price: l.price,
                    owned: l.owned,
                    fresh: !l.seen && !l.owned,
                })
                .collect(),
            line,
            group: text(&self.texts.groups, line).unwrap_or_default(),
            card: PartCard {
                style: word(5),
                charge: word(4),
                name: row.map(|r| r.name.clone()).unwrap_or_default(),
                gauges: stats.map_or(Vec::new(), |v| v[..gauges].to_vec()),
                description: row.map(|r| r.description.clone()).unwrap_or_default(),
            },
        }
    }

    /// Ce que le HUD au large montre (13.6, [`crate::garage_hud`]).
    pub fn hud_values(&self, set: &PartsShopArtSet) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{GarageHudValues, ShopValues, ShopView};
        let s = &self.shop;
        let text = |n: usize| set.system.get(n).cloned().unwrap_or_default();
        let (view, price) = if self.list_open {
            let list = self.hud_list();
            let price = list.rows.get(list.line).map(|r| r.price);
            (ShopView::List(list), price)
        } else {
            let view = ShopView::Shelves {
                shelf: usize::from(s.shelf),
                stock: std::array::from_fn(|k| s.shelves[k].len()),
            };
            (view, None)
        };
        GarageHudValues {
            shop: Some(ShopValues {
                dioramas: false,
                view,
                message: text(self.message()),
                question: (s.state == 5)
                    .then(|| (shop_choices(&text(0x15E)), usize::from(s.answer))),
                price,
                cash: s.money,
            }),
            light: 1.0 - f32::from(s.bright_b.unsigned_abs().min(16)) / 16.0,
            ..Default::default()
        }
    }

    /// `PartsShopTextRefresh` (`…ShelvesTextRefresh` aux rayons) : la page effacée, puis le
    /// message de l'état, l'argent, et dans une liste garnie le prix et les lignes, puis le
    /// groupe.
    fn refresh_text(&mut self, set: &PartsShopArtSet) {
        let s = &self.shop;
        let shelf = usize::from(s.shelf);
        let count = s.shelves[shelf].len();
        let list = !matches!(s.state, 0 | 1 | 2 | 10 | 11);
        let message = self.message();
        let mut writes: Vec<(TextBox, String, u8)> = Vec::new();
        writes.push((
            MESSAGE_BOX,
            set.system.get(message).cloned().unwrap_or_default(),
            INK,
        ));
        writes.push((
            CASH_BOX,
            format!("\u{8}RA{}", crate::text::money(s.money)),
            INK,
        ));
        if list && count != 0 {
            let price = s.shelves[shelf][usize::from(s.top) + usize::from(s.cursor)].price;
            writes.push((
                COST_BOX,
                format!("\u{8}RA{}", crate::text::money(price)),
                INK,
            ));
            let question = matches!(s.state, 5..=8);
            for (k, &y) in LINE_Y.iter().enumerate().take(usize::from(s.lines)) {
                let i = usize::from(s.top) + k;
                let owned = s.shelves[shelf][i].owned;
                let ink = if question && k != usize::from(s.cursor) || owned {
                    INK_OWNED
                } else {
                    INK
                };
                let name = self.texts.names[shelf].get(i).cloned().unwrap_or_default();
                let b = TextBox {
                    x: 0x54,
                    y,
                    width: 0x100,
                    height: 0x10,
                };
                writes.push((b, name, ink));
            }
        } else if list {
            let b = TextBox {
                x: 0x54,
                y: 0x18,
                width: 0x100,
                height: 0x10,
            };
            writes.push((b, set.system.get(0x15D).cloned().unwrap_or_default(), INK));
        }
        if list {
            let i = usize::from(s.top) + usize::from(s.cursor);
            let group = self.texts.groups[shelf].get(i).cloned().unwrap_or_default();
            writes.push((GROUP_BOX, group, INK));
        }
        // `ShopLowerTextClear` (`TextClearPage`), puis `TextSlotCloseAll`.
        self.text.clear_page(&mut self.top.obj);
        while self.text.close_last() {}
        for (area, body, ink) in writes {
            self.text.set_box(area);
            self.text.open_next(&mut self.top.obj);
            let obj = &mut self.top.obj;
            self.text
                .print(obj, &set.font, &set.viewer.icons, ink, &body);
        }
    }

    /// Le défilement du fond rose (registres BG0HOFS, BG0VOFS).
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
        // `FloatToInt` : vers zéro, sur 9 bits de registre.
        (registers.hofs[0], registers.vofs[0]) = self.scroll_registers();
        self.top
            .image_with(Unit::B, registers, i32::from(self.shop.bright_b), None)
    }
}

/// Les deux réponses de la question d'achat (« Buy », « Never Mind » : un message de deux lignes).
pub(crate) fn shop_choices(text: &str) -> [String; 2] {
    let mut lines = text.lines().map(str::to_owned);
    std::array::from_fn(|_| lines.next().unwrap_or_default())
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// La boutique de pièces ouverte par `ShopOpen` dans la boucle du client (12.4, jour 2, d4) : la
/// scène, sa 3D, et les deux images du dernier tour.
pub struct PartsShopSession {
    pub scene: PartsShopScene,
    painter: crate::battle_data_scene::BattleDataPainter,
    layer: Option<crate::hd::Painted>,
    images: [crate::garage_scene::Shots; 2],
    /// Au large (13.6) : le papier peint, le fond de la vitrine, et l'écran de ce tour, fait à la
    /// première demande (le même pour ses deux images).
    wallpaper: crate::shop_wide::Wallpaper,
    showcase: std::cell::RefCell<crate::shop_wide::ShowcaseBack>,
    wide: std::cell::OnceCell<crate::garage_scene::Shots>,
    /// Le HUD au large est choisi : la première image du tour, pour les écrans de la DS, n'est pas
    /// préparée.
    pub only_wide: bool,
    /// La durée relevée au début du tour d'avant (`FrameStart`) : celle que lit ce tour avant
    /// son propre `FrameStart` (`PartsShopVBlankStep`) ; 1 au premier tour (`PartsShopInit`).
    pub last: u8,
}

impl PartsShopSession {
    /// `PartsShopRun` : la boutique de la fiche `sheet` (`perform/shop`), d'après la partie
    /// `game` (pièces possédées et vues, arènes jouées, argent).
    pub fn open(
        rom: &hadron_rom::Rom,
        set: &PartsShopArtSet,
        game: &hadron_formats::GameBlock,
        sheet: &str,
    ) -> anyhow::Result<Self> {
        let sheet = hadron_assets::load_shop_sheet(rom, sheet)?;
        let money = game.money.max(0) as u32;
        let shop = PartsShop::new(hadron_assets::parts_shop_shelves(rom, game, &sheet), money);
        let texts = ShelfTexts::load(rom, &shop)?;
        let content = shop_content(rom, game, &shop)?;
        let painter = crate::battle_data_scene::BattleDataPainter::load(rom, &content)?;
        let scene = PartsShopScene::new(set, shop, texts, content);
        Ok(Self {
            wallpaper: crate::shop_wide::Wallpaper::new(&scene.top),
            showcase: Default::default(),
            wide: Default::default(),
            only_wide: false,
            scene,
            painter,
            layer: None,
            images: Default::default(),
            last: 1,
        })
    }

    /// La boutique rouverte au retour de *Test Fire* (`exit` : la sortie qui y est partie).
    pub fn resume(&mut self, set: &PartsShopArtSet, exit: &Exit) {
        self.scene.resume(set, exit);
    }

    /// Un tour (`now` : la durée mesurée par son `FrameStart`, celle du tour d'avant) ; rend la
    /// sortie de la boutique. Comme le juge `parts_shop_frames` : la première image montre la 2D
    /// du début du tour avec la 3D du tour d'avant ; la seconde, dans une liste garnie, la même
    /// 2D avec la 3D peinte à la fin de ce tour (`HubSceneUpdate` puis `SWAP_BUFFERS`).
    pub fn tour(&mut self, set: &PartsShopArtSet, pad: &mut Pad, now: u8) -> Option<Exit> {
        let frames = std::mem::replace(&mut self.last, now);
        self.wide = Default::default();
        let scene = &mut self.scene;
        scene.begin(frames);
        let top = scene.top_image();
        let opened = scene.shown.is_some();
        let first = (!(self.only_wide && opened)).then(|| scene.bottom_image(self.layer.as_ref()));
        let (bottom, bright, scroll) = (
            scene.bottom.clone(),
            scene.shop.bright_a,
            scene.list_bg_scroll(),
        );
        let exit = scene.finish(set, pad, frames, now);
        self.layer = scene
            .shown_setup()
            .cloned()
            .and_then(|setup| self.painter.paint_view(&scene.view, &setup));
        let second = if opened {
            bottom.image(i32::from(bright), scroll, self.layer.as_ref())
        } else {
            first.clone().unwrap_or_default()
        };
        let first = first.unwrap_or_else(|| second.clone());
        let ((first, first_hd), (second, second_hd)) = (first, second);
        self.images = [
            ((top.clone(), first), [None, first_hd]),
            ((top, second), [None, second_hd]),
        ];
        exit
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

    /// La boutique au large, sous son HUD (13.6) : le décor ; dans une liste, la vitrine dans sa
    /// fenêtre ([`crate::shop_wide`]).
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        self.wide.get_or_init(|| self.wide_shot()).clone()
    }

    fn wide_shot(&self) -> crate::garage_scene::Shots {
        use crate::shop_wide::{ARENAS, LEGS, PARTS, shot};
        let ((_, bottom), recipes) = &self.images[1];
        let scene = &self.scene;
        let shop = &scene.shop;
        let bright = i32::from(shop.bright_b);
        let wall = self.wallpaper.shown(scene.scroll_registers(), bright);
        if !scene.list_open || scene.shown.is_none() {
            return ((wall, bottom.clone()), [None, None]);
        }
        let b = &scene.bottom;
        let scroll = scene.list_bg_scroll() as u16;
        let mut showcase = self.showcase.borrow_mut();
        let back = showcase.shown(&b.bg, &b.palette, b.bg_control, scroll, 512);
        let model = recipes[1].as_ref().map(|r| &r.scene);
        let window = match shop.shelf {
            STAGE_SHELF => &ARENAS,
            LEGS_SHELF => &LEGS,
            _ => &PARTS,
        };
        let (top, recipe) = shot(&wall, window, &back, model, i32::from(shop.bright_a));
        ((top, bottom.clone()), [recipe, None])
    }
}
