//! L'écran de l'escalier de la survie dans le client (12.5, EXP-073) : le dessin des deux
//! écrans autour de la logique `hadron_sim::stairs` `[CRA][code lu ; CONFIRMÉ états 2D et
//! captures, traces/teleport/surv_*/]`.
//!
//! Image : le palier du donjon. En haut (moteur A) un mur et sa porte, le titre, le compteur
//! et le lot ; en bas (moteur B) le mur, une boîte translucide qui s'ouvre en grandissant, un
//! texte, deux boutons et le curseur qui entoure le bouton visé.

use hadron_assets::stairs_screen::{StairsArt, vram};
use hadron_formats::Font;
use hadron_raster::engine2d::{Affine, Registers, Unit};
use hadron_sim::adventure::Pad;
use hadron_sim::stairs::{Stairs, Text};

use crate::cell_anim::CellAnimation;
use crate::garage_scene::{EngineMemory, draw, top_text};
use crate::hud2d::Oam;
use crate::survive_widgets::{Place, draw_count, draw_prize};
use crate::text_layer::TextLayer;

/// Les registres des deux moteurs, relevés (`traces/teleport/surv_win/min/stairs_*`) : mode 2 ;
/// en haut BG1 (le mur, 256 couleurs) et les sprites ; en bas BG0 (le mur), BG3 (la boîte,
/// affine, montrée par son zoom) mélangé à moitié sur le reste, et les sprites.
pub(crate) mod registers {
    pub const DISPCNT_TOP: u32 = 0x8021_1212;
    pub const BGCNT_TOP: [u16; 4] = [0x1F8C, 0x1E83, 0x5D0E, 0x5C0D];
    pub const BLD_TOP: (u16, u16) = (0x324D, 0x0808);
    /// (`StairsScreenVideoSetup` : les couches `0x11` ; BG3 s'y ajoute quand son zoom l'ouvre.)
    pub const DISPCNT_BOTTOM: u32 = 0xC021_1112;
    pub const BGCNT_BOTTOM: [u16; 4] = [0x1883, 0xC088, 0x5B12, 0x5A11];
    pub const BLD_BOTTOM: (u16, u16) = (0x314E, 0x0808);
}

/// Le titre « Dungeon Arena » (`StairsTopSpriteInit`).
const TITLE: (usize, i32, i32) = (6, 128, 32);
/// La palette du texte de la boîte (`StairsTextCreate` : `TextLowerScreenSysCreate(1, …)`), ses
/// sprites derrière les boutons.
const TEXT_PALETTE: u16 = 1;
const TEXT_PRIORITY: u16 = 1;
/// La part de l'OAM du bas avant le texte.
const BUTTONS_OAM: (usize, usize) = (0, top_text::FIRST_OAM);

