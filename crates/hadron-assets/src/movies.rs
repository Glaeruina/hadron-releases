//! Les films VX et les logos du démarrage (EXP-068, partie g) : ce qu'ils lisent dans la ROM.
//!
//! Image : les logos sont quatre décors en kit (tuiles, plan, palette), posés sur un fond de
//! chaque moteur ; les films sont deux bandes (une par écran) que le décodeur déroule, avec
//! ses tables rangées dans la DTCM du programme.
//!
//! Fiches : `docs/re/systems/movie-player.md`, `docs/re/formats/vx.md`.

use hadron_formats::{VxTables, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive des logos (étiquette `CPY`, `CompanyLogosRun`).
pub const COMPANY_ARCHIVE: &str = "title/company/company.lz";

/// Où le jeu pose les logos `[CRA][code lu : CompanyLogoMainDisplaySetup, …SubDisplaySetup]` :
/// BG1 de chaque moteur, en mode 0, 256 couleurs, palette standard.
pub mod company_layout {
    /// Haut : `BG1CNT` = `0x3890` | priorité 3 (tuiles au bloc 4, carte au bloc `0x18`).
    pub const TOP_BG1_CONTROL: u16 = 0x3893;
    pub const TOP_TILES_AT: usize = 4 * 0x4000;
    pub const TOP_MAP_AT: usize = 0x18 * 0x800;
    /// Bas : `BG1CNT` = `0x4084` | priorité 2 (tuiles au bloc 1, carte au bloc 0, 512 × 256).
    pub const BOTTOM_BG1_CONTROL: u16 = 0x4086;
    pub const BOTTOM_TILES_AT: usize = 0x4000;
    pub const BOTTOM_MAP_AT: usize = 0;
}

/// Un fond des logos : ses tuiles (un octet par pixel), sa carte et ses 256 couleurs, en
/// octets comme en mémoire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogoArt {
    pub tiles: Vec<u8>,
    pub map: Vec<u8>,
    pub palette: Vec<u8>,
}

impl LogoArt {
    /// Pose le fond comme `NNSi_G2dBGLoadElements` : la palette au début de la palette standard,
    /// les tuiles et la carte à leurs places.
    pub fn place(&self, bg_vram: &mut [u8], palette: &mut [u8], tiles_at: usize, map_at: usize) {
        palette[..self.palette.len()].copy_from_slice(&self.palette);
        bg_vram[tiles_at..tiles_at + self.tiles.len()].copy_from_slice(&self.tiles);
        bg_vram[map_at..map_at + self.map.len()].copy_from_slice(&self.map);
    }
}

/// Les quatre fonds : les trois logos du haut, l'avis ESRB du bas.
#[derive(Clone, Debug)]
pub struct CompanyLogos {
    pub nintendo: LogoArt,
    pub noise: LogoArt,
    pub actimagine: LogoArt,
    pub esrb: LogoArt,
}

/// Un fond de l'archive des logos, par les noms de ses trois fichiers.
fn logo(rom: &Rom, palette: &str, tiles: &str, map: &str) -> Result<LogoArt, AssetError> {
    let member = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{COMPANY_ARCHIVE}/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = member(tiles)?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = member(map)?;
    let map = read_screen(&bytes)
        .map_err(invalid(path))?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    let (path, bytes) = member(palette)?;
    let palette = read_palette(&bytes)
        .map_err(invalid(path))?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(LogoArt {
        tiles,
        map,
        palette,
    })
}

/// Les fonds des logos (noms lus dans ov003, `0x02157B24` à `0x02157C00`).
pub fn load_company_logos(rom: &Rom) -> Result<CompanyLogos, AssetError> {
    Ok(CompanyLogos {
        nintendo: logo(rom, "Red_White.NCLR", "Red_White.NCGR", "Red_White.NSCR")?,
        noise: logo(rom, "NoiseLogo.NCLR", "NoiseLogo.NCGR", "NoiseLogo.NSCR")?,
        actimagine: logo(
            rom,
            "ActimagineLogo.NCLR",
            "Actimagine.NCGR",
            "ActimagineLogo.NSCR",
        )?,
        esrb: logo(rom, "esrb.NCLR", "esrb.NCGR", "esrb.NSCR")?,
    })
}

