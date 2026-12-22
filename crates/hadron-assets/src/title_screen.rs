//! L'écran-titre (EXP-068) : ce qu'il lit dans la ROM.
//!
//! Image : comme les menus, un décor en kit (tuiles, plan de montage `NSCR`, palette) que le
//! jeu range dans la mémoire vidéo avant que le moteur 2D assemble l'image. Ici, le haut est
//! le moteur A et le bas le moteur B (`POWCNT1` bit 15, `TitleDisplaySetup`).
//!
//! Fiche : `docs/re/systems/title-screen.md`.

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive du fond du haut (étiquette `TIP`, `TitleLogoBgLoad`).
pub const TITLE_TOP_ARCHIVE: &str = "title/title/bg.lz";

/// Où le jeu pose le fond du haut, et comment il le règle `[CRA][CONFIRMÉ EXP-068]` (relevé
/// `title_film.lua`, états 2D) : `NNS_G2dBGSetup(0, …, 0x18, …)`, BG0 du moteur A, tuiles de
/// 256 couleurs au début de la mémoire des fonds, carte au bloc d'écran `0x18`, palette
/// standard ; le reste de la mémoire est effacé.
pub mod title_top {
    pub const TILES_AT: usize = 0;
    pub const MAP_AT: usize = 0x18 * 0x800;
    /// `BG0CNT` = `0x3880` : priorité 0, tuiles au bloc 0, 256 couleurs, carte au bloc `0x18`.
    pub const BG0_CONTROL: u16 = 0x3880;
}

/// Le fond du haut : le logo sur son décor orange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleTopArt {
    /// Les tuiles (`logo.NCGR`), un octet par pixel.
    pub tiles: Vec<u8>,
    /// La carte (`logo.NSCR`), octets en mémoire.
    pub map: Vec<u8>,
    /// Les 256 couleurs (`logo.NCLR`), octets en mémoire.
    pub palette: Vec<u8>,
}

impl TitleTopArt {
    /// Pose le fond comme `NNS_G2dBGSetup` : la palette, les tuiles (`0xC000` octets, jusqu'au
    /// bloc de la carte tout juste), la carte. `bg_vram` = la mémoire des fonds du moteur A
    /// (128 Kio, effacée), `bg_palette` = ses 256 couleurs standard (`0x05000000`).
    pub fn place(&self, bg_vram: &mut [u8], bg_palette: &mut [u8]) {
        use title_top::*;
        bg_palette[..self.palette.len()].copy_from_slice(&self.palette);
        bg_vram[TILES_AT..TILES_AT + self.tiles.len()].copy_from_slice(&self.tiles);
        bg_vram[MAP_AT..MAP_AT + self.map.len()].copy_from_slice(&self.map);
    }
}

/// Les textes de l'écran-titre : la police (`msg/nitro_font_latin_L.lz`, `TextSelectFont(1)`),
/// les deux premières palettes de `msg/font.lz/font.NCLR` (le système de texte les pose aux
/// palettes 10 et 11 des sprites du haut), et la ligne du bas de l'écran du haut
/// (`TitleFooterTextDraw` : les messages communs `0x17A` et `0x17B` de `msg_system` bout à
/// bout, centrés), et les trois intitulés du sous-menu (`TitleSubMenuDrawLabels` : messages
/// `0x132` à `0x134`, *System*, *Change Name*, *Erase Data*).
#[derive(Clone, Debug)]
pub struct TitleTexts {
    pub font: hadron_formats::Font,
    pub palettes: [[u16; 16]; 2],
    pub footer: String,
    pub options: [String; 3],
}

/// Les textes de l'écran-titre.
pub fn load_title_texts(rom: &Rom) -> Result<TitleTexts, AssetError> {
    let invalid = |path: &str| {
        let path = path.to_owned();
        move |source| AssetError::Format { path, source }
    };
    let font_path = crate::background::END_FONT;
    let font =
        hadron_formats::read_font(&plain_file(rom, font_path)?).map_err(invalid(font_path))?;
    let palette_path = "msg/font.lz/font.NCLR";
    let colors = read_palette(&plain_file(rom, palette_path)?)
        .map_err(invalid(palette_path))?
        .colors;
    let palettes = std::array::from_fn(|p| {
        std::array::from_fn(|k| colors.get(16 * p + k).copied().unwrap_or(0))
    });
    let messages_path = "msg/msg_system.cbmg";
    let messages = hadron_formats::read_messages(&plain_file(rom, messages_path)?)
        .map_err(invalid(messages_path))?;
    let line = |i: usize| messages.get(i).map(|m| m.text.clone()).unwrap_or_default();
    Ok(TitleTexts {
        font,
        palettes,
        footer: line(0x17A) + &line(0x17B),
        options: std::array::from_fn(|k| line(0x132 + k)),
    })
}

