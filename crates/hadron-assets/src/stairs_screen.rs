//! Les images de l'écran de l'escalier de la survie (`versus/stair/bg.lz`, `versus/stair/obj.lz`)
//! et de ses deux afficheurs (`versus/survive_cnt.lz`, `versus/survive_prize.lz`)
//! `[CRA][code lu ; CONFIRMÉ EXP-073 : états 2D relevés, traces/teleport/surv_win/min/]`.
//!
//! Image : en haut (moteur A), un mur de briques et une porte (un seul fond de 256 couleurs),
//! et par-dessus des sprites : le titre, le compteur, le lot. En bas (moteur B), le même mur
//! sans porte, une boîte translucide qui s'ouvre en grandissant (un fond affine), deux boutons
//! et un curseur.

use hadron_formats::{CellBank, read_cell_bank, read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, SpriteBank, plain_file};

/// Les places en mémoire vidéo (`StairsBgLoad`, `StairsObjLoad`, registres relevés : `BG1CNT` du
/// moteur A = `0x1E83`, `BG0CNT` et `BG3CNT` du moteur B = `0x1883` et `0x5A11`).
pub mod vram {
    /// Moteur A : la carte du mur à la porte (ses tuiles en 0).
    pub const TOP_MAP: usize = 0xF000;
    /// Moteur B : la carte du mur (ses tuiles en 0), les tuiles et la carte (affine) de la boîte.
    pub const WALL_MAP: usize = 0xC000;
    pub const BOX_TILES: usize = 0x10000;
    pub const BOX_MAP: usize = 0xD000;
    /// Les tuiles du compteur et du lot dans la mémoire des sprites, à l'écran de l'escalier
    /// (`MessageBoxObjVramBase(0x50, 0x20000)` − `0x3000`, − `0x4400`) et dans le combat
    /// (`HudSurvivePanelCreate` : `0x15000`, `0x13C00`).
    pub const COUNT_TILES: usize = 0x18000;
    pub const PRIZE_TILES: usize = 0x16C00;
    pub const HUD_COUNT_TILES: usize = 0x15000;
    pub const HUD_PRIZE_TILES: usize = 0x13C00;
    /// Leurs palettes de 16 couleurs dans la palette standard des sprites.
    pub const COUNT_PALETTE: usize = 7;
    pub const PRIZE_PALETTE: usize = 6;
}

/// Un afficheur : ses tuiles (16 couleurs), ses 16 couleurs (octets) et ses cellules (la banque
/// rangée par 128 octets, celle des deux écrans où il sert).
#[derive(Clone, Debug)]
pub struct WidgetArt {
    pub tiles: Vec<u8>,
    pub palette: Vec<u8>,
    pub cells: CellBank,
}

impl WidgetArt {
    /// Pose les tuiles en `at` de la mémoire des sprites et les couleurs au rang `rank` de la
    /// palette standard des sprites `obj_palette` (`0x200` octets).
    pub fn place(&self, obj: &mut [u8], at: usize, obj_palette: &mut [u8], rank: usize) {
        put(obj, at, &self.tiles);
        put(obj_palette, 32 * rank, &self.palette);
    }
}

/// Les images de l'écran de l'escalier.
#[derive(Clone, Debug)]
pub struct StairsArt {
    /// La palette des fonds et celle des sprites (256 couleurs chacune, octets).
    pub bg_palette: Vec<u8>,
    pub obj_palette: Vec<u8>,
    /// Le mur à la porte (haut), le mur (bas), la boîte (bas, carte affine).
    pub top_tiles: Vec<u8>,
    pub top_map: Vec<u8>,
    pub wall_tiles: Vec<u8>,
    pub wall_map: Vec<u8>,
    pub box_tiles: Vec<u8>,
    pub box_map: Vec<u8>,
    /// Les sprites : le titre (cellule 6), les boutons (0 à 3), le curseur (séquence 0).
    pub obj: SpriteBank,
    pub count: WidgetArt,
    pub prize: WidgetArt,
}

