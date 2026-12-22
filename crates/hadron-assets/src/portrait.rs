//! Les portraits de l'aventure (`portrait/<nom>.lz`) : ce que `AdvPortraitLoad` tire de
//! l'archive (EXP-067, Notes, partie d2c3).
//!
//! Image : une archive par expression d'un personnage (`saki_w`, `saki_m`…). Elle range les
//! tuiles et la palette du dessin, les cellules et leurs animations (la tête, la bouche…), et
//! la multicellule qui pose ces animations côte à côte.

use hadron_formats::{
    CellBank, MultiCellBank, Sequence, read_animation_bank, read_cell_bank,
    read_multi_cell_animation_bank, read_multi_cell_bank, read_palette, read_tiles,
};
use hadron_rom::{Narc, Rom};

use crate::{AssetError, plain_file};

/// La palette d'un portrait mise en file : `0x200` octets, imposés par `AdvPortraitQueueGfx`
/// (une palette de 256 couleurs, la palette étendue 0 des sprites du bas) `[CRA][code lu]`.
pub const PORTRAIT_PALETTE_BYTES: usize = 0x200;

/// Un portrait décodé.
#[derive(Clone, Debug)]
pub struct PortraitArt {
    /// Les tuiles de `char.NCGR` (copiées au début de la mémoire des sprites, genre `0x23`).
    pub tiles: Vec<u8>,
    /// Les `0x200` premiers octets de `plt.NCLR` (genre `0x20`).
    pub palette: Vec<u8>,
    /// `cell.NCER` et les séquences de `cell.NANR` (jouées par les nœuds).
    pub cells: CellBank,
    pub sequences: Vec<Sequence>,
    /// `mcell.NMCR` et les séquences de `mcell.NMAR` (leurs images désignent des multicellules).
    pub multi_cells: MultiCellBank,
    pub multi_sequences: Vec<Sequence>,
}

/// Le portrait `name` (`portrait/<name>.lz`). Le jeu demande `cell.NCER` en minuscules, et 47
/// archives le rangent sous `Cell.NCER` : la recherche du jeu ignore la casse, la nôtre aussi.
pub fn load_portrait(rom: &Rom, name: &str) -> Result<PortraitArt, AssetError> {
    let archive = format!("portrait/{name}.lz");
    let narc = Narc::from_bytes(plain_file(rom, &archive)?).map_err(|source| AssetError::Narc {
        path: archive.clone(),
        source,
    })?;
    // Un membre de l'archive, cherché sans tenir compte des majuscules ; son chemin pour les
    // erreurs.
    let member = |inner: &str| -> Result<(String, &[u8]), AssetError> {
        narc.files()
            .find(|f| f.path.eq_ignore_ascii_case(inner))
            .map(|f| (format!("{archive}/{inner}"), f.data))
            .ok_or_else(|| AssetError::MissingInArchive {
                archive: archive.clone(),
                inner: inner.to_owned(),
            })
    };
    // `map_err` range l'erreur du format avec le chemin du fichier fautif.
    let format = |path: String| move |source| AssetError::Format { path, source };

    let (path, bytes) = member("char.NCGR")?;
    let tiles = read_tiles(bytes).map_err(format(path))?.data;
    let (path, bytes) = member("plt.NCLR")?;
    let mut palette: Vec<u8> = read_palette(bytes)
        .map_err(format(path))?
        .colors
        .iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    palette.resize(PORTRAIT_PALETTE_BYTES, 0);
    let (path, bytes) = member("cell.NCER")?;
    let cells = read_cell_bank(bytes).map_err(format(path))?;
    let (path, bytes) = member("cell.NANR")?;
    let sequences = read_animation_bank(bytes).map_err(format(path))?.sequences;
    let (path, bytes) = member("mcell.NMCR")?;
    let multi_cells = read_multi_cell_bank(bytes).map_err(format(path))?;
    let (path, bytes) = member("mcell.NMAR")?;
    let multi_sequences = read_multi_cell_animation_bank(bytes)
        .map_err(format(path))?
        .sequences;
    Ok(PortraitArt {
        tiles,
        palette,
        cells,
        sequences,
        multi_cells,
        multi_sequences,
    })
}

/// Le temps de l'animation d'un portrait, pour la logique de la carte (`AdvMultiCellAnimsDone`,
/// EXP-073) : les séquences (durées, mode, reprise, élément de chaque page), les multicellules
/// et leurs nœuds, et pour chaque cellule si elle n'a qu'un sprite.
pub fn portrait_data(art: &PortraitArt) -> hadron_sim::adventure::PortraitData {
    use hadron_formats::PlayMode;
    use hadron_sim::adventure::{PortraitMulti, PortraitNode, PortraitSequence};
    use hadron_sim::cell_anim::CellSequence;
    let sequence = |s: &Sequence| PortraitSequence {
        timing: CellSequence {
            durations: s.frames.iter().map(|f| f.duration).collect(),
            mode: match s.play_mode {
                PlayMode::Forward => 1,
                PlayMode::ForwardLoop => 2,
                PlayMode::PingPong => 3,
                PlayMode::PingPongLoop => 4,
            },
            loop_start: usize::from(s.loop_start),
        },
        elements: s.frames.iter().map(|f| f.element.cell()).collect(),
    };
    hadron_sim::adventure::PortraitData {
        nmar: art.multi_sequences.iter().map(sequence).collect(),
        multis: art
            .multi_cells
            .multi_cells
            .iter()
            .map(|m| PortraitMulti {
                anims: m.cell_animation_count,
                nodes: m
                    .nodes
                    .iter()
                    .map(|n| PortraitNode {
                        anim: n.cell_animation(),
                        sequence: n.sequence,
                        play_mode: n.play_mode(),
                    })
                    .collect(),
            })
            .collect(),
        nanr: art.sequences.iter().map(sequence).collect(),
        single: art.cells.cells.iter().map(|c| c.objs.len() == 1).collect(),
    }
}
