//! Les bandes de cinémascope de l'aventure (`scenario/cinesco.lz`, `AdvCinescoLoad`, EXP-073).
//!
//! Image : deux bandes noires qui glissent du haut et du bas de l'écran de la carte pendant
//! les scènes. Une multicellule à deux nœuds (la bande du haut à y = −96, celle du bas à
//! y = +96 de sa place), chacun joué par une séquence de translation (`down` et `up` : 6 pages,
//! de 0 à ±12 pixels).

use hadron_formats::{CellBank, Sequence, read_animation_bank, read_cell_bank, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Ce que les bandes lisent dans leur archive.
#[derive(Clone, Debug)]
pub struct CinescoArt {
    /// `cell.NCER` : la cellule 0 (la bande du haut), la 1 (celle du bas).
    pub cells: CellBank,
    /// `cell.NANR` : 0 `up` (la bande du bas), 1 `down` (celle du haut).
    pub sequences: Vec<Sequence>,
    /// `char.NCGR`, versé dans la mémoire des sprites du haut en `0x1D480`
    /// (`AdvCinescoLoadChars` : caractère `0x3A9`).
    pub tiles: Vec<u8>,
}

/// L'archive des bandes.
pub fn load_cinesco(rom: &Rom) -> Result<CinescoArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("scenario/cinesco.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = get("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = get("cell.NANR")?;
    let sequences = read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    let (path, bytes) = get("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    Ok(CinescoArt {
        cells,
        sequences,
        tiles,
    })
}
