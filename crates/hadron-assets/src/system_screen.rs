//! Les images de l'écran System (étape 11.3, EXP-067, partie d) : l'archive
//! `scenario/system.lz` (STM), que `SystemScreenLoadAssets` monte, et où le jeu en pose les
//! fichiers.
//!
//! Image : un décor de théâtre en kit. Les tuiles sont les briques, les écrans (`NSCR`) les
//! plans de montage, la palette les pots de peinture ; le jeu range chaque pièce à sa place
//! dans la mémoire vidéo, et le moteur 2D assemble l'image.
//!
//! Fiche : `docs/re/systems/system-screen.md`.

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive des écrans système.
pub const SYSTEM_ARCHIVE: &str = "scenario/system.lz";

/// L'écran du haut (moteur B), disposition 0 de `SystemScreenBgSetMode` : où le jeu pose ses
/// fichiers dans la mémoire des fonds (depuis `0x06200000`) et dans les palettes étendues des
/// fonds `[CRA][code lu ; CONFIRMÉ EXP-067]` (relevé `system_film.lua`, états 2D).
pub mod top {
    /// `system_up_char.NCGR` (256 couleurs) au bloc 1 des tuiles, puis `up_back.NCGR` au bloc 3,
    /// **par-dessus** la fin du premier (posé après).
    pub const UP_TILES_AT: usize = 0x4000;
    pub const BACK_TILES_AT: usize = 0xC000;
    /// BG1 `system_up_bg0.NSCR`, BG2 `system_top.NSCR`, BG3 `up_bg3.NSCR`.
    pub const BG1_MAP_AT: usize = 0x0000;
    pub const BG2_MAP_AT: usize = 0x0800;
    pub const BG3_MAP_AT: usize = 0x3000;
    /// `up_plt.NCLR` (256 couleurs) dans les emplacements 1, 2 et 3 des palettes étendues :
    /// la palette 0 de chacun.
    pub const EXT_PALETTES_AT: [usize; 3] = [0x2000, 0x4000, 0x6000];
    /// `BG1CNT` à `BG3CNT` du moteur B : 256 couleurs, tuiles aux blocs 1, 1, 3, cartes aux
    /// blocs 0, 1, 6, priorités 1, 2, 3.
    pub const BG_CONTROL: [u16; 3] = [0x0085, 0x0186, 0x068F];
}

/// Les fonds de l'écran du haut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemTopArt {
    pub up_tiles: Vec<u8>,
    pub back_tiles: Vec<u8>,
    /// Les trois cartes (BG1, BG2, BG3), octets en mémoire.
    pub maps: [Vec<u8>; 3],
    /// La palette de 256 couleurs, octets en mémoire.
    pub palette: Vec<u8>,
}

impl SystemTopArt {
    /// Pose les fonds comme le jeu : `bg_vram` depuis `0x06200000`, `bg_ext` = les quatre
    /// emplacements de palettes étendues des fonds du moteur B (32 Kio).
    pub fn place(&self, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use top::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, UP_TILES_AT, &self.up_tiles);
        put(bg_vram, BACK_TILES_AT, &self.back_tiles);
        for (at, map) in [BG1_MAP_AT, BG2_MAP_AT, BG3_MAP_AT]
            .into_iter()
            .zip(&self.maps)
        {
            put(bg_vram, at, map);
        }
        for at in EXT_PALETTES_AT {
            put(bg_ext, at, &self.palette);
        }
    }
}

/// Un fichier de l'archive, avec son chemin (pour les erreurs).
fn archive_file(rom: &Rom, file: &str) -> Result<(String, Vec<u8>), AssetError> {
    let path = format!("{SYSTEM_ARCHIVE}/{file}");
    Ok((path.clone(), plain_file(rom, &path)?))
}

/// Les tuiles d'un `NCGR` de l'archive, octets en mémoire.
fn archive_tiles(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = archive_file(rom, file)?;
    Ok(read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data)
}

/// La carte d'un `NSCR` de l'archive, octets en mémoire.
fn archive_map(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = archive_file(rom, file)?;
    let screen = read_screen(&bytes).map_err(|source| AssetError::Format { path, source })?;
    Ok(screen
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect())
}

/// Les couleurs d'un `NCLR` de l'archive, octets en mémoire.
fn archive_palette(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = archive_file(rom, file)?;
    Ok(read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect())
}

