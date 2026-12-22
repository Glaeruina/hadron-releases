//! L'écran Notes (les conseils, EXP-067) : ce qu'il lit dans la ROM.
//!
//! Image : comme l'écran System, un décor de théâtre en kit (tuiles, plans de montage `NSCR`,
//! palettes), que le jeu range à sa place dans la mémoire vidéo avant que le moteur 2D assemble
//! l'image. Ici, le haut est le moteur A et le bas le moteur B (`POWCNT1` bit 15).
//!
//! Fiche : `docs/re/systems/notes-screen.md`.

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;
use hadron_sim::notes::AdviceTables;

use crate::{AssetError, plain_file};

/// L'overlay de l'aventure et des menus, où vivent les listes de Notes.
const ADVENTURE_OVERLAY: u32 = 3;

/// L'archive de l'écran (ADV, `AdviceScreenLoadRes`).
pub const ADVICE_ARCHIVE: &str = "scenario/advice.lz";

/// Où le jeu pose les fonds d'un écran, depuis le début de la mémoire des fonds de son moteur
/// `[CRA][CONFIRMÉ EXP-067]` (relevé `notes_film.lua`, états 2D) : les tuiles (256 couleurs) au
/// bloc 1, la carte de BG1 au bloc d'écran 1, celle de BG3 au bloc 3 ; le reste est effacé.
pub mod place {
    pub const TILES_AT: usize = 0x4000;
    pub const BG1_MAP_AT: usize = 0x0800;
    pub const BG3_MAP_AT: usize = 0x1800;
    /// Les emplacements de palettes étendues des fonds (8 Kio chacun) où va la palette de
    /// l'écran : le 3 en haut (BG1 et BG3, `BG1CNT` bit 13), le 1 et le 3 en bas.
    pub const TOP_SLOTS: [usize; 1] = [3];
    pub const BOTTOM_SLOTS: [usize; 2] = [1, 3];
    /// `BG1CNT`, `BG3CNT` : 256 couleurs, tuiles au bloc 1, cartes aux blocs 1 et 3, priorités
    /// 1 et 3 en haut (palette étendue 3 pour BG1), 0 et 3 en bas.
    pub const TOP_CONTROL: [u16; 2] = [0x2185, 0x2387];
    pub const BOTTOM_CONTROL: [u16; 2] = [0x0184, 0x0387];
}

/// Les fonds d'un écran de Notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotesScreenArt {
    pub tiles: Vec<u8>,
    /// Les cartes de BG1 et de BG3, octets en mémoire.
    pub bg1: Vec<u8>,
    pub bg3: Vec<u8>,
    /// La palette de 256 couleurs, octets en mémoire.
    pub palette: Vec<u8>,
}

impl NotesScreenArt {
    /// Pose les fonds comme le jeu : `bg_vram` = la mémoire des fonds du moteur (128 Kio,
    /// effacée), `bg_ext` = ses quatre emplacements de palettes étendues (32 Kio).
    pub fn place(&self, bg_vram: &mut [u8], bg_ext: &mut [u8], slots: &[usize]) {
        use place::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, TILES_AT, &self.tiles);
        put(bg_vram, BG1_MAP_AT, &self.bg1);
        put(bg_vram, BG3_MAP_AT, &self.bg3);
        for &slot in slots {
            put(bg_ext, slot * 0x2000, &self.palette);
        }
    }
}

/// Un fichier de l'archive.
fn member(rom: &Rom, file: &str) -> Result<(String, Vec<u8>), AssetError> {
    let path = format!("{ADVICE_ARCHIVE}/{file}");
    let bytes = plain_file(rom, &path)?;
    Ok((path, bytes))
}

/// Les tuiles d'un `NCGR`, la carte d'un `NSCR`, les couleurs d'un `NCLR`, en octets.
fn tiles(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = member(rom, file)?;
    Ok(read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data)
}

fn map(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = member(rom, file)?;
    let screen = read_screen(&bytes).map_err(|source| AssetError::Format { path, source })?;
    Ok(screen
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect())
}

fn palette(rom: &Rom, file: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = member(rom, file)?;
    Ok(read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect())
}

/// Les fonds de l'écran du haut (la liste) : `up_char`, `up_bg1_0`, `up_bg3`, `up_plt`.
pub fn load_notes_top(rom: &Rom) -> Result<NotesScreenArt, AssetError> {
    Ok(NotesScreenArt {
        tiles: tiles(rom, "up_char.NCGR")?,
        bg1: map(rom, "up_bg1_0.NSCR")?,
        bg3: map(rom, "up_bg3.NSCR")?,
        palette: palette(rom, "up_plt.NCLR")?,
    })
}

/// Les fonds de l'écran du bas (la fiche) `[CRA][code lu]` (`AdviceScreenLoadRes`, fonds 5 et
/// 7) : `down_char`, `down_bg1_adv` (BG1), `down_bg3`, `down_plt` ; l'autre carte de BG1
/// (`down_bg1_chr`, en *Characters*, `AdviceQueuePageGfx(1)`) ; et le compteur de pages
/// (`down_page`, jeu de cellules `+0x988` : `CellAnimSetInit(…, 1, 0x200, 0)`), dessiné en cases
/// de BG1 dans la carte `down_bg1_adv`.
#[derive(Clone, Debug)]
pub struct NotesBottomArt {
    pub screen: NotesScreenArt,
    pub bg1_characters: Vec<u8>,
    pub pages: crate::BgCellArt,
}