/// Ce que l'écran lit dans la ROM.
pub struct StairsArtSet {
    pub art: StairsArt,
    pub font: Font,
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`).
    pub font_colors: Vec<u8>,
    /// Les messages de `msg_system`, développés.
    pub system: Vec<String>,
}

/// La police, ses couleurs et les messages communs, que plusieurs écrans partagent.
pub(crate) struct CommonTexts {
    pub font: Font,
    pub font_colors: Vec<u8>,
    pub system: Vec<String>,
}

impl CommonTexts {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        Ok(Self {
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
        })
    }
}

impl StairsArtSet {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let CommonTexts {
            font,
            font_colors,
            system,
        } = CommonTexts::load(rom)?;
        let system = system.into_iter().map(corrected).collect();
        Ok(Self {
            art: hadron_assets::stairs_screen::load_stairs_art(rom)?,
            font,
            font_colors,
            system,
        })
    }
}

/// La question de l'abandon quand une récompense est acquise, en français : la ROM Europe y dit le
/// contraire du jeu (« vous ne recevrez pas de prime » ; l'anglais, l'allemand, l'espagnol et
/// l'italien, et le code : on la reçoit).
// décision : corrigée, aux écrans de la DS aussi (choix du développeur, 2026-12-16).
const WRONG_FRENCH: &str = "vous\nne recevrez pas de prime.";
const RIGHT_FRENCH: &str = "vous\nrecevrez votre prime.";

fn corrected(message: String) -> String {
    message.replace(WRONG_FRENCH, RIGHT_FRENCH)
}

/// Ce qu'un tour laisse aux registres : la luminosité, `DISPCNT` du bas et la matrice de BG3.
type Shown = (i32, u32, [Affine; 2]);

fn shown_of(s: &Stairs) -> Shown {
    let (dispcnt, affine) = crate::garage_data_screens::moving(&s.bg, registers::DISPCNT_BOTTOM);
    (s.fade.value >> 12, dispcnt, affine)
}

/// L'écran de l'escalier.
pub struct StairsScene {
    pub screen: Stairs,
    top: EngineMemory,
    bottom: EngineMemory,
    text: TextLayer,
    written: Option<Text>,
    /// L'animation du curseur et la pose de séquence qu'elle suit.
    cursor: Option<CellAnimation>,
    posed: u32,
    /// Ce que le tour a dessiné (les deux OAM) et ses registres : montrés au tour suivant (le
    /// jeu les recopie après l'attente du VBlank).
    drawn: (Oam, Oam),
    pending: Shown,
    shown: Shown,
    /// Le mur et la porte du haut, sans sprites ni luminosité (l'image au large, 13.6).
    wall: Vec<u8>,
}

impl StairsScene {
    /// L'écran ouvert sur `wins` victoires, la table des gains `rewards`, depuis la luminosité
    /// `brightness` laissée par l'écran d'avant.
    pub fn new(set: &StairsArtSet, wins: i32, rewards: &[i32; 11], brightness: i32) -> Self {
        let (mut top, mut bottom) = (EngineMemory::new(0x20000), EngineMemory::new(0x20000));
        set.art.place_top(
            &mut top.bg,
            &mut top.obj,
            &mut top.palette,
            &mut top.obj_ext,
        );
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
        let screen = Stairs::new(wins, rewards, brightness);
        let shown = shown_of(&screen);
        use registers::{BGCNT_TOP, BLD_TOP, DISPCNT_TOP};
        let bare = DISPCNT_TOP & !(1 << 12);
        let wall = top.image(Unit::A, (bare, BGCNT_TOP, BLD_TOP), 0, None);
        Self {
            wall,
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
            drawn: (Oam::default(), Oam::default()),
            pending: shown,
            shown,
        }
    }

    /// Un tour de `frames` images ; rend le résultat quand l'écran finit (1 le combat, 2
    /// l'abandon).
    pub fn tour(&mut self, set: &StairsArtSet, pad: &mut Pad, frames: i32) -> Option<i32> {
        self.screen.step(pad.pressed, frames);
        let s = &self.screen;
        // Le texte de la boîte (`StairsWriteMenuText`, `StairsWriteQuitQuestion`), ou effacé.
        if s.text != self.written {
            self.written = s.text;
            match s.text {
                Some(text) => {
                    let (n, lines) = text.message();
                    crate::garage_list::write_message_box(
                        &mut self.text,
                        &mut self.bottom.obj,
                        &set.font,
                        set.system.get(n).map_or("", String::as_str),
                        lines,
                    );
                    self.text.priority = TEXT_PRIORITY;
                }
                None => crate::garage_list::clear_list_texts(&mut self.text, &mut self.bottom.obj),
            }
        }
        // Le haut : le compteur, le lot (`StairsScreenStep`), puis le titre (`StairsScreenDraw`).
        let mut top = self.drawn.0.clone();
        top.begin(0, 128);
        let tile = |at: usize| (at / 128) as u16;
        draw_count(
            &mut top,
            &set.art.count,
            Place {
                tile: tile(vram::COUNT_TILES),
                palette: vram::COUNT_PALETTE as u16,
            },
            &s.count,
        );
        draw_prize(
            &mut top,
            &set.art.prize,
            Place {
                tile: tile(vram::PRIZE_TILES),
                palette: vram::PRIZE_PALETTE as u16,
            },
            &s.prize,
        );
        if let Some(cell) = set.art.obj.cells.cells.get(TITLE.0) {
            top.draw_cell(cell, TITLE.1, TITLE.2);
        }
        top.finish();
        // Le bas : le curseur animé, puis les deux boutons ; le texte dans ses cases.
        let mut bottom = self.drawn.1.clone();
        bottom.begin(BUTTONS_OAM.0, BUTTONS_OAM.1);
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
        (s.result != 0).then_some(s.result)
    }

    /// L'escalier au large (13.6, maquette E3), sous son HUD : la porte et son mur sur toute la
    /// largeur ; en bas, l'écran de la DS.
    pub fn wide_shots(&self) -> crate::garage_scene::Shots {
        let wall = crate::shop_wide::mirrored(&self.wall, self.shown.0);
        ((wall, self.images().1), [None, None])
    }

    /// Ce que le HUD au large montre de ce tour ; `rewards` : la récompense de chaque dizaine.
    pub fn hud_values(
        &self,
        set: &StairsArtSet,
        rewards: &[i32; 11],
    ) -> crate::garage_hud::GarageHudValues {
        let s = &self.screen;
        // La boîte (BG3) : montrée par son zoom, à l'échelle de son compteur.
        let open = match (s.bg.shown[3], s.bg.zoom[3]) {
            (Some(true), Some((counter, length))) => {
                hadron_sim::ending::ease(counter, length.max(1)) as f32 / 4096.0
            }
            _ => 0.0,
        };
        let text = s.text.and_then(|text| set.system.get(text.message().0));
        crate::garage_hud::GarageHudValues {
            stairs: Some(crate::garage_hud::StairsValues {
                wins: s.wins,
                count: s.count,
                prize: s.prize,
                rewards: *rewards,
                open,
                text: text.cloned(),
                yes: s.buttons[1].shown().then_some(s.cursor != 0),
            }),
            light: 1.0 - self.shown.0.unsigned_abs().min(16) as f32 / 16.0,
            ..Default::default()
        }
    }

    /// Les deux écrans (haut, bas), RGBA.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        use registers::*;
        let (brightness, dispcnt, affine) = self.shown;
        let top = self
            .top
            .image(Unit::A, (DISPCNT_TOP, BGCNT_TOP, BLD_TOP), brightness, None);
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
            brightness,
            None,
        );
        (top, bottom)
    }
}
