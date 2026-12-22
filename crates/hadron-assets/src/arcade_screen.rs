//! Les images des écrans de l'arcade (`arcade/arcade.lz`, archive `ACD`, 31 fichiers :
//! `ArcadeScreenFilesLoad`) `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D relevés,
//! traces/teleport/arcade_score/states/]`.
//!
//! Image : un mur violet « ARCADE BATTLE » qui défile (le fond), et par-dessus trois calques de
//! cadres (les fenêtres), choisis selon le **genre** de l'écran. Les sprites vont par jeu de
//! trois fichiers (`obj_N`, `cell_N`, `cell_N.NANR`).
//!
//! Les genres (`ArcadeScreenBgLoad`), par mode de l'écran (moteur A, moteur B) : le choix du
//! parcours 7 et 6, la page *Score* 7 et 8, le panneau de fin d'un combat 5 (éteint) et 9, le
//! classement 10 et 8.

use hadron_formats::{CellBank, Sequence, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// Les places dans la mémoire des fonds d'un moteur (`NNS_G2dBGSetup`, registres relevés :
/// `BG0CNT` = `0x0007`, `BG1CNT` = `0x0194`, `BG2CNT` = `0x4215`, `BG3CNT` = `0x4316`) : le mur en
/// 16 couleurs (tuiles en `0x4000`, carte en 0), les cadres en 256 couleurs (tuiles en
/// `0x14000`), leurs cartes `_3`, `_2`, `_1` pour BG1, BG2, BG3.
pub mod vram {
    pub const BACK_TILES: usize = 0x4000;
    pub const BACK_MAP: usize = 0;
    pub const WINDOW_TILES: usize = 0x14000;
    /// Les cartes de BG1, BG2, BG3.
    pub const MAPS: [usize; 3] = [0x800, 0x1000, 0x1800];
}

/// Le genre d'un écran (`V + 4` pour le moteur A, `V + 8` pour le moteur B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    /// 6 : la liste des parcours (`scr_select`, sprites `cell_2`).
    Select,
    /// 7 : la fiche des trophées d'un parcours (`scr_norm`, sprites `cell_2`).
    Sheet,
    /// 8 : les scores (`scr_score`, sprites `cell_1`).
    Score,
    /// 9 : le panneau de fin d'un combat (`scr_clearance`, sprites `cell_1`).
    Clearance,
    /// 10 : le trophée gagné (`scr_get`, sprites `cell_3`), le mur sur BG1 (BG0 : la 3D).
    Get,
}

impl Genre {
    /// Le rang des cartes dans [`ArcadeArt::maps`] et celui du jeu de sprites.
    fn index(self) -> (usize, usize) {
        match self {
            Self::Select => (0, 1),
            Self::Sheet => (1, 1),
            Self::Score => (2, 0),
            Self::Clearance => (3, 0),
            Self::Get => (4, 2),
        }
    }

    /// Le nombre de cases d'OAM du texte (`ArcadeScreenTextCreate`) : 0x14 pour la liste, 0x32
    /// ailleurs ; les cellules prennent les cases suivantes, jusqu'à 0x7F.
    pub fn text_slots(self) -> usize {
        if self == Self::Select { 0x14 } else { 0x32 }
    }
}

/// Un jeu de sprites : `obj_N.NCGR`, `cell_N.NCER`, `cell_N.NANR`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcadeSprites {
    pub tiles: Vec<u8>,
    pub cells: CellBank,
    pub sequences: Vec<Sequence>,
}

/// Les images des écrans de l'arcade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcadeArt {
    pub back_tiles: Vec<u8>,
    pub window_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    /// La palette des fonds (256 couleurs) et celle des sprites (plusieurs palettes de 256
    /// couleurs, pour la palette étendue), en octets.
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Les trois cartes (`_1`, `_2`, `_3`) de `scr_select`, `scr_norm`, `scr_score`,
    /// `scr_clearance`, `scr_get`.
    pub maps: [[Vec<u8>; 3]; 5],
    /// La boîte de la question « OK? » (`scr_confirm_1`, `_2`), posée sur BG3 et BG2 du moteur B.
    pub confirm: [Vec<u8>; 2],
    /// Les jeux de sprites 1, 2, 3.
    pub sprites: [ArcadeSprites; 3],
}

