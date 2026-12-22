//! Les images du menu du Garage (étape 11.3, EXP-067, Garage, G1 partie d) : l'archive
//! `garage/top/bg.lz` (étiquette GBT), que `GarageTopBgCreate` monte, et où le jeu en pose les
//! fichiers.
//!
//! Image : l'écran du haut est un décor (BG0, repeint d'une autre couleur pour chaque colonne)
//! devant lequel glisse un panneau (BG2, une découpe par colonne : la liste de *Customize*, de
//! *Diorama*…).
//!
//! Fiche : `docs/re/systems/garage-menu.md`.

use hadron_formats::{read_palette, read_screen, read_tiles};
use hadron_rom::Rom;

use crate::{AssetError, plain_file};

/// L'archive des fonds du menu.
pub const GARAGE_TOP_ARCHIVE: &str = "garage/top/bg.lz";

/// Où le jeu pose les fonds de l'écran du haut (moteur B, mémoire des fonds depuis
/// `0x06200000`, palettes étendues) `[CRA][code lu : BG0CNT 0x1883, BG2CNT 0x5A12 ; mode 5]`.
pub mod top {
    /// `bg0_s.NCGR` (256 couleurs) au bloc 0 des tuiles ; sa carte `bg0_s.NSCR` en `0xC000`.
    pub const BG0_TILES_AT: usize = 0x0000;
    pub const BG0_MAP_AT: usize = 0xC000;
    /// `bg2_s.NCGR` au bloc 4 ; la carte du panneau en `0xD000` (BG2 affine étendu 256 × 256,
    /// dont le jeu n'écrit que les 24 premières rangées).
    pub const BG2_TILES_AT: usize = 0x10000;
    pub const BG2_MAP_AT: usize = 0xD000;
    /// `bg0_s_ex_0_5.NCLR` (16 palettes de 256 couleurs, `0xC00` octets copiés) aux palettes
    /// étendues de BG0 (emplacement 0) et de BG2 (emplacement 2).
    pub const EXT_PALETTES_AT: [usize; 2] = [0x0000, 0x4000];
    pub const EXT_PALETTES_BYTES: usize = 0xC00;
}

/// Les fonds du haut du menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageTopArt {
    pub bg0_tiles: Vec<u8>,
    /// La carte de BG0, telle qu'en archive (la palette de chaque case y est réécrite selon la
    /// colonne).
    pub bg0_map: Vec<u16>,
    pub bg2_tiles: Vec<u8>,
    /// Les six panneaux de BG2, octets en mémoire : `cus`, `dio`, `bsh`, `box1`, `box2`, `exit`.
    pub panels: [Vec<u8>; 6],
    /// Les palettes étendues, octets en mémoire (les `0xC00` premiers).
    pub palettes: Vec<u8>,
}

impl GarageTopArt {
    /// Le panneau et la palette du décor d'une colonne de genre `kind`
    /// (`GarageTopPanelMapByKind`, `GarageTopPanelPaletteByKind`) ; `one_box` : la colonne de
    /// genre 6 n'a qu'une entrée (modes 5 et 6 : `box1`).
    pub fn panel_of(kind: u8, one_box: bool) -> (usize, u16) {
        match kind {
            0 => (0, 0),
            2 => (1, 1),
            4 => (2, 2),
            6 if one_box => (3, 3),
            6 => (4, 3),
            8 => (5, 4),
            _ => (5, 5),
        }
    }

    /// Pose les fonds comme le jeu les laisse pour la colonne de genre `kind`.
    pub fn place(&self, kind: u8, one_box: bool, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use top::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        let (panel, palette) = Self::panel_of(kind, one_box);
        put(bg_vram, BG0_TILES_AT, &self.bg0_tiles);
        // `BgScreenSetPaletteRun(palette, 0x400, carte)` : la palette de toutes les cases.
        let map: Vec<u8> = self
            .bg0_map
            .iter()
            .flat_map(|e| (e & 0xFFF | palette << 12).to_le_bytes())
            .collect();
        put(bg_vram, BG0_MAP_AT, &map);
        put(bg_vram, BG2_TILES_AT, &self.bg2_tiles);
        put(bg_vram, BG2_MAP_AT, &self.panels[panel]);
        for at in EXT_PALETTES_AT {
            put(bg_ext, at, &self.palettes[..EXT_PALETTES_BYTES]);
        }
    }
}

fn file(rom: &Rom, name: &str) -> Result<(String, Vec<u8>), AssetError> {
    let path = format!("{GARAGE_TOP_ARCHIVE}/{name}");
    Ok((path.clone(), plain_file(rom, &path)?))
}

fn tiles(rom: &Rom, name: &str) -> Result<Vec<u8>, AssetError> {
    let (path, bytes) = file(rom, name)?;
    Ok(read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data)
}

fn map(rom: &Rom, name: &str) -> Result<Vec<u16>, AssetError> {
    let (path, bytes) = file(rom, name)?;
    Ok(read_screen(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .entries)
}

fn map_bytes(rom: &Rom, name: &str) -> Result<Vec<u8>, AssetError> {
    Ok(map(rom, name)?
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect())
}

/// Les fonds du haut du menu, lus dans l'archive.
pub fn load_garage_top(rom: &Rom) -> Result<GarageTopArt, AssetError> {
    let (path, bytes) = file(rom, "bg0_s_ex_0_5.NCLR")?;
    let palettes = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(GarageTopArt {
        bg0_tiles: tiles(rom, "bg0_s.NCGR")?,
        bg0_map: map(rom, "bg0_s.NSCR")?,
        bg2_tiles: tiles(rom, "bg2_s.NCGR")?,
        panels: [
            map_bytes(rom, "bg2_s_cus.NSCR")?,
            map_bytes(rom, "bg2_s_dio.NSCR")?,
            map_bytes(rom, "bg2_s_bsh.NSCR")?,
            map_bytes(rom, "bg2_s_box1.NSCR")?,
            map_bytes(rom, "bg2_s_box2.NSCR")?,
            map_bytes(rom, "bg2_s_exit.NSCR")?,
        ],
        palettes,
    })
}

/// L'archive des sprites du menu (étiquette GOT).
pub const GARAGE_OBJ_ARCHIVE: &str = "garage/top/obj.lz";

/// Une banque de sprites : tuiles (octets en mémoire), cellules, séquences.
#[derive(Clone, Debug)]
pub struct SpriteBank {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
}

/// Les sprites du menu (`GarageTopObjLoad`) : `obj_s` pour l'écran du haut (moteur B),
/// `obj_m_256` et `obj_m_16` pour celui du bas (moteur A), et leurs palettes.
#[derive(Clone, Debug)]
pub struct GarageObjArt {
    pub top: SpriteBank,
    pub bottom_256: SpriteBank,
    pub bottom_16: SpriteBank,
    /// `obj_s_ex_0`, `obj_s_ex_14`, `obj_m_256_ex_0`, `obj_m_256_ex_14` (`0x200` octets chacune)
    /// et `obj_m_16` (`0x60` octets copiés), octets en mémoire.
    pub palettes: [Vec<u8>; 5],
}

/// Où le jeu pose les sprites du menu `[CRA][code lu : GarageTopObjLoadBanks,
/// GarageTopQueueObjPalettes]`.
pub mod obj {
    /// `obj_s` au début des sprites du moteur B ; `obj_m_256` au début de ceux du moteur A,
    /// `obj_m_16` en `0x9800`.
    pub const TOP_TILES_AT: usize = 0;
    pub const BOTTOM_256_TILES_AT: usize = 0;
    pub const BOTTOM_16_TILES_AT: usize = 0x9800;
    /// Les palettes étendues 0 et 14 (`0x200` octets à `0` et `0x1C00`), de chaque moteur.
    pub const EXT_AT: [usize; 2] = [0, 0x1C00];
    pub const EXT_BYTES: usize = 0x200;
    /// `obj_m_16` : les 3 premières palettes de 16 couleurs des sprites du moteur A.
    pub const BOTTOM_16_PALETTE_BYTES: usize = 0x60;
}

impl GarageObjArt {
    /// Pose tuiles et palettes : `obj_a`, `obj_b` (mémoire des sprites des moteurs A et B),
    /// `ext_a`, `ext_b` (leurs palettes étendues), `palette_a` (palette des sprites du moteur A).
    pub fn place(
        &self,
        obj_a: &mut [u8],
        obj_b: &mut [u8],
        ext_a: &mut [u8],
        ext_b: &mut [u8],
        palette_a: &mut [u8],
    ) {
        use obj::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_b, TOP_TILES_AT, &self.top.tiles);
        put(obj_a, BOTTOM_256_TILES_AT, &self.bottom_256.tiles);
        put(obj_a, BOTTOM_16_TILES_AT, &self.bottom_16.tiles);
        put(ext_b, EXT_AT[0], &self.palettes[0][..EXT_BYTES]);
        put(ext_b, EXT_AT[1], &self.palettes[1][..EXT_BYTES]);
        put(ext_a, EXT_AT[0], &self.palettes[2][..EXT_BYTES]);
        put(ext_a, EXT_AT[1], &self.palettes[3][..EXT_BYTES]);
        put(palette_a, 0, &self.palettes[4][..BOTTOM_16_PALETTE_BYTES]);
    }
}

fn obj_file(rom: &Rom, name: &str) -> Result<(String, Vec<u8>), AssetError> {
    let path = format!("{GARAGE_OBJ_ARCHIVE}/{name}");
    Ok((path.clone(), plain_file(rom, &path)?))
}

fn sprite_bank(rom: &Rom, stem: &str) -> Result<SpriteBank, AssetError> {
    sprite_bank_in(rom, GARAGE_OBJ_ARCHIVE, stem)
}

/// Une banque de sprites (tuiles, cellules, séquences) `<stem>.NCGR/NCER/NANR` de l'archive.
pub fn sprite_bank_in(rom: &Rom, archive: &str, stem: &str) -> Result<SpriteBank, AssetError> {
    let obj_file = |_: &Rom, name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{archive}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = obj_file(rom, &format!("{stem}.NCGR"))?;
    let tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    let (path, bytes) = obj_file(rom, &format!("{stem}.NCER"))?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = obj_file(rom, &format!("{stem}.NANR"))?;
    let sequences = hadron_formats::read_animation_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .sequences;
    Ok(SpriteBank {
        tiles,
        cells,
        sequences,
    })
}

/// Les sprites du menu, lus dans l'archive.
pub fn load_garage_obj(rom: &Rom) -> Result<GarageObjArt, AssetError> {
    let palette = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = obj_file(rom, name)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    Ok(GarageObjArt {
        top: sprite_bank(rom, "obj_s")?,
        bottom_256: sprite_bank(rom, "obj_m_256")?,
        bottom_16: sprite_bank(rom, "obj_m_16")?,
        palettes: [
            palette("obj_s_ex_0.NCLR")?,
            palette("obj_s_ex_14.NCLR")?,
            palette("obj_m_256_ex_0.NCLR")?,
            palette("obj_m_256_ex_14.NCLR")?,
            palette("obj_m_16.NCLR")?,
        ],
    })
}

/// Les rangs 0 à 3 des cinq pièces portées, que montrent les lignes de la colonne des pièces
/// (`GarageTopRowsSetCells` : cellule `0x1A` + rang) : le niveau d'ensemble de la saleté de
/// chaque pièce (sa case dans la sauvegarde, au rang du catalogue), ramené à 0 (≤ 1), 1 (2),
/// 2 (3), 3 (≥ 4) (`GarageTierFrom…`) `[CRA][code lu ; CONFIRMÉ EXP-067, G1 d]`.
pub fn garage_tiers(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
    loadout: &crate::Loadout,
) -> Result<[i32; 5], AssetError> {
    use hadron_formats::PartFamily;
    let names = [
        &loadout.body,
        &loadout.gun,
        &loadout.bomb,
        &loadout.pod,
        &loadout.legs,
    ];
    let mut tiers = [0; 5];
    for ((tier, family), name) in tiers.iter_mut().zip(PartFamily::ALL).zip(names) {
        let index = crate::part_index(rom, family, name)
            .ok_or_else(|| AssetError::NotInCatalog(name.clone()))?;
        *tier = i32::from(game.part_dirt_overall(family, index)).clamp(1, 4) - 1;
    }
    Ok(tiers)
}

