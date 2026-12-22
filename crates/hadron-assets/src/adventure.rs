//! Les cartes de l'aventure (Phase 11, EXP-065) : la grille des murs pour la simulation de la
//! marche, et l'image de la carte pour l'écran du haut.
//!
//! Image : une carte est une archive `smap/<nom>.lz`. Ses tuiles (`char.NCGR`) et sa palette
//! (`plt.NCLR`) servent à deux feuilles posées l'une sur l'autre : `low`, le sol (fond BG2), et
//! `high`, ce qui passe devant les personnages (fond BG1). La troisième feuille, `attr.NSCR`, ne
//! se dessine pas : c'est le damier des murs (H-073).

use hadron_formats::{
    CellBank, PlayMode, read_animation_bank, read_cell_bank, read_palette, read_screen, read_tiles,
};
use hadron_rom::Rom;
use hadron_sim::adventure::{DialogAnims, Grid, Page, Shown, Track};
use hadron_sim::cell_anim::CellSequence;

use crate::{AssetError, plain_file};

/// Où le jeu range la carte dans la mémoire des fonds du moteur du haut (moteur B), et ses deux
/// fonds `[CRA][CONFIRMÉ EXP-065]` (états 2D relevés dans `all_map000`).
pub mod top {
    /// Les tuiles (256 couleurs), communes à BG1 et BG2.
    pub const TILES_AT: usize = 0x8000;
    /// La feuille `high` (BG1) et la feuille `low` (BG2), 512 × 512 (quatre blocs de 0x800).
    pub const HIGH_AT: usize = 0x0000;
    pub const LOW_AT: usize = 0x2000;
    /// `BG1CNT` : priorité 1, tuiles au bloc 2, 256 couleurs, carte au bloc 0, 512 × 512.
    pub const BG1_CONTROL: u16 = 0xC089;
    /// `BG2CNT` : priorité 2, tuiles au bloc 2, 256 couleurs, carte au bloc 4, 512 × 512.
    pub const BG2_CONTROL: u16 = 0xC48A;
    /// Les emplacements de palette étendue de BG1 et BG2 (0x2000 octets chacun) : seule leur
    /// première palette est remplie.
    pub const BG1_EXT_PALETTE_AT: usize = 0x2000;
    pub const BG2_EXT_PALETTE_AT: usize = 0x4000;
    /// `DISPCNT` : mode 0, les quatre fonds, les sprites (en 1D), la fenêtre 0, palettes
    /// étendues des fonds et des sprites.
    pub const DISPCNT: u32 = 0xC021_3F10;
    /// `BG0CNT` (textes du menu, 16 couleurs) et `BG3CNT` (la mer, 256 couleurs, sous le sol).
    pub const BG0_CONTROL: u16 = 0x091C;
    pub const BG3_CONTROL: u16 = 0x089B;
    /// La fenêtre 0 (`WinRectAnimStep`, rectangle du directeur `+0x990` au repos) : x de 0 à
    /// 255, y de 0 à 191, bornes droite et basse exclues. Hors fenêtre (`WINOUT` = `0x0020`),
    /// aucun fond ni sprite : **la dernière colonne et la dernière ligne sont noires**
    /// `[CRA][CONFIRMÉ EXP-065]`.
    pub const WIN0H: u16 = 0x00FF;
    pub const WIN0V: u16 = 0x00BF;
    pub const WININ: u16 = 0x3F3F;
    pub const WINOUT: u16 = 0x0020;
    /// `BLDALPHA` (sans effet : `BLDCNT` = 0).
    pub const BLDALPHA: u16 = 0x0010;
}

/// La grille des murs de la carte `name` (`smap/<name>.lz/attr.NSCR`, cases dans l'ordre du
/// fichier, comme le jeu les lit : `MapBgTileIdAtPixel`).
pub fn load_map_grid(rom: &Rom, name: &str) -> Result<Grid, AssetError> {
    let path = format!("smap/{name}.lz/attr.NSCR");
    let bytes = plain_file(rom, &path)?;
    let screen = read_screen(&bytes).map_err(|source| AssetError::Format { path, source })?;
    let mut grid = Grid::new(screen.entries);
    fix_rom_walls(name, &mut grid);
    Ok(grid)
}

/// **Écart voulu au jeu** (demande du développeur, 2026-12-06) : les défauts de murs de la ROM.
/// `player_house` : sous les deux chaises du bas de la table (x 176 à 215), le bloc de murs fait
/// 3 cases de haut (y 176 à 199) `[CRA][CONFIRMÉ EXP-073]` (le défaut est dans `attr.NSCR`) ;
/// la rangée y 192 est libérée. Pas plus : une rangée de plus fait passer la tête du héros sous
/// l'assise des chaises (couche `high`), essai du développeur du 2026-12-06. Aucun relevé ne
/// passe par là.
// décision (le développeur, 2026-12-06) : la correction des murs est toujours appliquée ; l'option
// « fidèle / corrigé » viendra avec les améliorations PC de la Phase 13.
fn fix_rom_walls(name: &str, grid: &mut Grid) {
    if name == "player_house" {
        for x in 22..=26 {
            grid.set_cell(x, 24, 0);
        }
    }
}