/// Les deux bandes d'un film (écran du haut, du bas), telles que dans la ROM.
#[derive(Clone, Debug)]
pub struct FilmFiles {
    /// Le numéro que `Main` donne au film (9 l'ouverture, 3 la démo).
    pub number: u32,
    pub top: Vec<u8>,
    pub bottom: Vec<u8>,
}

/// Un film par son numéro (`MoviePlayerRun`, `+0x20`) : 9 l'ouverture (`MOV007`), 3 la démo
/// d'attente (`MOV002`) [CRA][code lu : chemins `0x020B6B88` et `0x020B6BC8`] ; ceux de
/// l'histoire (`GameFlowLoop`, l'état du jeu 0xD + n joue `MOV00`(n + 1), chemins `0x020B7E14`
/// et suivants) : 1 le déploiement du Robo (`MOV001`, état 0xD), 4 (`MOV003`, état 0xF)
/// [CRA][CONFIRMÉ EXP-073 : relevés du jour 1] ; 3 (`MOV002`, état 0xE), 5, 6, 7 (`MOV004` à
/// `MOV006`, états 0x10 à 0x12) [CRA][code lu : `GameFlowLoop`, ses cases de pile]. Un autre
/// numéro n'a pas de film.
pub fn load_film(rom: &Rom, number: u32) -> Result<FilmFiles, AssetError> {
    let name = match number {
        1 => "MOV001",
        3 => "MOV002",
        4 => "MOV003",
        5 => "MOV004",
        6 => "MOV005",
        7 => "MOV006",
        9 => "MOV007",
        _ => return Err(AssetError::MissingFile(format!("film n° {number}"))),
    };
    Ok(FilmFiles {
        number,
        top: plain_file(rom, &format!("movie/{name}_U.avivx"))?,
        bottom: plain_file(rom, &format!("movie/{name}_D.avivx"))?,
    })
}

/// Les tables du décodeur VX, lues dans la DTCM du programme ARM9.
pub fn load_vx_tables(rom: &Rom) -> Result<VxTables, AssetError> {
    let path = "arm9 (DTCM)";
    let dtcm = rom
        .arm9_autoload(0x027E_0000)
        .ok_or_else(|| AssetError::MissingFile(path.to_owned()))?;
    VxTables::from_dtcm(dtcm).map_err(|source| AssetError::Format {
        path: path.to_owned(),
        source,
    })
}

/// L'archive de l'incrustation des films (étiquette `MV2`, `MovieOverlayLoad`).
pub const MOVIE_OVERLAY_ARCHIVE: &str = "movie/movie.lz";

/// L'incrustation des films de l'histoire : les boutons tactiles, sprites 256 couleurs de
/// l'écran du bas `[CRA][code lu : MovieOverlayLoad]` : tuiles (`char.NCGR`, au début de la
/// mémoire des sprites du bas, en 1D), palette étendue des sprites du bas (`plt.NCLR`, place
/// 0), cellules (`cell.NCER`) et une animation par bouton (`cell.NANR`).
#[derive(Clone, Debug)]
pub struct MovieOverlayArt {
    pub tiles: Vec<u8>,
    pub palette: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
}

/// L'incrustation des films.
pub fn load_movie_overlay(rom: &Rom) -> Result<MovieOverlayArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{MOVIE_OVERLAY_ARCHIVE}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = get("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = get("plt.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(invalid(path))?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let (path, bytes) = get("cell.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = get("cell.NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(MovieOverlayArt {
        tiles,
        palette,
        cells,
        sequences,
    })
}