/// La silhouette de la saleté (`brush/dirtrobo.lz`, `DirtScreenInit`) : 12 taches (`atama`,
/// `mune`, `kosi`, `ude_L`, `bomb`, `ude_R`, `gun`, `momo_L`, `leg_L`, `momo_R`, `leg_R`, `pod`),
/// tuiles 16 couleurs posées en `0xC000` des sprites du moteur B (décalage `0x180`), 5 palettes
/// (`0xA0` octets de `obj.NCLR` dès `+0x20`) aux palettes 1 à 5 des sprites du moteur B
/// `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct DirtRoboArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub palettes: Vec<u8>,
}

/// Où le jeu pose la silhouette.
pub mod dirt_robo {
    pub const TILES_AT: usize = 0xC000;
    pub const TILE_OFFSET: u16 = 0x180;
    pub const PALETTES_AT: usize = 0x20;
    pub const PALETTES_BYTES: usize = 0xA0;
}

impl DirtRoboArt {
    /// Pose tuiles et palettes : `obj_b` (sprites du moteur B), `palette_b` (leur palette).
    pub fn place(&self, obj_b: &mut [u8], palette_b: &mut [u8]) {
        use dirt_robo::*;
        obj_b[TILES_AT..TILES_AT + self.tiles.len()].copy_from_slice(&self.tiles);
        palette_b[PALETTES_AT..PALETTES_AT + PALETTES_BYTES]
            .copy_from_slice(&self.palettes[PALETTES_AT..PALETTES_AT + PALETTES_BYTES]);
    }
}

