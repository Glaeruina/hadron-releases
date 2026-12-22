//! L'écran du haut de la visionneuse des pièces (EXP-067), commun à Items (mode objets) et à
//! Battle Data (mode pièces) : la mémoire 2D du moteur B, la liste écrite dans le système de
//! texte, le curseur du texte, les cellules (`PartsViewerDrawListCells`) et la couleur qui pulse.
//!
//! Image : le même présentoir pour deux vitrines. Seules changent quelques places (la fenêtre
//! de la liste, la barre, les flèches, le titre) ; la vitrine des pièces ajoute ses six onglets
//! et l'étiquette « R Switch ».
//!
//! Fiche : `docs/re/systems/parts-viewer.md`.

use hadron_assets::{ItemsTopArt, ViewerObjArt};
use hadron_formats::Font;
use hadron_sim::adventure::ChoiceList;

use crate::cell_anim::CellAnimation;
use crate::hud2d::{Oam, affine_matrices, scroll_thumb};
use crate::items_scene::{cells, top_registers, top_text};
use crate::system_scene::{TopMemory, master_bright, pulse_color};
use crate::text::{Align, Pitch};
use crate::text_layer::{TextBox, TextLayer};

/// Les places d'un mode de la visionneuse (`PartsViewerBuildPartList`,
/// `PartsViewerDrawListCells`) `[CRA][code lu]`.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// La fenêtre de la liste (`ListMenuSetWindowRect`).
    pub list_box: TextBox,
    /// L'icône d'une ligne : cellule, x, y de la première ligne, pas.
    pub row: (usize, i32, i32, i32),
    /// L'icône de l'écran et le titre : cellule, x, y.
    pub icon: (usize, i32, i32),
    pub title: (usize, i32, i32),
    /// Les flèches haut et bas (animations 0 et 1).
    pub up: (i32, i32),
    pub down: (i32, i32),
    /// La barre de défilement : cellule, x, y, longueur.
    pub bar: (usize, i32, i32, i32),
    /// La séquence du curseur du texte, et sa place au départ (`None` : devant la ligne du
    /// curseur, posé par `ListMenuOpen`).
    pub cursor_sequence: usize,
    pub cursor_start: Option<(i32, i32)>,
    /// Les lignes s'écrivent avec les codes du jeu (le compteur calé à droite).
    pub coded_rows: bool,
    /// Les six onglets et « R Switch » (mode pièces).
    pub tabs: bool,
}

/// Items (`PartsViewerMain(1)`).
pub const ITEMS: Layout = Layout {
    list_box: top_text::LIST_BOX,
    row: cells::ROW,
    icon: cells::ICON,
    title: cells::TITLE,
    up: cells::UP,
    down: cells::DOWN,
    bar: cells::BAR,
    cursor_sequence: cells::CURSOR_SEQUENCE,
    cursor_start: Some(cells::CURSOR_START),
    coded_rows: false,
    tabs: false,
};

/// Battle Data (`PartsViewerMain(0)`) : la fenêtre (`0x2E`, `0x70`, `0xB0`, `0x48`), l'icône
/// de ligne en (`0x20`, `0x70` + `0x14` × ligne), l'icône `0x13`, le titre `0x1B`, les flèches en y = `0x68`
/// et `0xB0`, la barre (cellule 9) en x = `0xF0` sur `0x52` pixels depuis y = `0x60`, le
/// curseur du texte en séquence 6.
pub const PARTS: Layout = Layout {
    list_box: TextBox {
        x: 0x2E,
        y: 0x70,
        width: 0xB0,
        height: 0x48,
    },
    row: (8, 0x20, 0x70, 0x14),
    icon: (0x13, 0x14, 0x14),
    title: (0x1B, 0x80, 0),
    up: (0x80, 0x68),
    down: (0x80, 0xB0),
    bar: (9, 0xF0, 0x60, 0x52),
    cursor_sequence: 6,
    cursor_start: None,
    coded_rows: true,
    tabs: true,
};

/// Les onglets (mode pièces) : l'icône de l'onglet n° k (cellule `0x14` + k) en
/// (`0x65` + `0x1C` × k, `0x50`), le cadre de l'onglet choisi (animation 4) à la même place,
/// « R Switch » (cellule `0x1A`) en (`0xD0`, `0x68`).
pub mod tabs {
    pub const FIRST_CELL: usize = 0x14;
    pub const X: i32 = 0x65;
    pub const STEP: i32 = 0x1C;
    pub const Y: i32 = 0x50;
    pub const SWITCH: (usize, i32, i32) = (0x1A, 0xD0, 0x68);
}

/// L'écran du haut de la visionneuse.
pub struct ViewerTop {
    pub memory: TopMemory,
    pub text: TextLayer,
    pub layout: Layout,
    font: Font,
    obj: ViewerObjArt,
    /// Les 5 animations de cellules (`+0x3A2C`, séquences 7 à 11) et celle du curseur du
    /// texte, et sa place.
    anims: [CellAnimation; 5],
    cursor: CellAnimation,
    pub cursor_at: (i32, i32),
    /// La couleur qui pulse : les couleurs `0x1C` à `0x1F` (`+0x3C`), la phase (`+0x38`).
    pulse: [u16; 4],
    phase: i32,
}

