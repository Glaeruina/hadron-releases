//! *Polish Robo* : les fonds de l'établi (`brush/bg.lz`, EXP-067, Garage, G5 partie d).
//!
//! Image : deux décors peints. En haut (moteur B), le panneau de l'aide et du choix du
//! chiffon ; en bas (moteur A, sous la 3D), le cadre de l'établi. Chacun a deux variantes : la
//! vue d'ensemble et le gros plan.
//!
//! En vrai `[CRA][code lu : 0x02007810 et ses appels ; adresses tirées des registres relevés]` :
//! - moteur B : `bg0_s.NCGR` aux tuiles de BG0 (`0`), `bg0_s.NSCR` à sa carte (`0xC000`) ;
//!   `bg2_s.NCGR` aux tuiles de BG2 (`0x10000`), `bg2_s_view.NSCR` (vue d'ensemble) ou
//!   `bg2_s_look.NSCR` (gros plan) à sa carte (`0xD000`, posée à chaque changement de mode) ;
//!   `bg_s.NCLR` aux palettes étendues des fonds 0 et 2 (`0`, `0x4000`) ;
//! - moteur A : `bg2_m.NCGR` aux tuiles de BG2 (`0xC000`), `bg2_m_A.NSCR` (vue d'ensemble) ou
//!   `bg2_m_B.NSCR` (gros plan) à sa carte (`0xF800`) ; `bg3_m.NSCR` à la carte affine de BG3
//!   (`0xE000`) ; `0x100` octets de `bg_m.NCLR` dès `0x100` à la palette des fonds en `0x100`.

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Les places dans la mémoire des fonds (registres relevés pendant le polissage).
pub mod at {
    pub const B_BG0_TILES: usize = 0;
    pub const B_BG0_MAP: usize = 0xC000;
    pub const B_BG2_TILES: usize = 0x10000;
    pub const B_BG2_MAP: usize = 0xD000;
    pub const A_BG2_TILES: usize = 0xC000;
    pub const A_BG2_MAP: usize = 0xF800;
    pub const A_BG3_MAP: usize = 0xE000;
}

/// Les fonds de l'établi.
#[derive(Clone, Debug)]
pub struct BrushBgArt {
    pub b_bg0_tiles: Vec<u8>,
    pub b_bg0_map: Vec<u8>,
    pub b_bg2_tiles: Vec<u8>,
    /// Les cartes de BG2 du haut : vue d'ensemble, gros plan.
    pub b_bg2_maps: [Vec<u8>; 2],
    pub b_palette: Vec<u8>,
    pub a_bg2_tiles: Vec<u8>,
    /// Les cartes de BG2 du bas : vue d'ensemble (`A`), gros plan (`B`).
    pub a_bg2_maps: [Vec<u8>; 2],
    pub a_bg3_map: Vec<u8>,
    pub a_palette: Vec<u8>,
}

impl BrushBgArt {
    /// Pose les fonds : `bg_a` (64 Kio), `palette_a` (palettes standard des fonds du moteur A),
    /// `bg_b` (128 Kio), `ext_b` (palettes étendues des fonds du moteur B) ; `zoom` : les
    /// cartes du gros plan.
    pub fn place(
        &self,
        zoom: bool,
        bg_a: &mut [u8],
        palette_a: &mut [u8],
        bg_b: &mut [u8],
        ext_b: &mut [u8],
    ) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        let m = usize::from(zoom);
        put(bg_b, at::B_BG0_TILES, &self.b_bg0_tiles);
        put(bg_b, at::B_BG0_MAP, &self.b_bg0_map);
        put(bg_b, at::B_BG2_TILES, &self.b_bg2_tiles);
        put(bg_b, at::B_BG2_MAP, &self.b_bg2_maps[m]);
        put(ext_b, 0, &self.b_palette);
        put(ext_b, 0x4000, &self.b_palette);
        put(bg_a, at::A_BG2_TILES, &self.a_bg2_tiles);
        put(bg_a, at::A_BG2_MAP, &self.a_bg2_maps[m]);
        put(bg_a, at::A_BG3_MAP, &self.a_bg3_map);
        put(palette_a, 0x100, &self.a_palette);
    }
}

