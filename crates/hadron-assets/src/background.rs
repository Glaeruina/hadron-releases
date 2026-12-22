//! Le fond 2D d'une arène (moteur 2D du haut, couche BG1), rangé comme le jeu le range en
//! mémoire vidéo (Phase 9, EXP-040) `[CRA][CONFIRMÉ EXP-040]` (`tests/stage_background.rs` :
//! octet pour octet contre la mémoire relevée dans `stage018`, `stage030`, `stage009`).
//!
//! Image : un fond 2D de la DS, c'est une mosaïque. Des petits carreaux de 8 × 8 pixels (les
//! tuiles), une carte qui dit quel carreau va dans chaque case, et une boîte de 256 couleurs.
//! Le jeu recopie les tuiles en `0x4000`, la carte en `0x3000`, et remplit la boîte : les
//! couleurs 0 à 127 viennent du fond de l'arène, les couleurs 128 à 255 du cadre du HUD.

use hadron_formats::{
    AnimationBank, CellBank, Font, STAGE_SIZE, Screen, ScreenFormat, Stage, StageSlot,
    read_animation_bank, read_cell_bank, read_font, read_messages, read_palette, read_screen,
    read_tiles,
};
use hadron_rom::Rom;

use crate::tuning::read_sheet;
use crate::{AssetError, plain_file};

/// Où le jeu range le fond dans la mémoire des fonds du moteur du haut (`BG1CNT` = `0x6687` :
/// tuiles au bloc 1, carte au bloc 6).
pub const BACKGROUND_TILES_AT: usize = 0x4000;
pub const BACKGROUND_MAP_AT: usize = 0x3000;
/// Le registre `BG1CNT` du fond (priorité 3, 256 couleurs, 512 × 256).
pub const BACKGROUND_CONTROL: u16 = 0x6687;
/// La palette du cadre du HUD du haut, qui remplit les couleurs 128 à 255.
const FRAME_PALETTE: &str = "battle/2d_up.lz/bg_plt.NCLR";

/// Le fond d'une arène, prêt à être posé dans la mémoire du moteur du haut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageBackground {
    /// Le nom de l'archive (`BG_stage018`).
    pub name: String,
    /// Les tuiles (256 couleurs : un octet par pixel).
    pub tiles: Vec<u8>,
    /// La carte, octets en mémoire (entrées de 16 bits petit-boutistes, blocs de 32 × 32).
    pub map: Vec<u8>,
    /// Les 256 couleurs de la palette des fonds (BGR555).
    pub palette: [u16; 256],
}