/// La silhouette, lue dans l'archive.
pub fn load_dirt_robo(rom: &Rom) -> Result<DirtRoboArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("brush/dirtrobo.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = get("obj.NCGR")?;
    let tiles = read_tiles(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .data;
    let (path, bytes) = get("obj.NCER")?;
    let cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let (path, bytes) = get("obj.NCLR")?;
    let palettes = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(DirtRoboArt {
        tiles,
        cells,
        palettes,
    })
}

/// Le rang 0 à 3 de chacune des 12 taches de la silhouette (`DirtSpotsApplyLevels` : le niveau
/// de saleté de son segment, `GarageTierFromLevel`) : les 7 niveaux du corps aux taches 0, 1, 2,
/// 3, 5, 7, 9, la bombe à la 4, le gun à la 6, les jambes aux 8 et 10, le pod à la 11
/// (`EndRoboSegVals…`) `[CRA][code lu]`.
pub fn dirt_spot_tiers(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
    loadout: &crate::Loadout,
) -> Result<[i32; 12], AssetError> {
    use hadron_formats::PartFamily;
    let levels = |family: PartFamily, name: &String| -> Result<Vec<u8>, AssetError> {
        let index = crate::part_index(rom, family, name)
            .ok_or_else(|| AssetError::NotInCatalog(name.clone()))?;
        Ok(game.part_dirt(family, index).levels)
    };
    let body = levels(PartFamily::Body, &loadout.body)?;
    let gun = levels(PartFamily::Gun, &loadout.gun)?[0];
    let bomb = levels(PartFamily::Bomb, &loadout.bomb)?[0];
    let pod = levels(PartFamily::Pod, &loadout.pod)?[0];
    let legs = levels(PartFamily::Legs, &loadout.legs)?;
    let dirt = crate::DirtLevels {
        body: std::array::from_fn(|k| body[k]),
        gun,
        bomb,
        pod,
        legs: [legs[0], legs[1]],
    };
    Ok(spot_levels(&dirt).map(|level| i32::from(level).clamp(1, 4) - 1))
}

/// Les niveaux des 12 taches (segments) d'après ceux des pièces : le niveau k du corps va à
/// la tache `BODY_SPOTS[k]` (`[CRA][CONFIRMÉ EXP-067 G5 c : la partie écrite, G5 d6 : la
/// silhouette après le polissage]`), la bombe à la 4, le gun à la 6, les jambes aux 8 et 10, le
/// pod à la 11.
pub fn spot_levels(dirt: &crate::DirtLevels) -> [u8; 12] {
    let mut spots = [1; 12];
    for (k, &spot) in hadron_sim::garage::polish::BODY_SPOTS.iter().enumerate() {
        spots[spot] = dirt.body[k];
    }
    spots[4] = dirt.bomb;
    spots[6] = dirt.gun;
    spots[8] = dirt.legs[0];
    spots[10] = dirt.legs[1];
    spots[11] = dirt.pod;
    spots
}

/// Les textes du haut du menu (`GarageTopDraw…`) `[CRA][code lu]` : la police du système de
/// texte, les intitulés de `msg_system` (*View Diorama* `0xB9`, *Pose Robo* `0x9E`, *Change
/// Diorama* `0x9F`, *Polish Robo* `0xA0`, *Load Garage Data* `0xA1`, *Save Garage Data* `0xA2`,
/// *Back* `0xA4`), le nom affiché des cinq pièces portées et du diorama (`parts_name`).
#[derive(Clone, Debug)]
pub struct GarageTexts {
    pub font: hadron_formats::Font,
    pub dio: [String; 3],
    pub polish: String,
    pub data: [String; 2],
    pub back: String,
    pub parts: [String; 5],
    pub diorama: String,
}

/// Les textes du haut du menu, pour l'équipement `loadout` et le diorama `diorama` (sa fiche,
/// 6ᵉ case de la fiche d'équipement : `DIO00_2`).
pub fn load_garage_texts(
    rom: &Rom,
    loadout: &crate::Loadout,
    diorama: &str,
) -> Result<GarageTexts, AssetError> {
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let path = crate::background::END_FONT.to_owned();
    let font = hadron_formats::read_font(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let path = "msg/msg_system.cbmg".to_owned();
    let messages =
        hadron_formats::read_messages(&plain_file(rom, &path)?).map_err(invalid(path))?;
    let text = |i: usize| messages.get(i).map(|m| m.text.clone()).unwrap_or_default();
    use hadron_formats::PartFamily;
    let name = |family: PartFamily, sheet: &str| -> Result<String, AssetError> {
        catalog_name(rom, crate::saved::catalog(family), sheet)
    };
    Ok(GarageTexts {
        font,
        dio: [0xB9, 0x9E, 0x9F].map(text),
        polish: text(0xA0),
        data: [0xA1, 0xA2].map(text),
        back: text(0xA4),
        parts: [
            name(PartFamily::Body, &loadout.body)?,
            name(PartFamily::Gun, &loadout.gun)?,
            name(PartFamily::Bomb, &loadout.bomb)?,
            name(PartFamily::Pod, &loadout.pod)?,
            name(PartFamily::Legs, &loadout.legs)?,
        ],
        diorama: catalog_name(rom, DIORAMA_CATALOG, diorama)?,
    })
}

/// Le catalogue des dioramas dans le programme ARM9 : l'adresse du nom de sa première ligne et
/// son nombre de lignes (62 ; lignes de 20 octets : groupe en −4, nom, n° du nom dans
/// `parts_name` en +4) `[CRA][lu dans la ROM, EXP-067 G1 d]`.
const DIORAMA_CATALOG: (u32, usize) = (0x020C_2A70, 62);

/// Le nom affiché de la ligne `sheet` d'un catalogue (adresse du nom de sa première ligne,
/// nombre de lignes) : `SP_07` → *Ray Mk II*, `DIO00_2` → *Wire Frame* (`PartInfoGetByName`) ;
/// vide si elle n'y est pas.
fn catalog_name(rom: &Rom, catalog: (u32, usize), sheet: &str) -> Result<String, AssetError> {
    use crate::saved::{arm9_text, arm9_word};
    let messages = hadron_formats::read_messages(&plain_file(rom, crate::PARTS_NAME_FILE)?)
        .map_err(|source| AssetError::Format {
            path: crate::PARTS_NAME_FILE.to_owned(),
            source,
        })?;
    let (names, count) = catalog;
    Ok((0..count as u32)
        .map(|k| names + 20 * k)
        .find(|&at| arm9_word(rom, at).and_then(|a| arm9_text(rom, a)) == Some(sheet))
        .and_then(|at| arm9_word(rom, at + 4))
        .and_then(|id| messages.get(id as usize))
        .map(|m| m.text.clone())
        .unwrap_or_default())
}

/// Les fiches des dioramas (`perform/diorama/<…>`), dans l'ordre de leur catalogue.
pub fn diorama_files(rom: &Rom) -> Vec<String> {
    use crate::saved::{DIORAMA_CATALOG, arm9_text, arm9_word};
    let (names, count) = DIORAMA_CATALOG;
    (0..count as u32)
        .map(|k| {
            arm9_word(rom, names + 20 * k)
                .and_then(|a| arm9_text(rom, a))
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

/// Les noms montrés des dioramas, dans l'ordre de leur catalogue (`msg/parts_name`).
pub fn diorama_names(rom: &Rom) -> Result<Vec<String>, AssetError> {
    use crate::saved::{DIORAMA_CATALOG, arm9_word};
    let messages = hadron_formats::read_messages(&plain_file(rom, crate::PARTS_NAME_FILE)?)
        .map_err(|source| AssetError::Format {
            path: crate::PARTS_NAME_FILE.to_owned(),
            source,
        })?;
    let (names, count) = DIORAMA_CATALOG;
    Ok((0..count as u32)
        .map(|k| {
            arm9_word(rom, names + 20 * k + 4)
                .and_then(|id| messages.get(id as usize))
                .map(|m| m.text.clone())
                .unwrap_or_default()
        })
        .collect())
}

/// Le fond de l'écran du bas (BG1 du moteur A) : celui du diorama porté (`DioramaBgLoad` : sa
/// fiche `perform/diorama/<diorama>.bin` nomme le fond en `+0x10`, archive
/// `diorama/<fond>.lz` : tuiles en 0, `0x100` octets de palette en 0, carte en `0xE800`), et la
/// seconde moitié de la palette des fonds du bas (`bg_m.NCLR` de `garage/top/bg.lz`, `0x100`
/// octets dès `0x100`, `GarageTopBgLoadPalettes`) `[CRA][code lu ; CONFIRMÉ EXP-067]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageBottomArt {
    pub back_tiles: Vec<u8>,
    pub back_map: Vec<u8>,
    pub back_palette: Vec<u8>,
    pub menu_palette: Vec<u8>,
}

impl GarageBottomArt {
    /// Pose le fond : `bg_a` (fonds du moteur A), `palette_a` (palette de ses fonds).
    pub fn place(&self, bg_a: &mut [u8], palette_a: &mut [u8]) {
        self.place_back(bg_a, palette_a);
        palette_a[0x100..0x200].copy_from_slice(&self.menu_palette[0x100..0x200]);
    }

    /// Le fond du diorama seul (`DioramaBgLoad`) : tuiles, carte, première moitié de la
    /// palette des fonds ; la seconde moitié (la plaque d'une liste, le menu) n'est pas touchée.
    pub fn place_back(&self, bg_a: &mut [u8], palette_a: &mut [u8]) {
        bg_a[..self.back_tiles.len()].copy_from_slice(&self.back_tiles);
        bg_a[0xE800..0xE800 + self.back_map.len()].copy_from_slice(&self.back_map);
        palette_a[..0x100].copy_from_slice(&self.back_palette[..0x100]);
    }
}

/// Les sons d'ambiance des maquettes des fiches `files` (`perform/diorama/<fiche>.bin`), dans
/// leur ordre ; aucun pour une fiche sans nom de son ni première animation, ou si l'archive son
/// ne se lit pas.
pub fn diorama_ambients<'a>(
    rom: &Rom,
    files: impl Iterator<Item = &'a str>,
) -> Vec<Option<hadron_sim::part_view::Ambient>> {
    let library = plain_file(rom, "music/sound_data.sdat")
        .ok()
        .and_then(|sdat| hadron_audio::nitro::Library::new(sdat.into()).ok());
    files
        .map(|file| library.as_ref().and_then(|l| diorama_ambient(rom, l, file)))
        .collect()
}

/// Les sons d'ambiance de la maquette de la fiche `file` (`MenuModelSoundCuesStep`)
/// `[CRA][code lu]` : pour chaque voie, l'archive (`+0x90`, mots de 16 bits : 0 → archive 3,
/// 1 → 0, 2 → 1, 3 → 2, 4 → 4, sinon 3), le nom (`+0x94`, `+0xA4`) cherché dans cette archive
/// et dans l'archive 3, les images de départ (`+0xB4 + 0x60 × voie`) et d'arrêt
/// (`+0x174 + 0x40 × voie`) ; la longueur de la première animation (`dio.nsbca` de l'archive
/// `diorama/<modèle>.lz`, le modèle nommé en tête de la fiche).
fn diorama_ambient(
    rom: &Rom,
    library: &hadron_audio::nitro::Library,
    file: &str,
) -> Option<hadron_sim::part_view::Ambient> {
    use hadron_sim::part_view::{Ambient, AmbientVoice};
    let sheet = plain_file(rom, &format!("perform/diorama/{file}.bin")).ok()?;
    let half = |at: usize| i16::from_le_bytes([sheet[at], sheet[at + 1]]);
    let names = [diorama_text(&sheet, 0x94), diorama_text(&sheet, 0xA4)];
    if names.iter().all(String::is_empty) {
        return None;
    }
    let model = diorama_text(&sheet, 0);
    let anim = plain_file(rom, &format!("diorama/{model}.lz/dio.nsbca")).ok()?;
    let first = hadron_formats::read_animations(&anim)
        .ok()?
        .into_iter()
        .next()?;
    let voices = std::array::from_fn(|v| {
        let arc = match half(0x90 + 2 * v) {
            1 => 0,
            2 => 1,
            3 => 2,
            4 => 4,
            _ => 3,
        };
        let name = &names[v];
        let find = |arc: u16| (!name.is_empty()).then(|| library.archived_index_by_name(arc, name));
        AmbientVoice {
            arc,
            index: find(u16::from(arc)).flatten(),
            stop_index: find(3).flatten(),
            starts: std::array::from_fn(|k| half(0xB4 + 0x60 * v + 2 * k)),
            stops: std::array::from_fn(|k| half(0x174 + 0x40 * v + 2 * k)),
        }
    });
    Some(Ambient {
        voices,
        length: i32::from(first.frame_count) << 12,
    })
}

/// Le texte de la fiche de diorama `sheet` (16 octets dès `at`, coupé au premier nul).
fn diorama_text(sheet: &[u8], at: usize) -> String {
    sheet
        .get(at..at + 16)
        .unwrap_or(&[])
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect()
}

/// La musique de la maquette du diorama `diorama` (`DIO00_2`, `DIO_BRUSH`…) : le nom écrit en
/// `+0x80` de sa fiche, que `MenuModelSetMode(0)` passe à `PlaySoundA` (`STOP`, `SEQ_GARAGE1`,
/// vide pour `DIO_PARTS`) `[CRA][code lu]`.
pub fn diorama_music(rom: &Rom, diorama: &str) -> Result<String, AssetError> {
    let sheet = plain_file(rom, &format!("perform/diorama/{diorama}.bin"))?;
    Ok(diorama_text(&sheet, 0x80))
}

/// Le fond du bas pour le diorama `diorama` (sa fiche : `DIO00_2`).
pub fn load_garage_bottom(rom: &Rom, diorama: &str) -> Result<GarageBottomArt, AssetError> {
    let sheet = plain_file(rom, &format!("perform/diorama/{diorama}.bin"))?;
    let back = diorama_text(&sheet, 0x10);
    let invalid = |path: String| move |source| AssetError::Format { path, source };
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("diorama/{back}.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let (path, bytes) = get("char.NCGR")?;
    let back_tiles = read_tiles(&bytes).map_err(invalid(path))?.data;
    let (path, bytes) = get("scr.NSCR")?;
    let back_map = read_screen(&bytes)
        .map_err(invalid(path))?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    let colors = |path: String, bytes: Vec<u8>| -> Result<Vec<u8>, AssetError> {
        Ok(read_palette(&bytes)
            .map_err(invalid(path))?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let (path, bytes) = get("plt.NCLR")?;
    let back_palette = colors(path, bytes)?;
    let (path, bytes) = file(rom, "bg_m.NCLR")?;
    let menu_palette = colors(path, bytes)?;
    Ok(GarageBottomArt {
        back_tiles,
        back_map,
        back_palette,
        menu_palette,
    })
}

/// Les modèles de remplacement montrés pour une pièce « ??? » (`HubSceneSwapShownPart`,
/// textes `0x020B6C80` à `0x020B6CA0`) : le Robo d'exposition et les pièces vides.
pub const PLACEHOLDERS: [&str; 5] = ["SP_05", "gun999", "bomb999", "pod999", "leg999"];

/// Les tailles compressées du modèle « hi » de la fiche `sheet` et de son archive de salissure
/// (`dirt_archive_path` ; 0 si absente).
fn hi_sizes(rom: &Rom, slot: usize, sheet: &str) -> Result<(u32, u32, u32), AssetError> {
    use crate::PartKind;
    let path = match slot {
        0 => crate::hi_body_model_path(rom, sheet)?,
        1 => crate::hi_part_model_path(rom, PartKind::Gun, sheet)?,
        2 => crate::hi_part_model_path(rom, PartKind::Bomb, sheet)?,
        3 => crate::hi_part_model_path(rom, PartKind::Pod, sheet)?,
        _ => crate::hi_part_model_path(rom, PartKind::Legs, sheet)?,
    };
    let size = |p: &str| rom.file(p).map_or(0, |f| f.data.len() as u32);
    let archive = crate::dirt_archive_path(&path);
    Ok((size(&path), size(&archive), dirt_vram(rom, &archive)))
}

/// Les octets des grosses copies vers la VRAM d'une pièce au chargement de ses couleurs
/// (`EndRoboQueuePartLevelTexture`) : pour chaque texture de son archive de salissure (la
/// variante propre, `tex_X.ntft`), ses texels et 512 octets de palette ; 0 sans archive.
fn dirt_vram(rom: &Rom, archive: &str) -> u32 {
    let Ok(bytes) = crate::plain_file(rom, archive) else {
        return 0;
    };
    let Ok(narc) = hadron_rom::Narc::from_bytes(bytes) else {
        return 0;
    };
    narc.files()
        .filter(|f| {
            f.path.ends_with(".ntft")
                && !["_d1.", "_d2.", "_d3."].iter().any(|d| f.path.contains(d))
        })
        .map(|f| f.data.len() as u32 + 0x200)
        .sum()
}

/// Les pièces du Garage (*Customize*, EXP-067 G2) : pour chaque genre, son catalogue du
/// programme (fiches de `0x14` octets : groupe, fichier, nom, description, attributs `+0x10`),
/// les drapeaux de possession de la partie `game`, la taille du modèle de chaque ligne ; la
/// ligne portée par `loadout` ; les modèles de remplacement.
pub fn garage_parts(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
    loadout: &crate::Loadout,
) -> Result<hadron_sim::garage::Parts, AssetError> {
    use hadron_formats::PartFamily;
    use hadron_sim::garage::customize::{CatalogLine, SLOT_GENRES, SlotCatalog};
    let names = [
        &loadout.body,
        &loadout.gun,
        &loadout.bomb,
        &loadout.pod,
        &loadout.legs,
    ];
    let mut parts = hadron_sim::garage::Parts::default();
    for (slot, family) in PartFamily::ALL.into_iter().enumerate() {
        let (table, count) = crate::saved::catalog(family);
        let flags = crate::part_flags(game, SLOT_GENRES[slot]);
        let word = |at: u32| crate::saved::arm9_word(rom, at).unwrap_or(0);
        let mut lines = Vec::with_capacity(count);
        for k in 0..count {
            let at = table - 4 + 20 * k as u32;
            let file = crate::saved::arm9_text(rom, word(at + 4)).unwrap_or("");
            // Une ligne sans modèle lisible n'est jamais montrée possédée : tailles 0.
            let (size, dirt, vram) = hi_sizes(rom, slot, file).unwrap_or((0, 0, 0));
            // Un corps sans fiche lisible n'est jamais montré possédé : taille 0.
            let body_size = if slot == 0 {
                crate::load_body_size(rom, &crate::training::body_sheet(file)).unwrap_or(0)
            } else {
                0
            };
            lines.push(CatalogLine {
                group: word(at),
                flags: flags.get(k).copied().unwrap_or(0),
                attr: word(at + 0x10),
                size,
                dirt,
                vram,
                body_size,
                file: file.to_owned(),
                tier: i32::from(game.part_dirt_overall(family, k)).clamp(1, 4) - 1,
                levels: game.part_dirt(family, k).levels,
                polish: if slot == 0 {
                    polish_sheet(rom, file)
                } else {
                    None
                },
                forbidden: false,
            });
        }
        parts.catalogs[slot] = SlotCatalog { lines };
        parts.equipped[slot] = crate::part_index(rom, family, names[slot])
            .ok_or_else(|| AssetError::NotInCatalog(names[slot].clone()))?;
        // Une pièce « ??? » ne lit aucune archive de salissure : `Dirt` et `Tex` d'un corps
        // « ??? » finissent chacun en un tour `[CRA][CONFIRMÉ EXP-067 G2 d5d]`.
        parts.placeholders[slot] = (hi_sizes(rom, slot, PLACEHOLDERS[slot])?.0, 0);
    }
    // Les pièces de base de *POSE* (`0x02115F2C` à `0x02115F44`) : factices comme les « ??? »
    // (`HiRobo + 0x2BD8`…), elles ne lisent aucune archive de salissure.
    for (k, sheet) in ["gun998", "bomb998", "pod998", "leg998"]
        .into_iter()
        .enumerate()
    {
        parts.base_parts[k] = (hi_sizes(rom, k + 1, sheet)?.0, 0);
    }
    parts.placeholder_body_size =
        crate::load_body_size(rom, &crate::training::body_sheet(PLACEHOLDERS[0]))?;
    // Les dioramas (catégorie 13) : groupe en `-4` du nom, comme les pièces ; le porté nommé
    // dans la fiche d'équipement 0 (`+0x2C`).
    {
        use hadron_sim::garage::customize::{CatalogLine, SlotCatalog};
        let (table, count) = crate::saved::DIORAMA_CATALOG;
        let flags = crate::part_flags(game, 13);
        let word = |at: u32| crate::saved::arm9_word(rom, at).unwrap_or(0);
        let lines = (0..count)
            .map(|k| {
                let at = table + 20 * k as u32;
                CatalogLine {
                    group: word(at - 4),
                    flags: flags.get(k).copied().unwrap_or(0),
                    attr: word(at + 0xC),
                    file: crate::saved::arm9_text(rom, word(at))
                        .unwrap_or("")
                        .to_owned(),
                    ..CatalogLine::default()
                }
            })
            .collect::<Vec<_>>();
        let worn = game.bytes(LOADOUT_AT + 0x2C, 8);
        let worn: String = worn
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| char::from(b))
            .collect();
        parts.diorama = lines.iter().position(|l| l.file == worn).unwrap_or(0);
        parts.diorama_frames = lines
            .iter()
            .map(|l| {
                let sheet = crate::plain_file(rom, &format!("perform/diorama/{}.bin", l.file));
                let w = |b: &[u8], at: usize| {
                    b.get(at..at + 4)
                        .map_or(0, |v| i32::from_le_bytes(v.try_into().unwrap()))
                };
                sheet.map_or((0, 0), |b| (w(&b, 0x1F4), w(&b, 0x1F8)))
            })
            .collect();
        parts.diorama_counts = game
            .bytes(crate::saved::DIORAMA_FLAGS + lines.len(), lines.len())
            .to_vec();
        parts.ambients = diorama_ambients(rom, lines.iter().map(|l| l.file.as_str()));
        parts.dioramas = SlotCatalog { lines };
    }
    // Les 8 tiroirs (fiches d'équipement 1 à 8) et leurs noms (`+0x2D78`, 25 octets chacun)
    // `[CRA][code lu ; CONFIRMÉ EXP-067 G4 a]`.
    for k in 0..parts.drawers.len() {
        let drawer = &mut parts.drawers[k];
        let names = game.loadout_names(k + 1);
        for (slot, family) in PartFamily::ALL.into_iter().enumerate() {
            drawer[slot] = crate::part_index(rom, family, &names[slot])
                .ok_or_else(|| AssetError::NotInCatalog(names[slot].clone()))?;
        }
        parts
            .drawer_decors
            .push(decor(game, k + 1, &parts.dioramas));
        let name = game.bytes(0x2D78 + 25 * k, 25);
        parts.drawer_names[k] = name.iter().copied().take_while(|&b| b != 0).collect();
    }
    parts.rename = rename_tables(rom)?;
    // *Polish Robo* (G5) : les chiffons (objets ITM04 à ITM06 : compteurs du bloc de partie en
    // `+0xA5 + 0x1E + ligne`), l'usure du *Super* (`+0x2E84`), les règles de `cmn001`
    // `[CRA][code lu ; CONFIRMÉ EXP-067 G5 a]`.
    for (k, item) in ["ITM04", "ITM05", "ITM06"].into_iter().enumerate() {
        parts.cloths[k] = crate::saved::catalog_line(rom, 0xE, item).map_or(0, |line| {
            i32::from(game.bytes(0xA5 + 0x1E + line, 1)[0] as i8)
        });
    }
    let w = game.bytes(0x2E84, 4);
    parts.wear = i32::from_le_bytes([w[0], w[1], w[2], w[3]]);
    parts.polish_rules = polish_rules(rom)?;
    Ok(parts)
}

/// Ce que l'établi lit dans `cmn001` : le seuil du mouvement (`+0x640`), la vie du *Super*
/// (`+0x644`), les quantités des trois chiffons (`+0x660` à `+0x668`) `[CRA][code lu]`.
pub fn polish_rules(rom: &Rom) -> Result<hadron_sim::garage::polish::Rules, AssetError> {
    let b = crate::plain_file(rom, crate::COMMON_FILE)?;
    let word = |at: usize| i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    Ok(hadron_sim::garage::polish::Rules {
        move_threshold: word(0x640),
        super_life: word(0x644),
        amounts: [word(0x660), word(0x664), word(0x668)],
    })
}

/// Ce que l'établi lit dans la fiche `perform/body` d'un corps : le genre de sa table des
/// segments (`+0x20`), les pas des seuils (`+0x40`, `+0x3E` … `+0x34`), les tailles des
/// rectangles de ses 8 groupes de taches (`+0x64` …) `[CRA][code lu ; CONFIRMÉ EXP-067 G5]`.
pub fn polish_sheet(rom: &Rom, body: &str) -> Option<hadron_sim::garage::polish::BodySheet> {
    let b = crate::plain_file(rom, &crate::training::body_sheet(body)).ok()?;
    let short =
        |at: usize| -> Option<i16> { Some(i16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])) };
    Some(hadron_sim::garage::polish::BodySheet {
        kind: short(0x20)?,
        steps: {
            let mut steps = [0; 7];
            for (k, step) in steps.iter_mut().enumerate() {
                *step = i32::from(short(0x40 - 2 * k)?);
            }
            steps
        },
        sizes: {
            let mut sizes = [(0, 0); 8];
            for (g, size) in sizes.iter_mut().enumerate() {
                *size = (short(0x64 + 4 * g)?, short(0x66 + 4 * g)?);
            }
            sizes
        },
    })
}

/// Les fiches d'équipement du bloc de partie : la n° `set` (0 le Robo porté, 1 à 8 les tiroirs)
/// en `0xB28 + 0x3D0 × set`, ses cinq noms de pièces dès `+4` (8 octets chacun) ; les noms des
/// tiroirs en `0x2D78` (25 octets chacun) `[CRA][code lu ; CONFIRMÉ EXP-067 G4 a]`.
const LOADOUT_AT: usize = 0xB28;
/// La saleté de toutes les pièces dans le bloc de partie (`ModePartRecordsGet`).
pub const DIRT_RECORDS: std::ops::Range<usize> = 0x220..0xB18;
const LOADOUT_SIZE: usize = 0x3D0;
pub(crate) const DRAWER_NAMES_AT: usize = 0x2D78;
pub(crate) const DRAWER_NAME_SIZE: usize = 25;

/// Les six noms des fiches des démos du Garage (`LoadoutRecordInitDemo` : 8 octets chacun,
/// corps, gun, bombe, pod, jambes, diorama ; la démo 1 `0x30` plus loin) `[CRA][code lu]`.
const DEMO_NAMES: u32 = 0x020B_BDC4;

/// La fiche d'équipement de la démo du Garage n° `demo` (0 : `grg01`, 1 : `grg02`), telle que
/// `UpperLoopStateGarageBySeries` la remplit `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` :
/// `SaveLoadoutRecordInitDefault` (tout à zéro ; `+0x40` la hauteur de `garage/ofs000.bin`,
/// `+0x48` la pose de `garage/pose000.bin`, `+0x3B8` l'œil par défaut de la caméra), puis les
/// six noms de la démo dès `+4` (`LoadoutRecordInitDemo`).
pub fn demo_loadout(rom: &Rom, demo: usize) -> Result<Vec<u8>, AssetError> {
    let mut names = Vec::new();
    for k in 0..6 {
        let at = DEMO_NAMES + 0x30 * demo as u32 + 8 * k as u32;
        let name = crate::saved::arm9_text(rom, at)
            .ok_or_else(|| AssetError::MissingFile(format!("démo du Garage {demo}, nom {k}")))?;
        names.push(name);
    }
    default_loadout(rom, &names)
}

/// Une fiche d'équipement de `SaveLoadoutRecordInitDefault` : tout à zéro, les six noms
/// `names` (corps, gun, bombe, pod, jambes, diorama ; au plus 7 lettres) dès `+4`, `+0x40` la
/// hauteur de `garage/ofs000.bin`, `+0x48` la pose de `garage/pose000.bin`, `+0x3B8` l'œil par
/// défaut de la caméra `[CRA][code lu]`.
pub fn default_loadout(rom: &Rom, names: &[&str]) -> Result<Vec<u8>, AssetError> {
    let mut record = vec![0u8; LOADOUT_SIZE];
    for (k, name) in names.iter().enumerate() {
        let n = name.len().min(7);
        record[4 + 8 * k..4 + 8 * k + n].copy_from_slice(&name.as_bytes()[..n]);
    }
    let ofs = plain_file(rom, "garage/ofs000.bin")?;
    let pose = plain_file(rom, "garage/pose000.bin")?;
    let short = |path: &str, len: usize| AssetError::Format {
        path: path.to_owned(),
        source: hadron_formats::FormatError::WrongSize {
            expected: len,
            found: 0,
        },
    };
    record[0x40..0x44].copy_from_slice(ofs.get(4..8).ok_or_else(|| short("garage/ofs000.bin", 8))?);
    record[0x48..0x48 + 0x370].copy_from_slice(
        pose.get(..0x370)
            .ok_or_else(|| short("garage/pose000.bin", 0x370))?,
    );
    // `ViewCamDefaultEye` : (0, 10, 37) en fx32.
    for (k, v) in [0i32, 0xA000, 0x25000].into_iter().enumerate() {
        record[0x3B8 + 4 * k..0x3BC + 4 * k].copy_from_slice(&v.to_le_bytes());
    }
    Ok(record)
}

/// La partie que voit une démo du Garage : `block` (0x56B8 octets) dont la fiche 0 (le Robo
/// porté) est remplacée par `record` ; la possession, la saleté et le reste sont ceux de la
/// partie chargée.
pub fn with_demo_loadout(block: &[u8], record: &[u8]) -> Vec<u8> {
    let mut out = block.to_vec();
    out[LOADOUT_AT..LOADOUT_AT + LOADOUT_SIZE].copy_from_slice(record);
    out
}

/// Range dans le bloc de partie `block` (0x56B8 octets) ce que le Garage a changé : chaque
/// tiroir rangé (`GarageFadeEndSaveSlot` : ses pièces et son décor), les noms des tiroirs, et les
/// pièces du Robo porté (la fiche 0, écrite à la sortie du Garage).
pub fn store_garage(block: &mut [u8], parts: &hadron_sim::garage::Parts) {
    let names_of = |block: &mut [u8], set: usize, lines: &[usize; 5]| {
        for (slot, &line) in lines.iter().enumerate() {
            let at = LOADOUT_AT + LOADOUT_SIZE * set + 4 + 8 * slot;
            let file = parts.catalogs[slot].lines[line].file.as_bytes();
            // Au plus 7 lettres : le `00` final reste.
            let n = file.len().min(7);
            block[at..at + 8].fill(0);
            block[at..at + n].copy_from_slice(&file[..n]);
        }
    };
    for (k, lines) in parts.drawers.iter().enumerate() {
        if parts.stored[k] {
            names_of(block, k + 1, lines);
            if let Some(d) = parts.drawer_decors.get(k) {
                store_decor(block, k + 1, d, &parts.dioramas);
            }
        }
        let at = DRAWER_NAMES_AT + DRAWER_NAME_SIZE * k;
        let name = &parts.drawer_names[k];
        let n = name.len().min(DRAWER_NAME_SIZE - 1);
        block[at..at + DRAWER_NAME_SIZE].fill(0);
        block[at..at + n].copy_from_slice(&name[..n]);
    }
    names_of(block, 0, &parts.equipped);
}

/// Les règles de la saleté de la partie (`cmn001` : paliers des niveaux), pour l'écriture de
/// *Polish Robo*.
pub fn save_dirt_rules(rom: &Rom) -> Result<hadron_sim::dirt::DirtRules, AssetError> {
    let common: hadron_formats::Common =
        crate::tuning::read_sheet(rom, crate::COMMON_FILE, hadron_formats::COMMON_SIZE)?;
    Ok(crate::tuning::dirt_rules(&common))
}

/// `DirtRecomputePart` sur la fiche de corps en `at` (bloc de partie) : le genre du corps
/// recopie des compteurs (1 : `+4` → `+2` ; 2 : `+0xA` → `+0xC` et `+0xE`), puis les 7 niveaux
/// et leur moyenne `[CRA][code lu ; CONFIRMÉ EXP-067 G5 c]`.
fn recompute_body(block: &mut [u8], at: usize, rules: &hadron_sim::dirt::DirtRules) {
    match block[at] {
        1 => block.copy_within(at + 4..at + 6, at + 2),
        2 => {
            block.copy_within(at + 0xA..at + 0xC, at + 0xC);
            block.copy_within(at + 0xA..at + 0xC, at + 0xE);
        }
        _ => {}
    }
    let mut sum: i8 = 0;
    for k in 0..7 {
        let l = dirt_level(block, at + 2 + 2 * k, rules);
        block[at + 0x10 + k] = l;
        sum = sum.wrapping_add(l as i8);
    }
    block[at + 0x17] = (sum / 7) as u8;
}

/// Un pistolet, une bombe ou un pod : le niveau de son compteur recopié deux fois.
fn recompute_single(block: &mut [u8], at: usize, rules: &hadron_sim::dirt::DirtRules) {
    let l = dirt_level(block, at, rules);
    block[at + 2] = l;
    block[at + 3] = l;
}

/// Des jambes : les niveaux de leurs deux compteurs et leur moyenne.
fn recompute_legs(block: &mut [u8], at: usize, rules: &hadron_sim::dirt::DirtRules) {
    let (a, b) = (
        dirt_level(block, at, rules),
        dirt_level(block, at + 2, rules),
    );
    block[at + 4] = a;
    block[at + 5] = b;
    block[at + 6] = ((a as i8 + b as i8) / 2) as u8;
}

fn dirt_level(block: &[u8], at: usize, rules: &hadron_sim::dirt::DirtRules) -> u8 {
    rules.level(u16::from_le_bytes([block[at], block[at + 1]])) as u8
}

/// `DirtSetLevelByPartName(genre, « ALL », level)` pour les cinq familles (`PartDirt` mode 1),
/// dans le bloc de partie `block` `[CRA][code lu ; EXP-073]` : chaque ligne du catalogue,
/// possédée ou non, ses compteurs au bas du niveau (`DirtLevelFloor`), puis ses niveaux
/// recalculés ; les corps `MG_01` et `FV_02` prennent le genre 1, `SP_03` le genre 2
/// (`DirtSetBodyLevel`).
pub fn store_dirt_level(
    rom: &Rom,
    block: &mut [u8],
    rules: &hadron_sim::dirt::DirtRules,
    level: i32,
) {
    use hadron_formats::PartFamily;
    let floor = (rules.floor(level) as u16).to_le_bytes();
    let lines = |f| crate::saved::catalog(f).1;
    let special = [("MG_01", 1), ("FV_02", 1), ("SP_03", 2)]
        .map(|(n, g)| (crate::part_index(rom, PartFamily::Body, n), g));
    for line in 0..lines(PartFamily::Body) {
        let at = 0x220 + 0x18 * line;
        for &(index, genre) in &special {
            if index == Some(line) {
                block[at] = genre;
            }
        }
        for k in 0..7 {
            block[at + 2 + 2 * k..at + 4 + 2 * k].copy_from_slice(&floor);
        }
        recompute_body(block, at, rules);
    }
    for (family, start) in [
        (PartFamily::Gun, 0x790),
        (PartFamily::Bomb, 0x88C),
        (PartFamily::Pod, 0x960),
    ] {
        for line in 0..lines(family) {
            let at = start + 4 * line;
            block[at..at + 2].copy_from_slice(&floor);
            recompute_single(block, at, rules);
        }
    }
    for line in 0..lines(PartFamily::Legs) {
        let at = 0xA40 + 8 * line;
        block[at..at + 2].copy_from_slice(&floor);
        block[at + 2..at + 4].copy_from_slice(&floor);
        recompute_legs(block, at, rules);
    }
}

/// `PartRecordsResetDirt(0)` sur une copie `block` du bloc de partie `[CRA][code lu]` : la table
/// des fiches de pièces effacée (`PartRecordsClear` : `0x8F8` octets depuis `+0x220`), puis
/// chaque pièce au niveau 1, propre.
///
/// Image : un jeu de pièces sorti de la boîte. Les modes de jeu qui ne salissent pas la partie
/// (le rêve, l'arcade…) en reçoivent un à leur mise en place (`GameModeSetupStartState`), dans
/// leur table à part.
pub fn reset_dirt(rom: &Rom, block: &mut [u8]) -> Result<(), AssetError> {
    let rules = save_dirt_rules(rom)?;
    block[DIRT_RECORDS].fill(0);
    store_dirt_level(rom, block, &rules, 1);
    Ok(())
}

/// Les lignes du catalogue des objets des trois chiffons (ITM04 à ITM06).
pub fn cloth_lines(rom: &Rom) -> [usize; 3] {
    ["ITM04", "ITM05", "ITM06"].map(|n| crate::saved::catalog_line(rom, 0xE, n).unwrap_or(0))
}

/// Ce qu'une sortie de *Polish Robo* écrit dans le bloc de partie `block`
/// (`BrushScreenWriteDirt`, `BrushResultApplyCloths`) `[CRA][code lu ; CONFIRMÉ EXP-067 G5 c]` :
/// - chaque tache touchée : le compteur de sa pièce au bas de son niveau (`SegmentCounterToSave`,
///   `DirtLevelFloor`), corps taches 0 1 3 5 2 7 9 → `+2` à `+0xE`, gun 6, bombe 4, pod 11 →
///   `+0`, jambes 8 et 10 → `+0` et `+2` ;
/// - les niveaux des cinq cases recalculés (`DirtRecomputePart` : le genre du corps recopie
///   des compteurs, 7 niveaux et leur moyenne ; jambes : 2 niveaux et leur moyenne ; sinon un
///   niveau recopié) ;
/// - les objets ITM04 à ITM06 (compteurs `+0xA5 + 0x1E + ligne`, bornés à 0 et 99 ; un objet
///   qui change de nombre lève ses bits 0 et 1 s'il en reste, les baisse sinon) ;
/// - l'usure du *Super* (mot `+0x2E84`).
pub fn store_polish(
    block: &mut [u8],
    rules: &hadron_sim::dirt::DirtRules,
    write: &hadron_sim::garage::PolishWrite,
    cloth_lines: [usize; 3],
) {
    use hadron_sim::garage::polish::BODY_SPOTS;
    let put = |b: &mut [u8], at: usize, v: u16| b[at..at + 2].copy_from_slice(&v.to_le_bytes());
    let floor = |spot: usize| rules.floor(write.levels[spot]) as u16;
    let lines = write.lines;
    // Le corps.
    let body = 0x220 + 0x18 * lines[0];
    for (k, &spot) in BODY_SPOTS.iter().enumerate() {
        if write.touched[spot] {
            put(block, body + 2 + 2 * k, floor(spot));
        }
    }
    recompute_body(block, body, rules);
    // Le gun, la bombe, le pod : un compteur, son niveau recopié.
    for (at, spot) in [
        (0x790 + 4 * lines[1], 6),
        (0x88C + 4 * lines[2], 4),
        (0x960 + 4 * lines[3], 11),
    ] {
        if write.touched[spot] {
            put(block, at, floor(spot));
        }
        recompute_single(block, at, rules);
    }
    // Les jambes : deux compteurs, leurs niveaux et leur moyenne.
    let legs = 0xA40 + 8 * lines[4];
    for (k, spot) in [(0, 8), (1, 10)] {
        if write.touched[spot] {
            put(block, legs + 2 * k, floor(spot));
        }
    }
    recompute_legs(block, legs, rules);
    store_cloths(block, write.cloths, write.wear, cloth_lines);
}

/// `BrushResultApplyCloths` : les chiffons *Normal*, *Super*, *Dirty* (`cloths`) et l'usure du
/// *Super* rangés dans la partie (objets ITM04 à ITM06, `cloth_lines`) ; le Garage et le
/// concours de nettoyage `[CRA][code lu ; CONFIRMÉ EXP-067 G5 c, EXP-073 B3]`.
pub fn store_cloths(block: &mut [u8], cloths: [i32; 3], wear: i32, cloth_lines: [usize; 3]) {
    for (k, &line) in cloth_lines.iter().enumerate() {
        let at = 0xA5 + 0x1E + line;
        let new = cloths[k].clamp(0, 99) as u8;
        if block[at] != new {
            block[at] = new;
            if new == 0 {
                block[0xA5 + line] &= !3;
            } else {
                block[0xA5 + line] |= 3;
            }
        }
    }
    block[0x2E84..0x2E88].copy_from_slice(&wear.to_le_bytes());
}

/// Les touches du clavier et les mots interdits (`msg_nameinput`, messages `0` à `0x1C`, octets
/// bruts) `[CRA][code lu : RenameKeysBuild…, RenameBannedWordsLoad]`.
pub fn rename_tables(rom: &Rom) -> Result<hadron_sim::rename::RenameTables, AssetError> {
    let path = "msg/msg_nameinput.cbmg".to_owned();
    let messages = hadron_formats::read_messages(&plain_file(rom, &path)?)
        .map_err(|source| AssetError::Format { path, source })?;
    let rows: Vec<Vec<u8>> = messages.iter().take(0x1D).map(|m| m.raw.clone()).collect();
    Ok(hadron_sim::rename::RenameTables::from_messages(&rows))
}

/// L'archive des fonds de la liste de *Customize* (étiquette GBC, `GarageCusBgCreate`).
pub const GARAGE_CUS_ARCHIVE: &str = "garage/cus/bg.lz";

/// Où le jeu pose les fonds de la liste (moteur B, mode 5) `[CRA][code lu ; CONFIRMÉ EXP-067
/// G2 d]`.
pub mod cus {
    /// `bg0_s` : tuiles en 0, carte en `0xC000` (BG0, texte 256 couleurs).
    pub const BG0_TILES_AT: usize = 0x0000;
    pub const BG0_MAP_AT: usize = 0xC000;
    /// `bg2_s.NCGR` aux tuiles de BG2 (`0x10000`) et de BG3 (`0x1C000`) ; les tuiles de la barre
    /// des onglets `bg2_s_tab` juste après celles de BG2 (`0x10B00`, tuile `0x2C`).
    pub const BG2_TILES_AT: usize = 0x10000;
    pub const BG3_TILES_AT: usize = 0x1C000;
    pub const TAB_TILES_AT: usize = 0x10B00;
    pub const TAB_FIRST_TILE: u16 = 0x2C;
    /// La carte de BG2 (la barre des onglets, refaite par `GarageTabBarRedraw`) et celle de BG3.
    pub const BG2_MAP_AT: usize = 0xD000;
    pub const BG3_MAP_AT: usize = 0xD800;
    /// `bg_s.NCLR` (`0x2000` octets) aux palettes étendues des fonds 0, 2 et 3.
    pub const EXT_PALETTES_AT: [usize; 3] = [0x0000, 0x4000, 0x6000];
}

/// Les fonds de la liste de *Customize*.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageCusArt {
    pub bg0_tiles: Vec<u8>,
    pub bg0_map: Vec<u8>,
    pub bg2_tiles: Vec<u8>,
    /// La carte de BG2 de l'archive, recopiée à chaque redessin de la barre.
    pub bg2_map: Vec<u16>,
    pub bg3_map: Vec<u8>,
    pub tab_tiles: Vec<u8>,
    /// La largeur de la planche de la barre, en tuiles.
    pub tab_width: u16,
    pub palettes: Vec<u8>,
}

impl GarageCusArt {
    /// `GarageCusBgCreate` : les fonds posés (la carte de BG2 viendra avec la barre).
    pub fn place(&self, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        use cus::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, BG0_TILES_AT, &self.bg0_tiles);
        put(bg_vram, BG0_MAP_AT, &self.bg0_map);
        put(bg_vram, BG2_TILES_AT, &self.bg2_tiles);
        put(bg_vram, BG3_TILES_AT, &self.bg2_tiles);
        put(bg_vram, BG3_MAP_AT, &self.bg3_map);
        put(bg_vram, TAB_TILES_AT, &self.tab_tiles);
        for at in EXT_PALETTES_AT {
            put(bg_ext, at, &self.palettes);
        }
    }

    /// `GarageTabBarRedraw` : la carte de BG2 recopiée, toutes ses cases à la palette de
    /// l'onglet courant, puis les onglets (`GarageTabBarDrawTabs`) : `count` onglets, `tab`
    /// le courant (à partir de 1), `palettes` la palette de chacun.
    pub fn tab_bar(&self, count: i32, tab: i32, palettes: &[u16], bg_vram: &mut [u8]) {
        let mut map: Vec<u16> = self.bg2_map.iter().take(0x400).copied().collect();
        map.resize(0x400, 0);
        let current = palettes[(tab - 1) as usize];
        for e in &mut map {
            *e = *e & 0xFFF | current << 12;
        }
        // `GarageTabBarSelectPiece` puis `BgScreenPutTileBlock` : un morceau (0 à 3 : 1 × 2
        // tuiles, colonne `n` ; dès 4 : 4 × 3, dès la tuile 8 + 12 (n − 4)) en (x, 0).
        let w = i32::from(self.tab_width);
        let mut put = |piece: i32, x: i32, palette: u16| {
            let (pw, ph, base) = if piece < 4 {
                (1, 2, piece)
            } else {
                (4, 3, 8 + (piece - 4) * 12)
            };
            for ix in 0..pw {
                for iy in 0..ph {
                    let at = x + ix + iy * 0x20;
                    if (0..0x400).contains(&at) {
                        let tile = (i32::from(cus::TAB_FIRST_TILE) + base + iy * w + ix) as u16;
                        map[at as usize] = (tile & 0x3FF) | palette << 12;
                    }
                }
            }
        };
        put(tab + 3, tab, current);
        if tab > 1 {
            put(0, 1, palettes[0]);
            for i in 1..tab - 1 {
                put(1, i + 1, palettes[i as usize]);
            }
        }
        if tab < count {
            let last = count - tab - 1;
            for i in 0..last {
                put(2, i + tab + 4, palettes[(tab + i) as usize]);
            }
            put(3, last + tab + 4, palettes[(tab + last) as usize]);
        }
        let bytes: Vec<u8> = map.iter().flat_map(|e| e.to_le_bytes()).collect();
        bg_vram[cus::BG2_MAP_AT..cus::BG2_MAP_AT + bytes.len()].copy_from_slice(&bytes);
    }
}

/// Les sprites de la liste (`garage/cus/obj.lz`, `GarageCusObjLoad`) : la banque 16 couleurs
/// (tuiles en `0xD000` des sprites du moteur B, décalage `0x1A0` ; ses 3 premières palettes
/// aux palettes standard des sprites)
/// et la banque 256 couleurs (tuiles en `0x14800`, décalage `0x290` ; palette étendue 0)
/// `[CRA][CONFIRMÉ EXP-067 G2 d]`.
#[derive(Clone, Debug)]
pub struct GarageCusObjArt {
    pub b16: SpriteBank,
    pub b256: SpriteBank,
    pub palette16: Vec<u8>,
    pub palette256: Vec<u8>,
}

impl GarageCusObjArt {
    pub const TILES16_AT: usize = 0xD000;
    pub const TILES256_AT: usize = 0x14800;
    pub const OFFSET16: u16 = 0x1A0;
    pub const OFFSET256: u16 = 0x290;

    /// Pose les tuiles et les palettes (`obj_palette` : la palette standard des sprites du
    /// moteur B, `0x200` octets ; `obj_ext` : ses palettes étendues).
    pub fn place(&self, obj_vram: &mut [u8], obj_palette: &mut [u8], obj_ext: &mut [u8]) {
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(obj_vram, Self::TILES16_AT, &self.b16.tiles);
        put(obj_vram, Self::TILES256_AT, &self.b256.tiles);
        // `GarageCusObjLoadPalettes` : les 3 premières palettes seulement (`0x60` octets).
        put(obj_palette, 0, &self.palette16[..0x60]);
        put(obj_ext, 0, &self.palette256);
    }
}

/// Les sprites de la liste, lus dans l'archive.
pub fn load_garage_cus_obj(rom: &Rom) -> Result<GarageCusObjArt, AssetError> {
    const ARCHIVE: &str = "garage/cus/obj.lz";
    let palette = |stem: &str| -> Result<Vec<u8>, AssetError> {
        let path = format!("{ARCHIVE}/{stem}.NCLR");
        Ok(read_palette(&plain_file(rom, &path)?)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    Ok(GarageCusObjArt {
        b16: sprite_bank_in(rom, ARCHIVE, "obj_s_16")?,
        b256: sprite_bank_in(rom, ARCHIVE, "obj_s_256")?,
        palette16: palette("obj_s_16")?,
        palette256: palette("obj_s_256")?,
    })
}

/// Les fonds de la liste, lus dans l'archive.
pub fn load_garage_cus(rom: &Rom) -> Result<GarageCusArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("{GARAGE_CUS_ARCHIVE}/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let tiles = |name: &str| -> Result<hadron_formats::Tiles, AssetError> {
        let (path, bytes) = get(name)?;
        read_tiles(&bytes).map_err(|source| AssetError::Format { path, source })
    };
    let map = |name: &str| -> Result<Vec<u16>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_screen(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .entries)
    };
    let bytes = |m: Vec<u16>| m.iter().flat_map(|e| e.to_le_bytes()).collect::<Vec<u8>>();
    let (path, nclr) = get("bg_s.NCLR")?;
    let palettes = read_palette(&nclr)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let tab = tiles("bg2_s_tab.NCGR")?;
    Ok(GarageCusArt {
        bg0_tiles: tiles("bg0_s.NCGR")?.data,
        bg0_map: bytes(map("bg0_s.NSCR")?),
        bg2_tiles: tiles("bg2_s.NCGR")?.data,
        bg2_map: map("bg2_s.NSCR")?,
        bg3_map: bytes(map("bg3_s.NSCR")?),
        tab_width: tab.width.unwrap_or(0),
        tab_tiles: tab.data,
        palettes,
    })
}

/// La « classe » de chaque groupe de pièces (`PartOrderClass` : tables de 21 × 8 octets du
/// programme dès `0x020C10B4`, une par genre) : la palette de son onglet.
pub fn part_order_classes(rom: &Rom) -> [[u16; 21]; 5] {
    const TABLES: [u32; 5] = [
        0x020C_10B4,
        0x020C_115C,
        0x020C_1204,
        0x020C_12AC,
        0x020C_1354,
    ];
    TABLES.map(|t| {
        std::array::from_fn(|g| crate::saved::arm9_word(rom, t + 8 * g as u32).unwrap_or(0) as u16)
    })
}

/// Les textes de la liste de *Customize* : le nom de chaque ligne du catalogue de chaque genre
/// (`PartDisplayName`), l'intitulé de chaque groupe (`PartGroupLabel` : tables de 21 × 8
/// octets dès `0x020C10B0`, le n° du texte dans `parts_name`) et « ??? » (`msg_system`
/// `0xCD`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarageListTexts {
    /// Les noms, développés comme `TextExpandMessageCodes` : la balise des pièces « Illegal »
    /// (`1A 05 00 00 00`) devient l'icône en ligne `0B 00`, la tête de mort
    /// `[CRA][CONFIRMÉ EXP-074 : special_jm, la liste et le titre du panneau]`.
    pub names: [Vec<String>; 5],
    /// Les icônes en ligne du texte (`msg/font.lz/font.NCGR`, 128 octets chacune).
    pub icons: Vec<u8>,
    pub labels: [Vec<String>; 5],
    pub unknown: String,
    /// La description de chaque ligne (`parts_info`, n° en `+0xC` de la fiche du catalogue).
    pub descriptions: [Vec<String>; 5],
    /// Les valeurs des jauges du panneau de chaque ligne (fiche `perform` : corps `+0x2A` à
    /// `+0x32` et le style `+0x28`, gun, bombe, pod `+0x20` à `+0x28` ; jambes : aucune), et
    /// celles du corps de remplacement `SP_05` (le style d'un corps « ??? »).
    pub stats: [Vec<[i32; 6]>; 5],
    pub placeholder_stats: [i32; 6],
}

