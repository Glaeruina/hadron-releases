//! L'écran *Mission Battle* de Notes (`MissionCheckRun`, état `0x2D` de `GameFlowLoop`) : ses
//! images (`mission/check/mission.lz`, archive `MCD`) et le carnet des missions, M6-c0 lot d
//! `[CRA][code lu ; CONFIRMÉ EXP-074 : notes_missions]`.
//!
//! Image : le relevé de notes de l'auto-école. Cinq matières, jusqu'à 32 épreuves chacune, une
//! pastille par épreuve (jamais tentée, ratée, réussie) ; on ne peut repasser que les réussies.
//!
//! Le moteur B (l'écran du haut) montre les listes, le moteur A (celui du bas) la fiche.

use hadron_formats::CellBank;
use hadron_rom::Rom;

use crate::saved::{SUBJECT_FLAGS, part_display_name, part_flag_bit, subject_parts_owned};
use crate::stairs_screen::Archive;
use crate::{AssetError, plain_file};

/// Les places dans la mémoire des fonds (`BG1CNT` = `0x0086`, `BG3CNT` = `0x4115`).
pub mod vram {
    /// BG1, le décor : ses tuiles, sa carte en 0.
    pub const BACK_TILES: usize = 0x4000;
    /// BG3, le cadre (carte affine) : ses tuiles (le bloc 5), sa carte.
    pub const FRAME_TILES: usize = 0x14000;
    pub const FRAME_MAP: usize = 0x800;
}

/// Les images des deux écrans.
#[derive(Clone, Debug)]
pub struct MissionCheckArt {
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Le décor (BG1) : celui des listes, celui de la fiche.
    pub list_back: (Vec<u8>, Vec<u8>),
    pub sheet_back: (Vec<u8>, Vec<u8>),
    /// Les tuiles du cadre (BG3), ses cartes : les groupes, la grille, la fiche.
    pub frame_tiles: Vec<u8>,
    pub groups_frame: Vec<u8>,
    pub grid_frame: Vec<u8>,
    pub sheet_frame: Vec<u8>,
    /// Les sprites, communs aux deux écrans.
    pub obj_tiles: Vec<u8>,
    pub cells: CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
}

pub fn load_mission_check_art(rom: &Rom) -> Result<MissionCheckArt, AssetError> {
    let a = Archive {
        rom,
        path: "mission/check/mission.lz",
    };
    let path = format!("{}/Cell0.NANR", a.path);
    let sequences = hadron_formats::read_animation_bank(&plain_file(rom, &path)?)
        .map_err(|source| AssetError::Format { path, source })?
        .sequences;
    Ok(MissionCheckArt {
        bg_palette: a.palette("plt_bg0.NCLR", 256)?,
        obj_palette: a.palette("plt_obj.NCLR", 256)?,
        list_back: (a.tiles("char_bg0_up.NCGR")?, a.map("scr0_up.NSCR")?),
        sheet_back: (a.tiles("char_bg0_down.NCGR")?, a.map("scr0_down.NSCR")?),
        frame_tiles: a.tiles("char_bg1.NCGR")?,
        groups_frame: a.map("scr1_up_A.NSCR")?,
        grid_frame: a.map("scr1_up_B.NSCR")?,
        sheet_frame: a.map("scr1_down_B.NSCR")?,
        obj_tiles: a.tiles("obj.NCGR")?,
        cells: a.cells("Cell0.NCER")?,
        sequences,
    })
}

/// Une mission du carnet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCard {
    /// Son octet d'état dans la partie (bit 1 tentée, bit 2 réussie).
    pub state: u8,
    /// Les cinq pièces demandées possédées (`SubjectPartsOwned`).
    pub owned: bool,
    /// La limite de temps de sa fiche (`+0x20`), montrée si elle est positive.
    pub seconds: i32,
    /// Corps, gun, bombe, pod, jambes, arène : le nom d'une pièce, ou celui d'un filtre ; `None` :
    /// rien n'est demandé.
    pub parts: [Option<String>; 6],
    /// L'objectif (`SubjectGoalTextFormat`).
    pub goal: String,
    /// Le même, en entier (l'écran au large, 13.6).
    pub whole_goal: String,
}

