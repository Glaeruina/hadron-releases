//! Les fonds des écrans de *Diorama* (*View Diorama*, *Pose Robo* ; EXP-067, Garage, G6
//! partie d1) : `garage/pose/bg.lz`, l'archive « GBH » de l'écran de la pose.
//!
//! Image : un panneau d'aide en haut, qui change de page (*General*, *Posing*, *Turn* ou
//! *Parts*, *Camera*), et le cadre de la question en bas.

use hadron_formats::{read_palette, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Les places dans la mémoire des fonds `[CRA][code lu : 0x0210D380 à 0x0210D640 ; registres
/// relevés pendant Pose Robo]` : `QueueVramCopy` genres `0x16`, `0x1A` (BG2 du haut), `0x17`,
/// `0x1B` (BG3 du haut), `7`, `0xB` (BG3 du bas).
pub mod at {
    pub const B_BG2_TILES: usize = 0x10000;
    pub const B_BG2_MAP: usize = 0xD000;
    pub const B_BG3_TILES: usize = 0x1C000;
    pub const B_BG3_MAP: usize = 0xD800;
    pub const A_BG3_TILES: usize = 0xC000;
    pub const A_BG3_MAP: usize = 0xE000;
}

/// Les pages de l'aide (BG2 du haut, `+0x10` à `+0x40` de l'écran de la pose) : *General*,
/// *Posing*, *Turn* et *Parts*, *Camera*.
pub const PAGES: [&str; 4] = [
    "bg2_s_cmn.NSCR",
    "bg2_s_pose.NSCR",
    "bg2_s_other.NSCR",
    "bg2_s_view.NSCR",
];

/// La carte d'aide montrée pour une page de `GarageDioEvent` (`+0x104` : 1 à 3 *General*, 4
/// *Camera*, 5 *Posing*, 6 et 7 *Turn* et *Parts*).
pub fn page_map(page: u8) -> usize {
    match page {
        4 => 3,
        5 => 1,
        6 | 7 => 2,
        _ => 0,
    }
}

/// Les fonds des écrans de *Diorama*.
#[derive(Clone, Debug)]
pub struct PoseBgArt {
    pub b_bg2_tiles: Vec<u8>,
    pub b_bg2_maps: [Vec<u8>; 4],
    pub b_bg3_tiles: Vec<u8>,
    pub b_bg3_map: Vec<u8>,
    /// `bg_s.NCLR`, aux palettes étendues 2 et 3 des fonds du haut (`0x4000`, `0x6000`).
    pub b_palette: Vec<u8>,
    pub a_bg3_tiles: Vec<u8>,
    pub a_bg3_map: Vec<u8>,
    /// La seconde moitié de `bg_m.NCLR`, aux couleurs 128 à 255 des fonds du bas.
    pub a_palette: Vec<u8>,
}

impl PoseBgArt {
    /// Pose les fonds : `bg_a` (64 Kio), `palette_a` (palettes standard des fonds du moteur A),
    /// `bg_b` (128 Kio), `ext_b` (palettes étendues des fonds du moteur B) ; la carte d'aide
    /// `map` (0 à 3, [`page_map`]).
    pub fn place(
        &self,
        map: usize,
        bg_a: &mut [u8],
        palette_a: &mut [u8],
        bg_b: &mut [u8],
        ext_b: &mut [u8],
    ) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_b, at::B_BG2_TILES, &self.b_bg2_tiles);
        put(bg_b, at::B_BG2_MAP, &self.b_bg2_maps[map]);
        put(bg_b, at::B_BG3_TILES, &self.b_bg3_tiles);
        put(bg_b, at::B_BG3_MAP, &self.b_bg3_map);
        put(ext_b, 0x4000, &self.b_palette);
        put(ext_b, 0x6000, &self.b_palette);
        put(bg_a, at::A_BG3_TILES, &self.a_bg3_tiles);
        put(bg_a, at::A_BG3_MAP, &self.a_bg3_map);
        put(palette_a, 0x100, &self.a_palette);
    }
}