/// L'image d'une carte, prête à être posée dans la mémoire du moteur du haut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapPicture {
    /// Les tuiles, un octet par pixel.
    pub tiles: Vec<u8>,
    /// Les feuilles `high` et `low`, octets en mémoire (cases de 16 bits, quatre blocs).
    pub high: Vec<u8>,
    pub low: Vec<u8>,
    /// La palette de 256 couleurs (BGR555) que reçoivent BG1 et BG2.
    pub palette: [u16; 256],
}

impl MapPicture {
    /// Pose la carte comme le jeu (`AdvMapLoad`, `NNS_G2dBGSetup`) : `bg_vram` depuis
    /// `0x06200000`, `ext_palettes` = les quatre emplacements de palettes étendues des fonds.
    pub fn place(&self, bg_vram: &mut [u8], ext_palettes: &mut [u8]) {
        bg_vram[top::TILES_AT..top::TILES_AT + self.tiles.len()].copy_from_slice(&self.tiles);
        bg_vram[top::HIGH_AT..top::HIGH_AT + self.high.len()].copy_from_slice(&self.high);
        bg_vram[top::LOW_AT..top::LOW_AT + self.low.len()].copy_from_slice(&self.low);
        let colors: Vec<u8> = self.palette.iter().flat_map(|c| c.to_le_bytes()).collect();
        for at in [top::BG1_EXT_PALETTE_AT, top::BG2_EXT_PALETTE_AT] {
            ext_palettes[at..at + colors.len()].copy_from_slice(&colors);
        }
    }
}

