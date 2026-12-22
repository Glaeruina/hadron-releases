//! L'écran du nom d'une partie neuve (`RenameScreenRun(1, nom)`, EXP-073, 12.4 jour 1, d2).
//!
//! Image : le clavier du Garage (G4), seul cette fois, avec un écran du haut à lui. Le bas est
//! celui du Garage (mêmes fonds, sprites et textes) ; le haut est un **miroir** d'une partie du
//! bas (les mêmes tuiles, cartes et palette recopiées sur le moteur A), avec deux groupes de
//! sprites (l'icône et « NAME ENTRY », `obj_m`) et le message « Please enter a name. ».
//! La logique est `hadron_sim::rename::NameEntry` (c1) ; les deux écrans partent du noir et y
//! retournent (`SetBrightnessA`, `B`).
//!
//! Fiche : `docs/experiments/EXP-073-histoire.md` (jour 1, d2) `[CRA][code lu]`.

use hadron_assets::{GarageRenameArt, GarageRenameObjArt};
use hadron_formats::Font;
use hadron_raster::engine2d::Unit;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;
use hadron_sim::rename::{NameEntry, NameTour, RenameEvent, RenameTables};

use crate::cell_anim::CellAnimation;
use crate::garage_data_screens::{moving, registers};
use crate::garage_list::{clear_list_texts, write_message_box};
use crate::garage_rename::{KeyboardSprites, write_keyboard_texts, write_name_question};
use crate::garage_scene::{EngineMemory, top_text_layer};
use crate::text_layer::TextLayer;

/// Les registres du haut, relevés (EXP-073, d2) : mode 0, BG1, BG3 et les sprites ; le mélange
/// par défaut du moteur A (`SetBlendDefaultA(8, 0x37)`).
mod top_registers {
    pub const DISPCNT: u32 = 0x8021_1A10;
    pub const BGCNT: [u16; 4] = [0x3882, 0x1D83, 0x1F8D, 0x1C8C];
    pub const BLD: (u16, u16) = (0x3748, 0x0808);
}

/// Les deux groupes de sprites du haut (`0x020F5170`, `0x020F50D4`) : leur place (pixels) et
/// leur séquence de `obj_m.NANR`.
const TOP_GROUPS: [((i32, i32), usize); 2] = [((20, 20), 0), ((120, 16), 1)];

/// Le texte du haut (`MessageBoxTextSysInitUpper(0xE, …)`) : à partir de la case 0x20 de
/// l'OAM, priorité 0 (`TextSetObjPriority(0)`), tuiles et palette du texte du Garage.
const TOP_TEXT_OAM: usize = 0x20;