/// Le tampon de l'objectif (`0x02126700` : `SubjectGoalTextFormat(…, 0x46)`) : le jeu coupe les
/// objectifs plus longs (« his HP to 0 before ») `[CRA][CONFIRMÉ EXP-074 : notes_missions]`.
const GOAL_LETTERS: usize = 0x45;

/// Le nombre de groupes montrés (`0x0202DCB8`).
pub const GROUPS: i32 = 5;

/// Le carnet de la partie `block` : les missions de chaque groupe, dans l'ordre de la table.
/// `system` : les messages de `msg_system`, développés.
pub fn mission_cards(rom: &Rom, block: &[u8], system: &[String]) -> Vec<Vec<MissionCard>> {
    (0..GROUPS)
        .map(|group| {
            (0..)
                .map_while(|rank| crate::mission(rom, group, rank))
                .filter_map(|m| card(rom, block, system, &m))
                .collect()
        })
        .collect()
}

fn card(rom: &Rom, block: &[u8], system: &[String], m: &crate::Mission) -> Option<MissionCard> {
    let rules = crate::load_battle_rules(rom, &m.rules)
        .inspect_err(|e| eprintln!("{} : {e:#}", m.rules))
        .ok()?;
    let sheet: hadron_formats::Subject = crate::tuning::read_sheet(
        rom,
        &format!("perform/subject/{}.bin", m.rules),
        hadron_formats::SUBJECT_SIZE,
    )
    .ok()?;
    let [body, gun, bomb, pod, legs] = sheet.part_names();
    let arena = hadron_formats::text(&sheet.setup_text);
    let wanted = [
        (5, body),
        (8, gun),
        (9, bomb),
        (10, pod),
        (11, legs),
        (12, arena),
    ];
    let whole_goal = crate::goal_text(rom, m, &rules).unwrap_or_default();
    Some(MissionCard {
        state: block.get(SUBJECT_FLAGS + m.row).copied().unwrap_or(0),
        owned: subject_parts_owned(rom, block, &m.rules),
        seconds: sheet.time_limit,
        parts: wanted.map(|(genre, name)| {
            part_display_name(rom, genre, &name).or_else(|| {
                filter_message(genre, part_flag_bit(rom, &name)?)
                    .and_then(|n| system.get(n).cloned())
            })
        }),
        goal: whole_goal.chars().take(GOAL_LETTERS).collect(),
        whole_goal,
    })
}

/// Le nom d'un filtre de pièces (`LEGAL`, `R_WS`…) d'après son drapeau, pour le genre `genre` :
/// un message de `msg_system` (`0x0202D4EC`).
fn filter_message(genre: u32, flag: u32) -> Option<usize> {
    Some(match (flag, genre) {
        (0x4, _) => 0xF1,
        (0x8, _) => 0xEF,
        (0x10, _) => 0xF4,
        (0x100, _) => 0x106,
        (0x200, _) => 0xF3,
        (0x400, _) => 0xF2,
        (0x800, _) => 0xF0,
        (0x1000, _) => 0xF7,
        (0x2000, _) => 0xED,
        (0x4000, _) => 0xEC,
        (0x8000, _) => 0x107,
        (0x1_0000, _) => 0xF6,
        (0x2_0000, _) => 0xEA,
        (0x4_0000, 5) => 0x100,
        (0x4_0000, 8) => 0xEE,
        (0x4_0000, 9) => 0xEB,
        (0x4_0000, 10) => 0xF5,
        (0x8_0000, 5) => 0xF8,
        (0x10_0000, 5) => 0xFF,
        (0x20_0000, 5) => 0xFC,
        (0x40_0000, 5) => 0xFD,
        (0x80_0000, 5) => 0x102,
        (0x100_0000, 5) => 0x105,
        (0x200_0000, 5) => 0xFB,
        (0x400_0000, 5) => 0xFA,
        (0x800_0000, 5) => 0x104,
        (0x1000_0000, 5) => 0x103,
        (0x2000_0000, 5) => 0xF9,
        (0x4000_0000, 5) => 0xFE,
        (0x8000_0000, 5) => 0x101,
        _ => return None,
    })
}