impl StairsArt {
    /// La mémoire du moteur A (l'écran du haut) : `bg` les fonds, `obj` les sprites, `palette`
    /// les palettes standard (fonds puis sprites, `0x400`), `obj_ext` la palette étendue des
    /// sprites.
    pub fn place_top(&self, bg: &mut [u8], obj: &mut [u8], palette: &mut [u8], obj_ext: &mut [u8]) {
        put(bg, 0, &self.top_tiles);
        put(bg, vram::TOP_MAP, &self.top_map);
        put(palette, 0, &self.bg_palette);
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
        let sprites = &mut palette[0x200..];
        self.count
            .place(obj, vram::COUNT_TILES, sprites, vram::COUNT_PALETTE);
        self.prize
            .place(obj, vram::PRIZE_TILES, sprites, vram::PRIZE_PALETTE);
    }

    /// La mémoire du moteur B (l'écran du bas) ; `bg_ext` : la palette étendue des fonds (la
    /// palette des fonds y est posée aux rangs 0 et 3).
    pub fn place_bottom(
        &self,
        bg: &mut [u8],
        obj: &mut [u8],
        palette: &mut [u8],
        bg_ext: &mut [u8],
        obj_ext: &mut [u8],
    ) {
        put(bg, 0, &self.wall_tiles);
        put(bg, vram::WALL_MAP, &self.wall_map);
        put(bg, vram::BOX_TILES, &self.box_tiles);
        put(bg, vram::BOX_MAP, &self.box_map);
        put(palette, 0, &self.bg_palette);
        put(bg_ext, 0, &self.bg_palette);
        put(bg_ext, 0x6000, &self.bg_palette);
        put(obj, 0, &self.obj.tiles);
        put(obj_ext, 0, &self.obj_palette);
    }
}

fn put(dst: &mut [u8], at: usize, src: &[u8]) {
    let n = src.len().min(dst.len().saturating_sub(at));
    dst[at..at + n].copy_from_slice(&src[..n]);
}

/// Les lecteurs des fichiers 2D d'une archive.
pub(crate) struct Archive<'a> {
    pub(crate) rom: &'a Rom,
    pub(crate) path: &'static str,
}

impl Archive<'_> {
    fn get(&self, name: &str) -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{}/{name}", self.path);
        Ok((path.clone(), plain_file(self.rom, &path)?))
    }

    pub(crate) fn tiles(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = self.get(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    }

    pub(crate) fn map(&self, name: &str) -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = self.get(name)?;
        Ok(crate::background::screen_bytes(
            &read_screen(&bytes).map_err(|source| AssetError::Format { path, source })?,
        ))
    }

    pub(crate) fn palette(&self, name: &str, colors: usize) -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = self.get(name)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .take(colors)
            .flat_map(|c| c.to_le_bytes())
            .collect())
    }

    pub(crate) fn cells(&self, name: &str) -> Result<CellBank, AssetError> {
        let (path, bytes) = self.get(name)?;
        read_cell_bank(&bytes).map_err(|source| AssetError::Format { path, source })
    }

    /// Un afficheur : `obj.NCGR`, les 16 premières couleurs d'`obj.NCLR`, `obj_128.NCER`.
    fn widget(&self) -> Result<WidgetArt, AssetError> {
        Ok(WidgetArt {
            tiles: self.tiles("obj.NCGR")?,
            palette: self.palette("obj.NCLR", 16)?,
            cells: self.cells("obj_128.NCER")?,
        })
    }
}

/// Le compteur de victoires et le lot (aussi employés par le panneau du bas du combat).
pub fn load_survive_widgets(rom: &Rom) -> Result<(WidgetArt, WidgetArt), AssetError> {
    let count = Archive {
        rom,
        path: "versus/survive_cnt.lz",
    };
    let prize = Archive {
        rom,
        path: "versus/survive_prize.lz",
    };
    Ok((count.widget()?, prize.widget()?))
}

/// Lit les images de l'écran de l'escalier.
pub fn load_stairs_art(rom: &Rom) -> Result<StairsArt, AssetError> {
    let bg = Archive {
        rom,
        path: "versus/stair/bg.lz",
    };
    let obj = Archive {
        rom,
        path: "versus/stair/obj.lz",
    };
    let (count, prize) = load_survive_widgets(rom)?;
    Ok(StairsArt {
        bg_palette: bg.palette("bg.NCLR", 256)?,
        obj_palette: obj.palette("obj.NCLR", 256)?,
        top_tiles: bg.tiles("bg0_m.NCGR")?,
        top_map: bg.map("bg0_m.NSCR")?,
        wall_tiles: bg.tiles("bg0_s.NCGR")?,
        wall_map: bg.map("bg0_s.NSCR")?,
        box_tiles: bg.tiles("bg3_s.NCGR")?,
        box_map: bg.map("bg3_s.NSCR")?,
        obj: crate::sprite_bank_in(rom, obj.path, "obj")?,
        count,
        prize,
    })
}