/// Le fond du haut de l'écran-titre (`logo.NCGR`, `logo.NSCR`, `logo.NCLR`).
pub fn load_title_top(rom: &Rom) -> Result<TitleTopArt, AssetError> {
    let member = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{TITLE_TOP_ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = member("logo.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = member("logo.NSCR")?;
    let map = read_screen(&bytes)
        .map_err(invalid(path))?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    let (path, bytes) = member("logo.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(invalid(path))?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(TitleTopArt {
        tiles,
        map,
        palette,
    })
}

/// L'archive du bloc « appuie » (étiquette `TIP`, `TitlePressDoorResLoad`) et celle des fonds
/// du menu (`TBT`, `TitleMenuBgArchiveLoad`).
pub const TITLE_PRESS_ARCHIVE: &str = "title/title.lz";
pub const TITLE_MENU_BG_ARCHIVE: &str = "title/title/bg_s.lz";

/// Où le jeu pose les fonds du bas (moteur B) `[CRA][CONFIRMÉ EXP-068]` (relevé
/// `title_film.lua`, états 2D) :
/// - les trois portes du cube (`TitlePressBgObjSetup`, BG0 à BG2) : leurs tuiles communes
///   (`bg_door.NCGR`) au bloc 4, leurs cartes (256 × 512) aux blocs d'écran `0x19`, `0x1B`,
///   `0x1D` : la moitié du haut tirée de `bg_door1` à `bg_door3`, celle du bas remplie de la
///   case `0x3FF` ; leurs palettes (`bg_plt.NCLR`) aux emplacements étendus 0, 1, 2 ;
/// - le fond du menu (BG3, `TitleMenuQueueGfx`) : ses tuiles au bloc 0, sa carte au bloc
///   `0x1F`, sa palette (`bg.NCLR`) à l'emplacement étendu 3 ; `bg0_s_top` avec la carte
///   `top1` (une partie existe) ou `top0`, et `bg0_s_opt` dans le sous-menu.
///
/// `bg_back` n'est jamais posé ; le reste est effacé.
pub mod title_bottom {
    pub const MENU_TILES_AT: usize = 0;
    pub const DOOR_MAPS_AT: [usize; 3] = [0x19 * 0x800, 0x1B * 0x800, 0x1D * 0x800];
    pub const MENU_MAP_AT: usize = 0x1F * 0x800;
    pub const DOOR_TILES_AT: usize = 0x10000;
    /// La case des moitiés basses des cartes des portes.
    pub const EMPTY_TILE: u16 = 0x3FF;
    /// `BG0CNT` à `BG3CNT` du moteur B : 256 couleurs, palettes étendues 0 à 3.
    pub const BG_CONTROL: [u16; 4] = [0x9990, 0x5B91, 0x5D92, 0x1F83];
}

/// Le fond de BG3 que montre l'écran du bas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBackground {
    /// Le menu principal, sans partie (`top0`) ou avec (`top1`).
    Menu { has_save: bool },
    /// Le sous-menu d'*Options*.
    Options,
}

/// Les fonds du bas de l'écran-titre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleBottomArt {
    pub door_tiles: Vec<u8>,
    pub door_maps: [Vec<u8>; 3],
    pub door_palette: Vec<u8>,
    pub menu_tiles: Vec<u8>,
    pub options_tiles: Vec<u8>,
    /// Les cartes `top0`, `top1`, `opt`.
    pub menu_maps: [Vec<u8>; 3],
    pub menu_palette: Vec<u8>,
}

impl TitleBottomArt {
    /// Pose les portes et les palettes : `bg_vram` = la mémoire des fonds du moteur B (128 Kio,
    /// effacée), `bg_ext` = ses quatre emplacements de palettes étendues (32 Kio).
    pub fn place_doors(&self, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use title_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, DOOR_TILES_AT, &self.door_tiles);
        for (map, at) in self.door_maps.iter().zip(DOOR_MAPS_AT) {
            put(bg_vram, at, map);
            for k in 0..0x400 {
                put(bg_vram, at + 0x800 + 2 * k, &EMPTY_TILE.to_le_bytes());
            }
        }
        for slot in 0..3 {
            put(bg_ext, slot * 0x2000, &self.door_palette);
        }
        put(bg_ext, 3 * 0x2000, &self.menu_palette);
    }

    /// Pose le fond du menu (BG3) : ses tuiles et sa carte.
    pub fn place_menu(&self, bg_vram: &mut [u8], which: MenuBackground) {
        use title_bottom::*;
        let (tiles, map) = match which {
            MenuBackground::Menu { has_save } => {
                (&self.menu_tiles, &self.menu_maps[usize::from(has_save)])
            }
            MenuBackground::Options => (&self.options_tiles, &self.menu_maps[2]),
        };
        bg_vram[MENU_TILES_AT..MENU_TILES_AT + tiles.len()].copy_from_slice(tiles);
        bg_vram[MENU_MAP_AT..MENU_MAP_AT + map.len()].copy_from_slice(map);
    }
}

