//! Les sprites du HUD de combat (Phase 9, EXP-040) : tuiles, palettes et cellules d'une
//! archive `battle/2d_up.lz` (écran du haut) ou `battle/2d_down.lz` (écran du bas), rangées
//! comme le jeu les range.
//!
//! Image : une cellule, c'est un tampon encreur fait de plusieurs petits tampons (les OBJ).
//! Le jeu garde la boîte de tampons (le NCER), l'encre (la palette) et les dessins (les tuiles)
//! en mémoire vidéo ; à chaque tour, il tamponne les cellules voulues aux bonnes places.
//!
//! Rangement relevé `[CRA][CONFIRMÉ EXP-040]` (`probe2d.lua`, 15 relevés) : les tuiles de
//! `char.NCGR` à l'octet 0 de la mémoire des sprites ; les palettes 0 à 13 (haut) ou 0 à 11
//! et 15 (bas) = celles de `plt.NCLR` ; n° de tuile d'un OBJ = celui du NCER, sans décalage.

use hadron_formats::{AnimationBank, CellBank, read_animation_bank, read_cell_bank};
use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive des sprites de l'écran du haut (étiquettes P1 / P2, READY, LAUNCH!, KO…).
pub const HUD_TOP: &str = "battle/2d_up.lz";
/// L'archive des sprites de l'écran du bas (vitesse, armes, DANGER, Fusion pure…).
pub const HUD_BOTTOM: &str = "battle/2d_down.lz";

/// Les sprites d'un écran du HUD.
#[derive(Clone, Debug)]
pub struct HudSprites {
    /// Les tuiles (`char.NCGR`), telles que posées à l'octet 0 de la mémoire des sprites.
    pub tiles: Vec<u8>,
    /// Les 256 couleurs des sprites (`plt.NCLR` : 16 palettes de 16), BGR555.
    pub palette: Vec<u16>,
    /// Les cellules (`cell.NCER`).
    pub cells: CellBank,
    /// Leurs animations (`cell.NANR`).
    pub animations: AnimationBank,
}

