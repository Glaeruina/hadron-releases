//! L'écran du bas du rêve de l'histoire (12.4, EXP-073, d5) : le panneau des touches que le HUD
//! pose en mode de jeu 6 à la place du tableau des pièces (`HudInit` → `DownloadPanelInit`).
//!
//! Image : une affiche fixe, collée une fois au début du combat : trois fonds, le titre
//! *TYPE-A* et le nom de l'action de chaque bouton. Pendant tout le rêve, seule la lumière de
//! l'écran change (le fondu d'entrée, le blanc de la fin).
//!
//! Rangement relevé `[CRA][code lu ; CONFIRMÉ EXP-073]` (états 2D du rêve,
//! `traces/story/day1/dream2d/`, identiques de l'image 2241 à la fin du combat, hors
//! `MASTER_BRIGHT`) : registres de `DownloadPanelSubScreenSetup` et `DownloadPanelBlendSetup` ;
//! le titre (cellule de la configuration) collé en tête de l'OAM ; les étiquettes en
//! lettres-sprites à partir de la case 48 et de la tuile `0x360`, palette 14, priorité 0.

use hadron_assets::KeyPanel;
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

use crate::hud2d::Oam;
use crate::letters::LetterLine;
use crate::text::Align;

/// Les registres du moteur du bas : mode 0, BG0, BG2, BG3 et sprites (1D par 128 octets,
/// palettes étendues des sprites) ; `BG0CNT` (tuiles en `0x4000`, carte en `0`), `BG2CNT` et
/// `BG3CNT` (tuiles en `0x14000`, cartes en `0x1000` et `0x1800`), 256 couleurs ; mélange
/// alpha 8/8 de BG2 sur BG0 et le fond.
const DISPCNT: u32 = 0x8021_1D10;
const BGCNT: [u16; 4] = [0x0087, 0xC088, 0x0296, 0x0395];
const BLDCNT: u16 = 0x2144;
const BLDALPHA: u16 = 0x0808;

/// L'origine du titre (comme celui de l'écran System, `(0x38, 0x0C)`).
const TITLE_AT: (i32, i32) = (0x38, 0x0C);
/// La première case d'OAM et la première tuile (unités de 128 octets) des lettres.
const FIRST_LETTER_OAM: usize = 48;
const FIRST_LETTER_TILE: usize = 0x360;
/// La palette des lettres (les couleurs de la police) et leur encre.
const LETTER_PALETTE: u16 = 14;
const LETTER_INK: u8 = 8;
/// La largeur de la boîte de chaque étiquette (`TextSetBox(x, y, 0x100, 0x10)`).
const LABEL_WIDTH: i32 = 0x100;

/// Le panneau composé : la mémoire du moteur du bas et son OAM.
#[derive(Clone)]
pub struct KeyPanelScreen {
    bg_vram: Vec<u8>,
    /// Les palettes standard : fonds (512 octets), puis sprites.
    palette: Vec<u8>,
    obj_vram: Vec<u8>,
    oam: Oam,
    /// Les boutons et ce qu'ils font, pour la ligne du HUD au large (13.6, maquette R2).
    actions: Vec<(String, String)>,
}

/// Les boutons de la ligne du HUD, dans son ordre (la croix, évidente, n'y est pas).
const LINE: [(u16, &str); 7] = {
    use hadron_sim::Buttons as B;
    [
        (B::A.bits(), "A"),
        (B::B.bits(), "B"),
        (B::R.bits(), "R"),
        (B::L.bits(), "L"),
        (B::X.bits(), "X"),
        (B::Y.bits(), "Y"),
        (B::SELECT.bits(), "SELECT"),
    ]
};

impl KeyPanelScreen {
    /// Le panneau `panel` composé comme `DownloadPanelInit` le pose.
    pub fn new(panel: &KeyPanel) -> Self {
        let mut palette = vec![0u8; 0x400];
        let colors = [
            (0, panel.bg_palette.as_slice()),
            (0x200, panel.obj_palette.as_slice()),
            (
                0x200 + 32 * usize::from(LETTER_PALETTE),
                &panel.font_colors[..16],
            ),
        ];
        for (at, list) in colors {
            for (i, c) in list.iter().enumerate() {
                palette[at + 2 * i..at + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        let mut obj_vram = vec![0u8; 0x20000];
        obj_vram[..panel.obj_tiles.len()].copy_from_slice(&panel.obj_tiles);
        let mut oam = Oam::default();
        oam.begin(0, 128);
        if let Some(cell) = panel.cells.cells.get(panel.cell) {
            oam.draw_cell(cell, TITLE_AT.0, TITLE_AT.1);
        }
        oam.finish();
        let mut count = 0;
        for (x, y, text) in &panel.labels {
            let line = LetterLine {
                x: *x,
                y: *y,
                width: LABEL_WIDTH,
                align: Align::Left,
                ink: LETTER_INK,
                first_tile: FIRST_LETTER_TILE + count,
                first_oam: FIRST_LETTER_OAM + count,
                palette: LETTER_PALETTE,
                priority: 0,
            };
            count += line.write(&mut obj_vram, &mut oam, &panel.font, text);
        }
        Self {
            bg_vram: panel.bg_vram.clone(),
            palette,
            obj_vram,
            oam,
            actions: (LINE.iter())
                .filter_map(|&(bits, name)| {
                    let k = panel.buttons.iter().position(|&b| b == bits)?;
                    Some((name.to_owned(), panel.labels[k].2.clone()))
                })
                .collect(),
        }
    }

    /// Les boutons et ce qu'ils font.
    pub fn actions(&self) -> &[(String, String)] {
        &self.actions
    }

    /// L'OAM du panneau (pour les tests).
    pub fn oam(&self) -> &Oam {
        &self.oam
    }

    /// La mémoire des sprites (pour les tests).
    pub fn obj_vram(&self) -> &[u8] {
        &self.obj_vram
    }

    /// L'écran (RGBA 256 × 192) sous la luminosité `master_bright`.
    pub fn draw(&self, master_bright: u16) -> Vec<u8> {
        let oam = self.oam.to_bytes();
        Engine {
            unit: Unit::B,
            enabled: true,
            registers: Registers {
                dispcnt: DISPCNT,
                bgcnt: BGCNT,
                bldcnt: BLDCNT,
                bldalpha: BLDALPHA,
                master_bright,
                ..Registers::default()
            },
            memory: Memory {
                palette: &self.palette,
                oam: &oam,
                bg_vram: &self.bg_vram,
                obj_vram: &self.obj_vram,
                bg_ext_palettes: &[],
                obj_ext_palettes: &[],
            },
            layer3d: None,
        }
        .draw()
        .to_rgba8()
    }
}