/// Les textes de la liste.
pub fn load_garage_list_texts(rom: &Rom) -> Result<GarageListTexts, AssetError> {
    use crate::saved::arm9_word;
    use hadron_formats::PartFamily;
    let read = |path: &str| {
        hadron_formats::read_messages(&plain_file(rom, path)?).map_err(|source| {
            AssetError::Format {
                path: path.to_owned(),
                source,
            }
        })
    };
    let parts = read(crate::PARTS_NAME_FILE)?;
    let system = read("msg/msg_system.cbmg")?;
    let infos = read(crate::PARTS_INFO_FILE)?;
    let text = |m: &[hadron_formats::Message], id: u32| {
        m.get(id as usize)
            .map(|m| m.text.clone())
            .unwrap_or_default()
    };
    let expanded = |m: &[hadron_formats::Message], id: u32| {
        m.get(id as usize)
            .map(|m| expand_message_codes(&m.raw))
            .unwrap_or_default()
    };
    const LABELS: [u32; 5] = [
        0x020C_10B0,
        0x020C_1158,
        0x020C_1200,
        0x020C_12A8,
        0x020C_1350,
    ];
    let names = PartFamily::ALL.map(|family| {
        let (table, count) = crate::saved::catalog(family);
        (0..count as u32)
            .map(|k| {
                expanded(
                    &parts,
                    arm9_word(rom, table + 20 * k + 4).unwrap_or(u32::MAX),
                )
            })
            .collect()
    });
    let icons = load_text_icons(rom)?;
    let labels = LABELS.map(|t| {
        (0..21)
            .map(|g| text(&parts, arm9_word(rom, t + 8 * g).unwrap_or(u32::MAX)))
            .collect()
    });
    let descriptions = PartFamily::ALL.map(|family| {
        let (table, count) = crate::saved::catalog(family);
        (0..count as u32)
            .map(|k| {
                text(
                    &infos,
                    arm9_word(rom, table + 20 * k + 8).unwrap_or(u32::MAX),
                )
            })
            .collect()
    });
    const SHEETS: [(&str, [usize; 6]); 4] = [
        ("body", [0x2A, 0x2C, 0x2E, 0x30, 0x32, 0x28]),
        ("gun", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
        ("bomb", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
        ("pod", [0x20, 0x22, 0x24, 0x26, 0x28, 0x28]),
    ];
    let sheet_stats = |folder: &str, at: [usize; 6], file: &str| -> [i32; 6] {
        let sheet = plain_file(rom, &format!("perform/{folder}/{file}.bin")).unwrap_or_default();
        at.map(|a| {
            sheet
                .get(a..a + 2)
                .map_or(0, |b| i32::from(i16::from_le_bytes([b[0], b[1]])))
        })
    };
    let mut stats: [Vec<[i32; 6]>; 5] = Default::default();
    for (slot, family) in PartFamily::ALL.into_iter().enumerate() {
        let (table, count) = crate::saved::catalog(family);
        stats[slot] = (0..count as u32)
            .map(|k| {
                let file = arm9_word(rom, table + 20 * k)
                    .and_then(|a| crate::saved::arm9_text(rom, a))
                    .unwrap_or("");
                SHEETS
                    .get(slot)
                    .map_or([0; 6], |(folder, at)| sheet_stats(folder, *at, file))
            })
            .collect();
    }
    Ok(GarageListTexts {
        names,
        icons,
        labels,
        unknown: text(&system, 0xCD),
        descriptions,
        stats,
        placeholder_stats: sheet_stats(SHEETS[0].0, SHEETS[0].1, "SP_05"),
    })
}

/// Les icônes en ligne du texte (`msg/font.lz/font.NCGR`, 128 octets chacune) : la planche que
/// `TextDrawInlineIcon` recopie.
pub fn load_text_icons(rom: &Rom) -> Result<Vec<u8>, AssetError> {
    let path = "msg/font.lz/font.NCGR";
    let tiles = read_tiles(&plain_file(rom, path)?).map_err(|source| AssetError::Format {
        path: path.to_owned(),
        source,
    })?;
    Ok(tiles.data)
}

/// `TextExpandMessageCodes` pour les balises des noms de pièces : `1A`, longueur, groupe, code
/// sur deux octets ; au groupe 0, un code de 0 à 3 devient l'icône en ligne `0B 0n`, 0x46 et
/// 0x47 les icônes 70 et 71 `[CRA][code lu]`.
// Les autres balises (icônes de classe 4 à 0x45, nombres, couleurs…) sont sautées. Sans effet :
// les messages qu'elle développe n'ont que les icônes 0, 2 et 0x47 `[CRA][CONFIRMÉ]` (test
// `content::every_expanded_message_has_only_drawn_tags`).
pub fn expand_message_codes(raw: &[u8]) -> String {
    let (mut out, mut k) = (String::new(), 0);
    while k < raw.len() && raw[k] != 0 {
        if raw[k] != 0x1A {
            out.push(char::from(raw[k]));
            k += 1;
            continue;
        }
        let len = raw.get(k + 1).map_or(2, |&l| usize::from(l).max(2));
        let group = raw.get(k + 2).copied().unwrap_or(0xFF);
        let code = raw
            .get(k + 3..k + 5)
            .map_or(0xFFFF, |b| u16::from(b[0]) << 8 | u16::from(b[1]));
        if group == 0 {
            let icon = match code {
                0..=3 => Some(code),
                0x46 => Some(70),
                0x47 => Some(71),
                _ => None,
            };
            if let Some(n) = icon {
                out.push('\u{b}');
                out.push_str(&format!("{n:02}"));
            }
        }
        k += len;
    }
    out
}

/// La boîte du haut des listes de tiroirs (*Load / Save Garage Data*, moteur A ; EXP-067 G4 d) :
/// `garage/box/bg.lz` (`GarageBoxBgCreate` : `bg2_m.NCGR` aux tuiles de BG2, `bg2_m.NSCR` à sa
/// carte, `bg3_m.NSCR` à la carte affine de BG3, `0x100` octets de `bg_m.NCLR` dès `0x100` à la
/// palette des fonds en `0x100`) et `garage/box/obj.lz` (`GarageBoxObjLoad` : `obj.NCGR` en
/// `0xE000` des sprites, `obj_ex_15.NCLR` à la palette étendue 15) `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct GarageBoxArt {
    pub bg2_tiles: Vec<u8>,
    pub bg2_map: Vec<u8>,
    pub bg3_map: Vec<u8>,
    pub palette: Vec<u8>,
    pub obj_tiles: Vec<u8>,
    pub obj_cells: hadron_formats::CellBank,
    pub obj_palette: Vec<u8>,
}

impl GarageBoxArt {
    /// Pose la boîte : `bg_a` (fonds du moteur A, 64 Kio), `palette_a` (ses palettes standard
    /// des fonds), `obj_a` (sprites), `ext_obj_a` (palettes étendues des sprites).
    pub fn place(
        &self,
        bg_a: &mut [u8],
        palette_a: &mut [u8],
        obj_a: &mut [u8],
        ext_obj_a: &mut [u8],
    ) {
        use crate::items_bottom::*;
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_a, PANEL_TILES_AT, &self.bg2_tiles);
        put(bg_a, PANEL_MAP_AT, &self.bg2_map);
        put(bg_a, BOX_MAP_AT, &self.bg3_map);
        put(palette_a, 0x100, &self.palette);
        put(obj_a, 0xE000, &self.obj_tiles);
        put(ext_obj_a, 0x1E00, &self.obj_palette);
    }
}

