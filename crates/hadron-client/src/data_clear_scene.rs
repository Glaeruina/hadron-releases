//! L'écran d'effacement des données (`DataClearScreenRun(0)`, code 8 du titre) : le dessin des
//! deux écrans autour de la logique `hadron_sim::data_clear::DataClear` `[CRA][code lu ;
//! CONFIRMÉ captures et états 2D relevés, traces/dataclear/]`.
//!
//! Image : deux écrans fixes (décor et cadre, `hadron_assets::DataClearArt`), et par-dessus des
//! sprites : en haut l'icône et « ERASE DATA », en bas les boutons *Yes* et *No* (sprites
//! affines, qui « sautent » quand on les choisit), le curseur clignotant ou le cube qui tourne.
//! Le texte est écrit **une lettre par sprite** (`TextPrintf` en mode page : 16 × 16 à 16
//! couleurs, tuiles à partir de 512, palette 13), centré quand le message porte le code
//! `1A 05 01 00 10` (`08 "CT"`).

use hadron_assets::DataClearArt;
use hadron_formats::{Cell, Font};
use hadron_raster::engine2d::Unit;
use hadron_sim::data_clear::{DataClear, Pointer};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::EngineMemory;
use crate::hud2d::{Oam, affine_matrices};
use crate::text::{Canvas, Pitch, Slate};

/// Les registres des deux écrans, relevés (`traces/dataclear/probe/`) : mode 0, BG1 (le décor,
/// 256 couleurs, tuiles en `0x4000`), BG2 (le cadre, tuiles en `0x14000`, carte en `0x800`),
/// les sprites en 1D par 128 ; le cadre mélangé à moitié sur le décor (`SetBlendDefault(4, 2)`).
mod registers {
    pub const DISPCNT: u32 = 0x0021_1610;
    pub const BGCNT_TOP: [u16; 4] = [0x3882, 0x2087, 0x0195, 0x0000];
    pub const BGCNT_BOTTOM: [u16; 4] = [0x9992, 0x0087, 0x0195, 0x1F80];
    pub const BLD: (u16, u16) = (0x0244, 0x0808);
}

/// Le texte (`TextSysCreateWithFont(…, 0x4E, 0x32, 0x10000, 0xD, 0)`) : les cases 0x4E à
/// 0x7F de l'OAM, les tuiles depuis `0x10000` (unité 128 octets : 512), la palette 13, la
/// couleur 8, priorité 0.
const TEXT_OAM: usize = 0x4E;
const TEXT_COUNT: usize = 0x32;
const TEXT_TILE: usize = 0x200;
const TEXT_PALETTE: u16 = 13;

/// Les sprites du haut (`func_ov003_0211bef0`) : l'icône en (0x14, 0x14), « ERASE DATA » en
/// (0x74, 0x10) ; le message du haut (0x1C) dans la case (0x50, 0x54).
const TOP_CELLS: [(usize, (i32, i32)); 2] = [(0, (0x14, 0x14)), (1, (0x74, 0x10))];
const TOP_MESSAGE: (i32, i32) = (0x50, 0x54);

/// Le cube qui tourne (`func_ov003_0211c370`) : (0xD5, 0x8F).
const CUBE_AT: (i32, i32) = (0xD5, 0x8F);