/// Les fonds de l'établi, lus dans `brush/bg.lz`.
pub fn load_brush_bg(rom: &Rom) -> Result<BrushBgArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("brush/bg.lz/{name}");
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    let map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_screen(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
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
    // La carte affine de BG3 : les données du bloc `NRCS` telles quelles (en-tête de 0x24
    // octets, leur taille en 0x20), comme celle de la boîte de G4.
    let (path, bytes) = get("bg3_m.NSCR")?;
    let size = bytes
        .get(0x20..0x24)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .unwrap_or(0);
    let a_bg3_map = bytes
        .get(0x24..0x24 + size)
        .ok_or_else(|| AssetError::Format {
            path,
            source: hadron_formats::FormatError::WrongSize {
                expected: 0x24 + size,
                found: bytes.len(),
            },
        })?
        .to_vec();
    let a_palette = colors("bg_m.NCLR")?;
    Ok(BrushBgArt {
        b_bg0_tiles: tiles("bg0_s.NCGR")?,
        b_bg0_map: map("bg0_s.NSCR")?,
        b_bg2_tiles: tiles("bg2_s.NCGR")?,
        b_bg2_maps: [map("bg2_s_view.NSCR")?, map("bg2_s_look.NSCR")?],
        b_palette: colors("bg_s.NCLR")?,
        a_bg2_tiles: tiles("bg2_m.NCGR")?,
        a_bg2_maps: [map("bg2_m_A.NSCR")?, map("bg2_m_B.NSCR")?],
        a_bg3_map,
        a_palette: a_palette.get(0x100..0x200).unwrap_or_default().to_vec(),
    })
}

/// Les sprites de l'établi `[CRA][code lu : 0x0200BD8C, 0x0200BB64, 0x0200BCA0, 0x0200B28C,
/// 0x0200B254, BrushClothFrameSet]` :
/// - `brush/obj.lz` : `obj_s.NCGR` aux tuiles des sprites du moteur B (`0`), `obj_m.NCGR` à
///   celles du moteur A (`0`) ; `obj_s.NCLR` et `obj_m.NCLR` aux palettes étendues des sprites
///   des moteurs B et A ;
/// - la brosse (`brush/normal.lz`, `super.lz`, `dirty.lz`) : `0x140` octets de `obj.NCLR` dès
///   `0x20` à la palette des sprites du moteur A en `0x20` (palettes 1 à 10), et une image de
///   `obj.NCGR` (`0x1200` octets, la n-ième) aux tuiles des sprites du moteur A en `0x10000`.
#[derive(Clone, Debug)]
pub struct BrushObjArt {
    /// `obj_s` (moteur B, le haut) et `obj_m` (moteur A, le bas) : tuiles, cellules, séquences.
    pub b: crate::SpriteBank,
    pub a: crate::SpriteBank,
    pub b_ext: Vec<u8>,
    pub a_ext: Vec<u8>,
    /// Les trois chiffons : la palette (`0x140` octets) et la banque (toutes les images).
    pub cloths: [(Vec<u8>, crate::SpriteBank); 3],
}

/// La taille d'une image de la brosse.
pub const CLOTH_FRAME: usize = 0x1200;

impl BrushObjArt {
    /// Pose les sprites : `obj_a`, `obj_b` (tuiles), `pal_a` (palettes standard des sprites
    /// du moteur A, `0x200` octets), `ext_a`, `ext_b` (leurs palettes étendues) ; le chiffon
    /// `cloth` et son image `frame`.
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &self,
        cloth: usize,
        frame: usize,
        obj_a: &mut [u8],
        obj_b: &mut [u8],
        pal_a: &mut [u8],
        ext_a: &mut [u8],
        ext_b: &mut [u8],
    ) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_b, 0, &self.b.tiles);
        put(obj_a, 0, &self.a.tiles);
        put(ext_b, 0, &self.b_ext);
        put(ext_a, 0, &self.a_ext);
        let (palette, bank) = &self.cloths[cloth];
        put(pal_a, 0x20, palette);
        let at = CLOTH_FRAME * frame;
        put(obj_a, 0x10000, &bank.tiles[at..at + CLOTH_FRAME]);
    }
}

/// Les sprites de l'établi, lus dans leurs archives.
pub fn load_brush_obj(rom: &Rom) -> Result<BrushObjArt, AssetError> {
    let colors = |path: String| -> Result<Vec<u8>, AssetError> {
        let bytes = plain_file(rom, &path)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let cloth = |name: &str| -> Result<(Vec<u8>, crate::SpriteBank), AssetError> {
        let palette = colors(format!("brush/{name}.lz/obj.NCLR"))?;
        Ok((
            palette.get(0x20..0x160).unwrap_or_default().to_vec(),
            crate::sprite_bank_in(rom, &format!("brush/{name}.lz"), "obj")?,
        ))
    };
    Ok(BrushObjArt {
        b: crate::sprite_bank_in(rom, "brush/obj.lz", "obj_s")?,
        a: crate::sprite_bank_in(rom, "brush/obj.lz", "obj_m")?,
        b_ext: colors("brush/obj.lz/obj_s.NCLR".into())?,
        a_ext: colors("brush/obj.lz/obj_m.NCLR".into())?,
        cloths: [cloth("normal")?, cloth("super")?, cloth("dirty")?],
    })
}
