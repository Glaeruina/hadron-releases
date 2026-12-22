//! Les images de l'écran d'avant-combat (`ready3`, EXP-070 ; fiche
//! `docs/re/systems/ready-screen.md`) : les fonds de l'écran du bas (moteur B).
//!
//! Image : un décor en kit. `ready3/bg.lz` porte une palette, deux jeux de tuiles et des cartes
//! affines (un octet par case) ; le jeu pose les tuiles et la palette une fois, puis change de
//! carte selon la page (le menu, la question).
//!
//! En vrai `[CRA][code lu : func_0201c69c, func_0201c5c0, func_0201c514, ReadyScreenSubBg2MapShow,
//! ReadyScreenSubBg3MapShow]` : `bg_s.NCLR` à la palette des fonds du moteur B (`QueueVramCopy`
//! genre `0x1F`), `bg1_s.NCGR` aux tuiles de BG2 (genre `0x16`, base de caractères 4 :
//! `0x10000`), `bg3_s.NCGR` à celles de BG3 (genre `0x17`, base 6 : `0x18000`) ; les cartes de BG2
//! en `0xD000` (genre `0x1A`), de BG3 en `0xD800` (genre `0x1B`) (`BG2CNT` `0x5A10`, `BG3CNT`
//! `0x5B18`, `func_0201cb98`) ; le décor `bg0_s` (`func_0201c0ec`) : tuiles de BG0 en `0`
//! (genre `0x14`), carte en `0xC000` (genre `0x18`, `BG0CNT` `0x1880`, 256 couleurs).

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive des fonds de l'écran.
pub const READY_BG: &str = "ready3/bg.lz";

/// Les places dans la mémoire des fonds du moteur B.
pub mod at {
    pub const BG0_TILES: usize = 0;
    pub const BG0_MAP: usize = 0xC000;
    pub const BG2_TILES: usize = 0x10000;
    pub const BG2_MAP: usize = 0xD000;
    pub const BG3_TILES: usize = 0x18000;
    pub const BG3_MAP: usize = 0xD800;
}

/// Les cartes de l'écran : BG2 (`bg2_s_topA` le mode 3, `bg2_s_topB` les autres, `bg2_s_msg` la
/// question, `bg2_s_han` les handicaps) et BG3 (`bg3_s_topA`, `topB`, `topC`, `bg3_s_han`).
pub mod maps {
    pub const BG2_TOP_B: &str = "bg2_s_topB.NSCR";
    pub const BG2_MSG: &str = "bg2_s_msg.NSCR";
    pub const BG3_TOP_B: &str = "bg3_s_topB.NSCR";
    /// BG3 à la page des trois boutons avec *Quit* (le mode 4, l'arcade) `[CRA][code lu :
    /// ReadyScreenSubBgLoadAll]`.
    pub const BG3_TOP_C: &str = "bg3_s_topC.NSCR";
}

/// Les fonds du bas : palette (256 couleurs), tuiles de BG2 et de BG3, cartes affines (un octet
/// par case) par nom.
#[derive(Clone, Debug)]
pub struct ReadyBgArt {
    pub palette: Vec<u8>,
    /// Le décor de BG0 : tuiles et carte (deux octets par case).
    pub bg0_tiles: Vec<u8>,
    pub bg0_map: Vec<u8>,
    pub bg2_tiles: Vec<u8>,
    pub bg3_tiles: Vec<u8>,
    pub maps: Vec<(String, Vec<u8>)>,
}

impl ReadyBgArt {
    /// Pose la palette et les tuiles (`func_0201c5c0`, `func_0201c514`) : `bg` la mémoire des
    /// fonds du moteur B (128 Kio), `palette` sa palette des fonds (512 octets).
    pub fn place_tiles(&self, bg: &mut [u8], palette: &mut [u8]) {
        let n = self.palette.len().min(palette.len());
        palette[..n].copy_from_slice(&self.palette[..n]);
        bg[at::BG0_TILES..at::BG0_TILES + self.bg0_tiles.len()].copy_from_slice(&self.bg0_tiles);
        bg[at::BG0_MAP..at::BG0_MAP + self.bg0_map.len()].copy_from_slice(&self.bg0_map);
        bg[at::BG2_TILES..at::BG2_TILES + self.bg2_tiles.len()].copy_from_slice(&self.bg2_tiles);
        bg[at::BG3_TILES..at::BG3_TILES + self.bg3_tiles.len()].copy_from_slice(&self.bg3_tiles);
    }