/// La boîte, lue dans ses deux archives.
pub fn load_garage_box(rom: &Rom) -> Result<GarageBoxArt, AssetError> {
    let get = |path: &str| -> Result<(String, Vec<u8>), AssetError> {
        Ok((path.to_owned(), plain_file(rom, path)?))
    };
    let colors = |path: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(path)?;
        Ok(read_palette(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .colors
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect())
    };
    let tiles = |path: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(path)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    let (path, bytes) = get("garage/box/bg.lz/bg2_m.NSCR")?;
    let bg2_map = read_screen(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .entries
        .iter()
        .flat_map(|e| e.to_le_bytes())
        .collect();
    // La carte affine de BG3 : les données du bloc `NRCS` telles quelles (en-tête de 0x24
    // octets, leur taille en 0x20), comme celle du panneau.
    let (path, bytes) = get("garage/box/bg.lz/bg3_m.NSCR")?;
    let size = bytes
        .get(0x20..0x24)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .unwrap_or(0);
    let bg3_map = bytes
        .get(0x24..0x24 + size)
        .ok_or_else(|| AssetError::Format {
            path,
            source: hadron_formats::FormatError::WrongSize {
                expected: 0x24 + size,
                found: bytes.len(),
            },
        })?
        .to_vec();
    let (path, bytes) = get("garage/box/obj.lz/obj.NCER")?;
    let obj_cells = hadron_formats::read_cell_bank(&bytes)
        .map_err(|source| AssetError::Format { path, source })?;
    let palette = colors("garage/box/bg.lz/bg_m.NCLR")?;
    let mut obj_palette = colors("garage/box/obj.lz/obj_ex_15.NCLR")?;
    obj_palette.resize(0x200, 0);
    Ok(GarageBoxArt {
        bg2_tiles: tiles("garage/box/bg.lz/bg2_m.NCGR")?,
        bg2_map,
        bg3_map,
        palette: palette.get(0x100..0x200).unwrap_or_default().to_vec(),
        obj_tiles: tiles("garage/box/obj.lz/obj.NCGR")?,
        obj_cells,
        obj_palette: obj_palette[..0x200].to_vec(),
    })
}

/// Les fonds de l'écran de saisie du nom (`garage/rename/bg.lz`, moteur B ; EXP-067 G4 d) :
/// `bg0_s` (tuiles en 0, carte de BG0 en `0xC000`), `bg1_s` (tuiles de BG1 en `0x10000`, la
/// carte `bg1_s_A` en mode 2 et 3, `bg1_s_B` sinon, en `0xC800`), `bg2_s.NSCR` (la carte du
/// clavier, BG2 en `0xD000`, sous la barre des onglets), `bg2_s_tab` (tuiles en `0x10600`),
/// `bg3_s.NSCR` (BG3, `0xD800`), `bg_s.NCLR` aux quatre palettes étendues `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct GarageRenameArt {
    pub bg0_tiles: Vec<u8>,
    pub bg0_map: Vec<u8>,
    pub bg1_tiles: Vec<u8>,
    pub bg1_map_a: Vec<u8>,
    pub bg1_map_b: Vec<u8>,
    pub bg2_map: Vec<u16>,
    pub tab_tiles: Vec<u8>,
    pub bg3_map: Vec<u8>,
    pub palettes: Vec<u8>,
}

