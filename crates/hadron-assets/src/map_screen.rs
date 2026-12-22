//! L'écran du haut de n'importe quelle carte (EXP-072, étape 12.3 d1) : l'image de la carte et
//! sa variante de palette, les cellules animées écrites dans ses fonds, la mer en BG3
//! (`AdvMapLoad`, `MapLoadBgFiles`, `MapSeaBgLoad`, `CellAnimSetDrawAllToBg`,
//! `CellAnimSetQueueAllChars`) `[CRA][code lu]`.
//!
//! Image : un décor peint (les tuiles et deux feuilles), où l'on a découpé quelques carreaux
//! (les cellules : un écran, une porte) ; à chaque tour, on y glisse le dessin de leur page en
//! cours ; sous le sol, la mer, faite de 8 feuilles qui se relaient.

use hadron_formats::{
    Obj, read_animation_bank, read_cell_bank, read_palette, read_screen, read_tiles,
};
use hadron_rom::Rom;

use crate::adventure::{MapPicture, load_map_picture};
use crate::{AssetError, plain_file};

/// Le premier n° de tuile des cellules : elles prennent leurs tuiles en partant d'ici vers le
/// bas (`CellAnimSetInit(…, 0x400, …)`, réglage `+8`).
const CELL_TOP: i32 = 0x400;

/// Les cellules animées d'une carte (`anim.NCGR`, `anim.NCER`, `anim.NANR`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapCellArt {
    /// Les tuiles des cellules (256 couleurs, mappage 1D par pas de 128 octets).
    pub chars: Vec<u8>,
    /// Les OBJ de chaque cellule du NCER.
    pub cells: Vec<Vec<Obj>>,
    /// Pour chaque séquence du NANR : la cellule de chaque page, et sa translation (pixels).
    pub pages: Vec<Vec<(usize, (i32, i32))>>,
}

/// La mer (`smap/sea.lz`) : ses tuiles (bloc de tuiles 6, `0x18000`), sa palette (16 couleurs,
/// la variante choisie déjà recopiée en tête) et ses 8 écrans (`0x4000`, un tous les 5 tours).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeaArt {
    pub tiles: Vec<u8>,
    pub palette: [u16; 16],
    pub screens: Vec<Vec<u8>>,
}

/// L'écran du haut d'une carte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapTop {
    /// L'image, ses feuilles déjà marquées des cellules, sa palette déjà dans sa variante.
    pub picture: MapPicture,
    pub cells: Option<MapCellArt>,
    pub sea: SeaArt,
}

/// Où le jeu range la mer dans la mémoire des fonds du moteur du haut (`BG3CNT` = `0x089B` :
/// tuiles au bloc 6, carte au bloc 8 ; palette étendue de BG3 en `0x6000`).
pub mod sea {
    pub const TILES_AT: usize = 0x18000;
    pub const SCREEN_AT: usize = 0x4000;
    pub const EXT_PALETTE_AT: usize = 0x6000;
    /// La palette n° 1 de BG3, celle que prennent les écrans de mer : les mêmes 16 couleurs, que
    /// la tâche de fondu de palette de la mer y recopie (`AdvPalFadesInit` : `+0x118`, 0x20
    /// octets en `0x6200`) `[CRA][code lu ; CONFIRMÉ EXP-072 : 181 états 2D]`.
    pub const FADE_PALETTE_AT: usize = 0x6200;
}

/// Le n° de variante de palette (`AdvMapLoad`, `MapSeaBgLoad`) : la variable 9 / 100 vaut 3 → 1,
/// 4 → 2, sinon 0 ; seulement si le drapeau de la fiche le permet.
fn variant(var9: i32, allowed: bool) -> usize {
    match (allowed, var9 / 100) {
        (true, 3) => 1,
        (true, 4) => 2,
        _ => 0,
    }
}

/// L'écran du haut de l'image `name` (la variante `+0xC` ou le nom de fichier `+8` de la table),
/// la variable de partie 9 valant `var9`.
pub fn load_map_top(rom: &Rom, name: &str, var9: i32) -> Result<MapTop, AssetError> {
    // La fiche `perform/smap` (repli `all_map000`) : `+0x10`, bit 0 la carte, bit 1 la mer.
    let sheet = plain_file(rom, &format!("perform/smap/{name}.bin"))
        .or_else(|_| plain_file(rom, "perform/smap/all_map000.bin"))?;
    let flags = sheet.get(0x10).copied().unwrap_or(0);
    let mut picture = load_map_picture(rom, name)?;
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    // La variante de la carte : une palette de 256 couleurs du `plt.NCLR` recopiée sur la n° 0.
    let v = variant(var9, flags & 1 != 0);
    if v != 0 {
        let path = format!("smap/{name}.lz/plt.NCLR");
        let colors = read_palette(&plain_file(rom, &path)?)
            .map_err(invalid(path))?
            .colors;
        for (k, slot) in picture.palette.iter_mut().enumerate() {
            *slot = colors.get(v * 256 + k).copied().unwrap_or(0);
        }
    }
    let cells = load_cells(rom, name)?;
    if let Some(art) = &cells {
        art.draw_to_bg(&mut picture);
        let first: Vec<usize> = vec![0; art.pages.len()];
        art.upload(&mut picture.tiles, &first);
    }
    let sea = load_sea(rom, variant(var9, flags & 2 != 0))?;
    Ok(MapTop {
        picture,
        cells,
        sea,
    })
}