    /// Pose la carte `name` sur BG2 (`ReadyScreenSubBg2MapShow`) ou BG3.
    pub fn place_map(&self, bg: &mut [u8], name: &str, bg3: bool) {
        let Some((_, map)) = self.maps.iter().find(|(n, _)| n == name) else {
            return;
        };
        let at = if bg3 { at::BG3_MAP } else { at::BG2_MAP };
        bg[at..at + map.len()].copy_from_slice(map);
    }
}

/// Les fonds du bas de l'écran, lus dans `ready3/bg.lz`.
pub fn load_ready_bg(rom: &Rom) -> Result<ReadyBgArt, AssetError> {
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{READY_BG}/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = file(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    let (path, bytes) = file("bg_s.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let mut maps = Vec::new();
    for name in [
        "bg2_s_topA.NSCR",
        maps::BG2_TOP_B,
        maps::BG2_MSG,
        "bg2_s_han.NSCR",
        "bg3_s_topA.NSCR",
        maps::BG3_TOP_B,
        maps::BG3_TOP_C,
        "bg3_s_han.NSCR",
    ] {
        let (path, bytes) = file(name)?;
        let screen = read_screen(&bytes).map_err(|source| AssetError::Format { path, source })?;
        // Une carte affine : un octet par case (les entrées sont élargies à 16 bits).
        maps.push((
            name.to_owned(),
            screen.entries.iter().map(|&e| e as u8).collect(),
        ));
    }
    let (path, bytes) = file("bg0_s.NSCR")?;
    let bg0_map = read_screen(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    Ok(ReadyBgArt {
        palette,
        bg0_tiles: tiles("bg0_s.NCGR")?,
        bg0_map,
        bg2_tiles: tiles("bg1_s.NCGR")?,
        bg3_tiles: tiles("bg3_s.NCGR")?,
        maps,
    })
}

/// L'archive des sprites de l'écran du bas.
pub const READY_OBJ: &str = "ready3/obj_top.lz";

/// Où le jeu pose les sprites du bas `[CRA][code lu : func_0201f868, func_0201f72c]` :
/// `obj_top_256` au début des sprites du moteur B, `obj_top_16` en `0x9C00` (décalage de
/// caractère `0x138`, en unités de 128 octets) ; `obj_256.NCLR` aux palettes étendues des sprites
/// du moteur B (`0x400` octets), `obj_16.NCLR` aux deux premières palettes de 16 couleurs
/// (`0x40` octets).
pub mod obj {
    pub const TILES_256_AT: usize = 0;
    pub const TILES_16_AT: usize = 0x9C00;
    pub const TILE_OFFSET_16: u16 = 0x138;
    pub const EXT_BYTES: usize = 0x400;
    pub const PALETTE_16_BYTES: usize = 0x40;
}

/// Les sprites du bas : `obj_top_256` (la rangée de boutons et la marque, 256 couleurs, sans
/// animation), `obj_top_16` (le curseur et la paire de la question, avec leurs séquences) et
/// les deux palettes.
#[derive(Clone, Debug)]
pub struct ReadyObjArt {
    pub bank_256: crate::SpriteBank,
    pub bank_16: crate::SpriteBank,
    pub ext_palette: Vec<u8>,
    pub palette_16: Vec<u8>,
}

impl ReadyObjArt {
    /// Pose tuiles et palettes : `obj` la mémoire des sprites du moteur B, `ext` sa palette
    /// étendue des sprites, `palette` sa palette des sprites (512 octets).
    pub fn place(&self, obj_mem: &mut [u8], ext: &mut [u8], palette: &mut [u8]) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_mem, obj::TILES_256_AT, &self.bank_256.tiles);
        put(obj_mem, obj::TILES_16_AT, &self.bank_16.tiles);
        put(ext, 0, &self.ext_palette[..obj::EXT_BYTES]);
        put(palette, 0, &self.palette_16[..obj::PALETTE_16_BYTES]);
    }
}

/// Les sprites du bas de l'écran, lus dans `ready3/obj_top.lz`.
pub fn load_ready_obj(rom: &Rom) -> Result<ReadyObjArt, AssetError> {
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{READY_OBJ}/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let palette = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = file(name)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (path, bytes) = file("obj_top_256.NCGR")?;
    let tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    let (path, bytes) = file("obj_top_256.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    Ok(ReadyObjArt {
        bank_256: crate::SpriteBank {
            tiles,
            cells,
            sequences: Vec::new(),
        },
        bank_16: crate::sprite_bank_in(rom, READY_OBJ, "obj_top_16")?,
        ext_palette: palette("obj_256.NCLR")?,
        palette_16: palette("obj_16.NCLR")?,
    })
}

