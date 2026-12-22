//! L'écran « à suivre » dans le client (12.6, T3, EXP-073) : le dessin des deux écrans autour de
//! la logique `hadron_sim::tobe` `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D et captures,
//! traces/teleport/tobe21_yes/, tobe21_no/]`.
//!
//! Image : le décor de l'escalier de la survie, sans ses murs. En haut le logo « On to the Grand
//! Battles! » ; en bas la boîte, ses deux boutons, le curseur et son texte. Les registres sont
//! ceux de l'escalier.

use hadron_assets::tobe_screen::TobeArt;
use hadron_formats::Font;
use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::tobe::{LOGO_CELL, Text, Tobe};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::{EngineMemory, draw, top_text};
use crate::hud2d::Oam;
use crate::stairs_scene::registers;
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};

/// La palette du texte de la boîte (`TobeTextInit` : `TextLowerScreenSysCreate(1, …)`), ses
/// sprites derrière les boutons (OAM relevée : palette 1, priorité 1).
const TEXT_PALETTE: u16 = 1;
const TEXT_PRIORITY: u16 = 1;
/// La part de l'OAM du bas avant le texte.
const BUTTONS_OAM: (usize, usize) = (0, top_text::FIRST_OAM);
/// Les messages de `msg_system` : la question (`TobeWriteQuestion`) et l'écriture
/// (`TobeWriteSaving`).
const QUESTION: usize = 0x154;
const SAVING: usize = 0x155;
/// Le cube (`0x02048F64(2, …, 10, …)`) : sa place (OAM relevée : coin en (216, 152), la cellule
/// décalée de (−16, −16)), sa palette, et la durée de son agrandissement (l'effet `0x1000`,
/// de l'échelle `0x21` à `0x1000`). Ses tuiles sont posées ici à une place libre de la mémoire
/// des sprites du bas ; le jeu recopie celles de la cellule courante à la tuile `0x35C` (le
/// même dessin).
const CUBE_PLACE: (i32, i32) = (232, 168);
const CUBE_PALETTE: usize = 10;
const CUBE_TILES: usize = 0x10000;
const CUBE_GROW: i32 = 10;
/// La boîte de la question (`TextSetBox(0xC, 0x40, 0xE8, 0xA0)`).
const QUESTION_BOX: TextBox = TextBox {
    x: 0xC,
    y: 0x40,
    width: 0xE8,
    height: 0xA0,
};

/// Ce que l'écran lit dans la ROM.
pub struct TobeArtSet {
    pub art: TobeArt,
    pub font: Font,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// Les messages de `msg_system`, développés.
    pub system: Vec<String>,
    /// Le cube de l'écriture (`versus/cube.lz` : `obj.NCGR`, `obj_128.NCER`, `obj_128.NANR`) et
    /// ses 16 couleurs (la palette 0 d'`obj.NCLR`, posée en palette 10 des sprites du bas).
    pub cube: hadron_assets::SpriteBank,
    pub cube_palette: Vec<u8>,
}

impl TobeArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        Ok(Self {
            art: hadron_assets::tobe_screen::load_tobe_art(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            font_colors: hadron_formats::read_palette(&hadron_assets::plain_file(
                rom,
                "msg/font.lz/font.NCLR",
            )?)?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect(),
            system: hadron_formats::read_messages(&hadron_assets::plain_file(
                rom,
                "msg/msg_system.cbmg",
            )?)?
            .iter()
            .map(|m| hadron_assets::expand_message_codes(&m.raw))
            .collect(),
            cube: hadron_assets::SpriteBank {
                tiles: hadron_formats::read_tiles(&hadron_assets::plain_file(
                    rom,
                    "versus/cube.lz/obj.NCGR",
                )?)?
                .data,
                cells: hadron_formats::read_cell_bank(&hadron_assets::plain_file(
                    rom,
                    "versus/cube.lz/obj_128.NCER",
                )?)?,
                sequences: hadron_formats::read_animation_bank(&hadron_assets::plain_file(
                    rom,
                    "versus/cube.lz/obj_128.NANR",
                )?)?
                .sequences,
            },
            cube_palette: hadron_formats::read_palette(&hadron_assets::plain_file(
                rom,
                "versus/cube.lz/obj.NCLR",
            )?)?
            .colors
            .iter()
            .take(16)
            .flat_map(|c| c.to_le_bytes())
            .collect(),
        })
    }
}

/// Ce qu'un tour laisse aux registres : la luminosité (haut, bas), `DISPCNT` du bas et la
/// matrice de BG3.
type Shown = ([i32; 2], u32, [Affine; 2]);

fn shown_of(s: &Tobe) -> Shown {
    let (dispcnt, affine) = crate::garage_data_screens::moving(&s.bg, registers::DISPCNT_BOTTOM);
    (s.brightness, dispcnt, affine)
}