impl ViewerTop {
    /// Les fonds `art` posés, les deux palettes de la police (`colors`) et les sprites de la
    /// visionneuse (`obj`) chargés, l'OAM vidée (`OamManagersClearAll`).
    pub fn new(
        layout: Layout,
        art: &ItemsTopArt,
        colors: &[u16; 32],
        obj: &ViewerObjArt,
        font: &Font,
    ) -> Self {
        let mut memory = TopMemory {
            bg: vec![0; 0x20000],
            bg_ext: vec![0; 0x8000],
            obj: vec![0; 0x20000],
            obj_ext: vec![0; 0x2000],
            palette: vec![0; 0x400],
            oam: Oam::default(),
        };
        art.place(&mut memory.bg, &mut memory.bg_ext);
        for (k, c) in colors.iter().enumerate() {
            let at = 0x200 + 32 * usize::from(top_text::PALETTE) + 2 * k;
            memory.palette[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
        // `OamManagersClearAll` (`SystemScreenSetupDisplay`) : les trois attributs de chaque
        // case à `0x00C0` (y = 192, hors de l'écran).
        for entry in &mut memory.oam.entries {
            entry[..3].fill(0x00C0);
        }
        memory.obj[..obj.tiles.len()].copy_from_slice(&obj.tiles);
        let ext = obj.palettes.len().min(memory.obj_ext.len());
        memory.obj_ext[..ext].copy_from_slice(&obj.palettes[..ext]);
        let color = |k: usize| u16::from_le_bytes([obj.palettes[2 * k], obj.palettes[2 * k + 1]]);
        let pulse = std::array::from_fn(|k| color(cells::PULSE_FIRST + k));
        let anims = std::array::from_fn(|k| {
            let mut anim = CellAnimation::new(&obj.sequences[cells::FIRST_SEQUENCE + k]);
            anim.start(0x2000);
            anim
        });
        let mut cursor = CellAnimation::new(&obj.sequences[layout.cursor_sequence]);
        cursor.start(0x1000);
        let mut text = TextLayer::new(
            top_text::FIRST_OAM,
            top_text::OAM_COUNT,
            top_text::FIRST_TILE,
            top_text::PALETTE,
        );
        text.icon_tile = top_text::ICON_TILE;
        Self {
            memory,
            text,
            layout,
            font: font.clone(),
            obj: obj.clone(),
            anims,
            cursor,
            cursor_at: layout.cursor_start.unwrap_or((0, 0)),
            pulse,
            phase: 0,
        }
    }

    /// Le curseur du texte devant la ligne du curseur de la liste (la fenêtre − 12, + 2 ;
    /// `ListMenuOpen`, `ListMenuUpdate`).
    pub fn place_cursor(&mut self, list: &ChoiceList) {
        let b = self.layout.list_box;
        self.cursor_at = (
            b.x - 12,
            b.y + 2 + top_text::ROW_STEP as i32 * (list.cursor - list.top),
        );
    }

    /// `ListMenuDrawRows` : une case neuve dans la fenêtre, les lignes visibles l'une sous
    /// l'autre, encre 8 sous le curseur, 9 ailleurs ; leurs icônes en ligne, prises dans la planche
    /// `icon_art`.
    pub fn draw_rows(&mut self, list: &ChoiceList, rows: &[String], icon_art: &[u8]) {
        let text = &mut self.text;
        text.set_box(self.layout.list_box);
        text.open_next(&mut self.memory.obj);
        for (k, row) in (list.top..list.top + list.visible).enumerate() {
            let ink = if row == list.cursor {
                top_text::INK_CURSOR
            } else {
                top_text::INK_OTHER
            };
            let line = rows.get(row as usize).map_or("", String::as_str);
            let y = top_text::ROW_STEP * k as u32;
            if let Some(canvas) = text.current(ink) {
                if self.layout.coded_rows {
                    let icons = canvas.draw_coded_line(
                        &mut self.memory.obj,
                        &self.font,
                        line,
                        Pitch::Proportional,
                        y,
                    );
                    text.place_icons(&mut self.memory.obj, icon_art, &icons);
                } else {
                    canvas.draw_line(
                        &mut self.memory.obj,
                        &self.font,
                        line,
                        Pitch::Proportional,
                        Align::Left,
                        y,
                    );
                }
            }
        }
    }

    /// Une case de texte neuve dans `area`, et `line` écrit d'un coup avec les codes du jeu,
    /// encre `ink` (`TextSetBox`, `TextSlotOpenNext`, `TextPrintf`).
    pub fn write(&mut self, area: TextBox, line: &str, ink: u8) {
        self.text.set_box(area);
        self.text.open_next(&mut self.memory.obj);
        if let Some(canvas) = self.text.current(ink) {
            canvas.print(&mut self.memory.obj, &self.font, line, Pitch::Proportional);
        }
    }

    /// L'écran du haut en RGBA (256 × 192), comme les captures de BizHawk, avec la luminosité
    /// `brightness` ; les registres du moteur B sont les mêmes dans les deux modes (relevés).
    pub fn image(&self, brightness: i32) -> Vec<u8> {
        use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
        let top = &self.memory;
        let oam = top.oam.to_bytes();
        Engine {
            unit: Unit::B,
            enabled: true,
            registers: Registers {
                dispcnt: top_registers::DISPCNT,
                bgcnt: top_registers::BG_CONTROL,
                winin: top_registers::WININ,
                winout: top_registers::WINOUT,
                bldcnt: top_registers::BLDCNT,
                bldalpha: top_registers::BLDALPHA,
                master_bright: master_bright(brightness),
                ..Registers::default()
            },
            memory: Memory {
                palette: &top.palette,
                oam: &oam,
                bg_vram: &top.bg,
                obj_vram: &top.obj,
                bg_ext_palettes: &top.bg_ext,
                obj_ext_palettes: &top.obj_ext,
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }

    /// `PalColorPulseTick` : la phase avance de 4 par image (0 à 199 en boucle) ; la couleur
    /// `0x1F` passe entre `0x1D` et `0x1E` selon |phase − 100| (comme System).
    pub fn pulse_tick(&mut self, frames: i32) {
        self.phase += frames * 4;
        if self.phase > 199 {
            self.phase = 0;
        }
        let rate = (self.phase - 100).abs();
        self.pulse[3] = pulse_color(self.pulse[1], self.pulse[2], rate);
        for (k, c) in self.pulse.iter().enumerate() {
            let at = 2 * (cells::PULSE_FIRST + k);
            self.memory.obj_ext[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
    }

    /// La part du haut de `PartsViewerFrameEnd` : les sprites du texte, le curseur, les
    /// cellules (`PartsViewerDrawListCells`, onglet `tab` en mode pièces), puis les animations
    /// avancent (après l'envoi de l'OAM).
    pub fn draw_frame(&mut self, list: &ChoiceList, tab: usize) {
        let layout = self.layout;
        let oam = &mut self.memory.oam;
        self.text.build_oam(oam);
        // Le curseur, à sa place plus celle de sa page (dessiné s'il est à l'écran), en
        // palette 0 (`TextSysCursorDrawToOamManager` remplace celle de la cellule).
        let p = &self.cursor.placement;
        let (cx, cy) = (
            self.cursor_at.0 + i32::from(p.x),
            self.cursor_at.1 + i32::from(p.y),
        );
        oam.begin(cells::CURSOR_OAM.0, cells::CURSOR_OAM.1);
        if let Some(cell) = self.obj.cells.cells.get(usize::from(p.cell))
            && (-0x10..0x100).contains(&cx)
            && (-0x10..0xC0).contains(&cy)
        {
            let first = oam.next_free();
            oam.draw_cell(cell, cx, cy);
            let end = oam.next_free();
            for entry in &mut oam.entries[first..end] {
                entry[2] &= 0x0FFF;
            }
        }
        oam.finish();
        // Les cellules, dans l'ordre du jeu.
        let at = |anim: &CellAnimation, (x, y): (i32, i32)| {
            let p = &anim.placement;
            (usize::from(p.cell), x + i32::from(p.x), y + i32::from(p.y))
        };
        let mut draws = Vec::new();
        for row in 0..list.count.min(list.visible) {
            if list.cursor - list.top != row {
                draws.push((
                    layout.row.0,
                    layout.row.1,
                    layout.row.2 + layout.row.3 * row,
                ));
            }
        }
        draws.push(layout.icon);
        draws.push(layout.title);
        if list.top != 0 {
            draws.push(at(&self.anims[0], layout.up));
        }
        if list.top + list.visible < list.count {
            draws.push(at(&self.anims[1], layout.down));
        }
        if layout.tabs {
            draws.push(at(
                &self.anims[4],
                (tabs::X + tabs::STEP * tab as i32, tabs::Y),
            ));
            draws.push(tabs::SWITCH);
            for k in 0..6 {
                draws.push((
                    tabs::FIRST_CELL + k,
                    tabs::X + tabs::STEP * k as i32,
                    tabs::Y,
                ));
            }
        }
        let (scale, pos) = scroll_thumb(list.count, list.visible, list.top, layout.bar.3);
        let (inverse, direct) = affine_matrices(0, 0x1000, scale);
        let cells_bank = &self.obj.cells.cells;
        oam.begin_groups(cells::OAM.0, cells::OAM.1, 0);
        let (back, bx, by) = at(&self.anims[2], cells::BACK);
        if let Some(cell) = cells_bank.get(back) {
            oam.draw_cell(cell, bx, by);
        }
        if let Some(bar) = cells_bank.get(layout.bar.0) {
            let group = oam.add_group(inverse);
            oam.draw_cell_matrix(bar, layout.bar.1, pos + layout.bar.2, direct, group);
        }
        for (n, x, y) in draws {
            if let Some(cell) = cells_bank.get(n) {
                oam.draw_cell(cell, x, y);
            }
        }
        oam.finish();
        self.cursor.tick();
        for anim in &mut self.anims {
            anim.tick();
        }
    }
}