impl GarageRenameArt {
    /// Pose les fonds (mode 2, le Garage), la barre des onglets à l'onglet `tab` (0 à 2) : la
    /// mémoire des fonds du bas et ses palettes étendues vidées d'abord (rien de la liste n'y
    /// reste `[CRA][CONFIRMÉ EXP-067 G4 d]`).
    pub fn place(&self, tab: i32, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        bg_vram.fill(0);
        bg_ext.fill(0);
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, 0, &self.bg0_tiles);
        put(bg_vram, 0xC000, &self.bg0_map);
        put(bg_vram, 0x10000, &self.bg1_tiles);
        put(bg_vram, 0xC800, &self.bg1_map_a);
        put(bg_vram, 0x10600, &self.tab_tiles);
        put(bg_vram, 0xD800, &self.bg3_map);
        let map: Vec<u8> = self
            .tab_bar(tab)
            .iter()
            .flat_map(|e| e.to_le_bytes())
            .collect();
        put(bg_vram, 0xD000, &map);
        for at in [0, 0x2000, 0x4000, 0x6000] {
            put(bg_ext, at, &self.palettes);
        }
    }

    /// Pose les fonds de l'écran du nom de la partie neuve (mode 1, `RenameScreenRun`) : comme
    /// [`Self::place`], avec la carte `bg1_s_B` (modes autres que 2 et 3) `[CRA][code lu ;
    /// CONFIRMÉ EXP-073]`.
    pub fn place_player(&self, tab: i32, bg_vram: &mut [u8], bg_ext: &mut [u8]) {
        self.place(tab, bg_vram, bg_ext);
        bg_vram[0xC800..0xC800 + self.bg1_map_b.len()].copy_from_slice(&self.bg1_map_b);
    }

    /// Pose le haut de l'écran du nom (modes 1, 3, 4 : `+4` non nul), le miroir d'une partie du
    /// bas sur le moteur A (`0x020F1148`, `0x020F10C4`, `0x020F0BC0`, `0x020F09F0`) : les tuiles
    /// de `bg0_s` en 0 et sa carte en `0xE800` (BG1), les tuiles de `bg1_s` en `0xC000` et la
    /// carte `bg3_s` en `0xE000` (BG3), `bg_s.NCLR` dans la palette normale des fonds
    /// `[CRA][code lu ; CONFIRMÉ EXP-073]` (l'état 2D relevé pendant la saisie).
    pub fn place_top(&self, bg_vram: &mut [u8], palette: &mut [u8]) {
        bg_vram.fill(0);
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(bg_vram, 0, &self.bg0_tiles);
        put(bg_vram, 0xE800, &self.bg0_map);
        put(bg_vram, 0xC000, &self.bg1_tiles);
        put(bg_vram, 0xE000, &self.bg3_map);
        let n = self.palettes.len().min(0x200);
        palette[..n].copy_from_slice(&self.palettes[..n]);
    }

    /// La carte du clavier avec la barre des onglets (`0x020F0734`) : les morceaux de
    /// `bg2_s_tab` (une image de 22 × 3 tuiles : morceaux 0 à 3 de 4 de large, le 4, l'onglet
    /// courant, de 6), dès la tuile `0x18`, posés dès la rangée 4.
    pub fn tab_bar(&self, tab: i32) -> Vec<u16> {
        let mut map = self.bg2_map.clone();
        map.resize(0x400, 0);
        let mut put = |piece: i32, at: i32| {
            let (w, from) = if piece < 4 { (4, 4 * piece) } else { (6, 16) };
            for iy in 0..3 {
                for ix in 0..w {
                    let cell = (at + ix + (4 + iy) * 32) as usize;
                    if cell < map.len() {
                        map[cell] = (0x18 + from + iy * 22 + ix) as u16;
                    }
                }
            }
        };
        if tab > 0 {
            put(0, 1);
        }
        for i in 1..tab {
            put(1, i * 4 + 1);
        }
        put(4, tab * 4 + 1);
        for i in 0..1 - tab {
            put(2, i * 4 + tab * 4 + 7);
        }
        if tab < 2 {
            put(3, 4 + 7);
        }
        map
    }
}