/// L'image de la carte `name`. Sa palette est la n° 0 de `plt.NCLR` : le jeu en remplace les
/// couleurs par la n° 1 ou 2 quand la fiche de la carte le permet (`+0x230` bit 0) et que la
/// variable de partie 9 / 100 vaut 3 ou 4 (`AdvMapLoad`).
// Les palettes n° 1 et 2 (le soir, la nuit) : `crate::load_map_top`.
pub fn load_map_picture(rom: &Rom, name: &str) -> Result<MapPicture, AssetError> {
    let file = |f: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("smap/{name}.lz/{f}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let screen_bytes = |f: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = file(f)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        Ok(screen
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let high = screen_bytes("high.NSCR")?;
    let low = screen_bytes("low.NSCR")?;
    let (path, bytes) = file("plt.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let mut palette = [0u16; 256];
    for (slot, &c) in palette.iter_mut().zip(&colors) {
        *slot = c;
    }
    Ok(MapPicture {
        tiles,
        high,
        low,
        palette,
    })
}

/// Le chemin d'un fichier d'un chibi : `hero`, `saki`, `tohru` et `portable` ont un dossier
/// `chibi/<nom>/`, les autres une archive `chibi/<nom>.lz` (`AdvChibiSpriteLoad`).
pub fn chibi_path(name: &str, file: &str) -> String {
    if ["hero", "saki", "tohru", "portable"].contains(&name) {
        format!("chibi/{name}/{file}")
    } else {
        format!("chibi/{name}.lz/{file}")
    }
}

/// Les séquences du chibi `name` (`cell.NANR`), pour son animation dans la simulation.
pub fn load_chibi_tracks(rom: &Rom, name: &str) -> Result<Vec<Track>, AssetError> {
    let path = chibi_path(name, "cell.NANR");
    let bytes = plain_file(rom, &path)?;
    let bank = read_animation_bank(&bytes).map_err(|source| AssetError::Format { path, source })?;
    Ok(bank
        .sequences
        .iter()
        .map(|s| Track {
            pages: s
                .frames
                .iter()
                .map(|f| Page {
                    cell: f.element.cell(),
                    duration: f.duration,
                    offset: match f.element {
                        hadron_formats::FrameElement::Translation { x, y, .. } => (x, y),
                        _ => (0, 0),
                    },
                })
                .collect(),
            looping: matches!(s.play_mode, PlayMode::ForwardLoop | PlayMode::PingPongLoop),
            loop_start: usize::from(s.loop_start),
        })
        .collect())
}

/// Les durées des animations de la fenêtre du message de la carte (EXP-067, Save) : la plaque
/// de l'orateur sans script (`name/hero.lz`) et le cadre d'une liste de deux choix
/// (`scenario/msg_menu.lz`), la séquence 0 de chacun (`AdvNameTagLoad`, `AdvMsgMenuLoad`).
pub fn load_dialog_anims(rom: &Rom) -> Result<DialogAnims, AssetError> {
    let nth = |path: &str, k: usize| -> Result<CellSequence, AssetError> {
        let format = |source| AssetError::Format {
            path: path.to_owned(),
            source,
        };
        let bank = read_animation_bank(&plain_file(rom, path)?).map_err(format)?;
        let s = bank
            .sequences
            .get(k)
            .ok_or_else(|| format(hadron_formats::FormatError::OutOfBounds("séquence")))?;
        Ok(CellSequence {
            durations: s.frames.iter().map(|f| f.duration).collect(),
            mode: match s.play_mode {
                PlayMode::Forward => 1,
                PlayMode::ForwardLoop => 2,
                PlayMode::PingPong => 3,
                PlayMode::PingPongLoop => 4,
            },
            loop_start: usize::from(s.loop_start),
        })
    };
    Ok(DialogAnims {
        plate: nth("name/hero.lz/anim.NANR", 0)?,
        list_frame: nth("scenario/msg_menu.lz/anim.NANR", 0)?,
        list_frame3: nth("scenario/msg_menu.lz/anim.NANR", 1)?,
    })
}

/// Les quatre chibis des héros, lus dans leur dossier et sans variante de couleur : code 0 à 3
/// (`AdvChibiSpriteLoad`).
pub const HERO_CHIBIS: [&str; 4] = ["hero", "saki", "tohru", "portable"];

/// Où le jeu met les tuiles des chibis dans la mémoire des sprites du haut : à la suite, depuis
/// `0x10000`, un OBJ après l'autre, recopiées à chaque tour (`AdvChibiSpritesDrawSorted`,
/// H-074) ; leur n° de tuile en OAM compte par 128 octets (taille de la mémoire / 1 024).
pub const CHIBI_TILES_AT: usize = 0x10000;
/// La part de l'OAM du haut que remplissent les chibis : 36 cases depuis la case 0
/// (`AdvChibiFlushOam`) ; une case libre a son attribut 0 à `0x00C0` (cachée), ses attributs 1
/// et 2 ceux de son dernier usage ([`ChibiFrame::keep_stale`]).
pub const CHIBI_OAM: usize = 36;

/// Les images d'un chibi : ses cellules, ses tuiles (un octet par pixel), ses 64 couleurs.
#[derive(Clone, Debug)]
pub struct ChibiArt {
    pub cells: CellBank,
    pub tiles: Vec<u8>,
    pub palette: [u16; 64],
}

/// Les images du chibi `name` (`cell.NCER`, `char.NCGR`, les 64 premières couleurs de
/// `plt.NCLR`).
pub fn load_chibi_art(rom: &Rom, name: &str) -> Result<ChibiArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = chibi_path(name, file);
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("plt.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let mut palette = [0u16; 64];
    for (slot, &c) in palette.iter_mut().zip(&colors) {
        *slot = c;
    }
    Ok(ChibiArt {
        cells,
        tiles,
        palette,
    })
}

/// Tuiles de 64 octets d'un OBJ, par forme et taille (table de l'overlay 3 en `0x02156C14`,
/// recopiée telle quelle, son 21 compris).
const TILE_COUNTS: [[usize; 4]; 4] = [[1, 4, 16, 64], [2, 4, 8, 32], [2, 4, 8, 21], [0; 4]];

/// Le nombre de tuiles de 64 octets d'un OBJ (attributs 0 et 1).
fn tile_count(attributes: [u16; 3]) -> usize {
    TILE_COUNTS[usize::from(attributes[0] >> 14)][usize::from(attributes[1] >> 14)]
}

/// `CharDataAddColorOffset` en 256 couleurs : chaque octet non nul d'un mot de 32 bits reçoit
/// `shift`, en arithmétique de mot (une retenue passe à l'octet suivant, comme dans le jeu).
fn add_color_offset(bytes: &mut [u8], shift: u32) {
    for word in bytes.as_chunks_mut::<4>().0 {
        let mut w = u32::from_le_bytes(*word);
        for k in 0..4 {
            if w & (0xFF << (8 * k)) != 0 {
                w = w.wrapping_add(shift << (8 * k));
            }
        }
        *word = w.to_le_bytes();
    }
}

/// Les images d'un chibi chargé, telles que le jeu les garde en mémoire (`AdvChibiSpriteLoad`) :
/// partagées par les homonymes, avec leur code (`+0x16`) et leur état.
#[derive(Clone, Debug)]
pub struct ChibiSheet {
    /// Code : 0 à 3 les héros, sinon le n° du premier sprite qui l'a chargé + 4. Il donne la
    /// palette (emplacement `code / 4 + 1`, quart `code % 4`, `+0x14`) et, hors héros, la
    /// variante de couleur des tuiles (`(code % 4) × 64`).
    pub code: u8,
    /// Les cellules (renumérotées par le compactage, hors héros).
    pub cells: CellBank,
    /// Les tuiles : celles du fichier pour les héros, lues à chaque dessin ; compactées pour
    /// les autres, modifiées en place par la variante de couleur.
    pub tiles: Vec<u8>,
    /// Les n° de tuile déjà passés à la variante de couleur (registre `+0x1C`, 1 024 bits) :
    /// tous pour un héros ou une variante 0.
    pub shifted: Vec<bool>,
    /// Les 64 couleurs.
    pub palette: [u16; 64],
}

impl ChibiSheet {
    /// Un héros (code 0 à 3) : ses cellules et ses tuiles d'origine, sans variante.
    pub fn hero(art: &ChibiArt, code: u8) -> Self {
        Self {
            code,
            cells: art.cells.clone(),
            tiles: art.tiles.clone(),
            shifted: vec![true; 1024],
            palette: art.palette,
        }
    }

    /// Un autre personnage (`AdvChibiSpriteCompactTiles`) : seules restent les tuiles des
    /// cellules des séquences du masque `mask` (bit n = séquence n, 32 au plus), recopiées à la
    /// suite dans l'ordre des cellules et de leurs OBJ ; une cellule hors masque reçoit le
    /// n° de tuile 0. Un OBJ copie `(tuiles / 2) × 128` octets : rien pour un OBJ de 8 × 8.
    pub fn compacted(art: &ChibiArt, tracks: &[Track], mask: u32, code: u8) -> Self {
        let mut used = vec![false; art.cells.cells.len()];
        for (s, track) in tracks.iter().enumerate().take(32) {
            if mask & (1 << s) != 0 {
                for page in &track.pages {
                    if let Some(u) = used.get_mut(usize::from(page.cell)) {
                        *u = true;
                    }
                }
            }
        }
        let mut cells = art.cells.clone();
        let mut tiles = Vec::new();
        let mut moved: Vec<Option<u16>> = vec![None; 1024];
        let mut next = 0u16;
        for (c, cell) in cells.cells.iter_mut().enumerate() {
            for obj in &mut cell.objs {
                let a2 = obj.attributes[2];
                let name = if !used[c] {
                    0
                } else if let Some(n) = moved[usize::from(a2 & 0x3FF)] {
                    n
                } else {
                    let half = tile_count(obj.attributes) / 2;
                    let from = usize::from(a2 & 0x3FF) * 128;
                    let at = usize::from(next) * 128;
                    tiles.resize(at + half * 128, 0);
                    for k in 0..half * 128 {
                        tiles[at + k] = art.tiles.get(from + k).copied().unwrap_or(0);
                    }
                    moved[usize::from(a2 & 0x3FF)] = Some(next);
                    let n = next;
                    next += half as u16;
                    n
                };
                obj.attributes[2] = (a2 & 0xFC00) | (name & 0x3FF);
            }
        }
        Self {
            code,
            cells,
            tiles,
            shifted: vec![code.is_multiple_of(4); 1024],
            palette: art.palette,
        }
    }

    /// Passe à la variante de couleur les `count` tuiles de 64 octets du n° `name`, si ce n'est
    /// déjà fait (`AdvChibiSpriteDrawStream`).
    pub fn shift(&mut self, name: usize, count: usize) {
        if self.shifted[name] {
            return;
        }
        self.shifted[name] = true;
        let from = (name * 128).min(self.tiles.len());
        let to = (name * 128 + count * 64).min(self.tiles.len());
        add_color_offset(&mut self.tiles[from..to], u32::from(self.code % 4) << 6);
    }

    /// La taille (en tuiles de 64 octets) du premier OBJ des cellules qui porte le n° `name`.
    pub fn first_count(&self, name: usize) -> Option<usize> {
        self.cells
            .cells
            .iter()
            .flat_map(|c| &c.objs)
            .find(|o| usize::from(o.attributes[2] & 0x3FF) == name)
            .map(|o| tile_count(o.attributes))
    }
}

/// Ce que les chibis d'un tour écrivent dans le moteur du haut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChibiFrame {
    /// Les cases 0 à 35 de l'OAM (attributs 0, 1, 2).
    pub oam: Vec<[u16; 3]>,
    /// Les tuiles recopiées, depuis [`CHIBI_TILES_AT`].
    pub tiles: Vec<u8>,
    /// Le nombre de cases remplies (les suivantes sont libres).
    pub used: usize,
    /// Pour chaque case remplie, le rang de son chibi dans la liste dessinée (les images
    /// intermédiaires du client déplacent les cases de chaque chibi, 13.5).
    pub owners: Vec<usize>,
}

impl ChibiFrame {
    /// Les cases libres reprennent les attributs 1 et 2 de `previous` (l'OAM des chibis du tour
    /// d'avant) : `NNS_G2dResetOamManagerBuffer`, dans le mode de ce gestionnaire, ne remet que
    /// l'attribut 0 de chaque case à `0x00C0` ; seul `OamManagersClearAll` vide les trois
    /// `[DS][code lu]` `[CRA][CONFIRMÉ EXP-072]`.
    pub fn keep_stale(&mut self, previous: &[[u16; 3]]) {
        for (case, old) in self.oam.iter_mut().zip(previous).skip(self.used) {
            case[1] = old[1];
            case[2] = old[2];
        }
    }
}

/// Les sprites chibi d'une carte : les feuilles chargées, et celle de chaque sprite.
#[derive(Clone, Debug, Default)]
pub struct ChibiSprites {
    pub sheets: Vec<ChibiSheet>,
    /// Par n° de sprite (= n° du personnage) : sa feuille.
    pub sprite_sheet: Vec<Option<usize>>,
}

impl ChibiSprites {
    /// Les chibis d'un tour (`AdvChibiSpriteDrawStream` pour chacun, dans l'ordre du dessin) :
    /// chaque OBJ de la cellule à sa place (`DrawCell`), ses tuiles (passées à la variante de
    /// couleur au premier usage) recopiées à la suite des autres, son n° de tuile et sa palette
    /// réécrits. `mosaic` : le drapeau n° 1 de l'animation de mosaïque du directeur
    /// (`D + 0x954 + 0x2C + 4`), recopié dans le bit 12 de l'attribut 0 (sans effet tant que
    /// `MOSAIC` vaut 0).
    pub fn draw(&mut self, shown: &[Shown], mosaic: bool) -> ChibiFrame {
        let mut oam = Vec::new();
        let mut tiles = Vec::new();
        let mut owners = Vec::new();
        for (owner, s) in shown.iter().enumerate() {
            let Some(Some(k)) = self.sprite_sheet.get(s.sprite) else {
                continue;
            };
            let sheet = &mut self.sheets[*k];
            let Some(cell) = sheet.cells.cells.get(usize::from(s.cell)) else {
                continue;
            };
            let objs = cell.objs.clone();
            for obj in &objs {
                let [a0, a1, a2] = obj.attributes;
                let count = tile_count(obj.attributes);
                let name = usize::from(a2 & 0x3FF);
                if sheet.code >= 4 {
                    sheet.shift(name, count);
                }
                let from = name * 128;
                tiles.extend(
                    (from..from + count * 64).map(|i| sheet.tiles.get(i).copied().unwrap_or(0)),
                );
                let at = CHIBI_TILES_AT + tiles.len() - count * 64;
                let slot = u16::from(sheet.code / 4 + 1);
                oam.push([
                    (a0 & 0xEF00) | u16::from(mosaic) << 12 | ((s.y + obj.y()) as u16 & 0xFF),
                    (a1 & 0xFE00) | ((s.x + obj.x()) as u16 & 0x1FF),
                    (a2 & 0x0C00) | (at / 128) as u16 & 0x3FF | (slot & 0xF) << 12,
                ]);
                owners.push(owner);
            }
        }
        let used = oam.len();
        oam.resize(CHIBI_OAM, [0x00C0; 3]);
        ChibiFrame {
            oam,
            tiles,
            used,
            owners,
        }
    }

    /// Pose les palettes dans la palette étendue des sprites (16 × 256 couleurs) : les 64
    /// couleurs de chaque feuille dans le quart `code % 4` de l'emplacement `code / 4 + 1`
    /// (`NNS_G2dLoadPalette` à `code × 0x80 + 0x200`).
    pub fn place_palettes(&self, ext_palettes: &mut [u8]) {
        for sheet in &self.sheets {
            let at = usize::from(sheet.code) * 0x80 + 0x200;
            for (k, c) in sheet.palette.iter().enumerate() {
                ext_palettes[at + 2 * k..at + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
    }
}

/// Le menu de la carte dans le moteur du haut (`AdvMainMenuLoad`, `AdvMainMenuFlushOam`)
/// `[CRA][CONFIRMÉ EXP-065]`.
pub mod menu_top {
    /// Ses tuiles (16 couleurs), posées une fois dans la mémoire des sprites ; son dessin ajoute
    /// donc `0x1BC80 / 128 = 0x379` aux n° de tuile de ses cellules.
    pub const TILES_AT: usize = 0x1BC80;
    pub const TILE_BASE: u16 = 0x379;
    /// Sa part de l'OAM : 20 cases depuis la case 77 ; ses groupes affines depuis le n° 4.
    pub const OAM_FIRST: usize = 77;
    pub const OAM_COUNT: usize = 20;
    pub const FIRST_GROUP: usize = 4;
    /// La cellule du cadre de l'étiquette, et la séquence de la cellule animée du centre.
    pub const LABEL_FRAME_CELL: u16 = 0xE;
    pub const CURSOR_SEQUENCE: usize = 5;
    /// La palette de chaque icône (n° 0 à 6) dans la palette standard des sprites
    /// (`AdvMenuIconsResetPalettes`).
    pub const ICON_PALETTES: [usize; 7] = [0, 4, 6, 3, 2, 1, 5];
    /// L'étiquette (`AdvMainMenuLabelDraw`) : boîte de texte (x, y, largeur, hauteur), couleur,
    /// première tuile (unités de 128 octets), palette des sprites, cases de l'OAM.
    pub const LABEL_BOX: (i32, i32, u32, u32) = (0x43, 0x78, 0x80, 0x20);
    pub const LABEL_INK: u8 = 8;
    pub const LABEL_FIRST_TILE: usize = 0x3C1;
    pub const LABEL_PALETTE: u16 = 13;
    pub const LABEL_OAM: usize = 97;
}

/// La fiche du joueur sur l'écran du bas (moteur A) : où `CommanderPanelLoad` pose
/// `scenario/commander_data.lz` `[CRA][CONFIRMÉ EXP-065]`.
pub mod panel_bottom {
    /// Les tuiles des deux fonds (`char.NCGR`, 256 couleurs), au bloc 1 des tuiles.
    pub const TILES_AT: usize = 0x4000;
    /// BG3 (le cadre : `scr2.NSCR`) au bloc 0 des cartes, BG1 (le fond : `scr3.NSCR`) au bloc 2.
    pub const BG3_MAP_AT: usize = 0x0000;
    pub const BG1_MAP_AT: usize = 0x1000;
    /// Les 192 couleurs que les deux fonds lisent : la palette n° 15 de `plt.NCLR` (octets
    /// `0x1E00` à `0x1F7F`), posée en `0x7E00` des palettes étendues (emplacement 3, palette 15).
    pub const EXT_PALETTE_AT: usize = 0x7E00;
    pub const EXT_PALETTE_FROM: usize = 0x1E00 / 2;
    pub const EXT_PALETTE_COLORS: usize = 0x180 / 2;
    /// Les sprites (`obj.NCGR`, 16 couleurs, en 1D) depuis le début de leur mémoire, et les
    /// 6 premières palettes de `plt_obj.NCLR` (0xC0 octets) dans la palette standard des
    /// sprites.
    pub const OBJ_PALETTE_COLORS: usize = 0xC0 / 2;
    /// Le bouton « ⓧ Open/Close Menu » (`CommanderPanelDraw`) : sa cellule en (212, 11), en OBJ
    /// tournés double taille (groupe affine 0), cases 0 à 27 de l'OAM ; séquences jouées à la
    /// vitesse 2,0 (`CommanderPanelAnimStep`) : 4 à l'ouverture du menu, 5 à la fermeture.
    pub const BUTTON_AT: (i32, i32) = (0xD4, 0x0B);
    pub const BUTTON_OAM: usize = 0x1C;
    pub const OPEN_SEQUENCE: usize = 4;
    pub const CLOSE_SEQUENCE: usize = 5;
    /// `DISPCNT` : mode 0, BG0 en 3D, BG0, BG1, BG3 et les sprites (1D, 128 octets par n°),
    /// palettes étendues des fonds.
    pub const DISPCNT: u32 = 0x4021_1B18;
    /// `BG0CNT` (la 3D, priorité 2), `BG1CNT` (priorité 3, palette étendue n° 3), `BG2CNT`
    /// (éteint), `BG3CNT` (priorité 1).
    pub const BG_CONTROL: [u16; 4] = [0x3882, 0x2287, 0x4084, 0x0085];
    /// Les textes (`CommanderPanelStatsTextDraw`) : boîtes (x, y, largeur, hauteur) du nom, de
    /// l'argent, de la classe et de l'expérience, dans cet ordre d'ouverture.
    pub const NAME_BOX: (i32, i32, u32, u32) = (0x90, 0x2F, 0x60, 0x10);
    pub const MONEY_BOX: (i32, i32, u32, u32) = (0xA0, 0x8C, 0x50, 0x10);
    pub const CLASS_BOX: (i32, i32, u32, u32) = (0x8C, 0x54, 0x60, 0x10);
    pub const EXP_BOX: (i32, i32, u32, u32) = (0x8C, 0x66, 0x68, 0x10);
    /// La couleur des lettres (`TextSetColor(8)`).
    pub const INK: u8 = 8;
    /// Les sprites du texte : première tuile des boîtes (unités de 128 octets), première tuile
    /// des icônes en ligne (une par icône posée), première case d'OAM (les icônes d'abord), et la
    /// palette des lettres (les icônes prennent la suivante, ou celle d'après pour une classe).
    pub const TEXT_FIRST_TILE: usize = 0x368;
    pub const ICON_FIRST_TILE: usize = 0x360;
    pub const TEXT_OAM: usize = 48;
    pub const TEXT_PALETTE: u16 = 13;
    /// La table des classes dans le programme ARM9 (`ExpToClassLevel` : 16 classes × 9 seuils).
    pub const CLASS_TABLE: u32 = 0x020B_9090;
    /// Le mot du niveau dans `msg_system` (« Lv », « Niv. »…).
    pub const LEVEL_WORD_MESSAGE: usize = 0x21;
    /// La variante « objet » de BG1 (`CommanderPanelLoad(…, 0, 1)`, l'annonce d'une pièce
    /// obtenue) : `char_itemback.NCGR` au bloc 0 des tuiles, `scr_itemback.NSCR` au bloc de
    /// carte `0x1D` (les réglages de BG1 de la fiche d'Items, `GarageInfoSetBgControls`), et les
    /// 96 couleurs de `plt_itemback.NCLR` prises à `0x1E00` octets, posées au début de la
    /// palette standard des fonds `[CRA][code lu ; CONFIRMÉ EXP-071 : mémoire relevée]`.
    pub const ITEMBACK_TILES_AT: usize = 0x0000;
    pub const ITEMBACK_MAP_AT: usize = 0xE800;
    pub const ITEMBACK_PALETTE_FROM: usize = 0x1E00 / 2;
    pub const ITEMBACK_PALETTE_COLORS: usize = 0xC0 / 2;
}

/// Les images de la fiche du joueur (`scenario/commander_data.lz`), prêtes à poser.
#[derive(Clone, Debug)]
pub struct CommanderPanelArt {
    /// Les tuiles des fonds (un octet par pixel), les cartes de BG3 et de BG1 (octets en
    /// mémoire), leurs 192 couleurs.
    pub bg_tiles: Vec<u8>,
    pub bg3_map: Vec<u8>,
    pub bg1_map: Vec<u8>,
    pub bg_palette: Vec<u16>,
    /// Les tuiles des sprites (deux pixels par octet), leurs 96 couleurs.
    pub obj_tiles: Vec<u8>,
    pub obj_palette: Vec<u16>,
    /// Le texte : la police, les palettes 0 et 1 de `msg/font.lz/font.NCLR` (lettres et petites
    /// icônes : sprites 13 et 14), les icônes en ligne (`font.NCGR`, 128 octets chacune), les
    /// palettes des icônes de classe (`font_ext_class.NCLR`), la table des classes.
    pub font: hadron_formats::Font,
    pub text_palettes: [[u16; 16]; 2],
    pub icons: Vec<u8>,
    pub class_palettes: Vec<[u16; 16]>,
    pub class_thresholds: [[i32; 9]; 16],
    /// Le mot du niveau, collé devant son nombre (`msg_system` 0x21) : « Lv » (USA, anglais),
    /// « Lv. », « Nv. », « Niv. », « Liv. » (ROM Europe) ; le code USA l'écrit en dur
    /// (« Lv%d »), le code Europe le lit (« %s%d ») `[CRA][code lu]`.
    pub level_word: String,
    /// Le bouton « Open/Close Menu » : les cellules (`cell.NCER`) et les séquences
    /// (`cell.NANR` : 4 à l'ouverture, 5 à la fermeture).
    pub cells: CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
    /// La variante « objet » de BG1 : tuiles, carte (octets en mémoire), couleurs
    /// ([`panel_bottom::ITEMBACK_TILES_AT`]).
    pub itemback_tiles: Vec<u8>,
    pub itemback_map: Vec<u8>,
    pub itemback_palette: Vec<u16>,
}

impl CommanderPanelArt {
    /// Recharge BG1 seul, en variante « objet » (`CommanderPanelLoad(…, 0, 1)`) : `bg_vram`
    /// depuis `0x06000000`, `palette` = la palette standard du moteur A.
    pub fn place_itemback(&self, bg_vram: &mut [u8], palette: &mut [u8]) {
        use panel_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, ITEMBACK_TILES_AT, &self.itemback_tiles);
        put(bg_vram, ITEMBACK_MAP_AT, &self.itemback_map);
        let colors: Vec<u8> = self
            .itemback_palette
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        put(palette, 0, &colors);
    }

    /// Pose la fiche comme `CommanderPanelLoad` : `bg_vram` depuis `0x06000000`,
    /// `bg_ext` = les quatre emplacements de palettes étendues des fonds (32 Kio), `obj_vram`
    /// depuis `0x06400000`, `palette` = la palette standard du moteur A (fonds puis sprites).
    pub fn place(
        &self,
        bg_vram: &mut [u8],
        bg_ext: &mut [u8],
        obj_vram: &mut [u8],
        palette: &mut [u8],
    ) {
        use panel_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, TILES_AT, &self.bg_tiles);
        put(bg_vram, BG3_MAP_AT, &self.bg3_map);
        put(bg_vram, BG1_MAP_AT, &self.bg1_map);
        let bytes = |c: &[u16]| -> Vec<u8> { c.iter().flat_map(|c| c.to_le_bytes()).collect() };
        put(bg_ext, EXT_PALETTE_AT, &bytes(&self.bg_palette));
        put(obj_vram, 0, &self.obj_tiles);
        put(palette, 0x200, &bytes(&self.obj_palette));
    }
}

/// Les images de la fiche du joueur.
pub fn load_commander_panel(rom: &Rom) -> Result<CommanderPanelArt, AssetError> {
    use panel_bottom::*;
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("scenario/commander_data.lz/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("char.NCGR")?;
    let bg_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let map = |file: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = read(file)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        Ok(screen
            .entries
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect())
    };
    let bg3_map = map("scr2.NSCR")?;
    let bg1_map = map("scr3.NSCR")?;
    let colors = |file: &str, from: usize, count: usize| -> Result<Vec<u16>, AssetError> {
        let (path, bytes) = read(file)?;
        let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
        Ok((from..from + count)
            .map(|k| colors.get(k).copied().unwrap_or(0))
            .collect())
    };
    let bg_palette = colors("plt.NCLR", EXT_PALETTE_FROM, EXT_PALETTE_COLORS)?;
    let obj_palette = colors("plt_obj.NCLR", 0, OBJ_PALETTE_COLORS)?;
    let (path, bytes) = read("obj.NCGR")?;
    let obj_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("char_itemback.NCGR")?;
    let itemback_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let itemback_map = map("scr_itemback.NSCR")?;
    let itemback_palette = colors(
        "plt_itemback.NCLR",
        ITEMBACK_PALETTE_FROM,
        ITEMBACK_PALETTE_COLORS,
    )?;

    let font_file = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("msg/font.lz/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let sixteens = |file: &str| -> Result<Vec<[u16; 16]>, AssetError> {
        let (path, bytes) = font_file(file)?;
        let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
        Ok(colors
            .chunks(16)
            .map(|c| std::array::from_fn(|k| c.get(k).copied().unwrap_or(0)))
            .collect())
    };
    let font_palettes = sixteens("font.NCLR")?;
    let text_palettes = std::array::from_fn(|k| font_palettes.get(k).copied().unwrap_or([0; 16]));
    let class_palettes = sixteens("font_ext_class.NCLR")?;
    let (path, bytes) = font_file("font.NCGR")?;
    let icons = read_tiles(&bytes).map_err(invalid(path))?.data;
    let font = hadron_formats::read_font(&plain_file(rom, crate::background::END_FONT)?)
        .map_err(invalid(crate::background::END_FONT.to_owned()))?;

    let start = (CLASS_TABLE - rom.header().arm9.ram_address) as usize;
    let code = rom.arm9_data();
    let mut class_thresholds = [[0; 9]; 16];
    for (k, step) in class_thresholds.iter_mut().flatten().enumerate() {
        let at = start + 4 * k;
        let b = code.get(at..at + 4).ok_or_else(|| {
            AssetError::MissingFile("table des classes (programme ARM9)".to_owned())
        })?;
        *step = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    let path = "msg/msg_system.cbmg".to_owned();
    let bytes = plain_file(rom, &path)?;
    let messages = hadron_formats::read_messages(&bytes).map_err(invalid(path))?;
    let level_word =
        (messages.get(LEVEL_WORD_MESSAGE)).map_or_else(|| "Lv".to_owned(), |m| m.text.clone());
    let (path, bytes) = read("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("cell.NANR")?;
    let sequences = read_animation_bank(&bytes)
        .map_err(invalid(path))?
        .sequences;
    Ok(CommanderPanelArt {
        bg_tiles,
        bg3_map,
        bg1_map,
        bg_palette,
        obj_tiles,
        obj_palette,
        font,
        text_palettes,
        icons,
        class_palettes,
        class_thresholds,
        level_word,
        cells,
        sequences,
        itemback_tiles,
        itemback_map,
        itemback_palette,
    })
}

/// Les images du menu de la carte (`scenario/main_menu.lz`).
#[derive(Clone, Debug)]
pub struct MainMenuArt {
    pub cells: CellBank,
    /// Les tuiles (16 couleurs : deux pixels par octet), telles qu'en mémoire.
    pub tiles: Vec<u8>,
    /// 14 palettes de 16 couleurs : 0 à 6 les icônes, 7 à 13 leur version grisée.
    pub palettes: Vec<[u16; 16]>,
    /// Les séquences de ses cellules animées.
    pub tracks: Vec<Track>,
    /// L'étiquette : la police, les 16 couleurs du texte (palette des sprites n° 13), et le nom
    /// de chaque icône (`msg_system` 0x148, 0x14E, 0x14F, 0x150, 0x151, 0x152, 0x153, balise de
    /// centrage `08 "CT"` comprise).
    pub font: hadron_formats::Font,
    pub text_colors: [u16; 16],
    pub labels: Vec<String>,
}

impl MainMenuArt {
    /// Les 7 premières palettes standard des sprites (112 couleurs) après
    /// `AdvMenuIconsResetPalettes` : la palette 0 d'abord, puis pour chaque icône sa palette,
    /// grisée si l'icône n'est pas permise (`enabled`, `AdvMainMenuItemEnabled`).
    pub fn icon_palettes(&self, enabled: [bool; 7]) -> [u16; 112] {
        let mut out = [0u16; 112];
        out[..16].copy_from_slice(&self.palettes[0]);
        for (icon, &slot) in menu_top::ICON_PALETTES.iter().enumerate() {
            let from = slot + if enabled[icon] { 0 } else { 7 };
            out[slot * 16..slot * 16 + 16].copy_from_slice(&self.palettes[from]);
        }
        out
    }
}

/// Les images du menu de la carte.
pub fn load_main_menu(rom: &Rom) -> Result<MainMenuArt, AssetError> {
    let read = |file: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("scenario/main_menu.lz/{file}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = read("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = read("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = read("plt.NCLR")?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let palettes = colors
        .chunks(16)
        .take(14)
        .map(|c| std::array::from_fn(|k| c.get(k).copied().unwrap_or(0)))
        .collect();
    let (path, bytes) = read("cell.NANR")?;
    let bank = read_animation_bank(&bytes).map_err(invalid(path))?;
    let tracks = bank
        .sequences
        .iter()
        .map(|s| Track {
            pages: s
                .frames
                .iter()
                .map(|f| Page {
                    cell: f.element.cell(),
                    duration: f.duration,
                    offset: match f.element {
                        hadron_formats::FrameElement::Translation { x, y, .. } => (x, y),
                        _ => (0, 0),
                    },
                })
                .collect(),
            looping: matches!(s.play_mode, PlayMode::ForwardLoop | PlayMode::PingPongLoop),
            loop_start: usize::from(s.loop_start),
        })
        .collect();
    let (path, bytes) = (
        crate::background::END_FONT.to_owned(),
        plain_file(rom, crate::background::END_FONT)?,
    );
    let font = hadron_formats::read_font(&bytes).map_err(invalid(path))?;
    let path = "msg/font.lz/font.NCLR".to_owned();
    let bytes = plain_file(rom, &path)?;
    let colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    let text_colors = std::array::from_fn(|k| colors.get(k).copied().unwrap_or(0));
    let path = "msg/msg_system.cbmg".to_owned();
    let bytes = plain_file(rom, &path)?;
    let messages = hadron_formats::read_messages(&bytes).map_err(invalid(path))?;
    let labels = [0x148, 0x14E, 0x14F, 0x150, 0x151, 0x152, 0x153]
        .iter()
        .map(|&i| messages.get(i).map(|m| m.text.clone()).unwrap_or_default())
        .collect();
    Ok(MainMenuArt {
        cells,
        tiles,
        palettes,
        tracks,
        font,
        text_colors,
        labels,
    })
}
