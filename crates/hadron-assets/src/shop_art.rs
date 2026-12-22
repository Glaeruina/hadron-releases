//! Les images des deux boutiques. La boutique de pièces (`shop/parts_shop/bg.lz`, archive `PBG` ; `obj.lz`,
//! archive `POJ` : `PartsShopInit`) `[CRA][code lu ; CONFIRMÉ états 2D relevés,
//! traces/shop/boutique-pieces-probe/]`.
//!
//! Le fond rose qui défile (`scr0`, `char_bg0`, `plt_bg0`) : BG0 du moteur B (les rayons et la
//! liste, en haut) et BG1 du moteur A (en bas, hors de la vitrine). Le cadre en BG1 du moteur B :
//! `scr1A` (`char_bg1A`) aux rayons, `scr1B` (`char_bg1B`) dans une liste. Les sprites : `Cell1`
//! (`obj1`) aux rayons, `Cell2` (`obj2`) dans une liste, palette `plt_obj`.

use hadron_formats::{CellBank, Sequence, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Un jeu de sprites : tuiles (1D par 128 octets), cellules, séquences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopCells {
    pub tiles: Vec<u8>,
    pub cells: CellBank,
    pub sequences: Vec<Sequence>,
}

/// Les images de la boutique de pièces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartsShopArt {
    /// Le fond rose : tuiles, carte (octets en mémoire), palette (256 couleurs, octets).
    pub back_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    pub back_palette: Vec<u8>,
    /// Les cadres : rayons (`1A`), liste (`1B`).
    pub shelves_tiles: Vec<u8>,
    pub shelves_map: Vec<u8>,
    pub list_tiles: Vec<u8>,
    pub list_map: Vec<u8>,
    pub obj_palette: Vec<u8>,
    pub shelves: ShopCells,
    pub list: ShopCells,
}

/// Un fichier d'une archive de `shop/<dir>/` (`bg.lz`, `obj.lz`), avec son chemin.
fn get(rom: &Rom, dir: &str, archive: &str, name: &str) -> Result<(String, Vec<u8>), AssetError> {
    let path = format!("shop/{dir}/{archive}.lz/{name}");
    Ok((path.clone(), plain_file(rom, &path)?))
}

fn invalid(path: String) -> impl FnOnce(hadron_formats::FormatError) -> AssetError {
    move |source| AssetError::Format { path, source }
}

fn tiles(rom: &Rom, dir: &str, archive: &str, name: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = get(rom, dir, archive, name)?;
    Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
}

/// Une carte de fond, en octets comme en mémoire.
fn map(rom: &Rom, dir: &str, name: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = get(rom, dir, "bg", name)?;
    Ok(read_screen(&bytes)
        .map_err(invalid(path))?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect())
}

/// Une palette (256 couleurs au plus), en octets.
fn palette(rom: &Rom, dir: &str, archive: &str, name: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = get(rom, dir, archive, name)?;
    Ok(read_palette(&bytes)
        .map_err(invalid(path))?
        .colors
        .iter()
        .take(256)
        .flat_map(|c| c.to_le_bytes())
        .collect())
}

/// Le jeu de sprites `Cell<k>` (cellules, séquences) et ses tuiles `tiles_name`.
fn cells(rom: &Rom, dir: &str, k: u8, tiles_name: &str) -> Result<ShopCells, AssetError> {
    let (path, bytes) = get(rom, dir, "obj", &format!("Cell{k}.NCER"))?;
    let bank = hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = get(rom, dir, "obj", &format!("Cell{k}.NANR"))?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(ShopCells {
        tiles: tiles(rom, dir, "obj", tiles_name)?,
        cells: bank,
        sequences,
    })
}

/// Lit les images de la boutique de pièces.
pub fn load_parts_shop_art(rom: &Rom) -> Result<PartsShopArt, AssetError> {
    const DIR: &str = "parts_shop";
    Ok(PartsShopArt {
        back_tiles: tiles(rom, DIR, "bg", "char_bg0.NCGR")?,
        back_map: map(rom, DIR, "scr0.NSCR")?,
        back_palette: palette(rom, DIR, "bg", "plt_bg0.NCLR")?,
        shelves_tiles: tiles(rom, DIR, "bg", "char_bg1A.NCGR")?,
        shelves_map: map(rom, DIR, "scr1A.NSCR")?,
        list_tiles: tiles(rom, DIR, "bg", "char_bg1B.NCGR")?,
        list_map: map(rom, DIR, "scr1B.NSCR")?,
        obj_palette: palette(rom, DIR, "obj", "plt_obj.NCLR")?,
        shelves: cells(rom, DIR, 1, "obj1.NCGR")?,
        list: cells(rom, DIR, 2, "obj2.NCGR")?,
    })
}

/// Les images de la boutique de dioramas (`shop/item_shop/bg.lz`, archive `DBG` ; `obj.lz`,
/// archive `DOJ` : `ItemShopInit`, `ItemShopLoadTopBg`) `[CRA][code lu]`.
///
/// En haut (moteur B) : le fond vert qui défile (`bg0_up`, BG0) et le cadre des étagères
/// (`bg1`, BG1, avec la palette de `bg0_up`) ; les sprites `Cell0` (`obj`, palette `plt_obj`).
/// En bas (moteur A) : le fond de la vitrine (`bg0_down`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemShopArt {
    pub back_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    pub back_palette: Vec<u8>,
    pub frame_tiles: Vec<u8>,
    pub frame_map: Vec<u8>,
    pub obj_palette: Vec<u8>,
    pub cells: ShopCells,
    pub lower_tiles: Vec<u8>,
    pub lower_map: Vec<u8>,
    pub lower_palette: Vec<u8>,
}

/// Lit les images de la boutique de dioramas.
pub fn load_item_shop_art(rom: &Rom) -> Result<ItemShopArt, AssetError> {
    const DIR: &str = "item_shop";
    Ok(ItemShopArt {
        back_tiles: tiles(rom, DIR, "bg", "char_bg0_up.NCGR")?,
        back_map: map(rom, DIR, "scr0_up.NSCR")?,
        back_palette: palette(rom, DIR, "bg", "plt_bg0_up.NCLR")?,
        frame_tiles: tiles(rom, DIR, "bg", "char_bg1.NCGR")?,
        frame_map: map(rom, DIR, "scr1.NSCR")?,
        obj_palette: palette(rom, DIR, "obj", "plt_obj.NCLR")?,
        cells: cells(rom, DIR, 0, "obj.NCGR")?,
        lower_tiles: tiles(rom, DIR, "bg", "char_bg0_down.NCGR")?,
        lower_map: map(rom, DIR, "scr0_down.NSCR")?,
        lower_palette: palette(rom, DIR, "bg", "plt_bg0_down.NCLR")?,
    })
}
