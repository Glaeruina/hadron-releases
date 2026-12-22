//! L'écran d'erreur du jeu (`SystemErrorScreenRun`, `0x02067590` ; M6-c0, lot b) `[CRA][code lu ;
//! CONFIRMÉ EXP-074 : captures de l'allumage avec une puce abîmée]` : la sauvegarde abîmée au
//! démarrage (genre 1 : A, puis l'effacement imposé) et l'écriture ratée (genre 2).
//!
//! Image : un panneau posé devant la scène. En haut, le noir ; en bas, un cadre gris et un texte
//! qui respire.
//!
//! décision : après une écriture ratée, la console s'arrête pour de bon (`OS_Terminate`) ; ici, A
//! rend le jeu, pour que le joueur puisse réessayer.

use hadron_formats::Font;
use hadron_raster::engine2d::Unit;
use hadron_sim::adventure::keys;

use crate::garage_list::write_message_box_ink;
use crate::garage_scene::{EngineMemory, top_text};
use crate::hud2d::Oam;
use crate::text_layer::TextLayer;

/// Les registres du moteur B (`func_020674e4`) : mode 0, BG1 (256 couleurs, tuiles en `0x4000`,
/// carte en 0) et les sprites (1D par 128) ; `SetBlendB(0x10, 2, …)` : les sprites mélangés au
/// fond.
const DISPCNT: u32 = 0x0021_1210;
const BGCNT: [u16; 4] = [0, 0x0087, 0, 0];
const BLDCNT: u16 = 0x0250;
const TILES_AT: usize = 0x4000;
/// La palette du texte (`TextLowerScreenSysCreate(1, …)`) et son encre.
const TEXT_PALETTE: u16 = 1;
const INK: u8 = 2;
/// `OS_Sleep(1000)` avant l'écran : une seconde au noir.
const SLEEP: u16 = 60;
/// Les deux premières images, avant la boucle : le texte opaque (`SetBlendB` pas encore appelé).
const OPAQUE: u16 = 2;

/// Ce que montre l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// Genre 1 : « The Custom Robo Arena data is corrupted and will be deleted. ».
    Corrupted,
    /// Genre 2 : la carte n'a pas pu être écrite.
    Unwritten,
}

impl ErrorKind {
    /// Son message de `msg_system`.
    fn message(self) -> usize {
        match self {
            Self::Corrupted => 0x6F,
            Self::Unwritten => 0x6E,
        }
    }
}

/// Ce que l'écran lit dans la ROM (`error/bg.lz`).
pub struct ErrorArt {
    palette: Vec<u8>,
    tiles: Vec<u8>,
    map: Vec<u8>,
    font: Font,
    font_colors: Vec<u8>,
    messages: [String; 2],
}

impl ErrorArt {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        use hadron_assets::plain_file;
        let colors = |path: &str| -> anyhow::Result<Vec<u8>> {
            let palette = hadron_formats::read_palette(&plain_file(rom, path)?)?;
            let bytes = palette.colors.iter().flat_map(|c| c.to_le_bytes());
            Ok(bytes.collect())
        };
        let system = hadron_formats::read_messages(&plain_file(rom, "msg/msg_system.cbmg")?)?;
        let text = |kind: ErrorKind| {
            let message = system.get(kind.message());
            message.map_or_else(String::new, |m| hadron_assets::expand_message_codes(&m.raw))
        };
        Ok(Self {
            palette: colors("error/bg.lz/bg_s.NCLR")?,
            tiles: hadron_formats::read_tiles(&plain_file(rom, "error/bg.lz/bg2_s.NCGR")?)?.data,
            map: hadron_formats::read_screen(&plain_file(rom, "error/bg.lz/bg2_s.NSCR")?)?
                .entries
                .iter()
                .flat_map(|e| e.to_le_bytes())
                .collect(),
            font: hadron_formats::read_font(&plain_file(rom, hadron_assets::END_FONT)?)?,
            font_colors: colors("msg/font.lz/font.NCLR")?,
            messages: [ErrorKind::Corrupted, ErrorKind::Unwritten].map(text),
        })
    }
}

/// L'écran en cours.
pub struct ErrorScene {
    memory: EngineMemory,
    /// Les tours joués, l'attente comprise.
    tours: u16,
    /// L'angle de la respiration du texte (`func_020671f0` : + 0x100 par tour).
    angle: u16,
}

impl ErrorScene {
    pub fn new(art: &ErrorArt, kind: ErrorKind) -> Self {
        let mut memory = EngineMemory::new(0x20000);
        let put = |to: &mut [u8], at: usize, from: &[u8]| {
            let n = from.len().min(to.len() - at);
            to[at..at + n].copy_from_slice(&from[..n]);
        };
        put(&mut memory.bg, 0, &art.map);
        put(&mut memory.bg, TILES_AT, &art.tiles);
        put(
            &mut memory.palette[..0x200],
            0,
            &art.palette[..art.palette.len().min(0x200)],
        );
        put(
            &mut memory.palette,
            0x200 + 32 * usize::from(TEXT_PALETTE),
            &art.font_colors,
        );
        let mut text = TextLayer::new(
            top_text::FIRST_OAM,
            top_text::OAM_COUNT,
            top_text::FIRST_TILE,
            TEXT_PALETTE,
        );
        // `MessageBoxWrite(message, 0)` : autant de lignes que le message en a.
        let message = &art.messages[kind as usize];
        let lines = message.trim_end_matches('\n').split('\n').count() as i32;
        write_message_box_ink(&mut text, &mut memory.obj, &art.font, message, lines, INK);
        let mut oam = Oam::default();
        text.build_oam(&mut oam);
        memory.oam = oam;
        Self {
            memory,
            tours: 0,
            angle: 0,
        }
    }

    /// Un tour (une image), `pressed` les touches neuves ; vrai quand A ferme l'écran.
    pub fn tour(&mut self, pressed: u16) -> bool {
        self.tours = self.tours.saturating_add(1);
        if self.tours <= SLEEP + OPAQUE {
            return false;
        }
        self.angle = self.angle.wrapping_add(0x100);
        pressed & keys::A != 0
    }

    /// Les deux écrans (haut, bas), RGBA : le haut au noir ; les deux pendant l'attente.
    pub fn images(&self) -> (Vec<u8>, Vec<u8>) {
        let mut black = vec![0u8; 256 * 192 * 4];
        black.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0xFF);
        if self.tours <= SLEEP {
            return (black.clone(), black);
        }
        if self.tours <= SLEEP + OPAQUE {
            let bottom = (self.memory).image(Unit::B, (DISPCNT, BGCNT, (0, 0)), 0, None);
            return (black, bottom);
        }
        let sine = hadron_fx::Angle::from_raw(self.angle).sin().raw().abs();
        let eva = ((sine << 4) >> 12) as u16;
        let blend = (BLDCNT, eva | ((0x10 - eva) << 8));
        let bottom = self.memory.image(Unit::B, (DISPCNT, BGCNT, blend), 0, None);
        (black, bottom)
    }
}