/// Ce que l'écran lit dans la ROM.
pub struct DataClearArtSet {
    pub art: DataClearArt,
    pub font: Font,
    /// Les messages 0x1C à 0x20 de `msg_system`, et s'ils sont centrés (code `1A … 10`).
    pub messages: Vec<(String, bool)>,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`), palettes 13 et 14 des sprites.
    pub font_colors: Vec<u8>,
}

impl DataClearArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let system =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?;
        let messages = (0x1C..=0x20)
            .map(|k| {
                system.get(k).map_or((String::new(), false), |m| {
                    (m.text.clone(), m.raw.starts_with(&[0x1A, 5, 1, 0, 0x10]))
                })
            })
            .collect();
        Ok(Self {
            art: hadron_assets::load_data_clear(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            messages,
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

    fn message(&self, id: usize) -> &(String, bool) {
        &self.messages[id - 0x1C]
    }
}

/// L'écran en cours.
pub struct DataClearScene {
    pub screen: DataClear,
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    /// Le curseur (séquence 0, `cursor`) et le cube (séquence 7, `spincube`).
    cursor: CellAnimation,
    cube: CellAnimation,
    /// Le message du bas écrit (l'état qui l'a demandé) : réécrit à chaque changement.
    written: Option<(usize, i32)>,
}

impl DataClearScene {
    /// L'écran ouvert (`DataClearScreenRun`, sa mise en place) : les deux écrans posés, le
    /// message du haut écrit, au noir.
    pub fn new(set: &DataClearArtSet, forced: bool) -> Self {
        let art = &set.art;
        let mut top = EngineMemory::new(0x20000);
        let mut bottom = EngineMemory::new(0x20000);
        art.place(&art.top, &mut top.bg, &mut top.obj, &mut top.palette);
        art.place(
            &art.bottom,
            &mut bottom.bg,
            &mut bottom.obj,
            &mut bottom.palette,
        );
        for memory in [&mut top, &mut bottom] {
            let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
            let n = set.font_colors.len().min(0x40);
            memory.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        }
        let started = |k: usize| {
            let mut a = CellAnimation::new(&art.sequences[k]);
            a.start(0x1000);
            a
        };
        let mut scene = Self {
            screen: DataClear::new(forced),
            top,
            bottom,
            cursor: started(0),
            cube: started(7),
            written: None,
        };
        if forced {
            // Le cube, montré dès l'ouverture, a déjà compté les 3 images du chargement
            // `[CRA][mesuré : relevé error_boot]`.
            scene.cube.step(3 << 12);
        }
        let (text, centred) = set.message(0x1C);
        let mut oam = Oam::default();
        oam.begin(TEXT_OAM, TEXT_COUNT);
        print_letters(
            &mut scene.top.obj,
            &mut oam,
            &set.font,
            text,
            TOP_MESSAGE,
            *centred,
        );
        oam.finish();
        scene.top.oam = oam;
        // Le premier dessin vient après la logique du premier tour (la boucle de
        // `DataClearScreenRun`).
        scene
    }

    /// Un tour (une image) : la logique, puis le dessin (`func_ov003_0211bec8`, `0211c908`).
    /// `pressed` : les touches neuves ; `touch` : un toucher neuf sur l'écran du bas.
    pub fn tour(&mut self, set: &DataClearArtSet, pressed: u16, touch: Option<(i32, i32)>) -> bool {
        let done = self.screen.tour(pressed, touch);
        if !done {
            self.draw(set, 1);
        }
        done
    }

    /// Le dessin d'un tour de `frames` images.
    fn draw(&mut self, set: &DataClearArtSet, frames: i32) {
        let art = &set.art;
        // Le haut : l'icône, puis « ERASE DATA » (cellules simples).
        let mut oam = std::mem::take(&mut self.top.oam);
        oam.begin(0, TEXT_OAM);
        for &(cell, (x, y)) in &TOP_CELLS {
            if let Some(c) = art.top.cells.cells.get(cell) {
                oam.draw_cell(c, x, y);
            }
        }
        oam.finish();
        self.top.oam = oam;
        // Le bas : les boutons (affines, chacun son groupe), puis le curseur, ou le cube.
        let mut oam = std::mem::take(&mut self.bottom.oam);
        oam.begin(0, TEXT_OAM);
        let (buttons, pointer) = self.screen.drawn();
        for &b in &buttons {
            if let Some(c) = art.bottom.cells.cells.get(b) {
                let (x, y) = hadron_sim::data_clear::button_center(b);
                draw_affine(&mut oam, c, (x, y), self.screen.scale[b]);
            }
        }
        match pointer {
            Pointer::Cursor((x, y)) => {
                draw_animated(&mut oam, &art.bottom.cells.cells, &self.cursor, (x, y));
                self.cursor.step(0x1000);
            }
            Pointer::Nothing => {}
            Pointer::Cube => {
                draw_animated(&mut oam, &art.bottom.cells.cells, &self.cube, CUBE_AT);
                self.cube.step(frames << 12);
            }
        }
        oam.finish();
        // Le message du bas, réécrit toutes les 4 images (`func_ov003_0211c0e8` : le compteur
        // d'images multiple de 4) : un nouveau message attend jusque-là.
        let message = self.screen.message();
        if self.screen.tours.is_multiple_of(4) && message != self.written {
            self.written = message;
            let mut text = Oam::default();
            text.begin(TEXT_OAM, TEXT_COUNT);
            if let Some((id, y)) = message {
                let (body, centred) = set.message(id);
                print_letters(
                    &mut self.bottom.obj,
                    &mut text,
                    &set.font,
                    body,
                    (0, y),
                    *centred,
                );
            }
            text.finish();
            oam.entries[TEXT_OAM..TEXT_OAM + TEXT_COUNT]
                .copy_from_slice(&text.entries[TEXT_OAM..TEXT_OAM + TEXT_COUNT]);
        }
        // Sinon les cases du texte gardent celles du tour d'avant.
        self.bottom.oam = oam;
    }

    /// Un seul écran, au large (13.6, maquette E1) : le décor seul, répété sur les côtés comme
    /// celui de System.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        // (BG1 sans le cadre ni les sprites, et sans mélange.)
        let dispcnt = registers::DISPCNT & !0x1F00 | 0x200;
        let bright = i32::from(self.screen.bright[0]);
        let regs = (dispcnt, registers::BGCNT_TOP, (0, 0));
        let decor = self.top.image(Unit::A, regs, bright, None);
        let wide = crate::shop_wide::repeated(&decor).into_flattened();
        ((wide, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour : le cadre du bas, au milieu. Celui du haut ne dit
    /// que « Erase data. », comme le titre : il ne se montre pas (choix du développeur).
    pub fn hud_values(&self, set: &DataClearArtSet) -> crate::garage_hud::GarageHudValues {
        let s = &self.screen;
        let (buttons, pointer) = s.drawn();
        let on = match pointer {
            Pointer::Cursor(at) => Some(at),
            _ => None,
        };
        let buttons = (buttons.into_iter())
            .map(|b| crate::garage_hud::EraseButton {
                cell: b,
                scale: s.scale[b] as f32 / 4096.0,
                chosen: on == Some(hadron_sim::data_clear::button_center(b)),
            })
            .collect();
        let light = |k: usize| 1.0 - f32::from(s.bright[k].unsigned_abs().min(16)) / 16.0;
        crate::garage_hud::GarageHudValues {
            closing: Some(crate::garage_hud::ClosingValues::Erase(
                crate::garage_hud::EraseValues {
                    text: s.message().map(|(id, _)| set.message(id).0.clone()),
                    buttons,
                    cube: (pointer == Pointer::Cube).then(|| usize::from(self.cube.placement.cell)),
                },
            )),
            light: light(1),
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA, à leur luminosité.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        let [top_bright, bottom_bright] = self.screen.bright.map(i32::from);
        let regs = |bgcnt| (registers::DISPCNT, bgcnt, registers::BLD);
        (
            self.top
                .image(Unit::A, regs(registers::BGCNT_TOP), top_bright, None),
            self.bottom
                .image(Unit::B, regs(registers::BGCNT_BOTTOM), bottom_bright, None),
        )
    }
}

/// `func_ov003_0211c5d4` : la cellule `cell` centrée en `(x, y)`, à l'échelle `scale` (fx32),
/// en sprites affines sans double taille, son groupe pris à la suite (`AffineMatrices`,
/// `AffineGroupAdd`, `CellToOams`).
fn draw_affine(oam: &mut Oam, cell: &Cell, (x, y): (i32, i32), scale: i32) {
    let (inverse, direct) = affine_matrices(0, scale, scale);
    let group = oam.add_group(inverse);
    oam.draw_cell_matrix_normal_size(cell, x, y, direct, group);
}

/// `func_ov003_0211c510` : la cellule de la page ouverte de `anim` en `(x, y)` (plus la
/// translation de la page), en sprites simples.
fn draw_animated(oam: &mut Oam, cells: &[Cell], anim: &CellAnimation, (x, y): (i32, i32)) {
    let p = &anim.placement;
    if let Some(c) = cells.get(usize::from(p.cell)) {
        oam.draw_cell(c, x + i32::from(p.x), y + i32::from(p.y));
    }
}

/// `TextPrintf` en mode page : chaque lettre de `text` dans son propre sprite de 16 × 16
/// (16 couleurs, tuiles à la suite depuis [`TEXT_TILE`]), les lignes de 16 pixels depuis le
/// haut de la case `(x, y)`, chacune centrée dans sa largeur (255) si `centred` (`08 "CT"`) ; les
/// espaces avancent sans sprite.
fn print_letters(
    obj: &mut [u8],
    oam: &mut Oam,
    font: &Font,
    text: &str,
    (x, y): (i32, i32),
    centred: bool,
) {
    let advance = |c: char| {
        let w = font.width(font.index(c as u16));
        (i32::from(w.left) + i32::from(w.glyph) + 1).max(0)
    };
    let mut tile = TEXT_TILE;
    for (line, row) in text.split('\n').enumerate() {
        let width: i32 = row.chars().map(advance).sum();
        // Centrée dans la largeur de la case (`TextSetBox(…, 0xFF, 0xFF)`).
        let mut pen = if centred { x + (0xFF - width) / 2 } else { x };
        let top = y + 16 * line as i32;
        for c in row.chars() {
            if c != ' ' {
                let slates = [Slate {
                    x: 0,
                    y: 0,
                    columns: 2,
                    rows: 2,
                    tile,
                }];
                let canvas = Canvas {
                    width: 16,
                    height: 16,
                    slates: &slates,
                    ink: 8,
                    unit: crate::text::TILE_UNIT,
                };
                canvas.clear(obj);
                canvas.draw_at(obj, font, &c.to_string(), Pitch::Proportional, 0, 0);
                // Attribut 0 : 16 couleurs, carré ; 1 : 16 × 16 ; 2 : tuile, priorité 0,
                // palette 13.
                let a0 = (top as u16) & 0xFF;
                let a1 = 0x4000 | ((pen as u16) & 0x1FF);
                let a2 = (tile as u16 & 0x3FF) | (TEXT_PALETTE << 12);
                oam.push_raw([a0, a1, a2, 0]);
                tile += 1;
            }
            pen += advance(c);
        }
    }
}