impl ArcadeArt {
    /// Le jeu de sprites du genre.
    pub fn sprites(&self, genre: Genre) -> &ArcadeSprites {
        &self.sprites[genre.index().1]
    }

    /// Pose les fonds et les sprites d'un écran du genre `genre` dans la mémoire d'un moteur
    /// (`ArcadeScreenBgLoad`) : `bg` les fonds, `obj` les sprites, `palette` la palette standard
    /// (les fonds, en 0 ; celle des sprites ne porte que la police, posée par la scène),
    /// `obj_ext` la palette étendue des sprites.
    pub fn place(
        &self,
        genre: Genre,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
        obj_ext: &mut [u8],
    ) {
        let (maps, sprites) = genre.index();
        put(bg, vram::BACK_TILES, &self.back_tiles);
        put(bg, vram::BACK_MAP, &self.back_map);
        put(bg, vram::WINDOW_TILES, &self.window_tiles);
        // BG3 ← `_1`, BG2 ← `_2`, BG1 ← `_3` (au genre 10, BG1 porte le mur : pas de `_3`).
        let [first, second, third] = &self.maps[maps];
        put(bg, vram::MAPS[2], first);
        put(bg, vram::MAPS[1], second);
        if genre != Genre::Get {
            put(bg, vram::MAPS[0], third);
        }
        put(obj, 0, &self.sprites[sprites].tiles);
        put(palette, 0, &self.bg_palette);
        put(obj_ext, 0, &self.obj_palette);
    }

    /// `ArcadeScreenBgVramCopy` : la boîte de la question (`question` vrai) ou la liste remise,
    /// sur BG3 et BG2 du moteur B.
    pub fn place_question(&self, question: bool, bg: &mut [u8]) {
        let [first, second] = if question {
            [&self.confirm[0], &self.confirm[1]]
        } else {
            let [first, second, _] = &self.maps[Genre::Select.index().0];
            [first, second]
        };
        put(bg, vram::MAPS[2], first);
        put(bg, vram::MAPS[1], second);
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// Lit les images des écrans de l'arcade.
pub fn load_arcade_art(rom: &Rom) -> Result<ArcadeArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("arcade/arcade.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes).map_err(invalid(path))?.data)
    };
    let map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        // Les cadres de BG2 et BG3 sont des fonds affines : un octet par case.
        Ok(crate::background::screen_bytes(
            &read_screen(&bytes).map_err(invalid(path))?,
        ))
    };
    let palette = |name: &str, colors: usize| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_palette(&bytes)
            .map_err(invalid(path))?
            .colors
            .iter()
            .take(colors)
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let sprites = |n: usize| -> Result<ArcadeSprites, AssetError> {
        let (path, bytes) = get(&format!("cell_{n}.NCER"))?;
        let cells = hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))?;
        let (path, bytes) = get(&format!("cell_{n}.NANR"))?;
        let sequences = hadron_formats::read_animation_bank(&bytes)
            .map_err(invalid(path))?
            .sequences;
        Ok(ArcadeSprites {
            tiles: tiles(&format!("obj_{n}.NCGR"))?,
            cells,
            sequences,
        })
    };
    let three = |stem: &str| -> Result<[Vec<u8>; 3], AssetError> {
        Ok([
            map(&format!("scr_{stem}_1.NSCR"))?,
            map(&format!("scr_{stem}_2.NSCR"))?,
            map(&format!("scr_{stem}_3.NSCR"))?,
        ])
    };
    Ok(ArcadeArt {
        back_tiles: tiles("char_bg_back.NCGR")?,
        window_tiles: tiles("char_bg_window.NCGR")?,
        back_map: map("back.NSCR")?,
        bg_palette: palette("plt_bg.NCLR", 256)?,
        // Plusieurs palettes de 256 couleurs à la suite, pour la palette étendue des sprites.
        obj_palette: palette("plt_obj.NCLR", 0x1000)?,
        maps: [
            three("select")?,
            three("norm")?,
            three("score")?,
            three("clearance")?,
            three("get")?,
        ],
        confirm: [map("scr_confirm_1.NSCR")?, map("scr_confirm_2.NSCR")?],
        sprites: [sprites(1)?, sprites(2)?, sprites(3)?],
    })
}