/// L'écran « à suivre ».
pub struct TobeScene {
    pub screen: Tobe,
    top: EngineMemory,
    bottom: EngineMemory,
    text: TextLayer,
    written: Option<Text>,
    /// L'animation du curseur et la pose de séquence qu'elle suit.
    cursor: Option<CellAnimation>,
    posed: u32,
    /// Le cube : le temps depuis son apparition (`None` : caché) ; son animation, qui part quand
    /// il a fini de grandir (la cellule 0 avant) `[CRA][CONFIRMÉ EXP-073 : la cellule recopiée
    /// relevée aux images 1 300 et 1 490]`.
    cube: Option<i32>,
    cube_anim: Option<CellAnimation>,
    /// La cellule du cube et son échelle (fx32) à ce tour.
    cube_shown: Option<(usize, i32)>,
    /// Ce que le tour a dessiné (les deux OAM) et ses registres : montrés au tour suivant (le
    /// jeu les recopie après l'attente du VBlank).
    drawn: (Oam, Oam),
    pending: Shown,
    shown: Shown,
}

impl TobeScene {
    /// L'écran ouvert depuis la luminosité `brightness` laissée par l'écran d'avant.
    pub fn new(set: &TobeArtSet, brightness: i32) -> Self {
        let (mut top, mut bottom) = (EngineMemory::new(0x20000), EngineMemory::new(0x20000));
        set.art
            .place_top(&mut top.obj, &mut top.palette, &mut top.obj_ext);
        set.art.place_bottom(
            &mut bottom.bg,
            &mut bottom.obj,
            &mut bottom.palette,
            &mut bottom.bg_ext,
            &mut bottom.obj_ext,
        );
        let at = 0x200 + 32 * usize::from(TEXT_PALETTE);
        let n = set.font_colors.len().min(0x400 - at);
        bottom.palette[at..at + n].copy_from_slice(&set.font_colors[..n]);
        let at = 0x200 + 32 * CUBE_PALETTE;
        bottom.palette[at..at + set.cube_palette.len()].copy_from_slice(&set.cube_palette);
        bottom.obj[CUBE_TILES..CUBE_TILES + set.cube.tiles.len()].copy_from_slice(&set.cube.tiles);
        let screen = Tobe::new(brightness);
        let shown = shown_of(&screen);
        Self {
            screen,
            top,
            bottom,
            text: TextLayer::new(
                top_text::FIRST_OAM,
                top_text::OAM_COUNT,
                top_text::FIRST_TILE,
                TEXT_PALETTE,
            ),
            written: None,
            cursor: None,
            posed: 0,
            cube: None,
            cube_anim: None,
            cube_shown: None,
            drawn: (Oam::default(), Oam::default()),
            pending: shown,
            shown,
        }
    }