/// Les fonds de l'écran de saisie, lus dans leur archive.
pub fn load_garage_rename(rom: &Rom) -> Result<GarageRenameArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("garage/rename/bg.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let tiles = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    // Les cartes copiées telles quelles : les données du bloc `NRCS` (en-tête de 0x24 octets,
    // leur taille en 0x20), comme `QueueVramCopy(…, données + 0xC, taille)`.
    let raw_map = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        let size = bytes
            .get(0x20..0x24)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .unwrap_or(0);
        Ok(bytes
            .get(0x24..0x24 + size)
            .ok_or_else(|| AssetError::Format {
                path,
                source: hadron_formats::FormatError::WrongSize {
                    expected: 0x24 + size,
                    found: bytes.len(),
                },
            })?
            .to_vec())
    };
    let (path, bytes) = get("bg_s.NCLR")?;
    let palettes = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let bg2 = raw_map("bg2_s.NSCR")?;
    Ok(GarageRenameArt {
        bg0_tiles: tiles("bg0_s.NCGR")?,
        bg0_map: raw_map("bg0_s.NSCR")?,
        bg1_tiles: tiles("bg1_s.NCGR")?,
        bg1_map_a: raw_map("bg1_s_A.NSCR")?,
        bg1_map_b: raw_map("bg1_s_B.NSCR")?,
        bg2_map: bg2
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect(),
        tab_tiles: tiles("bg2_s_tab.NCGR")?,
        bg3_map: raw_map("bg3_s.NSCR")?,
        palettes,
    })
}

/// Les sprites de l'écran de saisie (`garage/rename/obj.lz`, mode 2 : le moteur B seul) :
/// `obj_s.NCGR` dès 0 de la mémoire des sprites, `obj.NCLR` dès 0 de leurs palettes étendues
/// (genre `0x20` de `QueueVramCopy`), les cellules et les animations `obj_s` `[CRA][code lu ;
/// CONFIRMÉ EXP-067 G4 d]`.
#[derive(Clone, Debug)]
pub struct GarageRenameObjArt {
    pub tiles: Vec<u8>,
    pub cells: hadron_formats::CellBank,
    pub sequences: Vec<hadron_formats::Sequence>,
    pub palette: Vec<u8>,
    /// Les sprites du haut (`obj_m`, modes 1, 3, 4) : l'icône et « NAME ENTRY ».
    pub top_tiles: Vec<u8>,
    pub top_cells: hadron_formats::CellBank,
    pub top_sequences: Vec<hadron_formats::Sequence>,
}

impl GarageRenameObjArt {
    /// Pose tuiles et palette : `obj_b` (mémoire des sprites du bas), `ext_b` (leurs palettes
    /// étendues).
    pub fn place(&self, obj_b: &mut [u8], ext_b: &mut [u8]) {
        obj_b[..self.tiles.len()].copy_from_slice(&self.tiles);
        let n = self.palette.len().min(ext_b.len());
        ext_b[..n].copy_from_slice(&self.palette[..n]);
    }
}

/// Les sprites de l'écran de saisie, lus dans leur archive.
pub fn load_garage_rename_obj(rom: &Rom) -> Result<GarageRenameObjArt, AssetError> {
    let get = |name: &str| -> Result<(String, Vec<u8>), AssetError> {
        let path = format!("garage/rename/obj.lz/{name}");
        Ok((path.clone(), plain_file(rom, &path)?))
    };
    let tiles_of = |name: &str| -> Result<Vec<u8>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(read_tiles(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .data)
    };
    let cells_of = |name: &str| -> Result<hadron_formats::CellBank, AssetError> {
        let (path, bytes) = get(name)?;
        hadron_formats::read_cell_bank(&bytes).map_err(|source| AssetError::Format { path, source })
    };
    let sequences_of = |name: &str| -> Result<Vec<hadron_formats::Sequence>, AssetError> {
        let (path, bytes) = get(name)?;
        Ok(hadron_formats::read_animation_bank(&bytes)
            .map_err(|source| AssetError::Format { path, source })?
            .sequences)
    };
    let tiles = tiles_of("obj_s.NCGR")?;
    let cells = cells_of("obj_s.NCER")?;
    let sequences = sequences_of("obj_s.NANR")?;
    let (path, bytes) = get("obj.NCLR")?;
    let palette = read_palette(&bytes)
        .map_err(|source| AssetError::Format { path, source })?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    Ok(GarageRenameObjArt {
        tiles,
        cells,
        sequences,
        palette,
        top_tiles: tiles_of("obj_m.NCGR")?,
        top_cells: cells_of("obj_m.NCER")?,
        top_sequences: sequences_of("obj_m.NANR")?,
    })
}

/// Les 20 nœuds au repos d'après le modèle du corps `body` (un os absent : nœud identité).
pub fn rest_joints(body: &hadron_formats::Model) -> [hadron_sim::garage::skeleton::Joint; 20] {
    use hadron_formats::RenderCommand;
    use hadron_sim::garage::skeleton::{IDENTITY, JOINTS, Joint, ONE, PARENTS};
    let bone_of = |name: &str| body.bones.iter().position(|b| b.name == name);
    // Les os qui compensent l'échelle de leur parent : bit 0 de la commande d'os.
    let compensates = |bone: usize| {
        body.render_commands.iter().any(|c| {
            matches!(*c, RenderCommand::Bone { bone: b, flags, .. }
                if usize::from(b) == bone && flags & 1 != 0)
        })
    };
    std::array::from_fn(|k| {
        let Some(bone) = bone_of(JOINTS[k]) else {
            return Joint {
                local: IDENTITY,
                scale: [ONE; 3],
            };
        };
        let rest = &body.bones[bone];
        let mut local = IDENTITY;
        if let Some(t) = rest.translation {
            local[9..12].copy_from_slice(&t);
        }
        if compensates(bone)
            && let Some(parent) = PARENTS[k]
            && let Some(inv) = bone_of(JOINTS[parent]).and_then(|p| body.bones[p].inverse_scale)
        {
            (local[0], local[4], local[8]) = (inv[0], inv[1], inv[2]);
        }
        Joint {
            local,
            scale: rest.scale.unwrap_or([ONE; 3]),
        }
    })
}

