//! Le générique de fin (12.6, G) : ses scripts, lus dans l'overlay 3.
//!
//! Les deux pistes (la table `0x02164234` : deux adresses), la piste d'interruption
//! (`0x0216423C`) et les deux commandes de chargement des calques de `CreditsInit` (`0x0216420C`
//! pour le haut, `0x021641FC` pour le bas). Une piste se lit jusqu'à sa commande 0 (la fin)
//! comprise `[CRA][code lu : CreditsTrackScript, CreditsInit ; EXP-073 G1]`.

use hadron_formats::{ColorDepth, read_cell_bank, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;
use hadron_sim::credits::{Command, UPPER_TEXTS};

use crate::saved::{arm9_text, arm9_word};
use crate::{AssetError, plain_file};

const OVERLAY: u32 = 3;
const TRACKS: u32 = 0x0216_4234;
const INTERRUPT: u32 = 0x0216_423C;
const INIT_TOP: u32 = 0x0216_420C;
const INIT_BOTTOM: u32 = 0x0216_41FC;

/// Les scripts du générique et leurs adresses (pistes 0, 1, interruption).
#[derive(Clone, Debug)]
pub struct CreditsScript {
    pub tracks: [Vec<Command>; 2],
    pub interrupt: Vec<Command>,
    pub init: [Command; 2],
    pub starts: [u32; 3],
}

/// Lit les scripts du générique dans l'overlay 3.
pub fn load_credits_script(rom: &Rom) -> Result<CreditsScript, AssetError> {
    let missing = || AssetError::MissingFile(format!("overlay {OVERLAY}, scripts du générique"));
    let overlay = rom
        .arm9_overlays()
        .iter()
        .find(|o| o.id == OVERLAY)
        .ok_or_else(missing)?;
    let code = rom.overlay_data(overlay).ok_or_else(missing)?;
    let base = overlay.ram_address;
    let command = |addr: u32| -> Result<Command, AssetError> {
        let start = addr.checked_sub(base).ok_or_else(missing)? as usize;
        let bytes: &[u8; 16] = code
            .get(start..start + 16)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(missing)?;
        Ok(Command::read(bytes))
    };
    let word = |addr: u32| -> Result<u32, AssetError> {
        let start = addr.checked_sub(base).ok_or_else(missing)? as usize;
        let b = code.get(start..start + 4).ok_or_else(missing)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // Une piste : jusqu'à la commande 0 comprise (au plus 4 096, une borne de sûreté).
    let script = |start: u32| -> Result<Vec<Command>, AssetError> {
        let mut out = Vec::new();
        for k in 0..4096 {
            let c = command(start + 16 * k)?;
            out.push(c);
            if c.op == 0 {
                return Ok(out);
            }
        }
        Err(missing())
    };
    let starts = [word(TRACKS)?, word(TRACKS + 4)?, INTERRUPT];
    Ok(CreditsScript {
        tracks: [script(starts[0])?, script(starts[1])?],
        interrupt: script(INTERRUPT)?,
        init: [command(INIT_TOP)?, command(INIT_BOTTOM)?],
        starts,
    })
}

/// Les tables de noms du gestionnaire de ressources 2D (`Res2dLoad`) : écrans (genre 3),
/// tuiles (2), palettes (1), entrées de `0x28` octets ; cellules (4), animations (5), de `0x24`.
/// Une entrée : le nom (`0x20` octets), la ressource liée (`+0x20` : l'écran nomme ses tuiles,
/// les tuiles leur palette, les cellules leurs tuiles), puis (`+0x24`) la place en mémoire vidéo
/// des écrans (blocs de 2 Kio) et des tuiles (blocs de 16 Kio pour un fond, de 4 Kio pour des
/// sprites) `[CRA][code lu : Res2dLoad, NNS_G2dBGSetup, 0x0205E32C ; CONFIRMÉ EXP-073 :
/// BGxCNT relevés]`.
mod names {
    pub const SCREENS: u32 = 0x020B_DDEC;
    pub const TILES: u32 = 0x020B_E224;
    pub const PALETTES: u32 = 0x020B_DA7C;
    pub const CELLS: u32 = 0x020B_D9EC;
    pub const ENTRY: u32 = 0x28;
    pub const SMALL_ENTRY: u32 = 0x24;
}

/// Le jeu de textes 10 (`CreditsTextSetLoad`) : sa table (`0x020BD28C` + 4 × 10 → les entrées
/// de 16 octets : x, y, encre, n° de message de `msg_credit`).
const TEXT_SET: u32 = 0x020B_D28C + 4 * 10;

/// Un fond du générique (`Res2dBgLoad` : l'écran, ses tuiles, leur palette).
#[derive(Clone, Debug)]
pub struct CreditsBg {
    /// L'écran (octets en mémoire), sa taille (bits 14 et 15 du contrôle) et son bloc.
    pub map: Vec<u8>,
    pub size: u16,
    pub screen_base: usize,
    /// Les tuiles, en 256 couleurs ou non, et leur bloc.
    pub tiles: Vec<u8>,
    pub color256: bool,
    pub char_base: usize,
    /// Les couleurs (octets) ; versées dans la palette étendue du BG si l'écran est en 256
    /// couleurs ou si la palette l'est, sinon dans la palette ordinaire
    /// (`BgLoadPaletteForScreen`).
    pub palette: Vec<u8>,
    pub extended: bool,
}

impl CreditsBg {
    /// Pose le fond sur le BG `bg` (0 à 3) d'un moteur comme `NNS_G2dBGSetup` : la palette, les
    /// tuiles, l'écran ; `bg_vram` 128 Kio, `palette` la palette ordinaire des fonds (`0x200`),
    /// `bg_ext` les quatre palettes étendues (`0x2000` chacune) ; `control` le contrôle du BG
    /// avant (la priorité et le bit 13, qui choisit la palette étendue de BG0 et BG1). Rend le
    /// nouveau contrôle.
    pub fn place(
        &self,
        bg: usize,
        control: u16,
        bg_vram: &mut [u8],
        palette: &mut [u8],
        bg_ext: &mut [u8],
    ) -> u16 {
        if self.extended {
            // `BgGetExtPlttSlot` : BG0 et BG1 prennent la palette 2 ou 3 avec le bit 13.
            let slot = if bg < 2 && control & 0x2000 != 0 {
                bg + 2
            } else {
                bg
            };
            put(
                bg_ext,
                0x2000 * slot,
                &self.palette[..self.palette.len().min(0x2000)],
            );
        } else {
            put(palette, 0, &self.palette[..self.palette.len().min(0x200)]);
        }
        put(bg_vram, 0x4000 * self.char_base, &self.tiles);
        put(bg_vram, 0x800 * self.screen_base, &self.map);
        (control & 0x2003)
            | (self.char_base as u16) << 2
            | u16::from(self.color256) << 7
            | (self.screen_base as u16) << 8
            | self.size << 14
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// Une ligne du jeu de textes 10 : sa place (x, y), son encre et son texte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreditsLine {
    pub x: i32,
    pub y: i32,
    pub ink: u8,
    pub text: String,
}

/// Les images du générique.
#[derive(Clone, Debug)]
pub struct CreditsArt {
    /// Les fonds n° 1 à 26 (rang n − 1), dans l'ordre de la table des écrans.
    pub bgs: Vec<CreditsBg>,
    /// Les lignes du jeu 10.
    pub lines: Vec<CreditsLine>,
    /// « END » (l'objet animé n° `0x19` : `creditFin`, sa séquence 0, jamais avancée) : ses
    /// tuiles, posées en `end_tiles_at` de la mémoire des sprites du bas, ses couleurs (palette
    /// ordinaire des sprites, rang 0) et sa cellule.
    pub end_tiles: Vec<u8>,
    pub end_tiles_at: usize,
    pub end_palette: Vec<u8>,
    pub end_cell: hadron_formats::Cell,
}

/// L'objet animé n° `0x19` (`0x0205F940` : la table `0x020BD2BC`, une entrée de 3 mots) :
/// `0x04000101` (les cellules n° 1, la séquence 1 − 1), à (184, 152), sur l'écran 1 (le moteur
/// B) `[CRA][code lu ; CONFIRMÉ EXP-073 : OAM du bas relevée]`.
pub const END_PLACE: (i32, i32) = (184, 152);

/// Lit les images du générique : les fonds de la table des écrans, le jeu de textes 10 et
/// « END ».
pub fn load_credits_art(rom: &Rom) -> Result<CreditsArt, AssetError> {
    let missing = |what: &str| AssetError::MissingFile(format!("générique : {what}"));
    // Une entrée d'une table de noms : le nom, la ressource liée, la place.
    let entry = |table: u32, size: u32, n: u32| -> Result<(String, u32, u32), AssetError> {
        let at = table + size * (n - 1);
        let name = arm9_text(rom, at).ok_or_else(|| missing("table des noms"))?;
        let link = arm9_word(rom, at + 0x20).ok_or_else(|| missing("table des noms"))?;
        let place = if size == names::ENTRY {
            arm9_word(rom, at + 0x24).ok_or_else(|| missing("table des noms"))?
        } else {
            0
        };
        Ok((name.to_owned(), link & 0xFFFF, place))
    };
    let file = |name: &str, ext: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("credit/{name}.{ext}lz");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let palette_of = |n: u32| -> Result<(Vec<u8>, bool), AssetError> {
        let (name, _, _) = entry(names::PALETTES, names::ENTRY, n)?;
        let (path, bytes) = file(&name, "NCLR")?;
        let p = read_palette(&bytes).map_err(invalid(path))?;
        let colors = p.colors.iter().flat_map(|c| c.to_le_bytes()).collect();
        Ok((colors, p.depth == ColorDepth::Bpp8))
    };
    let mut bgs = Vec::new();
    for n in 1.. {
        let at = names::SCREENS + names::ENTRY * (n - 1);
        if arm9_text(rom, at).is_none_or(|s| !s.starts_with("credit")) {
            break;
        }
        let (name, tiles_n, screen_base) = entry(names::SCREENS, names::ENTRY, n)?;
        let (path, bytes) = file(&name, "NSCR")?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        let (tiles_name, palette_n, char_base) = entry(names::TILES, names::ENTRY, tiles_n)?;
        let (path, bytes) = file(&tiles_name, "NCGR")?;
        let tiles = read_tiles(&bytes).map_err(invalid(path))?;
        let (palette, palette256) = palette_of(palette_n)?;
        let color256 = screen.depth == ColorDepth::Bpp8;
        // `BgSetupControlText` : la plus petite taille d'écran qui le contient.
        let size = u16::from(screen.width > 256) | u16::from(screen.height > 256) << 1;
        bgs.push(CreditsBg {
            map: screen
                .entries
                .iter()
                .flat_map(|e| e.to_le_bytes())
                .collect(),
            size,
            screen_base: screen_base as usize,
            tiles: tiles.data,
            color256,
            char_base: char_base as usize,
            palette,
            extended: color256 || palette256,
        });
    }
    // Les lignes du jeu 10.
    let messages = hadron_formats::read_messages(&plain_file(rom, "msg/msg_credit.cbmg")?)
        .map_err(invalid("msg/msg_credit.cbmg".to_owned()))?;
    let table = arm9_word(rom, TEXT_SET).ok_or_else(|| missing("jeu de textes"))?;
    let mut lines = Vec::new();
    for k in 0..UPPER_TEXTS as u32 {
        let word =
            |i: u32| arm9_word(rom, table + 16 * k + 4 * i).ok_or_else(|| missing("jeu de textes"));
        let message = messages
            .get(word(3)? as usize)
            .ok_or_else(|| missing("message de msg_credit"))?;
        lines.push(CreditsLine {
            x: word(0)? as i32,
            y: word(1)? as i32,
            ink: word(2)? as u8,
            text: crate::expand_message_codes(&message.raw),
        });
    }
    // « END » : les cellules n° 1, leurs tuiles et leur palette.
    let (cells_name, tiles_n, _) = entry(names::CELLS, names::SMALL_ENTRY, 1)?;
    let (path, bytes) = file(&cells_name, "NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (tiles_name, palette_n, tiles_place) = entry(names::TILES, names::ENTRY, tiles_n)?;
    let (path, bytes) = file(&tiles_name, "NCGR")?;
    let end_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (end_palette, _) = palette_of(palette_n)?;
    let (path, bytes) = file(&cells_name, "NANR")?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    let first = sequences
        .first()
        .and_then(|s| s.frames.first())
        .ok_or_else(|| missing("séquence de « END »"))?;
    let end_cell = cells
        .cells
        .get(usize::from(first.element.cell()))
        .cloned()
        .ok_or_else(|| missing("cellule de « END »"))?;
    Ok(CreditsArt {
        bgs,
        lines,
        end_tiles,
        end_tiles_at: 0x1000 * tiles_place as usize,
        end_palette,
        end_cell,
    })
}
