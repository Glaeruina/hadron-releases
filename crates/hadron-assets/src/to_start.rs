//! L'icône « Touch to Start!! » des démos (le module `PTS`, archive `versus/to_start.lz`) :
//! posée sur l'écran du bas des démos de combat par `HudInit` (EXP-068, f-d), et aussi par les
//! démos du Garage et le lecteur des films.
//!
//! Image : un autocollant animé, toujours au même endroit. Le jeu copie une fois ses tuiles et
//! sa palette en mémoire vidéo ; à chaque tour, il fait avancer son animation et colle la
//! cellule du moment dans l'OAM, avant le reste du HUD (donc par-dessus).

use hadron_formats::{
    CellBank, Sequence, read_animation_bank, read_cell_bank, read_palette, read_tiles,
};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive du module (`ToStartIconCreate` : monter `versus/to_start.lz` sous le nom `PTS`).
const ARCHIVE: &str = "versus/to_start.lz";

/// Où le combat range ses tuiles dans la mémoire des sprites du bas (`HudInit` :
/// `ToStartIconCreate(2, 0x4000, …)`) `[CRA][code lu]`.
pub const TO_START_TILES_AT: usize = 0x4000;
/// La palette des sprites du bas qu'il prend (`HudInit` : 11) `[CRA][code lu]`.
pub const TO_START_PALETTE: usize = 11;

/// Les images de l'icône : ses cellules et sa séquence 0 pour des sprites rangés par blocs de
/// 128 octets (`obj_128` : le bas du combat a 128 Kio de sprites), ses tuiles, ses 16
/// couleurs.
#[derive(Clone, Debug)]
pub struct ToStartArt {
    pub cells: CellBank,
    pub sequence: Sequence,
    pub tiles: Vec<u8>,
    pub palette: [u16; 16],
}

/// Les images de l'icône (`obj_128.NCER`, `obj_128.NANR`, `obj.NCGR`, `obj.NCLR`)
/// `[CRA][code lu]` (`0x02052C9C` : le jeu prend les fichiers `_128` quand la mémoire des
/// sprites dépasse 64 Kio).
pub fn load_to_start(rom: &Rom) -> Result<ToStartArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("obj_128.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("obj_128.NANR")?;
    let sequence = read_animation_bank(&bytes)
        .map_err(invalid(path.clone()))?
        .sequences
        .into_iter()
        .next()
        .ok_or(AssetError::MissingInArchive {
            archive: ARCHIVE.to_owned(),
            inner: "obj_128.NANR, séquence 0".to_owned(),
        })?;
    let (path, bytes) = read("obj.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("obj.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let mut palette = [0u16; 16];
    for (slot, &c) in palette.iter_mut().zip(&colors) {
        *slot = c;
    }
    Ok(ToStartArt {
        cells,
        sequence,
        tiles,
        palette,
    })
}