/// Lit le fond de l'arène `stage` (fiche `perform/stage/<stage>.bin`, case 0 : `BG_stageNNN`).
pub fn load_stage_background(rom: &Rom, stage: &str) -> Result<StageBackground, AssetError> {
    let sheet: Stage = read_sheet(rom, &format!("perform/stage/{stage}.bin"), STAGE_SIZE)?;
    let name = sheet.name(StageSlot::Background);
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("stage/{name}.lz/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("scr.NSCR")?;
    let screen = read_screen(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("plt.NCLR")?;
    let own = read_palette(&bytes).map_err(invalid(path))?;
    let frame = read_palette(&plain_file(rom, FRAME_PALETTE)?)
        .map_err(invalid(FRAME_PALETTE.to_owned()))?;

    // Les couleurs du fond jusqu'à sa dernière couleur non nulle (128 dans les arènes
    // relevées), puis celles du cadre aux mêmes cases.
    let own_colors = &own.colors[..own.colors.len().min(256)];
    let used = own_colors
        .iter()
        .rposition(|&c| c != 0)
        .map_or(0, |i| i + 1);
    let mut palette = [0u16; 256];
    for (i, slot) in palette.iter_mut().enumerate() {
        *slot = if i < used {
            own_colors[i]
        } else {
            frame.colors.get(i).copied().unwrap_or(0)
        };
    }
    Ok(StageBackground {
        name,
        tiles: tiles.data,
        map: screen
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect(),
        palette,
    })
}

/// Le défilement horizontal du fond (`BG1HOFS`) pour l'angle `angle` de la caméra (mot
/// `+0x72` de sa fiche) : `(−(angle >> 7)) & 0x1FF` ; le panorama de 512 pixels fait un tour
/// quand la caméra en fait un (65 536 / 128 = 512). Le défilement vertical est 0
/// `[CRA][CONFIRMÉ EXP-040]` (15 relevés sur 15, `stage018`, `stage009`, `stage030` ; la valeur
/// écrite au début du VBlank vient de la caméra du pas noté à partir de cette image).
pub fn background_scroll(angle: u16) -> u16 {
    (angle >> 7).wrapping_neg() & 0x1FF
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quelques couples (angle, défilement) relevés (EXP-040).
    #[test]
    fn scroll_follows_the_camera_angle() {
        assert_eq!(background_scroll(1136), 0x1F8);
        assert_eq!(background_scroll(2632), 0x1EC);
        assert_eq!(background_scroll(64400), 0x009);
        assert_eq!(background_scroll(0), 0);
    }
}

/// L'archive des fonds de l'écran du bas de la scène de fin (EXP-041, palier C) : le logo
/// (`bg0_s`), les panneaux (`bg2_s_*`, `bg3_s_*`), leurs couleurs (`bg_s.NCLR`).
pub const END_LOWER: &str = "win/bg.lz";

/// L'archive des sprites de l'écran du bas de la scène de fin (EXP-041, pas C3) : les cellules
/// du panneau des résultats et de « TRY AGAIN? » (`obj_s`).
pub const END_LOWER_SPRITES: &str = "win/obj.lz";
/// Les couleurs des textes (police) : `msg/font.lz/font.NCLR`, dont le jeu recopie les 16
/// premières dans la palette des sprites n° 1 du moteur B.
const FONT_PALETTE: &str = "msg/font.lz/font.NCLR";
/// La police des textes du panneau (NFTR, 1 bit par pixel, cases de 12 × 12) : ses lettres
/// sont celles relevées dans la mémoire des sprites `[CRA][CONFIRMÉ EXP-041, relevé 8]`.
pub const END_FONT: &str = "msg/nitro_font_latin_L.lz";
/// Le recueil des messages du système, et le numéro de « TRY AGAIN? » (`0x1A0`, lu par
/// `0x0200E6D4` → `0x020523F4`) `[CRA][code lu, EXP-041 pas C3b-2]`.
const SYSTEM_MESSAGES: &str = "msg/msg_system.cbmg";
const RETRY_MESSAGE: usize = 0x1A0;

/// L'écran du bas pendant la scène de fin, rangé comme le jeu le range `[CRA][CONFIRMÉ
/// EXP-041]` (relevé 7 pour le logo ; relevé 8 pour le reste, `tests/end_lower_memory.rs`) :
/// - la mémoire des fonds du moteur B (128 Kio) : carte du logo `bg0_s.NSCR` à l'octet 0, ses
///   tuiles `bg0_s.NCGR` (16 couleurs) à `0x4000` (`BG0CNT` = `0x0007`) ; carte du cadre du
///   panneau (fond affine, une case par octet) à `0x800`, ses tuiles `bg2_s.NCGR` (256
///   couleurs) à `0x10000` (`BG2CNT` = `0x4112`) ; le cadre de la victoire (`bg2_s_sce`) dans
///   [`EndLower::bg_vram`], celui de « TRY AGAIN? » (`bg2_s_retry`) dans
///   [`EndLower::retry_bg_vram`], celui d'une mission (`bg2_s_subj`, `EndPanelBgLoadAll`)
///   dans [`EndLower::mission_bg_vram`] ;
/// - les couleurs des fonds (`bg_s.NCLR`, 256) ;
/// - les sprites : tuiles `obj_s.NCGR` (256 couleurs) à l'octet 0 de leur mémoire, couleurs
///   `obj_s.NCLR` dans la palette **étendue** des sprites n° 0 (`DISPCNT` B, bit 31) ; les
///   couleurs des textes dans la palette standard des sprites n° 1 ([`FONT_PALETTE`]). Le
///   reste de la palette standard des sprites garde, dans le jeu, des couleurs du combat qui
///   ne servent pas.
#[derive(Clone, Debug)]
pub struct EndLower {
    pub bg_vram: Vec<u8>,
    pub retry_bg_vram: Vec<u8>,
    pub mission_bg_vram: Vec<u8>,
    pub palette: Vec<u16>,
    pub obj_vram: Vec<u8>,
    /// La palette standard des sprites (256 couleurs).
    pub obj_palette: Vec<u16>,
    /// Les palettes étendues des sprites (16 × 256 couleurs, 8 Kio).
    pub obj_ext_palettes: Vec<u8>,
    pub cells: CellBank,
    /// La police des textes ([`END_FONT`]).
    pub font: Font,
    /// Les animations des sprites (`obj_s.NANR` : curseur, rangs…).
    pub animations: AnimationBank,
    /// Le texte du panneau de défaite (« TRY AGAIN? »).
    pub retry_text: String,
}

/// Les cases d'une carte telles qu'en mémoire : un octet par case pour un fond affine, deux
/// sinon.
pub(crate) fn screen_bytes(screen: &Screen) -> Vec<u8> {
    match screen.format {
        ScreenFormat::Affine => screen.entries.iter().map(|&e| e as u8).collect(),
        _ => screen
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect(),
    }
}

/// Lit l'écran du bas de la scène de fin ([`END_LOWER`], [`END_LOWER_SPRITES`]).
pub fn load_end_lower(rom: &Rom) -> Result<EndLower, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let file = |archive: &str, f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let tiles = |archive: &str, f: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = file(archive, f)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let map = |f: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = file(END_LOWER, f)?;
        Ok(screen_bytes(&read_screen(&bytes).map_err(invalid(path))?))
    };
    let colors = |archive: &str, f: &str| -> Result<Vec<u16>, AssetError> {
        let (path, bytes) = file(archive, f)?;
        let mut colors = read_palette(&bytes).map_err(invalid(path))?.colors;
        colors.resize(256, 0);
        Ok(colors)
    };
    let place = |vram: &mut [u8], at: usize, data: &[u8]| {
        vram[at..at + data.len()].copy_from_slice(data);
    };

    let mut bg_vram = vec![0u8; 0x20000];
    place(&mut bg_vram, 0, &map("bg0_s.NSCR")?);
    place(
        &mut bg_vram,
        END_LOWER_TILES_AT,
        &tiles(END_LOWER, "bg0_s.NCGR")?,
    );
    place(
        &mut bg_vram,
        PANEL_TILES_AT,
        &tiles(END_LOWER, "bg2_s.NCGR")?,
    );
    let mut retry_bg_vram = bg_vram.clone();
    let mut mission_bg_vram = bg_vram.clone();
    place(&mut mission_bg_vram, PANEL_MAP_AT, &map("bg2_s_subj.NSCR")?);
    place(&mut bg_vram, PANEL_MAP_AT, &map("bg2_s_sce.NSCR")?);
    place(&mut retry_bg_vram, PANEL_MAP_AT, &map("bg2_s_retry.NSCR")?);

    let mut obj_vram = vec![0u8; 0x20000];
    place(&mut obj_vram, 0, &tiles(END_LOWER_SPRITES, "obj_s.NCGR")?);
    let mut obj_ext_palettes = vec![0u8; 0x2000];
    let own: Vec<u8> = colors(END_LOWER_SPRITES, "obj_s.NCLR")?
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    place(&mut obj_ext_palettes, 0, &own);
    let (archive, f) = FONT_PALETTE.rsplit_once('/').unwrap_or(("", FONT_PALETTE));
    let font = colors(archive, f)?;
    let mut obj_palette = vec![0u16; 256];
    obj_palette[16..32].copy_from_slice(&font[..16]);
    let (path, bytes) = file(END_LOWER_SPRITES, "obj_s.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;

    let font = read_font(&plain_file(rom, END_FONT)?).map_err(invalid(END_FONT.to_owned()))?;
    let (path, bytes) = file(END_LOWER_SPRITES, "obj_s.NANR")?;
    let animations = read_animation_bank(&bytes).map_err(invalid(path))?;
    let messages = read_messages(&plain_file(rom, SYSTEM_MESSAGES)?)
        .map_err(invalid(SYSTEM_MESSAGES.to_owned()))?;
    let retry_text = messages
        .get(RETRY_MESSAGE)
        .map(|m| m.text.clone())
        .unwrap_or_default();

    Ok(EndLower {
        bg_vram,
        retry_bg_vram,
        mission_bg_vram,
        palette: colors(END_LOWER, "bg_s.NCLR")?,
        obj_vram,
        obj_palette,
        obj_ext_palettes,
        cells,
        font,
        animations,
        retry_text,
    })
}

/// Où vont les tuiles du logo du bas (`BG0CNT` = `0x0007` : base des tuiles 1).
const END_LOWER_TILES_AT: usize = 0x4000;
/// Où vont la carte et les tuiles du cadre du panneau (`BG2CNT` = `0x4112` : carte au bloc 1,
/// tuiles au bloc 4).
const PANEL_MAP_AT: usize = 0x800;
const PANEL_TILES_AT: usize = 0x10000;