/// Les fonds de l'écran du bas.
pub fn load_notes_bottom(rom: &Rom) -> Result<NotesBottomArt, AssetError> {
    Ok(NotesBottomArt {
        screen: NotesScreenArt {
            tiles: tiles(rom, "down_char.NCGR")?,
            bg1: map(rom, "down_bg1_adv.NSCR")?,
            bg3: map(rom, "down_bg3.NSCR")?,
            palette: palette(rom, "down_plt.NCLR")?,
        },
        bg1_characters: map(rom, "down_bg1_chr.NSCR")?,
        pages: crate::message_window::bg_cell_files(
            rom,
            ADVICE_ARCHIVE,
            ["down_page.NCER", "down_page.NCGR", "down_page.NANR"],
            0x200,
        )?,
    })
}

/// Les sprites de Notes (`AdviceScreenLoadRes`) : `char.NCGR` (256 couleurs) au début de la
/// mémoire des sprites du haut et en `0x10000` de celle du bas, les cellules `cell.NCER` et
/// leurs animations `cell.NANR`, et `plt.NCLR` (16 palettes de 256 couleurs) posé entier au
/// début des palettes étendues des sprites des deux moteurs `[CRA][CONFIRMÉ EXP-067]`.
#[derive(Clone, Debug)]
pub struct NotesObjArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
    /// `plt.NCLR`, octets en mémoire (8 Kio).
    pub palettes: Vec<u8>,
}

/// Les sprites de Notes.
pub fn load_notes_obj(rom: &Rom) -> Result<NotesObjArt, AssetError> {
    let (path, bytes) = member(rom, "cell.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = member(rom, "cell.NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .sequences;
    Ok(NotesObjArt {
        tiles: tiles(rom, "char.NCGR")?,
        cells,
        sequences,
        palettes: palette(rom, "plt.NCLR")?,
    })
}

/// Les textes de Notes : la police, les messages de `msg/advice.cbmg` (octets bruts, balises
/// comprises) et les couleurs de la police (palette 13 des sprites).
#[derive(Clone, Debug)]
pub struct NotesTexts {
    pub font: hadron_formats::Font,
    pub messages: Vec<hadron_formats::Message>,
    pub colors: [u16; 16],
}

impl NotesTexts {
    /// `MsgFileGetText` puis `TextExpandMessageCodes` : le message `n`, ses balises développées.
    /// La seule balise de `msg/advice.cbmg` est `(1, 0x13)`, le texte-argument suivant
    /// (`TextSetStringArg`, `args`, dans l'ordre) `[CRA][code lu]`.
    // Les autres balises (couleurs, icônes, nombres, noms de pièces) sont sautées. Sans effet :
    // `msg/advice.cbmg` n'en a aucune `[CRA][CONFIRMÉ]` (test
    // `content::every_expanded_message_has_only_drawn_tags`).
    pub fn message(&self, n: u32, args: &[String]) -> String {
        let Some(raw) = self.messages.get(n as usize).map(|m| &m.raw) else {
            return String::new();
        };
        let (mut out, mut next, mut k) = (String::new(), 0, 0);
        while k < raw.len() {
            if raw[k] == 0x1A {
                let len = raw.get(k + 1).map_or(2, |&l| usize::from(l).max(2));
                if raw.get(k + 2..k + 5) == Some(&[1, 0, 0x13][..]) {
                    out.push_str(args.get(next).map_or("", String::as_str));
                    next += 1;
                }
                k += len;
            } else {
                out.push(char::from(raw[k]));
                k += 1;
            }
        }
        out
    }
}

/// Les textes de Notes.
pub fn load_notes_texts(rom: &Rom) -> Result<NotesTexts, AssetError> {
    let invalid = |path: &str| {
        let path = path.to_owned();
        move |source| AssetError::Format { path, source }
    };
    let path = crate::background::END_FONT;
    let font = hadron_formats::read_font(&plain_file(rom, path)?).map_err(invalid(path))?;
    let path = "msg/advice.cbmg";
    let messages = hadron_formats::read_messages(&plain_file(rom, path)?).map_err(invalid(path))?;
    let path = "msg/font.lz/font.NCLR";
    let colors = read_palette(&plain_file(rom, path)?)
        .map_err(invalid(path))?
        .colors;
    Ok(NotesTexts {
        font,
        messages,
        colors: std::array::from_fn(|k| colors.get(k).copied().unwrap_or(0)),
    })
}

/// Les listes et les portraits de Notes : l'overlay 3 entier, avec son adresse de chargement
/// (le jeu lit ses entrées par adresse, parfois au-delà de la fin d'une liste).
pub fn load_advice_tables(rom: &Rom) -> Result<AdviceTables, AssetError> {
    let missing = || AssetError::MissingFile(format!("overlay {ADVENTURE_OVERLAY}"));
    let overlay = rom
        .arm9_overlays()
        .iter()
        .find(|o| o.id == ADVENTURE_OVERLAY)
        .ok_or_else(missing)?;
    // L'overlay 3 n'est pas compressé dans la ROM (`hadron overlays`).
    if overlay.is_compressed() {
        return Err(missing());
    }
    let code = rom.overlay_data(overlay).ok_or_else(missing)?;
    Ok(AdviceTables::new(overlay.ram_address, code.to_vec()))
}