/// Ce que l'écran lit dans la ROM.
pub struct NameEntryArt {
    pub bg: GarageRenameArt,
    pub obj: GarageRenameObjArt,
    pub font: Font,
    /// Les messages de `msg_system` : « Name » (0xCE), la question (0xCF), « Please enter a
    /// name. » (0xD0).
    pub texts: [String; 3],
    pub tables: RenameTables,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`), palettes 14 et 15 des sprites.
    pub font_colors: Vec<u8>,
}

impl NameEntryArt {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let system =
            hadron_formats::read_messages(&hadron_assets::plain_file(rom, "msg/msg_system.cbmg")?)?;
        let text = |k: usize| system.get(k).map(|m| m.text.clone()).unwrap_or_default();
        Ok(Self {
            bg: hadron_assets::load_garage_rename(rom)?,
            obj: hadron_assets::load_garage_rename_obj(rom)?,
            font: hadron_formats::read_font(&hadron_assets::plain_file(
                rom,
                hadron_assets::END_FONT,
            )?)?,
            texts: [text(0xCE), text(0xCF), text(0xD0)],
            tables: hadron_assets::rename_tables(rom)?,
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

/// L'écran du nom en cours.
pub struct NameEntryScene {
    pub entry: NameEntry,
    pub top: EngineMemory,
    pub bottom: EngineMemory,
    keys: KeyboardSprites,
    text: TextLayer,
    top_text: TextLayer,
    top_groups: Vec<CellAnimation>,
    /// Le décor du haut (BG1), seul, qui se répète sur l'image au large (13.6).
    wall: crate::shop_wide::Wallpaper,
}

impl NameEntryScene {
    /// `RenameScreenInit` en mode 1 avec le nom `name` : les fonds des deux écrans, les sprites,
    /// le message du haut.
    pub fn new(art: &NameEntryArt, name: &[u8]) -> Self {
        let entry = NameEntry::new(name, art.tables.clone());
        let mut top = EngineMemory::new(0x10000);
        let mut bottom = EngineMemory::new(0x20000);
        art.bg
            .place_player(entry.screen.tab, &mut bottom.bg, &mut bottom.bg_ext);
        art.obj.place(&mut bottom.obj, &mut bottom.obj_ext);
        art.bg.place_top(&mut top.bg, &mut top.palette);
        top.obj[..art.obj.top_tiles.len()].copy_from_slice(&art.obj.top_tiles);
        let n = art.obj.palette.len().min(top.obj_ext.len());
        top.obj_ext[..n].copy_from_slice(&art.obj.palette[..n]);
        // Les couleurs du texte, sur les deux écrans (les systèmes de texte, palette 0xE).
        for memory in [&mut top, &mut bottom] {
            memory.palette[0x200 + 0x1C0..0x200 + 0x200].copy_from_slice(&art.font_colors[..0x40]);
        }
        let bare = top_registers::DISPCNT & !0x1F00 | 1 << 9;
        let controls = (bare, top_registers::BGCNT, top_registers::BLD);
        let wall = top.image(Unit::A, controls, 0, None);
        let wall = crate::shop_wide::Wallpaper::from_pixels(wall.as_chunks::<4>().0.to_vec());
        let mut top_text = top_text_layer();
        top_text.first_oam = TOP_TEXT_OAM;
        // `MessageBoxWrite(…, 1)` : une ligne, y = 0x30 + 5 × 8 = 88 (les sprites du texte
        // relevés ; le pseudo-C montre 0, le registre r1 n'y est pas suivi).
        write_message_box(&mut top_text, &mut top.obj, &art.font, &art.texts[2], 1);
        let top_groups = TOP_GROUPS
            .iter()
            .filter_map(|&(_, seq)| {
                art.obj.top_sequences.get(seq).map(|s| {
                    let mut a = CellAnimation::new(s);
                    a.start(0x1000);
                    a
                })
            })
            .collect();
        Self {
            entry,
            top,
            bottom,
            keys: KeyboardSprites::new(),
            text: top_text_layer(),
            top_text,
            top_groups,
            wall,
        }
    }

    /// Un tour : la logique, puis le dessin des deux écrans (comme le clavier du Garage en bas).
    pub fn tour(
        &mut self,
        art: &NameEntryArt,
        pad: &mut Pad,
        touch: Touch,
        frames: i32,
    ) -> NameTour {
        let tour = self.entry.tour(pad, touch, frames);
        let r = &self.entry.screen;
        self.keys.apply(&art.obj, r, true);
        self.keys.update(&art.obj, frames);
        self.keys.apply(&art.obj, r, false);
        let map: Vec<u8> = art
            .bg
            .tab_bar(r.tab)
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect();
        self.bottom.bg[0xD000..0xD000 + map.len()].copy_from_slice(&map);
        for e in &r.events {
            let RenameEvent::Text(kind) = *e else {
                continue;
            };
            let obj = &mut self.bottom.obj;
            match kind {
                0 => clear_list_texts(&mut self.text, obj),
                1 => write_keyboard_texts(&mut self.text, obj, &art.font, &art.texts[0], r),
                2 => {
                    write_name_question(&mut self.text, obj, &art.font, &r.validated, &art.texts[1])
                }
                _ => write_message_box(&mut self.text, obj, &art.font, &art.texts[2], 3),
            }
        }
        self.bottom.oam.begin(0, 0x30);
        self.keys.draw(&art.obj, r, &mut self.bottom.oam, frames);
        self.bottom.oam.finish();
        self.text.build_oam(&mut self.bottom.oam);
        // Le haut : le texte, puis les deux groupes (`0x020F556C` : `TextUpperFlushOam`, puis
        // le gestionnaire des sprites du haut).
        self.top.oam.begin(0, TOP_TEXT_OAM);
        for (anim, &(at, _)) in self.top_groups.iter_mut().zip(&TOP_GROUPS) {
            anim.step(frames << 12);
            if let Some(c) = art
                .obj
                .top_cells
                .cells
                .get(usize::from(anim.placement.cell))
            {
                self.top.oam.draw_cell(c, at.0, at.1);
            }
        }
        self.top.oam.finish();
        self.top_text.build_oam(&mut self.top.oam);
        tour
    }

    /// L'écran au large (13.6, maquette N1), sous son HUD : le décor du haut sur toute la largeur ;
    /// en bas, l'écran de la DS.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let wall = self.wall.shown((0, 0), self.entry.bright);
        ((wall, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour : le clavier du Garage.
    pub fn hud_values(&self, art: &NameEntryArt) -> crate::garage_hud::GarageHudValues {
        use crate::garage_hud::{DataValues, GarageHudValues};
        let r = &self.entry.screen;
        let [label, use_name, empty] = &art.texts;
        GarageHudValues {
            data: Some(DataValues {
                title: String::new(),
                drawers: Vec::new(),
                chosen: 0,
                lines: Vec::new(),
                question: crate::garage_scene::name_question(r, use_name),
                choices: [hadron_sim::rename::NO_AT, hadron_sim::rename::YES_AT],
                keyboard: Some(crate::garage_scene::keyboard_values(r, label, empty)),
                player: true,
            }),
            light: 1.0 - self.entry.bright.unsigned_abs().min(16) as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA, à la luminosité de l'écran.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        let bright = self.entry.bright;
        let top = self.top.image(
            Unit::A,
            (
                top_registers::DISPCNT,
                top_registers::BGCNT,
                top_registers::BLD,
            ),
            bright,
            None,
        );
        let (dispcnt, affine) = moving(&self.entry.fx, registers::KEYBOARD_DISPCNT);
        // Le défilement de BG1 (l'effet de fond, comme au Garage).
        let mut vofs = [0u16; 4];
        if let Some(y) = self.entry.fx.scrolled[1] {
            vofs[1] = y as u16;
        }
        let bottom = self.bottom.image_moving(
            Unit::B,
            (dispcnt, registers::KEYBOARD_BGCNT, registers::KEYBOARD_BLD),
            (vofs, affine),
            bright,
            None,
        );
        (top, bottom)
    }
}