/// Les cellules animées de l'image `name`, s'il y en a (`MapLoadBgFiles` : `+0x1B0` nul sans
/// les trois fichiers).
fn load_cells(rom: &Rom, name: &str) -> Result<Option<MapCellArt>, AssetError> {
    let file = |f: &str| plain_file(rom, &format!("smap/{name}.lz/{f}"));
    let (Ok(chars), Ok(ncer), Ok(nanr)) = (file("anim.NCGR"), file("anim.NCER"), file("anim.NANR"))
    else {
        return Ok(None);
    };
    let invalid = |f: &str| {
        let path = format!("smap/{name}.lz/{f}");
        move |source| AssetError::Format { path, source }
    };
    let chars = read_tiles(&chars).map_err(invalid("anim.NCGR"))?.data;
    let bank = read_cell_bank(&ncer).map_err(invalid("anim.NCER"))?;
    let anims = read_animation_bank(&nanr).map_err(invalid("anim.NANR"))?;
    let pages = anims
        .sequences
        .iter()
        .map(|s| {
            s.frames
                .iter()
                .map(|f| {
                    let at = match f.element {
                        hadron_formats::FrameElement::Translation { x, y, .. } => {
                            (i32::from(x), i32::from(y))
                        }
                        hadron_formats::FrameElement::Srt { srt, .. } => {
                            (i32::from(srt.x), i32::from(srt.y))
                        }
                        hadron_formats::FrameElement::Index { .. } => (0, 0),
                    };
                    (usize::from(f.element.cell()), at)
                })
                .collect()
        })
        .collect();
    Ok(Some(MapCellArt {
        chars,
        cells: bank.cells.into_iter().map(|c| c.objs).collect(),
        pages,
    }))
}

/// La taille d'un OBJ en tuiles (`ObjShapeSizeToDims`).
fn dims(o: &Obj) -> (i32, i32) {
    let (w, h) = o.size().unwrap_or((8, 8));
    (w as i32 / 8, h as i32 / 8)
}

impl MapCellArt {
    /// `CellAnimSetDrawAllToBg` à l'entrée : la cellule de la première page de chaque séquence
    /// écrite dans la feuille de la priorité de chacun de ses OBJ (1 `high`, 2 `low`), ses
    /// tuiles numérotées depuis `0x400` vers le bas, cumulées sur toutes les séquences, avec la
    /// palette de l'OBJ ; à la place de la translation de la page + celle de l'OBJ (÷ 8, vers
    /// zéro).
    pub fn draw_to_bg(&self, picture: &mut MapPicture) {
        let mut used = 0;
        for seq in &self.pages {
            let Some(&(cell, (tx, ty))) = seq.first() else {
                continue;
            };
            for o in self.cells.get(cell).into_iter().flatten() {
                let (w, h) = dims(o);
                used += w * h;
                let base = CELL_TOP - used;
                let (cx, cy) = ((tx + o.x()) / 8, (ty + o.y()) / 8);
                let map = match o.priority() {
                    1 => &mut picture.high,
                    2 => &mut picture.low,
                    _ => continue,
                };
                for k in 0..w * h {
                    let entry = (((base + k) & 0x3FF) as u16) | (u16::from(o.palette()) << 12);
                    put_entry(map, cx + k % w, cy + k / w, entry);
                }
            }
        }
    }

    /// `CellAnimSetQueueAllChars` : les tuiles de la cellule de la page en cours (`pages[i]`)
    /// de chaque séquence recopiées à leurs n° (`0x400` − le cumul), depuis l'octet n° de
    /// caractère × 128 de `anim.NCGR`.
    pub fn upload(&self, tiles: &mut [u8], pages: &[usize]) {
        let mut used = 0;
        for (seq, &page) in self.pages.iter().zip(pages) {
            let Some(&(cell, _)) = seq.get(page) else {
                continue;
            };
            for o in self.cells.get(cell).into_iter().flatten() {
                let (w, h) = dims(o);
                used += w * h;
                let at = (CELL_TOP - used).max(0) as usize * 0x40;
                let src = usize::from(o.tile()) * 128;
                let len = (w * h) as usize * 0x40;
                if let (Some(to), Some(from)) =
                    (tiles.get_mut(at..at + len), self.chars.get(src..src + len))
                {
                    to.copy_from_slice(from);
                }
            }
        }
    }
}

/// Écrit l'entrée (x, y) (en cases) d'une feuille de 512 × 512 (quatre blocs de 32 × 32, octets
/// en mémoire) ; hors de la feuille, rien.
fn put_entry(map: &mut [u8], x: i32, y: i32, entry: u16) {
    if !(0..64).contains(&x) || !(0..64).contains(&y) {
        return;
    }
    let block = usize::from(x > 31) + 2 * usize::from(y > 31);
    let at = 2 * (block * 0x400 + (y as usize % 32) * 32 + x as usize % 32);
    if let Some(b) = map.get_mut(at..at + 2) {
        b.copy_from_slice(&entry.to_le_bytes());
    }
}

/// La mer (`MapSeaBgLoad`) : ses tuiles, ses 8 écrans, et 16 couleurs de sa palette, la
/// variante `v` recopiée en tête.
fn load_sea(rom: &Rom, v: usize) -> Result<SeaArt, AssetError> {
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("smap/sea.lz/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file("plt.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let palette = std::array::from_fn(|k| colors.get(v * 256 + k).copied().unwrap_or(0));
    let screens = (0..8)
        .map(|n| {
            let (path, bytes) = file(&format!("sea{n}.NSCR"))?;
            let screen = read_screen(&bytes).map_err(invalid(path))?;
            Ok(screen
                .entries
                .iter()
                .flat_map(|e| e.to_le_bytes())
                .collect())
        })
        .collect::<Result<_, AssetError>>()?;
    Ok(SeaArt {
        tiles,
        palette,
        screens,
    })
}