/// Les fonds du bas de l'écran-titre.
pub fn load_title_bottom(rom: &Rom) -> Result<TitleBottomArt, AssetError> {
    let read = |archive: &str, file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let tiles = |archive: &str, file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(archive, file)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let map = |archive: &str, file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(archive, file)?;
        Ok(read_screen(&bytes)
            .map_err(invalid(path))?
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let palette = |archive: &str, file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(archive, file)?;
        Ok(read_palette(&bytes)
            .map_err(invalid(path))?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (press, menu) = (TITLE_PRESS_ARCHIVE, TITLE_MENU_BG_ARCHIVE);
    Ok(TitleBottomArt {
        door_tiles: tiles(press, "bg_door.NCGR")?,
        door_maps: [
            map(press, "bg_door1.NSCR")?,
            map(press, "bg_door2.NSCR")?,
            map(press, "bg_door3.NSCR")?,
        ],
        door_palette: palette(press, "bg_plt.NCLR")?,
        menu_tiles: tiles(menu, "bg0_s_top.NCGR")?,
        options_tiles: tiles(menu, "bg0_s_opt.NCGR")?,
        menu_maps: [
            map(menu, "bg0_s_top0.NSCR")?,
            map(menu, "bg0_s_top1.NSCR")?,
            map(menu, "bg0_s_opt.NSCR")?,
        ],
        menu_palette: palette(menu, "bg.NCLR")?,
    })
}

/// L'archive des sprites du menu (étiquette `TOT`, `TitleMenuObjArchiveLoad`).
pub const TITLE_MENU_OBJ_ARCHIVE: &str = "title/title/obj_s.lz";

/// Où le jeu pose les sprites du bas `[CRA][CONFIRMÉ EXP-068]` (relevé `title_film.lua`) : les
/// tuiles du cube (`obj_door.NCGR`) au début de la mémoire des sprites, celles du menu
/// (`obj_s.NCGR`) en `0x3800` ; les 16 palettes du menu (`obj.NCLR`) dans les palettes
/// étendues des sprites, la n° 0 remplacée ensuite par celle du cube (`obj_plt.NCLR`).
pub mod title_sprites {
    pub const DOOR_TILES_AT: usize = 0;
    pub const MENU_TILES_AT: usize = 0x3800;
}

/// Les sprites du bas : ceux du bloc « appuie » (le cube, « Touch to Start!! ») et ceux du
/// menu.
#[derive(Clone, Debug)]
pub struct TitleObjArt {
    pub door_tiles: Vec<u8>,
    pub door_cells: hadron_formats::CellBank,
    pub door_sequences: Vec<hadron_formats::Sequence>,
    /// La palette du cube (256 couleurs), octets en mémoire.
    pub door_palette: Vec<u8>,
    pub menu_tiles: Vec<u8>,
    pub menu_cells: hadron_formats::CellBank,
    pub menu_sequences: Vec<hadron_formats::Sequence>,
    /// Les 16 palettes du menu, octets en mémoire.
    pub menu_palettes: Vec<u8>,
}

impl TitleObjArt {
    /// Pose les tuiles et les palettes : `obj` = la mémoire des sprites du moteur B (128 Kio),
    /// `obj_ext` = ses palettes étendues (8 Kio).
    pub fn place(&self, obj: &mut [u8], obj_ext: &mut [u8]) {
        use title_sprites::*;
        obj[DOOR_TILES_AT..DOOR_TILES_AT + self.door_tiles.len()].copy_from_slice(&self.door_tiles);
        obj[MENU_TILES_AT..MENU_TILES_AT + self.menu_tiles.len()].copy_from_slice(&self.menu_tiles);
        obj_ext[..self.menu_palettes.len()].copy_from_slice(&self.menu_palettes);
        obj_ext[..self.door_palette.len()].copy_from_slice(&self.door_palette);
    }
}

/// Les sprites du bas de l'écran-titre.
pub fn load_title_obj(rom: &Rom) -> Result<TitleObjArt, AssetError> {
    let read = |archive: &str, file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let tiles = |archive: &str, file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(archive, file)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let cells = |archive: &str, file: &str| -> Result<hadron_formats::CellBank, AssetError> {
        let (path, bytes) = read(archive, file)?;
        hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))
    };
    let sequences =
        |archive: &str, file: &str| -> Result<Vec<hadron_formats::Sequence>, AssetError> {
            let (path, bytes) = read(archive, file)?;
            Ok(hadron_formats::read_animation_bank(&bytes)
                .map_err(invalid(path))?
                .sequences)
        };
    let palette = |archive: &str, file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(archive, file)?;
        Ok(read_palette(&bytes)
            .map_err(invalid(path))?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (press, menu) = (TITLE_PRESS_ARCHIVE, TITLE_MENU_OBJ_ARCHIVE);
    Ok(TitleObjArt {
        door_tiles: tiles(press, "obj_door.NCGR")?,
        door_cells: cells(press, "obj_cell.NCER")?,
        door_sequences: sequences(press, "obj_cell.NANR")?,
        door_palette: palette(press, "obj_plt.NCLR")?,
        menu_tiles: tiles(menu, "obj_s.NCGR")?,
        menu_cells: cells(menu, "obj_s.NCER")?,
        menu_sequences: sequences(menu, "obj_s.NANR")?,
        menu_palettes: palette(menu, "obj.NCLR")?,
    })
}
