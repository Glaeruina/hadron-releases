//! Les images de l'écran d'effacement des données (`title/dataclear/dataclear.lz`, archive
//! `DAC` : `DataClearScreenRun`) `[CRA][code lu ; CONFIRMÉ états 2D relevés,
//! traces/dataclear/probe/]`.
//!
//! Les deux écrans partagent leurs fonds : le décor (`char_bg0.NCGR`, cartes `bg0_up` et
//! `bg0_down`) en BG1, derrière, et le cadre (`char_bg1_up.NCGR`, cartes `bg1_up` et
//! `bg1_down`) en BG2, devant, mélangé à moitié sur le décor ; la palette de 256 couleurs
//! `plt_bg0.NCLR`. Les
//! sprites : `obj_up.NCGR` et `Cell_up` en haut (l'icône, « ERASE DATA »), `obj_down.NCGR` et
//! `Cell_down` en bas (curseur, boutons, cube), palette `plt_obj.NCLR`.

use hadron_formats::{CellBank, Sequence, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Les places dans la mémoire des fonds (`BG1CNT` = `0x0087`, `BG2CNT` = `0x0195`, relevés) :
/// les tuiles du décor en `0x4000`, sa carte en 0 ; celles du cadre en `0x14000`, sa carte en
/// `0x800`.
pub mod vram {
    pub const DECOR_TILES: usize = 0x4000;
    pub const DECOR_MAP: usize = 0;
    pub const FRAME_TILES: usize = 0x14000;
    pub const FRAME_MAP: usize = 0x800;
}

/// Un écran de l'effacement : ses deux cartes, ses sprites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataClearScreenArt {
    /// La carte du décor (BG1) et celle du cadre (BG2), octets en mémoire.
    pub decor_map: Vec<u8>,
    pub frame_map: Vec<u8>,
    /// Les tuiles des sprites (mappage 1D par pas de 128 octets), les cellules.
    pub obj_tiles: Vec<u8>,
    pub cells: CellBank,
}

/// Les images de l'écran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataClearArt {
    pub decor_tiles: Vec<u8>,
    pub frame_tiles: Vec<u8>,
    /// Les palettes des fonds et des sprites (256 couleurs chacune, octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    pub top: DataClearScreenArt,
    pub bottom: DataClearScreenArt,
    /// Les séquences du bas (`Cell_down.NANR`) : `cursor`, `yes_on`… `spincube`.
    pub sequences: Vec<Sequence>,
}

impl DataClearArt {
    /// Pose les fonds et les sprites de l'écran `screen` dans la mémoire d'un moteur : `bg`
    /// (fonds), `obj` (sprites), `palette` (standard : fonds en 0, sprites en `0x200`).
    pub fn place(
        &self,
        screen: &DataClearScreenArt,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
    ) {
        let put = |dst: &mut [u8], at: usize, src: &[u8]| {
            let n = src.len().min(dst.len().saturating_sub(at));
            dst[at..at + n].copy_from_slice(&src[..n]);
        };
        put(bg, vram::DECOR_TILES, &self.decor_tiles);
        put(bg, vram::DECOR_MAP, &screen.decor_map);
        put(bg, vram::FRAME_TILES, &self.frame_tiles);
        put(bg, vram::FRAME_MAP, &screen.frame_map);
        put(obj, 0, &screen.obj_tiles);
        put(palette, 0, &self.bg_palette);
        put(palette, 0x200, &self.obj_palette);
    }
}

/// Lit les images de l'écran d'effacement.
pub fn load_data_clear(rom: &Rom) -> Result<DataClearArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("title/dataclear/dataclear.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_screen(&bytes)
            .map_err(invalid(path))?
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let palette = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_palette(&bytes)
            .map_err(invalid(path))?
            .colors
            .iter()
            .take(256)
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let cells = |name: &str| -> Result<CellBank, AssetError> {
        let (path, bytes) = get(name)?;
        hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))
    };
    let (path, bytes) = get("Cell_down.NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(DataClearArt {
        decor_tiles: tiles("char_bg0.NCGR")?,
        frame_tiles: tiles("char_bg1_up.NCGR")?,
        bg_palette: palette("plt_bg0.NCLR")?,
        obj_palette: palette("plt_obj.NCLR")?,
        top: DataClearScreenArt {
            decor_map: map("bg0_up.NSCR")?,
            frame_map: map("bg1_up.NSCR")?,
            obj_tiles: tiles("obj_up.NCGR")?,
            cells: cells("Cell_up.NCER")?,
        },
        bottom: DataClearScreenArt {
            decor_map: map("bg0_down.NSCR")?,
            frame_map: map("bg1_down.NSCR")?,
            obj_tiles: tiles("obj_down.NCGR")?,
            cells: cells("Cell_down.NCER")?,
        },
        sequences,
    })
}