/// Les fonds de l'écran du haut, lus dans l'archive.
pub fn load_system_top(rom: &Rom) -> Result<SystemTopArt, AssetError> {
    Ok(SystemTopArt {
        up_tiles: archive_tiles(rom, "system_up_char.NCGR")?,
        back_tiles: archive_tiles(rom, "up_back.NCGR")?,
        maps: [
            archive_map(rom, "system_up_bg0.NSCR")?,
            archive_map(rom, "system_top.NSCR")?,
            archive_map(rom, "up_bg3.NSCR")?,
        ],
        palette: archive_palette(rom, "up_plt.NCLR")?,
    })
}

/// L'écran du haut de la visionneuse en mode objets (Items), disposition 7 de
/// `SystemScreenBgSetMode` : BG1 `item_up.NSCR` sur les tuiles `item_up_char.NCGR`, BG3
/// `up_bg3.NSCR` sur `up_back.NCGR`, la palette `up_plt2.NCLR` (`[CRA][code lu]`, places
/// relevées : `docs/re/systems/parts-viewer.md`).
pub mod items_top {
    /// Les tuiles de BG1 au bloc 1, celles de BG3 au bloc 3 (comme System).
    pub const UP_TILES_AT: usize = 0x4000;
    pub const BACK_TILES_AT: usize = 0xC000;
    /// BG1 au bloc de carte 1 (`BG1CNT` = `0x0185`), BG3 au bloc 6 (`0x068F`).
    pub const BG1_MAP_AT: usize = 0x0800;
    pub const BG3_MAP_AT: usize = 0x3000;
    /// Les emplacements des palettes étendues de BG1 et BG3.
    pub const EXT_PALETTES_AT: [usize; 2] = [0x2000, 0x6000];
}

/// Les fonds du haut d'Items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemsTopArt {
    pub up_tiles: Vec<u8>,
    pub back_tiles: Vec<u8>,
    /// Les cartes de BG1 et BG3, octets en mémoire.
    pub maps: [Vec<u8>; 2],
    /// La palette de 256 couleurs, octets en mémoire.
    pub palette: Vec<u8>,
}

impl ItemsTopArt {
    /// Pose les fonds comme le jeu (mêmes mémoires que [`SystemTopArt::place`]).
    pub fn place(&self, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use items_top::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, UP_TILES_AT, &self.up_tiles);
        put(bg_vram, BACK_TILES_AT, &self.back_tiles);
        put(bg_vram, BG1_MAP_AT, &self.maps[0]);
        put(bg_vram, BG3_MAP_AT, &self.maps[1]);
        for at in EXT_PALETTES_AT {
            put(bg_ext, at, &self.palette);
        }
    }
}

/// Les fonds du haut d'Items, lus dans l'archive.
pub fn load_items_top(rom: &Rom) -> Result<ItemsTopArt, AssetError> {
    viewer_top(rom, "item_up_char.NCGR", "item_up.NSCR", "up_plt2.NCLR")
}

/// Les fonds du haut de Battle Data (mode pièces), disposition 5 de `SystemScreenBgSetMode`
/// (la 6 ne fait que reposer la même carte) : BG1 `commander_up_top.NSCR` sur
/// `commander_up_char.NCGR`, BG3 `up_bg3.NSCR` sur `up_back.NCGR`, la palette `up_plt.NCLR` ;
/// mêmes places qu'Items (`[CRA][code lu]`, fichiers 4, 8, 22 de la table de
/// `SystemScreenLoadAssets`).
pub fn load_battle_data_top(rom: &Rom) -> Result<ItemsTopArt, AssetError> {
    viewer_top(
        rom,
        "commander_up_char.NCGR",
        "commander_up_top.NSCR",
        "up_plt.NCLR",
    )
}

/// Le haut de la visionneuse : BG1 (tuiles, carte) et BG3 `up_bg3` sur `up_back`, une palette.
fn viewer_top(rom: &Rom, tiles: &str, map: &str, palette: &str) -> Result<ItemsTopArt, AssetError> {
    Ok(ItemsTopArt {
        up_tiles: archive_tiles(rom, tiles)?,
        back_tiles: archive_tiles(rom, "up_back.NCGR")?,
        maps: [archive_map(rom, map)?, archive_map(rom, "up_bg3.NSCR")?],
        palette: archive_palette(rom, palette)?,
    })
}

