//! La fenêtre du message de la carte, en images (EXP-067, Save, partie d1 ; fiche
//! `docs/re/systems/save-menu.md`) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
//!
//! Image : la fenêtre est un fond (BG0 de l'écran du haut) qu'on remplit par morceaux. Le jeu
//! garde neuf dessins de la fenêtre plus ou moins dépliée (`window0` à `window8`) et une
//! « carte de travail » ; à chaque tour d'ouverture, il recopie une tranche du dessin suivant
//! dans la carte de travail, puis dans l'écran. Le cadre de la liste et la plaque du nom sont
//! des cellules de sprites, converties en cases de fond dans la même carte de travail ; leurs
//! tuiles sont recopiées à chaque page de leur animation.
//!
//! En vrai : `AdvMsgWindowLoad` (`scenario/window.lz`, fond 4 : BG0 du moteur B),
//! `AdvNameTagCopyMapPart`, `AdvMsgMenuLoad` (`scenario/msg_menu.lz`), `AdvNameTagLoad`
//! (`name/<nom>.lz`), `CellAnimSetDrawCellToBg`, `CellAnimSetQueueCellChars`.

use hadron_formats::{
    CellBank, FrameElement, Sequence, read_animation_bank, read_cell_bank, read_palette,
};
use hadron_formats::{read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Où le jeu range la fenêtre dans la mémoire du moteur du haut (`BG0CNT = 0x091C`)
/// `[CRA][CONFIRMÉ EXP-067]`.
pub mod window_top {
    /// La carte de BG0 (32 × 32 cases).
    pub const MAP_AT: usize = 0x4800;
    /// Les tuiles de BG0 (16 couleurs) : celles de la fenêtre, puis celles des cellules,
    /// réservées depuis le haut.
    pub const TILES_AT: usize = 0x1C000;
    /// La transparence posée par `AdvMsgWindowAnimStep` (`G2x_SetBlendAlpha` : BG0 sur tout le
    /// reste, EVA = `+0x1140` + 0x18, EVB = 7 − `+0x1140`, `+0x1140` restant à 0).
    pub const BLDCNT: u16 = 0x1E41;
    pub const BLDALPHA: u16 = 0x0718;
    /// Le curseur du texte : ses tuiles dans la mémoire des sprites (`0x1F980`, n° `0x3F3` en
    /// unités de 128 octets), sa palette (n° 12 des sprites), sa case d'OAM (après les 30 du
    /// calque de texte, depuis 97).
    pub const CURSOR_TILES_AT: usize = 0x1F980;
    pub const CURSOR_TILE: u16 = 0x3F3;
    pub const CURSOR_PALETTE: u16 = 12;
    pub const CURSOR_OAM: usize = 127;
}

/// Une cellule animée posée en cases de fond : ses cellules, ses tuiles (16 couleurs), ses
/// pages (cellule et place), et le haut de ses tuiles réservées (`CellAnimSetInit`, 3e
/// paramètre).
#[derive(Clone, Debug)]
pub struct BgCellArt {
    pub cells: CellBank,
    pub tiles: Vec<u8>,
    pub pages: Vec<(u16, i32, i32)>,
    pub top: u16,
}

impl BgCellArt {
    /// Les sprites de la cellule de la page `page`, avec leur taille en cases et le n° de
    /// tuile réservée de leur première case : le n° part du haut moins `offset` (2e paramètre
    /// des deux fonctions du jeu) et descend de la taille de chaque sprite, dans l'ordre de la
    /// cellule.
    fn objs(
        &self,
        page: usize,
        offset: u16,
    ) -> impl Iterator<Item = (&hadron_formats::Obj, u32, u32, u16)> {
        let cell = usize::from(self.pages[page].0);
        let mut used = u32::from(offset);
        self.cells.cells[cell].objs.iter().map(move |o| {
            let (w, h) = o.size().unwrap_or((8, 8));
            let (w, h) = (w / 8, h / 8);
            used += w * h;
            (o, w, h, self.top - used as u16)
        })
    }

    /// `CellAnimSetDrawCellToBg(page, offset, …)` : les cases de la cellule écrites dans `map`
    /// (32 × 32), chaque sprite en un rectangle de cases à sa place + celle de la page, divisée
    /// par 8 ; les n° de ses tuiles réservées, ligne par ligne, et sa palette.
    // Fonds de 32 × 32 cases seulement (`BgMapCopyTileRect`, les blocs voisins des fonds plus
    // grands ne sont pas faits), sprites de priorité 0 seulement : la fenêtre n'a qu'un fond de
    // 32 × 32 et ses sprites, jugés identiques au jeu (EXP-073).
    pub fn draw_to_map(&self, page: usize, offset: u16, map: &mut [u16]) {
        let (_, px, py) = self.pages[page];
        for (o, w, h, first) in self.objs(page, offset) {
            // `Div32Signed` : vers zéro.
            let (x0, y0) = ((o.x() + px) / 8, (o.y() + py) / 8);
            for j in 0..h as i32 {
                for i in 0..w as i32 {
                    let (x, y) = (x0 + i, y0 + j);
                    if (0..32).contains(&x) && (0..32).contains(&y) {
                        let tile = (first + (j * w as i32 + i) as u16) & 0x3FF;
                        map[(y * 32 + x) as usize] = tile | u16::from(o.palette()) << 12;
                    }
                }
            }
        }
    }

    /// `CellAnimSetQueueCellChars(page, offset, …)` : les tuiles de chaque sprite de la cellule,
    /// (place dans les tuiles du fond, octets) : leur n° réservé × la taille d'une tuile (64
    /// octets en 256 couleurs, sinon 32) ; la source est le n° de tuile du sprite × 128 octets
    /// (le jeu multiplie par la taille de la mémoire des fonds en Kio, 128 pour le moteur B).
    pub fn tile_copies(&self, page: usize, offset: u16) -> impl Iterator<Item = (usize, &[u8])> {
        self.objs(page, offset).filter_map(|(o, w, h, first)| {
            let unit = if o.colors_256() { 64 } else { 32 };
            let size = unit * (w * h) as usize;
            let from = 128 * usize::from(o.tile());
            let src = self.tiles.get(from..from + size)?;
            Some((unit * usize::from(first), src))
        })
    }

    /// Les tuiles de [`Self::tile_copies`] recopiées dans la mémoire des fonds `bg`, depuis
    /// `tiles_at` (le début des tuiles du fond).
    pub fn copy_tiles(&self, page: usize, offset: u16, bg: &mut [u8], tiles_at: usize) {
        for (at, src) in self.tile_copies(page, offset) {
            bg[tiles_at + at..tiles_at + at + src.len()].copy_from_slice(src);
        }
    }
}

/// La fenêtre du message et ce qu'elle porte.
#[derive(Clone, Debug)]
pub struct MessageWindowArt {
    /// Les tuiles de `scenario/window.lz` (posées en [`window_top::TILES_AT`]) et sa palette
    /// (la palette standard des fonds du haut, depuis la couleur 0).
    pub tiles: Vec<u8>,
    pub palette: Vec<u16>,
    /// `window0` à `window8` : la fenêtre de fermée à dépliée.
    pub screens: Vec<Vec<u16>>,
    /// Le cadre d'une liste de deux choix (`scenario/msg_menu.lz`, séquence 0, tuiles sous
    /// `0x200`) et la plaque de l'orateur sans script (`name/hero.lz`, sous `0x120`).
    pub list_frame: BgCellArt,
    /// Le cadre d'une liste de trois choix (`msg_menu`, séquence 1 : `AdvMsgMenuLoad(menu, 1)`).
    pub list_frame3: BgCellArt,
    pub plate: BgCellArt,
    /// Les plaques des orateurs des scripts (`name/<nom>.lz`, sous `0x120`) : toutes celles de
    /// la ROM, par nom (EXP-070, EXP-071).
    pub script_plates: Vec<(String, BgCellArt)>,
    /// Les textes qu'elle écrit (`msg_system`, par n°) : [`WINDOW_MESSAGES`].
    pub texts: Vec<(u16, String)>,
    /// Les deux curseurs du texte (`TextCurLoadCursorRes`) : 0 `scenario/cursor6.lz` (la flèche
    /// de la liste, le cube de l'attente), 1 `scenario/cursor4.lz` (le cube de l'écriture).
    pub cursors: [CursorArt; 2],
}

/// Un curseur du texte : ses tuiles (posées en [`window_top::CURSOR_TILES_AT`] de la mémoire
/// des sprites), sa palette (la n° 12 des sprites, 16 couleurs), ses cellules et ses séquences.
#[derive(Clone, Debug)]
pub struct CursorArt {
    pub tiles: Vec<u8>,
    pub palette: Vec<u16>,
    pub cells: CellBank,
    pub sequences: Vec<Sequence>,
}

/// Les messages de la fenêtre de Save et d'Exit to Title (`msg_system`) : *Yes*, *No*,
/// « Save complete. », « Save and quit. », « Quit without saving. », « Are you sure you want to
/// quit without saving? », « Unable to save. », « Save? », « Saving... ».
pub const WINDOW_MESSAGES: [u16; 9] = [
    0x138, 0x139, 0x149, 0x14A, 0x14B, 0x14C, 0x14D, 0x154, 0x155,
];

impl MessageWindowArt {
    /// Le texte du message `n` de `msg_system` (vide s'il n'a pas été chargé).
    pub fn text(&self, n: u16) -> &str {
        self.texts
            .iter()
            .find(|(k, _)| *k == n)
            .map_or("", |(_, t)| t.as_str())
    }

    /// La tranche que recopie `AdvNameTagCopyMapPart` pour la source `n` (en cases) : tout
    /// pour 0, depuis la ligne 16 pour 1 à 4 et 8, depuis la case `0x220` pour 5 à 7.
    pub fn part_range(n: u8) -> std::ops::Range<usize> {
        match n {
            0 => 0..0x300,
            1..=4 | 8 => 0x200..0x300,
            _ => 0x220..0x300,
        }
    }
}

/// Une cellule animée en cases de fond, lue dans l'archive `archive` (`anim.NCER`,
/// `char.NCGR`, `anim.NANR`).
fn bg_cell(rom: &Rom, archive: &str, top: u16) -> Result<BgCellArt, AssetError> {
    bg_cell_files(rom, archive, ["anim.NCER", "char.NCGR", "anim.NANR"], top)
}

/// [`bg_cell`] sur la séquence `sequence` (la cellule courante de l'animation n° `sequence`,
/// `CellAnimSetDrawCellToBg`).
fn bg_cell_sequence(
    rom: &Rom,
    archive: &str,
    top: u16,
    sequence: usize,
) -> Result<BgCellArt, AssetError> {
    bg_cell_files_at(
        rom,
        archive,
        ["anim.NCER", "char.NCGR", "anim.NANR"],
        top,
        sequence,
    )
}

/// Une cellule animée en cases de fond : ses cellules, ses tuiles et ses animations (la
/// séquence 0), lues dans l'archive `archive` sous les noms `files`.
pub(crate) fn bg_cell_files(
    rom: &Rom,
    archive: &str,
    files: [&str; 3],
    top: u16,
) -> Result<BgCellArt, AssetError> {
    bg_cell_files_at(rom, archive, files, top, 0)
}

fn bg_cell_files_at(
    rom: &Rom,
    archive: &str,
    files: [&str; 3],
    top: u16,
    sequence: usize,
) -> Result<BgCellArt, AssetError> {
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file(files[0])?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file(files[1])?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file(files[2])?;
    let bank = read_animation_bank(&bytes).map_err(invalid(path.clone()))?;
    let sequence = bank
        .sequences
        .get(sequence)
        .ok_or_else(|| invalid(path)(hadron_formats::FormatError::OutOfBounds("séquence")))?;
    let pages = sequence
        .frames
        .iter()
        .map(|f| match f.element {
            FrameElement::Translation { cell, x, y } => (cell, i32::from(x), i32::from(y)),
            other => (other.cell(), 0, 0),
        })
        .collect();
    Ok(BgCellArt {
        cells,
        tiles,
        pages,
        top,
    })
}

/// Un curseur du texte, `scenario/<nom>.lz`.
fn cursor(rom: &Rom, name: &str) -> Result<CursorArt, AssetError> {
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("scenario/{name}.lz/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file("plt.NCLR")?;
    // `NNS_G2dLoadPalette` après que le jeu a ramené la taille à 0x20 octets : 16 couleurs.
    let palette = read_palette(&bytes).map_err(invalid(path))?.colors;
    let palette = palette.into_iter().take(16).collect();
    let (path, bytes) = file("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("cell.NANR")?;
    let sequences = read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(CursorArt {
        tiles,
        palette,
        cells,
        sequences,
    })
}

/// La fenêtre du message de la carte, depuis la ROM.
pub fn load_message_window(rom: &Rom) -> Result<MessageWindowArt, AssetError> {
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("scenario/window.lz/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file("plt.NCLR")?;
    let palette = read_palette(&bytes).map_err(invalid(path))?.colors;
    let screens = (0..9)
        .map(|n| {
            let (path, bytes) = file(&format!("window{n}.NSCR"))?;
            Ok(read_screen(&bytes).map_err(invalid(path))?.entries)
        })
        .collect::<Result<_, AssetError>>()?;
    let path = "msg/msg_system.cbmg".to_owned();
    let messages =
        hadron_formats::read_messages(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let texts = WINDOW_MESSAGES
        .iter()
        .map(|&n| {
            let text = messages.get(usize::from(n)).map(|m| m.text.clone());
            (n, text.unwrap_or_default())
        })
        .collect();
    Ok(MessageWindowArt {
        texts,
        tiles,
        palette,
        screens,
        cursors: [cursor(rom, "cursor6")?, cursor(rom, "cursor4")?],
        list_frame: bg_cell(rom, "scenario/msg_menu.lz", 0x200)?,
        list_frame3: bg_cell_sequence(rom, "scenario/msg_menu.lz", 0x200, 1)?,
        plate: bg_cell(rom, "name/hero.lz", 0x120)?,
        script_plates: rom
            .files()
            .filter_map(|f| f.path.strip_prefix("name/")?.strip_suffix(".lz"))
            .map(|name| {
                Ok((
                    name.to_owned(),
                    bg_cell(rom, &format!("name/{name}.lz"), 0x120)?,
                ))
            })
            .collect::<Result<_, AssetError>>()?,
    })
}