/// La jauge de Fusion pure des écrans (`SoulPanel`, `soul/soul.lz`) : ses tuiles (16 couleurs),
/// ses quatre palettes de 16 couleurs (`0x80` octets, posées d'un bloc) et ses cellules (la
/// banque rangée par 128 octets) `[CRA][code lu : SoulPanelGaugeLoadGraphics ; CONFIRMÉ
/// EXP-073 : état 2D d'un combat de survie]`.
#[derive(Clone, Debug)]
pub struct SoulArt {
    pub tiles: Vec<u8>,
    pub palette: Vec<u8>,
    pub cells: CellBank,
}

pub fn load_soul_art(rom: &Rom) -> Result<SoulArt, AssetError> {
    let a = Archive {
        rom,
        path: "soul/soul.lz",
    };
    Ok(SoulArt {
        tiles: a.tiles("obj.NCGR")?,
        palette: a.palette("obj.NCLR", 64)?,
        cells: a.cells("obj_128.NCER")?,
    })
}

/// Les places du panneau du bas du combat de survie dans la mémoire du moteur B
/// (`HudSurvivePanelCreate`, registres relevés : `BG0CNT` = `0x0087`).
pub mod hud_vram {
    /// Le fond (256 couleurs, palette étendue) : ses tuiles, sa carte en 0.
    pub const BG_TILES: usize = 0x4000;
    /// Les tuiles de la jauge de Fusion pure, ses palettes (rangs 1 à 4 des sprites).
    pub const SOUL_TILES: usize = 0x11C00;
    pub const SOUL_PALETTE: usize = 1;
}

/// Les images du panneau du bas du combat de survie (`battle/survive_btl/bg.lz`, `obj.lz`) et
/// de ses trois afficheurs.
#[derive(Clone, Debug)]
pub struct SurviveHudArt {
    /// Le fond : sa palette (256 couleurs, octets), ses tuiles, sa carte.
    pub bg_palette: Vec<u8>,
    pub bg_tiles: Vec<u8>,
    pub bg_map: Vec<u8>,
    /// La mention « Tap for Soulboost » (sa séquence 0) et ses 16 couleurs.
    pub mark: SpriteBank,
    pub mark_palette: Vec<u8>,
    pub count: WidgetArt,
    pub prize: WidgetArt,
    pub soul: SoulArt,
}

impl SurviveHudArt {
    /// La mémoire du moteur B au départ d'un combat de survie.
    pub fn place(&self, bg: &mut [u8], obj: &mut [u8], palette: &mut [u8], bg_ext: &mut [u8]) {
        put(bg, hud_vram::BG_TILES, &self.bg_tiles);
        put(bg, 0, &self.bg_map);
        put(bg_ext, 0, &self.bg_palette);
        put(obj, 0, &self.mark.tiles);
        let sprites = &mut palette[0x200..];
        put(sprites, 0, &self.mark_palette);
        put(obj, hud_vram::SOUL_TILES, &self.soul.tiles);
        put(sprites, 32 * hud_vram::SOUL_PALETTE, &self.soul.palette);
        self.count
            .place(obj, vram::HUD_COUNT_TILES, sprites, vram::COUNT_PALETTE);
        self.prize
            .place(obj, vram::HUD_PRIZE_TILES, sprites, vram::PRIZE_PALETTE);
    }
}

pub fn load_survive_hud_art(rom: &Rom) -> Result<SurviveHudArt, AssetError> {
    let bg = Archive {
        rom,
        path: "battle/survive_btl/bg.lz",
    };
    let obj = Archive {
        rom,
        path: "battle/survive_btl/obj.lz",
    };
    let (count, prize) = load_survive_widgets(rom)?;
    Ok(SurviveHudArt {
        bg_palette: bg.palette("bg_s.NCLR", 256)?,
        bg_tiles: bg.tiles("bg0_s.NCGR")?,
        bg_map: bg.map("bg0_s.NSCR")?,
        mark: crate::sprite_bank_in(rom, obj.path, "obj_s")?,
        mark_palette: obj.palette("obj_s.NCLR", 16)?,
        count,
        prize,
        soul: load_soul_art(rom)?,
    })
}