/// Les textes de l'écran System (`OptionsDrawMenuLines`, messages communs `msg_system`) et
/// leur police `[CRA][code lu ; CONFIRMÉ EXP-067]`.
#[derive(Clone, Debug)]
pub struct SystemTexts {
    /// `msg/nitro_font_latin_L.lz`, celle du système de texte.
    pub font: hadron_formats::Font,
    /// Les étiquettes des trois lignes, centrées (`08 "CT"` puis `0x171`, `0x148`, `0x171` :
    /// « Battle », « Garage », « Battle »).
    pub labels: [String; 3],
    /// L'aide, par n° : 0 la ligne 0 (`0x170`), 2 + valeur la ligne 1 (`0x173`, `0x172`),
    /// 4 + valeur la ligne 2 (`0x174`, `0x175`), 6 la question (`0x176`).
    pub helps: [String; 7],
    /// Les couleurs de la police (`msg/font.lz/font.NCLR`, 16 couleurs) : la palette 13 des
    /// sprites des deux moteurs.
    pub colors: [u16; 16],
    /// Le schéma des touches (`OptionsDrawKeyConfigPreview`) : le nom de l'action de chaque
    /// bouton du jeu, dans l'ordre A, B, X, Y, R, L (`0xD8`, `0xD9`, `0xD7`, `0xDA`, `0xD6`,
    /// `0xD3`), « Move » (`0xD4`) et le texte de SELECT (`0x177`).
    pub actions: [String; 6],
    pub moves: String,
    pub select: String,
    /// La phrase du stylet (`OptionsDrawSettingPreview`) : main droite (`0x179`), gauche (`0x178`).
    pub hands: [String; 2],
    /// Les configurations des touches ([`key_configs`]) ; l'écran montre les cinq premières.
    pub key_configs: [hadron_sim::KeyConfig; 6],
}

/// Les messages de l'aide, dans l'ordre des n° de [`SystemTexts::helps`].
const HELPS: [usize; 7] = [0x170, 0x170, 0x173, 0x172, 0x174, 0x175, 0x176];