/// Les fonds des écrans de *Diorama*, lus dans `garage/pose/bg.lz`.
pub fn load_pose_bg(rom: &Rom) -> Result<PoseBgArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("garage/pose/bg.lz/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    // Une carte telle quelle : les données du bloc `NRCS` (en-tête de 0x24 octets, leur taille
    // en 0x20), comme `QueueVramCopy(…, données + 0xC, taille)`.
    let raw_map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        let size = bytes
            .get(0x20..0x24)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .unwrap_or(0);
        Ok(bytes
            .get(0x24..0x24 + size)
            .ok_or_else(|| AssetError::Format {
                path,
                source: hadron_formats::FormatError::WrongSize {
                    expected: 0x24 + size,
                    found: bytes.len(),
                },
            })?
            .to_vec())
    };
    let colors = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let a_palette = colors("bg_m.NCLR")?;
    Ok(PoseBgArt {
        b_bg2_tiles: tiles("bg2_s.NCGR")?,
        b_bg2_maps: [
            raw_map(PAGES[0])?,
            raw_map(PAGES[1])?,
            raw_map(PAGES[2])?,
            raw_map(PAGES[3])?,
        ],
        b_bg3_tiles: tiles("bg3_s.NCGR")?,
        b_bg3_map: raw_map("bg3_s.NSCR")?,
        b_palette: colors("bg_s.NCLR")?,
        a_bg3_tiles: tiles("bg3_m.NCGR")?,
        a_bg3_map: raw_map("bg3_m.NSCR")?,
        a_palette: a_palette.get(0x100..0x200).unwrap_or_default().to_vec(),
    })
}

/// Les sprites des écrans de *Diorama* (`garage/pose/obj.lz`, l'archive « GOH » ; `0x02111BCC`,
/// `0x02111E00`) : quatre banques (tuiles, cellules, séquences) et leurs palettes.
#[derive(Clone, Debug)]
pub struct PoseObjArt {
    /// Le haut (moteur B) : `obj_s_256` (tuiles en `0xD000`), `obj_s_16` (en `0x15800`).
    pub b_256: crate::SpriteBank,
    pub b_16: crate::SpriteBank,
    /// Le bas (moteur A) : `obj_m_256` (en `0xE000`), `obj_m_16` (en `0x14000`).
    pub a_256: crate::SpriteBank,
    pub a_16: crate::SpriteBank,
    /// `obj_s_256.NCLR` et `obj_m_256.NCLR` (palettes étendues des sprites, en `0x1400`).
    pub b_ext: Vec<u8>,
    pub a_ext: Vec<u8>,
    /// `obj_s_16.NCLR` (les `0xA0` premiers octets de la palette des sprites du haut) et
    /// `obj_m_16.NCLR` (`0x80` octets dès `0x60` de celle du bas).
    pub b_pal: Vec<u8>,
    pub a_pal: Vec<u8>,
}

impl PoseObjArt {
    /// Pose les sprites : `obj_a`, `obj_b` (tuiles), `pal_a`, `pal_b` (palettes standard des
    /// sprites, `0x200` octets chacune), `ext_a`, `ext_b` (palettes étendues).
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &self,
        obj_a: &mut [u8],
        obj_b: &mut [u8],
        pal_a: &mut [u8],
        pal_b: &mut [u8],
        ext_a: &mut [u8],
        ext_b: &mut [u8],
    ) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_b, 0xD000, &self.b_256.tiles);
        put(obj_b, 0x15800, &self.b_16.tiles);
        put(obj_a, 0xE000, &self.a_256.tiles);
        put(obj_a, 0x14000, &self.a_16.tiles);
        put(ext_b, 0x1400, &self.b_ext);
        put(ext_a, 0x1400, &self.a_ext);
        put(pal_b, 0, &self.b_pal);
        put(pal_a, 0x60, &self.a_pal);
    }
}

/// Les sprites des écrans de *Diorama*, lus dans `garage/pose/obj.lz`.
pub fn load_pose_obj(rom: &Rom) -> Result<PoseObjArt, AssetError> {
    const ARCHIVE: &str = "garage/pose/obj.lz";
    let colors = |name: &str| -> Result<Vec<u8>, AssetError> {
        let path = format!("{ARCHIVE}/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let b_pal = colors("obj_s_16.NCLR")?;
    let a_pal = colors("obj_m_16.NCLR")?;
    Ok(PoseObjArt {
        b_256: crate::sprite_bank_in(rom, ARCHIVE, "obj_s_256")?,
        b_16: crate::sprite_bank_in(rom, ARCHIVE, "obj_s_16")?,
        a_256: crate::sprite_bank_in(rom, ARCHIVE, "obj_m_256")?,
        a_16: crate::sprite_bank_in(rom, ARCHIVE, "obj_m_16")?,
        b_ext: colors("obj_s_256.NCLR")?,
        a_ext: colors("obj_m_256.NCLR")?,
        b_pal: b_pal.get(..0xA0).unwrap_or_default().to_vec(),
        a_pal: a_pal.get(0x60..0xE0).unwrap_or_default().to_vec(),
    })
}