/// Le décor `w` écrit dans la fiche d'équipement `set` (0 le Robo porté, 1 à 8 les tiroirs) du bloc
/// de partie `block` (`LoadoutRecordStoreSection`, sections 0 à 7 ; EXP-067 G6) : la pose spéciale
/// (`+0x00`), le nom du diorama (`+0x2C`), le repère (`+0x38`), la place (`+0x3C`), la pose (`+0x48`, 20 fois
/// la rotation 3 × 3 puis 4 angles), la caméra (`+0x3B8` l'œil, `+0x3C4` les angles), le sens
/// des pièces (`+0x3CC`).
pub fn store_decor(
    block: &mut [u8],
    set: usize,
    w: &hadron_sim::garage::Decor,
    dioramas: &hadron_sim::garage::customize::SlotCatalog,
) {
    let at = LOADOUT_AT + LOADOUT_SIZE * set;
    let put = |block: &mut [u8], off: usize, v: i32| {
        block[at + off..at + off + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put16 = |block: &mut [u8], off: usize, v: u16| {
        block[at + off..at + off + 2].copy_from_slice(&v.to_le_bytes());
    };
    let name = dioramas.lines[w.diorama].file.as_bytes();
    let n = name.len().min(7);
    block[at + 0x2C..at + 0x34].fill(0);
    block[at + 0x2C..at + 0x2C + n].copy_from_slice(&name[..n]);
    put(block, 0, w.special);
    put(block, 0x38, w.slot);
    for (k, &v) in w.place.iter().enumerate() {
        put(block, 0x3C + 4 * k, v);
    }
    for (j, (rot, angles)) in w.pose.iter().enumerate() {
        let base = 0x48 + 0x2C * j;
        for (k, &v) in rot.iter().enumerate() {
            put(block, base + 4 * k, v);
        }
        for (k, &a) in angles.iter().enumerate() {
            put16(block, base + 36 + 2 * k, a);
        }
    }
    let (eye, angles) = w.cam;
    for (k, &v) in eye.iter().enumerate() {
        put(block, 0x3B8 + 4 * k, v);
    }
    for (k, &a) in angles.iter().enumerate() {
        put16(block, 0x3C4 + 2 * k, a);
    }
    for (k, &d) in w.dirs.iter().enumerate() {
        block[at + 0x3CC + k] = u8::from(d);
    }
}

/// La pose rangée en `at` dans `bytes` (20 × `0x2C` : rotation 3 × 3 et 4 angles).
fn read_pose(bytes: &[u8], at: usize) -> [([i32; 9], [u16; 4]); 20] {
    let word = |k: usize| {
        bytes
            .get(k..k + 4)
            .map_or(0, |v| i32::from_le_bytes(v.try_into().unwrap()))
    };
    let half = |k: usize| {
        bytes
            .get(k..k + 2)
            .map_or(0, |v| u16::from_le_bytes(v.try_into().unwrap()))
    };
    std::array::from_fn(|j| {
        let at = at + 0x2C * j;
        (
            std::array::from_fn(|i| word(at + 4 * i)),
            std::array::from_fn(|i| half(at + 36 + 2 * i)),
        )
    })
}

/// Le décor de la fiche d'équipement `set` de la partie (voir [`store_decor`]) ; un diorama
/// inconnu du catalogue : la ligne 0.
fn decor(
    game: &hadron_formats::GameBlock,
    set: usize,
    dioramas: &hadron_sim::garage::customize::SlotCatalog,
) -> hadron_sim::garage::Decor {
    let record = game.bytes(LOADOUT_AT + LOADOUT_SIZE * set, LOADOUT_SIZE);
    let word = |at: usize| i32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    let half = |at: usize| u16::from_le_bytes(record[at..at + 2].try_into().unwrap());
    let name = &record[0x2C..0x34];
    let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(8)];
    hadron_sim::garage::Decor {
        diorama: dioramas
            .lines
            .iter()
            .position(|l| l.file.as_bytes() == name)
            .unwrap_or(0),
        slot: word(0x38),
        place: [word(0x3C), word(0x40), word(0x44)],
        pose: read_pose(record, 0x48),
        cam: (
            std::array::from_fn(|k| word(0x3B8 + 4 * k)),
            std::array::from_fn(|k| half(0x3C4 + 2 * k)),
        ),
        special: word(0),
        dirs: std::array::from_fn(|k| record[0x3CC + k] != 0),
    }
}

/// Les triangles d'une forme de touche dans l'ordre où `RayPickShapeTriangles` (`0x0202DD00`)
/// les teste `[CRA][code lu]` : triangles (0, 1, 2) ; quadrilatères (0, 1, 2) et (0, 2, 3) ;
/// bandes de triangles **et** de quadrilatères (0, 1, 2), (2, 1, 3), (2, 3, 4), (4, 3, 5)…
/// (le jeu coupe une bande de quadrilatères comme une bande de triangles). La normale est la
/// commande `NORMAL` courante au dernier sommet (1.9, `<< 3` en fx32).
pub fn shape_triangles(piece: &hadron_formats::Piece) -> Vec<hadron_sim::collision::Triangle> {
    use hadron_formats::PrimitiveKind as K;
    use hadron_fx::Vec3;
    let mut out = Vec::new();
    for prim in &piece.primitives {
        let n = prim.vertices.len();
        let faces: Vec<[usize; 3]> = match prim.kind {
            K::Triangles => (0..n / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
            K::Quads => (0..n / 4)
                .flat_map(|i| [[4 * i, 4 * i + 1, 4 * i + 2], [4 * i, 4 * i + 2, 4 * i + 3]])
                .collect(),
            K::TriangleStrip | K::QuadStrip => (0..n.saturating_sub(2))
                .map(|i| {
                    if i % 2 == 0 {
                        [i, i + 1, i + 2]
                    } else {
                        [i + 1, i, i + 2]
                    }
                })
                .collect(),
        };
        for f in faces {
            let v = |i: usize| Vec3::from_raw(prim.vertices[i].position);
            let last = prim.vertices[f.iter().copied().max().unwrap_or(0)];
            let normal = last.normal.unwrap_or_default().map(|c| i32::from(c) << 3);
            out.push(hadron_sim::collision::Triangle {
                normal: Vec3::from_raw(normal),
                vertices: f.map(v),
            });
        }
    }
    out
}

/// Les quatre rotules des membres (`model_hi/ball_jnt`, `0x020FF098` et `0x020FEAF4`) pour le
/// corps `model` au repos `rest` `[CRA][code lu ; CONFIRMÉ EXP-074 : pose_limits]` : la place et la
/// rotation au repos de l'épaule ou de la hanche, ± 45° autour de Z aux jambes, et les carrés du
/// modèle.
fn sockets(
    rom: &Rom,
    model: &hadron_formats::Model,
    rest: &[hadron_sim::garage::skeleton::Joint; 20],
) -> Result<[hadron_sim::garage::pose_limit::Socket; 4], AssetError> {
    use hadron_sim::garage::pose_limit::{SOCKET_JOINTS, Socket};
    use hadron_sim::garage::skeleton::{IDENTITY, JOINTS, ONE, concat43, scale_rows};
    let matrix = |rotation: Option<[i32; 9]>, translation: Option<[i32; 3]>| {
        let mut m = IDENTITY;
        if let Some(r) = rotation {
            m[..9].copy_from_slice(&r);
        }
        if let Some(t) = translation {
            m[9..].copy_from_slice(&t);
        }
        m
    };
    let raw = |b: &hadron_formats::Bone| b.rotation.as_ref().and_then(|r| r.to_raw());
    let mut out = Vec::with_capacity(4);
    for (k, name) in ["JntArmL", "JntArmR", "JntLegL", "JntLegR"]
        .iter()
        .enumerate()
    {
        let path = format!("model_hi/ball_jnt/{name}.nsbmdlz");
        let planks = hadron_formats::read_models(&plain_file(rom, &path)?)
            .map_err(|source| AssetError::Format { path, source })?
            .remove(0);
        // Le premier carré seul (voir `Socket`), posé par l'os `pPlane1`.
        let plank = planks.bones.iter().find(|b| b.name == "pPlane1");
        let rotation = plank.and_then(raw);
        let place = matrix(rotation, plank.and_then(|b| b.translation));
        let scale = plank.and_then(|b| b.scale).unwrap_or([ONE; 3]);
        let joint = SOCKET_JOINTS[k];
        let turned = model
            .bones
            .iter()
            .find(|b| b.name == JOINTS[joint])
            .and_then(raw);
        let (s, c) = ([0, 0, -0xB50, 0xB50][k], [ONE, ONE, 0xB50, 0xB50][k]);
        out.push(Socket {
            rest: concat43(&matrix(turned, None), &rest[joint].local),
            turn: [c, s, 0, -s, c, 0, 0, 0, ONE, 0, 0, 0],
            matrix: scale_rows(&place, scale),
            rotation: std::array::from_fn(|i| place[i]),
            triangles: planks.pieces.first().map_or_else(Vec::new, shape_triangles),
        });
    }
    Ok(out.try_into().expect("quatre rotules"))
}

/// Les trois mouvements de la pose spéciale du corps `body` (fiche `perform/body_motion_hi`,
/// `+0x100`, `+0x120`, `+0x140` : `EndPoseToMotionCase` 9 à 11).
fn special_clips(
    rom: &Rom,
    model: &hadron_formats::Model,
    body: &str,
) -> Result<hadron_sim::garage::special::SpecialClips, AssetError> {
    let names = crate::body_motion_hi_names(rom, body)?;
    let clip = |k: usize| -> Result<hadron_sim::pose::Clip, AssetError> {
        let path = format!(
            "model_hi/body_motion/{}.nsbcalz",
            names.get(k).map_or("", String::as_str)
        );
        let bytes = plain_file(rom, &path)?;
        let animation = hadron_formats::read_animations(&bytes)
            .map_err(|source| AssetError::Format {
                path: path.clone(),
                source,
            })?
            .remove(0);
        crate::clip_from(&animation, &bytes, &model.bones)
            .map_err(|source| AssetError::Format { path, source })
    };
    Ok(hadron_sim::garage::special::SpecialClips {
        clips: [clip(8)?, clip(9)?, clip(10)?],
        bones: std::array::from_fn(|k| {
            let name = hadron_sim::garage::skeleton::JOINTS[k];
            model.bones.iter().position(|b| b.name == name)
        }),
    })
}

/// L'entrée de *Pose Robo* (EXP-067 G6) d'après la partie `game` et le corps porté `body` : les
/// os au repos du modèle « hi », les os présents, les poses par défaut (`garage/pose000.bin`,
/// `pose001.bin`) et leurs hauteurs (`ofs000.bin`, `ofs001.bin`), la pose spéciale du corps (fiche
/// `+0x1AC` = 2), et le décor de la fiche d'équipement 0 (les lignes de `dioramas`).
pub fn pose_input(
    rom: &Rom,
    game: &hadron_formats::GameBlock,
    body: &str,
    dioramas: &hadron_sim::garage::customize::SlotCatalog,
) -> Result<hadron_sim::garage::PoseInput, AssetError> {
    let path = crate::hi_body_model_path(rom, body)?;
    let model = hadron_formats::read_models(&plain_file(rom, &path)?)
        .map_err(|source| AssetError::Format {
            path: path.clone(),
            source,
        })?
        .remove(0);
    let file = |name: &str| plain_file(rom, &format!("garage/{name}"));
    let height = |name: &str| -> Result<i32, AssetError> {
        Ok(file(name)?
            .get(4..8)
            .map_or(0, |v| i32::from_le_bytes(v.try_into().unwrap())))
    };
    let sheet = plain_file(rom, &format!("perform/body/{body}.bin"))?;
    let rest = crate::rest_joints(&model);
    Ok(hadron_sim::garage::PoseInput {
        sockets: sockets(rom, &model, &rest)?,
        rest,
        exists: std::array::from_fn(|k| {
            model
                .bones
                .iter()
                .any(|b| b.name == hadron_sim::garage::skeleton::JOINTS[k])
        }),
        defaults: [
            read_pose(&file("pose000.bin")?, 0),
            read_pose(&file("pose001.bin")?, 0),
        ],
        heights: [height("ofs000.bin")?, height("ofs001.bin")?],
        decor: decor(game, 0, dioramas),
        special: if sheet.get(0x1AC..0x1AE) == Some(&[2, 0]) {
            Some(special_clips(rom, &model, body)?)
        } else {
            None
        },
    })
}