/// Les textes de l'écran System.
pub fn load_system_texts(rom: &Rom) -> Result<SystemTexts, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let path = crate::background::END_FONT.to_owned();
    let font = hadron_formats::read_font(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let path = "msg/msg_system.cbmg".to_owned();
    let messages =
        hadron_formats::read_messages(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let text = |i: usize| messages.get(i).map(|m| m.text.clone()).unwrap_or_default();
    let path = "msg/font.lz/font.NCLR".to_owned();
    let colors = read_palette(&plain_file(rom, &path)?)
        .map_err(invalid(path))?
        .colors;
    Ok(SystemTexts {
        font,
        labels: [0x171, 0x148, 0x171].map(|i| format!("\u{8}CT{}", text(i))),
        helps: HELPS.map(text),
        colors: std::array::from_fn(|k| colors.get(k).copied().unwrap_or(0)),
        actions: [0xD8, 0xD9, 0xD7, 0xDA, 0xD6, 0xD3].map(text),
        moves: text(0xD4),
        select: text(0x177),
        hands: [0x179, 0x178].map(text),
        key_configs: key_configs(rom)?,
    })
}

/// La table des configurations des touches (`GameKeyConfigTable`) : 6 × 12 paires de `u16`.
const KEY_CONFIG_TABLE: u32 = 0x020B_1620;

/// Les six configurations des touches : TYPE-A à TYPE-E, puis la main gauche du Garage.
pub fn key_configs(rom: &Rom) -> Result<[hadron_sim::KeyConfig; 6], AssetError> {
    let code = rom.arm9_data();
    let start = (KEY_CONFIG_TABLE - rom.header().arm9.ram_address) as usize;
    let half = |at: usize| -> Result<u16, AssetError> {
        code.get(start + at..start + at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or_else(|| {
                AssetError::MissingFile("configurations des touches (programme ARM9)".to_owned())
            })
    };
    let mut out = [hadron_sim::KeyConfig::default(); 6];
    for (c, config) in out.iter_mut().enumerate() {
        for (k, pair) in config.0.iter_mut().enumerate() {
            let at = 0x30 * c + 4 * k;
            *pair = (half(at)?, half(at + 2)?);
        }
    }
    Ok(out)
}

/// Les réglages de *System* qu'un combat lit (`MatchSetupFromRequest`) : la configuration des
/// touches et la caméra *REAR* (`+0x2F` = 7). Sans bloc système : ceux d'une partie neuve.
pub fn battle_options(
    rom: &Rom,
    system: Option<&hadron_formats::SystemBlock>,
) -> Result<(hadron_sim::KeyConfig, bool), AssetError> {
    Ok(match system {
        Some(b) => (
            key_configs(rom)?[usize::from(b.key_config).min(4)],
            b.camera_option == 7,
        ),
        None => Default::default(),
    })
}

/// Les sprites de l'écran du haut (`system_obj`, 256 couleurs) : cellules, animations, palette
/// `[CRA][code lu ; CONFIRMÉ EXP-067]`. Les tuiles sont posées au début de la mémoire des
/// sprites du moteur B, la palette n° 0 de `system_obj_plt.NCLR` dans l'emplacement 0 de ses
/// palettes étendues.
#[derive(Clone, Debug)]
pub struct SystemObjArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
    /// La palette n° 0 (256 couleurs).
    pub palette: [u16; 256],
}

/// Les cellules et séquences de l'écran du haut (`OptionsMenuDrawCells`, `SystemScreenLoadAssets`).
pub mod top_cells {
    /// Le titre : icône (cellule `0xE` en `(0x14, 0x14)`) et « SYSTEM » (`0xD` en `(0x80, 0x10)`).
    pub const ICON: (usize, i32, i32) = (0xE, 0x14, 0x14);
    pub const TITLE: (usize, i32, i32) = (0xD, 0x80, 0x10);
    /// Le fond de la ligne Control/Battle (cellule 5 en `(0x38, 0x38)`).
    pub const ROW: (usize, i32, i32) = (5, 0x38, 0x38);
    /// Les séquences des trois cellules animées (« B Back », « A Confirm », « R Default » :
    /// 0, 1, 2, jouées à 2,0 par tour), posées en `(0xAC, 0xBB)`, `(0xE6, 0xBB)`, `(0xD8, 0x1A)`.
    pub const ANIMATED: [(usize, i32, i32); 3] =
        [(0, 0xAC, 0xBB), (1, 0xE6, 0xBB), (2, 0xD8, 0x1A)];
    /// Le curseur : séquence 3 sur la ligne 0 (32 × 32), 4 sur les autres (64 × 32), à 1,0.
    pub const CURSOR_SEQUENCES: [usize; 2] = [3, 4];
    /// La couleur qui pulse : les couleurs `0x1C` à `0x1F` de la palette, la dernière refaite à
    /// chaque tour entre `0x1D` et `0x1E` (`PalColorPulseTick`).
    pub const PULSE_FIRST: usize = 0x1C;
}

/// Les sprites de l'écran du haut.
pub fn load_system_obj(rom: &Rom) -> Result<SystemObjArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{SYSTEM_ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("system_obj.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("system_obj.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("system_obj.NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    let (path, bytes) = read("system_obj_plt.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    Ok(SystemObjArt {
        tiles,
        cells,
        sequences,
        palette: std::array::from_fn(|k| colors.get(k).copied().unwrap_or(0)),
    })
}

/// L'écran du bas d'Items (moteur A) : le fond quadrillé de la disposition 7 et les fonds de
/// l'écran d'informations des pièces (`GarageInfo*`, archive `info/bg.lz`) `[CRA][code lu ;
/// CONFIRMÉ EXP-067]` (places relevées : `docs/re/systems/parts-viewer.md`).
pub mod items_bottom {
    /// BG1 : `item_back.NCGR` (256 couleurs) au bloc 0 des tuiles, `item_back.NSCR` au bloc de
    /// carte `0x1D` (`BG1CNT` = `0x5D83`, 512 × 256).
    pub const BACK_TILES_AT: usize = 0x0000;
    pub const BACK_MAP_AT: usize = 0xE800;
    /// BG2 : `bg2_m.NCGR` au bloc 3 des tuiles, la carte `bg2_m_leg.NSCR` (la catégorie 2 de
    /// `GarageInfoBg2ShowForCategory`) au bloc `0x1F` (`BG2CNT` = `0x1F8D`).
    pub const PANEL_TILES_AT: usize = 0xC000;
    pub const PANEL_MAP_AT: usize = 0xF800;
    /// BG3 (affine, `BG3CNT` = `0x5C0C`) : la carte `bg3_m.NSCR` (32 × 32 cases d'un octet : la
    /// boîte de texte du bas, rangées 16 à 23) au bloc `0x1C`, sur les tuiles de BG2
    /// (`GarageInfoLoadBg3Screen`).
    pub const BOX_MAP_AT: usize = 0xE000;
    /// La palette standard des fonds : la variante 2 de `bg_m_ex.NCLR` (`0x100` octets depuis
    /// `0x500`, `GarageInfoQueuePaletteVariant`) en `0x100`, puis `0x80` octets de
    /// `item_back.NCLR` en `0x180` : la disposition 7 avance de `0xC0` le pointeur de sa palette
    /// à chaque fois qu'elle est appliquée ; appliquée deux fois, la copie part de `0x180`.
    pub const PANEL_PALETTE: (usize, usize, usize) = (0x500, 0x100, 0x100);
    pub const BACK_PALETTE: (usize, usize, usize) = (0x180, 0x80, 0x180);
}

/// Les fonds du bas d'Items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemsBottomArt {
    pub back_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    pub panel_tiles: Vec<u8>,
    pub panel_map: Vec<u8>,
    /// La carte affine de BG3, un octet par case.
    pub box_map: Vec<u8>,
    /// `item_back.NCLR` et `bg_m_ex.NCLR`, octets en mémoire.
    pub back_palette: Vec<u8>,
    pub panel_palette: Vec<u8>,
}

impl ItemsBottomArt {
    /// Pose les fonds comme le jeu : `bg_vram` depuis `0x06000000` (64 Kio), `palette` = les
    /// palettes standard du moteur A (fonds puis sprites).
    pub fn place(&self, bg_vram: &mut [u8], palette: &mut [u8]) {
        use items_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, BACK_TILES_AT, &self.back_tiles);
        put(bg_vram, BACK_MAP_AT, &self.back_map);
        put(bg_vram, PANEL_TILES_AT, &self.panel_tiles);
        put(bg_vram, PANEL_MAP_AT, &self.panel_map);
        put(bg_vram, BOX_MAP_AT, &self.box_map);
        for ((from, len, to), source) in [
            (PANEL_PALETTE, &self.panel_palette),
            (BACK_PALETTE, &self.back_palette),
        ] {
            put(palette, to, &source[from..from + len]);
        }
    }
}

/// Les fonds du bas d'Items, lus dans les archives.
pub fn load_items_bottom(rom: &Rom) -> Result<ItemsBottomArt, AssetError> {
    let info = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("info/bg.lz/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = info("bg2_m.NCGR")?;
    let panel_tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    let (path, bytes) = info("bg2_m_leg.NSCR")?;
    let panel_map = read_screen(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    // Une carte affine : 32 × 32 cases d'un octet, posées telles quelles (`read_screen`, fait
    // pour les cases de deux octets, les réordonnerait) : les données du bloc `NRCS` (en-tête de
    // 0x24 octets, leur taille en 0x20).
    let (path, bytes) = info("bg3_m.NSCR")?;
    let size = bytes
        .get(0x20..0x24)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let box_map = size
        .and_then(|n| bytes.get(0x24..0x24 + n))
        .ok_or_else(|| AssetError::Format {
            path,
            source: hadron_formats::FormatError::WrongSize {
                expected: 0x24 + size.unwrap_or(0),
                found: bytes.len(),
            },
        })?
        .to_vec();
    let (path, bytes) = info("bg_m_ex.NCLR")?;
    let panel_palette = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(ItemsBottomArt {
        back_tiles: archive_tiles(rom, "item_back.NCGR")?,
        back_map: archive_map(rom, "item_back.NSCR")?,
        panel_tiles,
        panel_map,
        box_map,
        back_palette: archive_palette(rom, "item_back.NCLR")?,
        panel_palette,
    })
}

/// Le bas de Battle Data (mode pièces) `[CRA][code lu ; CONFIRMÉ EXP-067]` : les fonds d'Items
/// sans `item_back`. BG1 porte le fond de la maquette des pièces (`DioramaBgLoad` : la fiche
/// `perform/diorama/DIO_PARTS` nomme `BG_DIO00_1` en `+0x10`, archive `diorama/BG_DIO00_1.lz` :
/// tuiles en 0, `0x100` octets de palette en 0, carte en `0xE800`), ou celui de l'arène ; BG2
/// la plaque du nom, sa carte selon la catégorie (`GarageInfoBg2ShowForCategory` : corps, gun,
/// jambes) ; BG3 la boîte de texte ; la palette du panneau, une variante de `bg_m_ex`.
pub mod battle_bottom {
    pub const BACK_TILES_AT: usize = 0x0000;
    pub const BACK_MAP_AT: usize = 0xE800;
    pub const BACK_PALETTE_SIZE: usize = 0x100;
}

/// Les fonds du bas de Battle Data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleDataBottomArt {
    /// Le fond de la maquette des pièces : tuiles (256 couleurs), carte, palette (octets).
    pub back_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    pub back_palette: Vec<u8>,
    pub panel_tiles: Vec<u8>,
    /// Les cartes de BG2 : `bg2_m_body`, `bg2_m_gun`, `bg2_m_leg`.
    pub panel_maps: [Vec<u8>; 3],
    pub box_map: Vec<u8>,
    /// `bg_m_ex.NCLR`, toutes ses couleurs : la variante `v` du panneau en `0x100 + 0x200 × v`.
    pub panel_palette: Vec<u8>,
}

impl BattleDataBottomArt {
    /// Pose les fonds communs (BG2 de la catégorie `category`, BG3, la variante `variant` de la
    /// palette du panneau en `0x100`) : `bg_vram` depuis `0x06000000` (64 Kio), `palette` = les
    /// palettes standard du moteur A.
    pub fn place_panel(
        &self,
        bg_vram: &mut [u8],
        palette: &mut [u8],
        category: usize,
        variant: usize,
    ) {
        use items_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, PANEL_TILES_AT, &self.panel_tiles);
        put(bg_vram, PANEL_MAP_AT, &self.panel_maps[category]);
        put(bg_vram, BOX_MAP_AT, &self.box_map);
        // `GarageInfoQueuePaletteVariant` : `0x100` octets depuis `0x100 + 0x200 × variante`
        // (0 en général, 1 pour l'écran 13 et le mode 1, 2 pour l'écran 14) `[CRA][code lu]`.
        let from = 0x100 + 0x200 * variant;
        put(palette, 0x100, &self.panel_palette[from..from + 0x100]);
    }

    /// Pose le fond de la maquette des pièces sur BG1 (`DioramaBgLoad`).
    pub fn place_back(&self, bg_vram: &mut [u8], palette: &mut [u8]) {
        place_back(
            bg_vram,
            palette,
            &self.back_tiles,
            &self.back_map,
            &self.back_palette,
        );
    }
}

/// Un fond de BG1 du bas (`QueueVramCopy` : tuiles, `0x100` octets de palette, carte), tel que
/// le jeu le copie : la carte d'un fond plus petit laisse la suite de l'ancienne en place.
pub fn place_back(bg_vram: &mut [u8], palette: &mut [u8], tiles: &[u8], map: &[u8], colors: &[u8]) {
    use battle_bottom::*;
    let put = |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
    put(bg_vram, BACK_TILES_AT, tiles);
    put(bg_vram, BACK_MAP_AT, map);
    put(palette, 0, &colors[..BACK_PALETTE_SIZE.min(colors.len())]);
}

/// Les fonds du bas de Battle Data, lus dans les archives.
pub fn load_battle_data_bottom(rom: &Rom) -> Result<BattleDataBottomArt, AssetError> {
    let invalid = |path: &str| {
        let path = path.to_owned();
        move |source| AssetError::Format { path, source }
    };
    let tiles = |path: &str| -> Result<Vec<u8>, AssetError> {
        Ok(read_tiles(&plain_file(rom, path)?)
            .map_err(invalid(path))?
            .data)
    };
    let map = |path: &str| -> Result<Vec<u8>, AssetError> {
        Ok(read_screen(&plain_file(rom, path)?)
            .map_err(invalid(path))?
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let colors = |path: &str| -> Result<Vec<u8>, AssetError> {
        Ok(read_palette(&plain_file(rom, path)?)
            .map_err(invalid(path))?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let items = load_items_bottom(rom)?;
    Ok(BattleDataBottomArt {
        back_tiles: tiles("diorama/BG_DIO00_1.lz/char.NCGR")?,
        back_map: map("diorama/BG_DIO00_1.lz/scr.NSCR")?,
        back_palette: colors("diorama/BG_DIO00_1.lz/plt.NCLR")?,
        panel_tiles: items.panel_tiles,
        panel_maps: [
            map("info/bg.lz/bg2_m_body.NSCR")?,
            map("info/bg.lz/bg2_m_gun.NSCR")?,
            items.panel_map,
        ],
        box_map: items.box_map,
        panel_palette: items.panel_palette,
    })
}

/// Les sprites de l'écran d'informations des pièces (`GarageInfoSpritesLoadGfx`, archive
/// `info/obj.lz`) `[CRA][code lu ; CONFIRMÉ EXP-067]` : `obj_m_16.NCGR` en `0xE000` de la
/// mémoire des sprites du bas (décalage de caractère 448) et `obj_m_256.NCGR` en `0x12C00`
/// (décalage 600) ; `obj_m_16.NCLR` dans la palette standard des sprites, `obj_m_ex_14.NCLR`
/// dans la palette étendue 14 des sprites.
pub mod info_obj {
    pub const TILES_16_AT: usize = 0xE000;
    pub const TILES_256_AT: usize = 0x12C00;
    pub const CHAR_256: u16 = 600;
    pub const PALETTE_16: (usize, usize) = (0x200, 0x40);
    pub const EXT_14_AT: usize = 0x1C00;
}

/// Les sprites de l'écran d'informations des pièces.
#[derive(Clone, Debug)]
pub struct InfoObjArt {
    pub tiles_16: Vec<u8>,
    pub tiles_256: Vec<u8>,
    pub cells_256: hadron_formats::CellBank,
    /// Les cellules 16 couleurs (l'icône du genre, les jauges : décalage de caractère 448).
    pub cells_16: hadron_formats::CellBank,
    /// `obj_m_16.NCLR` et `obj_m_ex_14.NCLR`, octets en mémoire.
    pub palette_16: Vec<u8>,
    pub ext_14: Vec<u8>,
}

impl InfoObjArt {
    /// Pose les sprites comme le jeu : `obj_vram` depuis `0x06400000`, `palette` = les palettes
    /// standard du moteur A (fonds puis sprites), `obj_ext` = ses palettes étendues des sprites.
    pub fn place(&self, obj_vram: &mut [u8], palette: &mut [u8], obj_ext: &mut [u8]) {
        use info_obj::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_vram, TILES_16_AT, &self.tiles_16);
        put(obj_vram, TILES_256_AT, &self.tiles_256);
        let (at, len) = PALETTE_16;
        put(
            palette,
            at,
            &self.palette_16[..len.min(self.palette_16.len())],
        );
        put(
            obj_ext,
            EXT_14_AT,
            &self.ext_14[..0x200.min(self.ext_14.len())],
        );
    }
}

/// Les sprites de l'écran d'informations, lus dans l'archive.
pub fn load_info_obj(rom: &Rom) -> Result<InfoObjArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("info/obj.lz/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let tiles = |file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(file)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    let colors = |file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(file)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (path, bytes) = read("obj_m_256.NCER")?;
    let cells_256 = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = read("obj_m_16.NCER")?;
    let cells_16 = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    Ok(InfoObjArt {
        cells_16,
        tiles_16: tiles("obj_m_16.NCGR")?,
        tiles_256: tiles("obj_m_256.NCGR")?,
        cells_256,
        palette_16: colors("obj_m_16.NCLR")?,
        ext_14: colors("obj_m_ex_14.NCLR")?,
    })
}

/// Les sprites de la visionneuse (`SystemScreenLoadAssets` avec 5 ou 7) : `char.NCGR`
/// (256 couleurs) au début de la mémoire des sprites du haut, `plt.NCLR` posé entier dans ses
/// palettes étendues, les cellules `cell.NCER` et leurs animations `cell.NANR` `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct ViewerObjArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
    /// `plt.NCLR`, octets en mémoire.
    pub palettes: Vec<u8>,
}

/// Les sprites de la visionneuse, lus dans l'archive.
pub fn load_viewer_obj(rom: &Rom) -> Result<ViewerObjArt, AssetError> {
    let (path, bytes) = archive_file(rom, "cell.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = archive_file(rom, "cell.NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .sequences;
    Ok(ViewerObjArt {
        tiles: archive_tiles(rom, "char.NCGR")?,
        cells,
        sequences,
        palettes: archive_palette(rom, "plt.NCLR")?,
    })
}

/// L'écran du bas (moteur A) : où le jeu pose ses fonds (depuis `0x06000000`) et leur palette
/// `[CRA][code lu ; CONFIRMÉ EXP-067]` (`SystemScreenBgSetMode`, dispositions 1 à 4).
pub mod bottom {
    /// `system_down_char.NCGR` au bloc 1 des tuiles, puis `down_back.NCGR` au bloc 3, par-dessus.
    pub const DOWN_TILES_AT: usize = 0x4000;
    pub const BACK_TILES_AT: usize = 0xC000;
    /// Les cartes de BG2, BG1, BG3.
    pub const BG2_MAP_AT: usize = 0x0000;
    pub const BG1_MAP_AT: usize = 0x0800;
    pub const BG3_MAP_AT: usize = 0x1800;
    /// `down_plt.NCLR` (16 palettes de 256 couleurs) dans les emplacements 2 et 3 des palettes
    /// étendues des fonds (banque G : `0x0000` et `0x2000` de ses 16 Kio).
    pub const EXT_PALETTES_AT: [usize; 2] = [0x0000, 0x2000];
    /// `BG0CNT` (la 3D) à `BG3CNT` : 256 couleurs, BG1 en palette étendue 3.
    pub const BG_CONTROL: [u16; 4] = [0x3880, 0x2185, 0x2086, 0x238F];
    /// `DISPCNT` : au départ, BG0 à BG3 et les sprites (`SetViewFlagBit4(0x1F)`,
    /// `SystemScreenSetupDisplay`) ; après un changement de ligne, BG1 à BG3 et les sprites pour
    /// la ligne 0 (`0x1E`), BG2, BG3 et les sprites pour les autres (`0x1C`) ; mode 0, BG0 en 3D,
    /// sprites 1D, palettes étendues.
    pub const DISPCNT_START: u32 = 0x4011_1F18;
    pub const DISPCNT: [u32; 2] = [0x4011_1E18, 0x4011_1C18];
    /// Le mélange : BG2 sur BG0 et BG3 (`SetBlendDefaultA(4, 9)`), 8/16 et 8/16.
    pub const BLDCNT: u16 = 0x0944;
    pub const BLDALPHA: u16 = 0x0808;
}

/// Les fonds de l'écran du bas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemBottomArt {
    pub down_tiles: Vec<u8>,
    pub back_tiles: Vec<u8>,
    /// Les cartes, octets en mémoire.
    pub key_bg0: Vec<u8>,
    pub key_bg1: Vec<u8>,
    pub down_bg2: Vec<u8>,
    pub down_bg3: Vec<u8>,
    pub pose_config: Vec<u8>,
    /// Les vignettes de la caméra : *NORMAL*, *REAR* (`system_camera_bg1_BACK`).
    pub camera: [Vec<u8>; 2],
    /// `down_plt.NCLR`, octets en mémoire.
    pub palette: Vec<u8>,
}

impl SystemBottomArt {
    /// Les tuiles et la palette, posées une fois : `bg_vram` depuis `0x06000000`, `bg_ext` = les
    /// emplacements 2 et 3 des palettes étendues des fonds (16 Kio).
    pub fn place(&self, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, DOWN_TILES_AT, &self.down_tiles);
        put(bg_vram, BACK_TILES_AT, &self.back_tiles);
        for at in EXT_PALETTES_AT {
            put(bg_ext, at, &self.palette);
        }
    }

    /// Les cartes de la ligne `line` (`SystemScreenBgSetMode` : 3 pour la ligne 0, 2 pour la 1,
    /// 4 pour la 2, la vignette selon `camera`, 0 *NORMAL* ou 1 *REAR*) : seules celles que la
    /// disposition copie (BG1 n'est copié que pour la ligne 0).
    pub fn place_maps(&self, bg_vram: &mut [u8], line: i32, camera: i32) {
        use bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        match line {
            0 => {
                put(bg_vram, BG1_MAP_AT, &self.key_bg0);
                put(bg_vram, BG2_MAP_AT, &self.key_bg1);
                put(bg_vram, BG3_MAP_AT, &self.down_bg3);
            }
            1 => {
                put(bg_vram, BG2_MAP_AT, &self.pose_config);
                put(bg_vram, BG3_MAP_AT, &self.down_bg3);
            }
            _ => {
                put(bg_vram, BG2_MAP_AT, &self.camera[usize::from(camera != 0)]);
                put(bg_vram, BG3_MAP_AT, &self.down_bg2);
            }
        }
    }
}

/// Les fonds de l'écran du bas, lus dans l'archive.
pub fn load_system_bottom(rom: &Rom) -> Result<SystemBottomArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{SYSTEM_ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let tiles = |file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(file)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let map = |file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(file)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        Ok(screen
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let (path, bytes) = read("down_plt.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(invalid(path))?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(SystemBottomArt {
        down_tiles: tiles("system_down_char.NCGR")?,
        back_tiles: tiles("down_back.NCGR")?,
        key_bg0: map("system_key_bg0.NSCR")?,
        key_bg1: map("system_key_bg1.NSCR")?,
        down_bg2: map("down_bg2.NSCR")?,
        down_bg3: map("down_bg3.NSCR")?,
        pose_config: map("system_pose_config.NSCR")?,
        camera: [
            map("system_camera_bg1_NORMAL.NSCR")?,
            map("system_camera_bg1_BACK.NSCR")?,
        ],
        palette,
    })
}

/// Les sprites de l'écran du bas (`system_obj_down`, 16 couleurs) `[CRA][code lu ; CONFIRMÉ
/// EXP-067]` : tuiles au début de la mémoire des sprites du moteur A, palettes 0 à 6 de
/// `system_obj_plt_down.NCLR` dans ses palettes standard des sprites. Cellules 4 à 8 : les titres
/// *TYPE-A* à *E* ; 0 à 3 : les étiquettes des vignettes de la caméra.
#[derive(Clone, Debug)]
pub struct SystemObjDownArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    /// Les palettes 0 à 6 (16 couleurs chacune).
    pub palettes: [[u16; 16]; 7],
}

/// Les sprites de l'écran du bas.
pub fn load_system_obj_down(rom: &Rom) -> Result<SystemObjDownArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{SYSTEM_ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("system_obj_down.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("system_obj_down.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("system_obj_plt_down.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    Ok(SystemObjDownArt {
        tiles,
        cells,
        palettes: std::array::from_fn(|p| {
            std::array::from_fn(|k| colors.get(16 * p + k).copied().unwrap_or(0))
        }),
    })
}