/// Le texte du bas : la police et la question de *Quit* (`msg_system` `0x13D`,
/// `ReadyScreenBottomMessageWrite`), et les couleurs de la police (`msg/font.lz/font.NCLR`,
/// 32 : palettes 14 et 15 des sprites).
#[derive(Clone, Debug)]
pub struct ReadyTexts {
    pub font: hadron_formats::Font,
    pub question: String,
    pub font_colors: Vec<u8>,
    /// Les icônes en ligne (la tête de mort des arènes « Illegal »).
    pub icons: Vec<u8>,
}

/// Le texte du bas de l'écran.
pub fn load_ready_texts(rom: &Rom) -> Result<ReadyTexts, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let path = crate::background::END_FONT.to_owned();
    let font = hadron_formats::read_font(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let path = "msg/msg_system.cbmg".to_owned();
    let messages =
        hadron_formats::read_messages(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let path = "msg/font.lz/font.NCLR".to_owned();
    let colors = read_palette(&plain_file(rom, &path)?)
        .map_err(invalid(path))?
        .colors;
    Ok(ReadyTexts {
        font,
        icons: crate::load_text_icons(rom)?,
        question: messages
            .get(0x13D)
            .map(|m| m.text.clone())
            .unwrap_or_default(),
        font_colors: colors
            .iter()
            .take(32)
            .flat_map(|c| c.to_le_bytes())
            .collect(),
    })
}

/// L'icône START de l'écran du haut (l'objet PST, `versus/start.lz`, `VersusStartCreate(1, …)`)
/// `[CRA][code lu : func_02047cf8, func_02047bc0, func_02047a38]` : ses tuiles (`obj.NCGR`) en
/// `MessageBoxObjVramBase − 0x400` = `0x1AC00` des sprites du moteur A (décalage de caractère
/// `0x358`), sa palette (`obj.NCLR`, 16 couleurs dès `+0x1A0`) à la palette 13 des sprites, sa
/// cellule 0 de `obj_128.NCER` en (224, 24).
#[derive(Clone, Debug)]
pub struct StartIconArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub palette: Vec<u8>,
}

pub mod start_icon {
    pub const TILES_AT: usize = 0x1AC00;
    pub const TILE_OFFSET: u16 = 0x358;
    pub const PALETTE_AT: usize = 0x1A0;
    pub const AT: (i32, i32) = (224, 24);
}

impl StartIconArt {
    /// Pose tuiles et couleurs : `obj_mem` la mémoire des sprites du moteur A, `palette` ses
    /// palettes standard des sprites (512 octets).
    pub fn place(&self, obj_mem: &mut [u8], palette: &mut [u8]) {
        let at = start_icon::TILES_AT;
        obj_mem[at..at + self.tiles.len()].copy_from_slice(&self.tiles);
        let p = start_icon::PALETTE_AT;
        palette[p..p + 0x20].copy_from_slice(&self.palette[p..p + 0x20]);
    }
}

/// L'icône START, lue dans `versus/start.lz`.
pub fn load_start_icon(rom: &Rom) -> Result<StartIconArt, AssetError> {
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("versus/start.lz/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let (path, bytes) = file("obj.NCGR")?;
    let tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    let (path, bytes) = file("obj_128.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = file("obj.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(StartIconArt {
        tiles,
        cells,
        palette,
    })
}

/// Le nom et la description de l'arène `stage` (le catalogue des arènes, genre 12 :
/// `PartInfoGetByNameOrDefault(0xC, …)` de `ReadyScreenInit`).
pub fn arena_texts(rom: &Rom, stage: &str) -> Result<(String, String), AssetError> {
    let rows = crate::catalog_rows(rom, 12, &[2; 256])?;
    Ok(rows
        .into_iter()
        .find(|r| r.file == stage)
        .map(|r| (r.name, r.description))
        // (Une fiche hors des listes : `stage999`, la case *Random Select* de la borne.)
        .or_else(|| crate::saved::part_texts(rom, 12, stage))
        .unwrap_or_default())
}
