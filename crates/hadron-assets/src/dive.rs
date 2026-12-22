//! L'annonce du combat sur la carte (état 0x23 du directeur, `scenario/dive.lz`, étiquette
//! `DIV`) : ce qu'elle lit dans la ROM (EXP-073, d3).
//!
//! Image : quand un adversaire défie le joueur, la carte s'éteint derrière le portrait, puis un
//! décor de lignes de vitesse défile et des boules de lumière volent avant le combat.
//!
//! Le chargement (`0x02133384`, au deuxième tour de l'annonce) pose trois fonds sur l'écran
//! du haut (`NNS_G2dBGSetup` 4, 5 et 7 : les fonds 0, 1 et 3 du moteur B), les tuiles des
//! sprites et leur palette `[CRA][code lu]`.

use hadron_formats::{CellBank, Sequence, read_animation_bank, read_cell_bank, read_palette};
use hadron_formats::{read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive de l'annonce.
pub const DIVE_ARCHIVE: &str = "scenario/dive.lz";

/// Ce que l'annonce lit dans son archive (les octets tels qu'en mémoire).
#[derive(Clone, Debug)]
pub struct DiveArt {
    /// Le fond 0 (`bg0.NCGR`, `bg0.NSCR`).
    pub bg0_tiles: Vec<u8>,
    pub bg0_map: Vec<u8>,
    /// Le fond 1 (`bg3.NCGR`, `bg3.NSCR` : le nom du fichier n'est pas celui du fond).
    pub bg1_tiles: Vec<u8>,
    pub bg1_map: Vec<u8>,
    /// Le fond 3, en affinité : sa carte (`bg1_0.NSCR`) et les 4 images de ses tuiles
    /// (`bg1_0.NCGR` à `bg1_3.NCGR`), jouées en aller-retour.
    pub bg3_frames: [Vec<u8>; 4],
    pub bg3_map: Vec<u8>,
    /// La palette des trois fonds (`bg_plt.NCLR`) et celle des sprites (`plt.NCLR`, dont le
    /// jeu ne verse que les 0x60 premiers octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Les sprites : tuiles (`char.NCGR`), cellules (`cell.NCER`), animations (`cell.NANR`).
    pub obj_tiles: Vec<u8>,
    pub cells: CellBank,
    pub sequences: Vec<Sequence>,
}

/// Les fichiers de l'annonce.
pub fn load_dive(rom: &Rom) -> Result<DiveArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{DIVE_ARCHIVE}/{name}");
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
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (path, bytes) = get("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = get("cell.NANR")?;
    let sequences = read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(DiveArt {
        bg0_tiles: tiles("bg0.NCGR")?,
        bg0_map: map("bg0.NSCR")?,
        bg1_tiles: tiles("bg3.NCGR")?,
        bg1_map: map("bg3.NSCR")?,
        bg3_frames: [
            tiles("bg1_0.NCGR")?,
            tiles("bg1_1.NCGR")?,
            tiles("bg1_2.NCGR")?,
            tiles("bg1_3.NCGR")?,
        ],
        bg3_map: map("bg1_0.NSCR")?,
        bg_palette: palette("bg_plt.NCLR")?,
        obj_palette: palette("plt.NCLR")?,
        obj_tiles: tiles("char.NCGR")?,
        cells,
        sequences,
    })
}

/// Où le chargement pose l'annonce dans la mémoire du haut `[CRA][CONFIRMÉ EXP-073]` (état 2D
/// de l'image 33 599, `dive_memory`).
pub mod dive_top {
    /// Fond 0 : tuiles au bloc 1, carte au bloc d'écran 0 (`BG0CNT` = `0x8084`).
    pub const BG0_TILES_AT: usize = 0x4000;
    pub const BG0_MAP_AT: usize = 0;
    /// Fond 1 : tuiles au bloc 4, carte au bloc 3 (`BG1CNT` = `0x8393`).
    pub const BG1_TILES_AT: usize = 0x10000;
    pub const BG1_MAP_AT: usize = 0x1800;
    /// Fond 3, en affinité étendue : tuiles au bloc 7, carte au bloc 2 (`BG3CNT` = `0x421D`).
    pub const BG3_TILES_AT: usize = 0x1C000;
    pub const BG3_MAP_AT: usize = 0x1000;
    /// La palette des fonds dans les places étendues 0, 1 et 3 (la 2 garde celle de la carte).
    pub const BG_EXT_SLOTS: [usize; 3] = [0, 0x2000, 0x6000];
    /// La palette des sprites : ses 0x60 premiers octets, palette standard des sprites.
    pub const OBJ_PALETTE_BYTES: usize = 0x60;
    /// Les tuiles des sprites (caractère `0x200` en pas de 128 octets).
    pub const OBJ_TILES_AT: usize = 0x10000;
}

impl DiveArt {
    /// Le chargement (`0x02133384`) : les trois fonds (l'image 0 du fond 3), leurs palettes,
    /// les tuiles et la palette des sprites. `bg` : la mémoire des fonds du haut, `bg_ext` :
    /// ses palettes étendues, `obj` : la mémoire des sprites, `obj_palette` : les 256 couleurs
    /// standard des sprites (octets).
    pub fn place(&self, bg: &mut [u8], bg_ext: &mut [u8], obj: &mut [u8], obj_palette: &mut [u8]) {
        use dive_top::*;
        let put = |to: &mut [u8], at: usize, from: &[u8]| {
            to[at..at + from.len()].copy_from_slice(from);
        };
        put(bg, BG0_TILES_AT, &self.bg0_tiles);
        put(bg, BG0_MAP_AT, &self.bg0_map);
        put(bg, BG1_TILES_AT, &self.bg1_tiles);
        put(bg, BG1_MAP_AT, &self.bg1_map);
        put(bg, BG3_MAP_AT, &self.bg3_map);
        self.place_bg3_frame(0, bg);
        for at in BG_EXT_SLOTS {
            put(bg_ext, at, &self.bg_palette);
        }
        put(obj, OBJ_TILES_AT, &self.obj_tiles);
        put(obj_palette, 0, &self.obj_palette[..OBJ_PALETTE_BYTES]);
    }

    /// Les tuiles de l'image `k` (0 à 3) du fond 3.
    pub fn place_bg3_frame(&self, k: usize, bg: &mut [u8]) {
        let at = dive_top::BG3_TILES_AT;
        bg[at..at + self.bg3_frames[k].len()].copy_from_slice(&self.bg3_frames[k]);
    }
}