    /// Un tour de `frames` images ; rend vrai quand l'écran est fini.
    pub fn tour(&mut self, set: &TobeArtSet, pad: &Pad, frames: i32) -> bool {
        self.screen.step(pad.pressed, frames);
        let s = &self.screen;
        // Le texte de la boîte : la question (centrée dans sa boîte) ou l'écriture.
        if s.text != self.written {
            self.written = s.text;
            let message = |n: usize| set.system.get(n).map_or("", String::as_str);
            match s.text {
                Some(Text::Question) => {
                    crate::garage_list::clear_list_texts(&mut self.text, &mut self.bottom.obj);
                    self.text.priority = 0;
                    self.text.set_box(QUESTION_BOX);
                    self.text.open_next(&mut self.bottom.obj);
                    let line = format!("\u{8}CT{}", message(QUESTION));
                    if let Some(canvas) = self.text.current(8) {
                        canvas.print(&mut self.bottom.obj, &set.font, &line, Pitch::Proportional);
                    }
                }
                Some(Text::Saving) => {
                    let text = message(SAVING);
                    crate::garage_list::write_message_box(
                        &mut self.text,
                        &mut self.bottom.obj,
                        &set.font,
                        text,
                        text.lines().count() as i32,
                    );
                }
                None => crate::garage_list::clear_list_texts(&mut self.text, &mut self.bottom.obj),
            }
            self.text.priority = TEXT_PRIORITY;
        }
        // Le haut : le logo.
        let mut top = self.drawn.0.clone();
        top.begin(0, 128);
        if s.logo.shown() {
            draw(&mut top, &set.art.obj, &s.logo, LOGO_CELL as usize, 0);
        }
        top.finish();
        // Le bas : le cube (`TobeDraw`), le curseur animé, puis les deux boutons ; le texte dans
        // ses cases.
        let mut bottom = self.drawn.1.clone();
        bottom.begin(BUTTONS_OAM.0, BUTTONS_OAM.1);
        if s.cube {
            let time = self.cube.get_or_insert(-frames);
            *time += frames;
            let cell = if *time < CUBE_GROW {
                0
            } else {
                let anim = self.cube_anim.get_or_insert_with(|| {
                    let mut a = CellAnimation::new(&set.cube.sequences[0]);
                    a.start(0x1000);
                    a
                });
                anim.step(frames << 12);
                usize::from(anim.placement.cell)
            };
            // La 12ᵉ page de l'animation nomme la cellule 12, absente de `obj_128.NCER` : le jeu y
            // montre la cellule 0 `[CRA][CONFIRMÉ EXP-073 : captures 1 236 à 1 243]`.
            let cell = if cell < set.cube.cells.cells.len() {
                cell
            } else {
                0
            };
            self.cube_shown = Some((cell, 0x1000));
            if let Some(cell) = set.cube.cells.cells.get(cell) {
                let mut moved = cell.clone();
                let offset = (CUBE_TILES / 128) as u16;
                for obj in &mut moved.objs {
                    let a2 = obj.attributes[2];
                    obj.attributes[2] = (a2 & 0x0C00)
                        | (CUBE_PALETTE as u16) << 12
                        | ((a2 & 0x3FF) + offset) & 0x3FF;
                }
                let (x, y) = CUBE_PLACE;
                if let Some(time) = self.cube.filter(|&t| t < CUBE_GROW) {
                    // `SpriteTweenStepScale` : la courbe douce, de `0x21` à `0x1000`.
                    let w = hadron_sim::ending::ease(time, CUBE_GROW);
                    let part =
                        |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
                    let scale = part(0x21, 0x1000 - w) + part(0x1000, w);
                    self.cube_shown = self.cube_shown.map(|(cell, _)| (cell, scale));
                    let (inverse, direct) = crate::hud2d::affine_matrices(0, scale, scale);
                    let group = bottom.add_group(inverse);
                    bottom.draw_cell_matrix_normal_size(&moved, x, y, direct, group);
                } else {
                    bottom.draw_cell(&moved, x, y);
                }
            }
        } else {
            (self.cube, self.cube_anim, self.cube_shown) = (None, None, None);
        }
        // Chaque pose de séquence relance l'animation du curseur à sa première page.
        if s.pointer_posed != self.posed || self.cursor.is_none() {
            self.posed = s.pointer_posed;
            self.cursor = set.art.obj.sequences.first().map(|seq| {
                let mut a = CellAnimation::new(seq);
                a.start(0x1000);
                a
            });
        }
        if s.pointer.shown()
            && let Some(anim) = self.cursor.as_mut()
        {
            anim.step(frames << 12);
            let cell = usize::from(anim.placement.cell);
            draw(&mut bottom, &set.art.obj, &s.pointer, cell, 0);
        }
        for b in s.buttons.iter().filter(|b| b.shown()) {
            draw(&mut bottom, &set.art.obj, b, b.cell as usize, 0);
        }
        bottom.finish();
        self.text.build_oam(&mut bottom);
        // Ce tour sera montré au suivant.
        let drawn = std::mem::replace(&mut self.drawn, (top, bottom));
        (self.top.oam, self.bottom.oam) = drawn;
        self.shown = std::mem::replace(&mut self.pending, shown_of(s));
        s.done
    }

    /// Un seul écran, au large (13.6, maquette T1) : le noir de la DS sur toute la largeur.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let black = [0, 0, 0, 0xFF].repeat(crate::screen::WIDE_WIDTH as usize * 192);
        ((black, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour : le logo, puis la boîte, au même endroit.
    pub fn hud_values(&self, set: &TobeArtSet) -> crate::garage_hud::GarageHudValues {
        let s = &self.screen;
        // La boîte (BG3 du bas) : montrée par son zoom, à l'échelle de son compteur.
        let open = match (s.bg.shown[3], s.bg.zoom[3]) {
            (Some(true), Some((counter, length))) => {
                hadron_sim::ending::ease(counter, length.max(1)) as f32 / 4096.0
            }
            _ => 0.0,
        };
        let level = |k: usize| 1.0 - s.brightness[k].unsigned_abs().min(16) as f32 / 16.0;
        let message = |text| match text {
            Text::Question => QUESTION,
            Text::Saving => SAVING,
        };
        crate::garage_hud::GarageHudValues {
            closing: Some(crate::garage_hud::ClosingValues::Tobe(
                crate::garage_hud::TobeValues {
                    logo: (s.logo.shown()).then_some((s.logo.pos.0 as f32 / 4096.0, level(0))),
                    open,
                    text: s.text.and_then(|t| set.system.get(message(t))).cloned(),
                    yes: s.buttons[1].shown().then_some(s.choice != 0),
                    cube: (self.cube_shown).map(|(cell, k)| (cell, k as f32 / 4096.0)),
                },
            )),
            light: level(1),
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        use registers::*;
        let ([top_brightness, bottom_brightness], dispcnt, affine) = self.shown;
        let top = self.top.image(
            Unit::A,
            (DISPCNT_TOP, BGCNT_TOP, BLD_TOP),
            top_brightness,
            None,
        );
        let bottom = self.bottom.image_with(
            Unit::B,
            Registers {
                dispcnt,
                bgcnt: BGCNT_BOTTOM,
                affine,
                bldcnt: BLD_BOTTOM.0,
                bldalpha: BLD_BOTTOM.1,
                ..Registers::default()
            },
            bottom_brightness,
            None,
        );
        (top, bottom)
    }
}