/// Lit les sprites de l'archive `archive` ([`HUD_TOP`] ou [`HUD_BOTTOM`]).
pub fn load_hud_sprites(rom: &Rom, archive: &str) -> Result<HudSprites, AssetError> {
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("plt.NCLR")?;
    let palette = read_palette(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("cell.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("cell.NANR")?;
    let animations = read_animation_bank(&bytes).map_err(invalid(path))?;
    let mut colors = palette.colors;
    colors.resize(256, 0);
    Ok(HudSprites {
        tiles: tiles.data,
        palette: colors,
        cells,
        animations,
    })
}

/// Le « KO » de l'écran du haut : une seule cellule (`cell3.NCER`, quatre OBJ 64 × 64) et son
/// animation (`cell3.NANR` : penché de 45° et agrandi 2 fois, il se redresse en 16 pages)
/// `[CRA][CONFIRMÉ EXP-042]`, et ses tuiles (`char3.NCGR`, 256 tuiles de 4 bits).
#[derive(Clone, Debug)]
pub struct KoSprites {
    pub cells: CellBank,
    pub animations: AnimationBank,
    /// Les tuiles, telles que le jeu les copie à l'octet [`KO_TILES_AT`] de la mémoire des
    /// sprites du haut.
    pub tiles: Vec<u8>,
}

/// Où le jeu copie les tuiles du KO dans la mémoire des sprites du haut : l'octet `0x2380`
/// (tuile `0x11C`), par-dessus celles de READY ; la copie est mise en file au départ du KO
/// (`QueueVramCopy(0x13, 0x2380, 0x2400, …)`) et faite au VBlank `[CRA][code lu ; CONFIRMÉ
/// EXP-042, relevé 2]`.
pub const KO_TILES_AT: usize = 0x2380;
/// La taille de la copie demandée (`0x2400` octets, 288 tuiles).
pub const KO_TILES_SIZE: usize = 0x2400;

/// La mémoire des sprites du haut en combat : 16 Kio (une seule banque ; au-delà, rien n'est
/// branché, la lecture rend 0 ; le bus la répète tous les 32 Kio) `[CRA][CONFIRMÉ EXP-042,
/// relevé 2]`.
pub const TOP_OBJ_VRAM_SIZE: usize = 0x4000;

/// Fait la copie des tuiles du KO dans la mémoire des sprites du haut `vram` : `KO_TILES_SIZE`
/// octets à partir de [`KO_TILES_AT`], pris dans les tuiles de `char3.NCGR` (`0x2000` octets ;
/// ce qui suit dans la source n'est pas connu, et n'importe pas : la copie dépasse la fin de la
/// mémoire de 16 Kio dès l'octet `0x1C80`, la fin est perdue) `[CRA][CONFIRMÉ EXP-042]`.
pub fn copy_ko_tiles(vram: &mut [u8], ko: &KoSprites) {
    let end = (KO_TILES_AT + KO_TILES_SIZE).min(vram.len());
    let n = end.saturating_sub(KO_TILES_AT).min(ko.tiles.len());
    vram[KO_TILES_AT..KO_TILES_AT + n].copy_from_slice(&ko.tiles[..n]);
}

/// Lit le « KO » dans [`HUD_TOP`].
pub fn load_ko_sprites(rom: &Rom) -> Result<KoSprites, AssetError> {
    let read = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{HUD_TOP}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = read("cell3.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = read("cell3.NANR")?;
    let animations =
        read_animation_bank(&bytes).map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = read("char3.NCGR")?;
    let tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    Ok(KoSprites {
        cells,
        animations,
        tiles,
    })
}

/// Les six cartes des fonds du bas, dans l'ordre des blocs d'écran 8 à 13 (`0x4000 + 0x800·k`
/// de la mémoire des fonds du moteur B) `[CRA][CONFIRMÉ EXP-040]` : silhouette (trois
/// versions : normale, puis deux de la Fusion pure), panneaux, jauge de vitesse, fond.
const LOWER_MAPS: [&str; 6] = [
    "bg0_A.NSCR",
    "bg0_B.NSCR",
    "bg0_C.NSCR",
    "bg1.NSCR",
    "bg2.NSCR",
    "bg3.NSCR",
];
/// Où vont les cartes et les tuiles des fonds du bas (`BGnCNT` : blocs d'écran 8 à 13, base des
/// tuiles 2).
pub const LOWER_MAPS_AT: usize = 0x4000;
pub const LOWER_TILES_AT: usize = 0x8000;

/// La mémoire du moteur 2D du bas en combat, telle que le jeu la remplit (EXP-040).
#[derive(Clone, Debug)]
pub struct LowerScreen {
    /// La mémoire des fonds (128 Kio, banque C) : tuiles `bg_char.NCGR` et les six cartes.
    pub bg_vram: Vec<u8>,
    /// Les palettes étendues des fonds (banque H, 32 Kio) : `bg_plt.NCLR` (16 × 256 couleurs)
    /// dans chacun des quatre emplacements.
    pub bg_ext_palettes: Vec<u8>,
    /// Les sprites de `battle/2d_down.lz` (tuiles posées à l'octet 0 de la mémoire des sprites).
    pub sprites: HudSprites,
}

/// Lit la mémoire de l'écran du bas du combat.
pub fn load_lower_screen(rom: &Rom) -> Result<LowerScreen, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{HUD_BOTTOM}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let mut bg_vram = vec![0u8; 0x20000];
    let (path, bytes) = file("bg_char.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?;
    bg_vram[LOWER_TILES_AT..LOWER_TILES_AT + tiles.data.len()].copy_from_slice(&tiles.data);
    for (k, name) in LOWER_MAPS.iter().enumerate() {
        let (path, bytes) = file(name)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        let at = LOWER_MAPS_AT + 0x800 * k;
        for (i, entry) in screen.entries.iter().enumerate().take(0x400) {
            bg_vram[at + 2 * i..at + 2 * i + 2].copy_from_slice(&entry.to_le_bytes());
        }
    }
    let (path, bytes) = file("bg_plt.NCLR")?;
    let palette = read_palette(&bytes).map_err(invalid(path))?;
    let slot: Vec<u8> = palette
        .colors
        .iter()
        .take(0x1000)
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let mut bg_ext_palettes = vec![0u8; 0x8000];
    for chunk in bg_ext_palettes.chunks_mut(0x2000) {
        chunk[..slot.len()].copy_from_slice(&slot);
    }
    Ok(LowerScreen {
        bg_vram,
        bg_ext_palettes,
        sprites: load_hud_sprites(rom, HUD_BOTTOM)?,
    })
}

/// L'archive des grands mots de la fin du combat (EXP-041, palier C) : `obj_win`, `obj_lose`,
/// `obj_per`, `obj_draw`, chacun avec ses tuiles, ses couleurs et sa cellule.
pub const END_WORDS: &str = "battle/btl_res.lz";

/// Les sprites d'un grand mot de la fin : tuiles (à l'octet 0 de la mémoire des sprites), 256
/// couleurs, cellules (sans animation : l'archive n'a pas de NANR).
#[derive(Clone, Debug)]
pub struct EndWordSprites {
    pub tiles: Vec<u8>,
    pub palette: Vec<u16>,
    pub cells: CellBank,
}

/// Les sprites du grand mot `name` (`obj_per`…) de [`END_WORDS`].
pub fn load_end_word(rom: &Rom, name: &str) -> Result<EndWordSprites, AssetError> {
    let file = |ext: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{END_WORDS}/{name}.{ext}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = file("NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("NCLR")?;
    let palette = read_palette(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let mut colors = palette.colors;
    colors.resize(256, 0);
    Ok(EndWordSprites {
        tiles: tiles.data,
        palette: colors,
        cells,
    })
}

/// Le menu de pause du combat (EXP-064) : ce que le HUD du haut range en mémoire **dès sa
/// création** `[CRA][CONFIRMÉ EXP-064]` (relevé `pause_film2d.lua`, avant la première pause) :
/// - fond BG3 du haut (affine, 256 couleurs) : tuiles `bg_char.NCGR` à l'octet 0, carte
///   `scr_2line.NSCR` au bloc d'écran 3 (`0x1800`, le menu à deux lignes), `scr_3line.NSCR`
///   au bloc 4 (`0x2000`, la confirmation) ; couleurs des fonds 128 à 255 = `bg_plt.NCLR`
///   (les 128 premières sont celles de l'arène) ;
/// - palette des sprites n° 14 = les 16 premières couleurs de la police (`msg/font.lz`) ;
///
/// et ce que l'ouverture copie : les tuiles des cellules `cell2` (`char2.NCGR`) à l'octet
/// [`PAUSE_TILES_AT`] de la mémoire des sprites, par-dessus celles du HUD.
#[derive(Clone, Debug)]
pub struct PauseArt {
    pub bg_tiles: Vec<u8>,
    /// Les cartes à deux, trois et quatre lignes, une case par octet. `HudLoadScreenCells`
    /// range au bloc 3 celle de la mise en page du HUD (table locale : deux lignes pour les
    /// mises en page 0, 1, 4 et 5 ; trois pour la 2, celle d'une mission ; quatre pour la 3) et
    /// toujours celle à trois lignes au bloc 4 `[CRA][code lu ; CONFIRMÉ EXP-064 : mise en
    /// page 0 ; EXP-073 : mise en page 2]`.
    pub maps: [Vec<u8>; 3],
    /// Le cadre de viseur et le mot « REAR » du fond BG2 (`bg_screen.NSCR` : des cases de 16 bits
    /// sur les mêmes tuiles et couleurs), rangé en [`REAR_FRAME_AT`] et montré en vue REAR
    /// `[CRA][code lu, HudLoadScreenCells ; CONFIRMÉ EXP-074 : mis_options]`.
    pub rear_frame: Vec<u8>,
    pub bg_colors: Vec<u16>,
    /// Les cellules du menu (`cell2.NCER` : barre, aides B et A, marques) et leurs animations.
    pub cells: CellBank,
    pub animations: AnimationBank,
    pub tiles: Vec<u8>,
    /// Les 16 couleurs du texte (palette des sprites n° 14).
    pub text_colors: Vec<u16>,
    /// La police du texte, et les textes du menu (`msg_system`, `0x135` à `0x13C`).
    pub font: hadron_formats::Font,
    pub texts: Vec<String>,
    /// Le texte de l'objectif d'une mission (`H + 900`, écrit par `HudInit`), que montre la
    /// page *View Objective?* ; vide hors d'une mission.
    pub objective: String,
}

/// Où l'ouverture copie les tuiles du menu (`H + 0x378` = `0x1980` en vrai combat,
/// `HudSetTileLayoutByMode`).
pub const PAUSE_TILES_AT: usize = 0x1980;
/// Où commence ce que la fermeture remet des tuiles du HUD (`char.NCGR`) : `0x1D80`, pas
/// `0x1980` : les 32 tuiles entre les deux gardent celles du menu `[CRA][CONFIRMÉ EXP-064]`.
pub const PAUSE_RESTORE_AT: usize = 0x1D80;
/// Les cartes du fond du menu, et leurs places.
pub const PAUSE_MAPS_AT: [usize; 2] = [0x1800, 0x2000];
/// La place de la carte du cadre REAR (`BG2CNT` = `0x2581` : bloc d'écran 5).
pub const REAR_FRAME_AT: usize = 0x2800;

/// Lit le menu de pause dans [`HUD_TOP`].
pub fn load_pause_art(rom: &Rom) -> Result<PauseArt, AssetError> {
    let file = |path: String| -> Result<(String, Vec<u8>), AssetError> {
        let bytes = plain_file(rom, &path)?;
        Ok((path, bytes))
    };
    let top = |name: &str| file(format!("{HUD_TOP}/{name}"));
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let (path, bytes) = top("bg_char.NCGR")?;
    let bg_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = top(name)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        Ok(screen.entries.iter().map(|&e| e as u8).collect())
    };
    let maps = [
        map("scr_2line.NSCR")?,
        map("scr_3line.NSCR")?,
        map("scr_4line.NSCR")?,
    ];
    let (path, bytes) = top("bg_screen.NSCR")?;
    let rear_frame = read_screen(&bytes)
        .map_err(invalid(path))?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    let (path, bytes) = top("bg_plt.NCLR")?;
    let mut bg_colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    bg_colors.resize(256, 0);
    let (path, bytes) = top("cell2.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = top("cell2.NANR")?;
    let animations = read_animation_bank(&bytes).map_err(invalid(path))?;
    let (path, bytes) = top("char2.NCGR")?;
    let tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file("msg/font.lz/font.NCLR".to_owned())?;
    let mut text_colors = read_palette(&bytes).map_err(invalid(path))?.colors;
    text_colors.resize(16, 0);
    let (path, bytes) = file(crate::background::END_FONT.to_owned())?;
    let font = hadron_formats::read_font(&bytes).map_err(invalid(path))?;
    let (path, bytes) = file("msg/msg_system.cbmg".to_owned())?;
    let messages = hadron_formats::read_messages(&bytes).map_err(invalid(path))?;
    let texts = (0x135..=0x13C)
        .map(|i| messages.get(i).map(|m| m.text.clone()).unwrap_or_default())
        .collect();
    Ok(PauseArt {
        bg_tiles,
        maps,
        rear_frame,
        bg_colors,
        cells,
        animations,
        tiles,
        text_colors,
        font,
        texts,
        objective: String::new(),
    })
}

/// L'archive du panneau des touches de l'écran du bas en modes 6 et 0xD (le rêve de l'histoire :
/// `HudInit` → `DownloadPanelInit`) `[CRA][code lu ; CONFIRMÉ EXP-073]`.
pub const KEY_PANEL: &str = "battle/download.lz";

/// Le panneau des touches (`DownloadPanelInit`) : les trois fonds de [`KEY_PANEL`], le titre
/// *TYPE-A* à *E* (une cellule par configuration), les 8 étiquettes du schéma des touches en
/// lettres-sprites (`func_02052600` : pour chaque bouton de la table `0x020B1950`, le nom de
/// l'action que lui donne la configuration, `GameKeyButtons`) `[CRA][code lu ; CONFIRMÉ
/// EXP-073]`.
#[derive(Clone, Debug)]
pub struct KeyPanel {
    /// La mémoire des fonds du bas (128 Kio) : `bg0_s` (tuiles en `0x4000`, carte en `0`),
    /// `bg2_s` (tuiles en `0x14000`, cartes de `bg2_s` en `0x1000` et `bg3_s` en `0x1800`).
    pub bg_vram: Vec<u8>,
    /// Les couleurs des fonds (`bg_s.NCLR`, 256) et celles des sprites (`obj_s.NCLR`, les
    /// 80 premières), BGR555.
    pub bg_palette: Vec<u16>,
    pub obj_palette: Vec<u16>,
    /// Les tuiles des sprites (`obj_s.NCGR`, à l'octet 0 de leur mémoire) et les cellules
    /// `type_A` à `type_E` (`obj_s.NCER`).
    pub obj_tiles: Vec<u8>,
    pub cells: CellBank,
    /// La cellule de la configuration (0 à 4 : *TYPE-A* à *E*).
    pub cell: usize,
    /// La police du texte (`msg/nitro_font_latin_L.lz`) et ses couleurs (`msg/font.lz/font.NCLR`,
    /// palette 14 des sprites).
    pub font: hadron_formats::Font,
    pub font_colors: Vec<u16>,
    /// Les 8 étiquettes : leur boîte (x, y : table `0x020B1980`) et leur texte.
    pub labels: Vec<(i32, i32, String)>,
    /// Le bouton de la console de chaque étiquette, 0 s'il ne fait rien.
    pub buttons: Vec<u16>,
}

/// Les boutons du schéma (`0x020B1950`, 8 × `u16`) et les places de leurs étiquettes
/// (`0x020B1980`, 8 × (x, y) en `i32`), dans le programme ARM9.
const KEY_PANEL_BUTTONS: u32 = 0x020B_1950;
const KEY_PANEL_PLACES: u32 = 0x020B_1980;
/// Le message du premier bouton de la table (`0xD3` « POD » ; le bouton n° k : `0xD3 + k`).
const KEY_PANEL_FIRST_MESSAGE: usize = 0xD3;
/// Le bouton du jeu sans action en combat (Y).
const KEY_PANEL_IDLE: u16 = 0x800;

/// Lit le panneau des touches pour la configuration `config` (0 à 4, bloc système + `0x2D`).
pub fn load_key_panel(rom: &Rom, config: usize) -> Result<KeyPanel, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let file = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{KEY_PANEL}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let mut bg_vram = vec![0u8; 0x20000];
    for (name, at) in [("bg0_s.NCGR", 0x4000), ("bg2_s.NCGR", 0x14000)] {
        let (path, bytes) = file(name)?;
        let tiles = read_tiles(&bytes).map_err(invalid(path))?;
        bg_vram[at..at + tiles.data.len()].copy_from_slice(&tiles.data);
    }
    for (name, at) in [
        ("bg0_s.NSCR", 0),
        ("bg2_s.NSCR", 0x1000),
        ("bg3_s.NSCR", 0x1800),
    ] {
        let (path, bytes) = file(name)?;
        let screen = read_screen(&bytes).map_err(invalid(path))?;
        for (i, entry) in screen.entries.iter().enumerate().take(0x400) {
            bg_vram[at + 2 * i..at + 2 * i + 2].copy_from_slice(&entry.to_le_bytes());
        }
    }
    let (path, bytes) = file("bg_s.NCLR")?;
    let mut bg_palette = read_palette(&bytes).map_err(invalid(path))?.colors;
    bg_palette.resize(256, 0);
    // `QueueVramCopy(0x1E, 0, …, 0xA0)` : les 80 premières couleurs des sprites.
    let (path, bytes) = file("obj_s.NCLR")?;
    let mut obj_palette = read_palette(&bytes).map_err(invalid(path))?.colors;
    obj_palette.truncate(0x50);
    let (path, bytes) = file("obj_s.NCGR")?;
    let obj_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = file("obj_s.NCER")?;
    let cells = read_cell_bank(&bytes).map_err(invalid(path))?;

    let path = crate::background::END_FONT.to_owned();
    let font = hadron_formats::read_font(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let path = "msg/font.lz/font.NCLR".to_owned();
    let font_colors = read_palette(&plain_file(rom, &path)?)
        .map_err(invalid(path))?
        .colors;
    let path = "msg/msg_system.cbmg".to_owned();
    let messages =
        hadron_formats::read_messages(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let code = rom.arm9_data();
    let base = rom.header().arm9.ram_address;
    let word = |address: u32, size: usize| -> Result<u32, AssetError> {
        let at = (address - base) as usize;
        code.get(at..at + size)
            .map(|b| b.iter().rev().fold(0, |acc, &x| (acc << 8) | u32::from(x)))
            .ok_or_else(|| AssetError::MissingFile("panneau des touches (programme ARM9)".into()))
    };
    let buttons: Vec<u16> = (0..8)
        .map(|k| word(KEY_PANEL_BUTTONS + 2 * k, 2).map(|v| v as u16))
        .collect::<Result<_, _>>()?;
    let configs = crate::system_screen::key_configs(rom)?;
    let mut labels = Vec::new();
    let mut used = Vec::new();
    for (k, &button) in buttons.iter().enumerate() {
        let x = word(KEY_PANEL_PLACES + 8 * k as u32, 4)? as i32;
        let y = word(KEY_PANEL_PLACES + 8 * k as u32 + 4, 4)? as i32;
        // `GameKeyButtons` : l'union des boutons du jeu des paires qui citent ce bouton ; le
        // message du premier bouton de la table qui lui est égal (aucun : le n° 8).
        let game = configs[config.min(4)].game_keys(button);
        let n = buttons.iter().position(|&b| b == game).unwrap_or(8);
        let text = messages
            .get(KEY_PANEL_FIRST_MESSAGE + n)
            .map(|m| m.text.clone())
            .unwrap_or_default();
        labels.push((x, y, text));
        // (Y ne fait rien en combat : son message, « None », compris.)
        let idle = buttons.get(n).is_none_or(|&b| b == KEY_PANEL_IDLE);
        used.push(if idle { 0 } else { button });
    }
    Ok(KeyPanel {
        bg_vram,
        bg_palette,
        obj_palette,
        obj_tiles,
        cells,
        cell: config.min(4),
        font,
        font_colors,
        labels,
        buttons: used,
    })
}
