//! NCLR : les palettes 2D (« quelle couleur porte le numéro n »).
//!
//! Bloc `PLTT` : les couleurs `BGR555`, rangées par palettes de 16 ou 256. Bloc facultatif
//! `PCMP` : quand le fichier ne garde que certaines palettes, la liste de leurs numéros.

use binrw::binread;

use super::{ColorDepth, Container, slice_at, u16_at};
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `PLTT` (après ses 8 octets d'en-tête) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct PlttHead {
    /// `GXTexFmt` : 3 = 16 couleurs, 4 = 256 couleurs.
    depth: u32,
    /// 1 = palettes étendues (plusieurs palettes de 256 couleurs) [DS][COMMUNAUTÉ].
    extended: u32,
    /// Octets de couleurs.
    data_size: u32,
    /// Début des couleurs, compté depuis le contenu du bloc (16 en pratique).
    data_offset: u32,
}

/// La partie fixe du bloc `PCMP` [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct PcmpHead {
    /// Nombre de palettes gardées.
    count: u16,
    #[br(temp)]
    _padding: u16,
    /// Début de la liste des numéros, compté depuis le contenu du bloc (8 en pratique).
    table_offset: u32,
}

/// Une palette 2D décodée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// Version du fichier (`0x0100`…).
    pub version: u16,
    /// 16 ou 256 couleurs par palette.
    pub depth: ColorDepth,
    /// Drapeau « palettes étendues » du fichier.
    pub extended: bool,
    /// Toutes les couleurs, en `BGR555` brut (bit 15 compris, tel qu'écrit).
    pub colors: Vec<u16>,
    /// Octets de couleurs annoncés par l'en-tête (parfois plus que `colors` × 2).
    pub declared_bytes: u32,
    /// Bloc `PCMP` : le numéro de chaque palette rangée (la 1ʳᵉ rangée est la palette
    /// `slots[0]`…). `None` : la palette n° n est simplement la n-ième.
    pub slots: Option<Vec<u16>>,
    /// Signatures des blocs, à l'endroit.
    pub blocks: Vec<String>,
}

impl Palette {
    /// Les couleurs de la palette n° `number` (16 ou 256), ou `None` si le fichier ne l'a pas.
    ///
    /// La dernière palette peut être incomplète : on rend ce qu'il y a.
    pub fn colors_of(&self, number: usize) -> Option<&[u16]> {
        let per = self.depth.colors();
        let position = match &self.slots {
            Some(slots) => slots.iter().position(|&id| usize::from(id) == number)?,
            None => number,
        };
        let start = position * per;
        if start >= self.colors.len() {
            return None;
        }
        Some(&self.colors[start..self.colors.len().min(start + per)])
    }

    /// Nombre de palettes (complètes ou non) rangées dans le fichier.
    pub fn count(&self) -> usize {
        self.colors.len().div_ceil(self.depth.colors())
    }
}

/// Lit un fichier NCLR (déjà décompressé).
pub fn read_palette(bytes: &[u8]) -> Result<Palette, FormatError> {
    let container = Container::read(bytes, b"NCLR")?;
    let pltt = container.require(b"PLTT", "PLTT")?;
    let head: PlttHead = read_at(pltt, 0)?;
    let depth = ColorDepth::from_tex_format("NCLR : profondeur", head.depth)?;
    // Le fichier peut annoncer plus de couleurs qu'il n'en contient : la taille annoncée
    // déborde alors du bloc, qui s'arrête après les vraies couleurs [CRA][CONFIRMÉ,
    // `tests/rom_2d.rs` : 2 fichiers sur 861, dont `credit/creditFin.NCLRlz` qui annonce
    // 480 octets et en range 32]. On lit jusqu'à la fin du bloc.
    let start = head.data_offset as usize;
    let available = pltt.len().saturating_sub(start);
    let data = slice_at(
        pltt,
        start,
        (head.data_size as usize).min(available),
        "NCLR : couleurs",
    )?;
    let (pairs, _odd) = data.as_chunks::<2>();
    let colors = pairs.iter().map(|&p| u16::from_le_bytes(p)).collect();

    let slots = match container.block(b"PCMP") {
        Some(pcmp) => {
            let head: PcmpHead = read_at(pcmp, 0)?;
            let start = head.table_offset as usize;
            let ids = (0..usize::from(head.count))
                .map(|i| u16_at(pcmp, start + 2 * i, "NCLR : PCMP"))
                .collect::<Result<_, _>>()?;
            Some(ids)
        }
        None => None,
    };

    Ok(Palette {
        version: container.version,
        depth,
        extended: head.extended != 0,
        colors,
        declared_bytes: head.data_size,
        slots,
        blocks: container.names(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{build_file, le};
    use super::*;

    /// Un NCLR de 16 couleurs (deux palettes de 16 : 32 couleurs) ; `pcmp` ajoute le bloc PCMP.
    fn nclr(pcmp: Option<&[u16]>) -> Vec<u8> {
        let mut pltt = le(&[(3, 4), (0, 4), (64, 4), (16, 4)]);
        pltt.extend((0..32u16).flat_map(|c| c.to_le_bytes()));
        let mut blocks = vec![(b"PLTT", pltt)];
        if let Some(ids) = pcmp {
            let mut block = le(&[(ids.len() as u32, 2), (0xBEEF, 2), (8, 4)]);
            block.extend(ids.iter().flat_map(|id| id.to_le_bytes()));
            blocks.push((b"PCMP", block));
        }
        build_file(b"NCLR", &blocks)
    }

    #[test]
    fn reads_plain_palettes() {
        let palette = read_palette(&nclr(None)).unwrap();
        assert_eq!(palette.depth, ColorDepth::Bpp4);
        assert_eq!(palette.count(), 2);
        assert_eq!(palette.colors_of(1).unwrap()[0], 16);
        assert_eq!(palette.colors_of(2), None);
        assert_eq!(palette.blocks, ["PLTT"]);
    }

    #[test]
    fn pcmp_renames_the_stored_palettes() {
        // Les deux palettes rangées sont les n° 5 et 9.
        let palette = read_palette(&nclr(Some(&[5, 9]))).unwrap();
        assert_eq!(palette.slots.as_deref(), Some(&[5u16, 9][..]));
        assert_eq!(palette.colors_of(9).unwrap()[0], 16);
        assert_eq!(palette.colors_of(5).unwrap()[0], 0);
        assert_eq!(palette.colors_of(0), None);
    }

    #[test]
    fn a_short_block_keeps_the_colors_it_has() {
        // Le bloc annonce 64 octets mais n'en contient que 16 : on garde les 8 couleurs.
        let mut file = nclr(None);
        file.truncate(0x28 + 16);
        let size = (file.len() - 0x10) as u32;
        file[0x14..0x18].copy_from_slice(&size.to_le_bytes());
        let palette = read_palette(&file).unwrap();
        assert_eq!((palette.colors.len(), palette.declared_bytes), (8, 64));
    }

    #[test]
    fn rejects_unknown_depth() {
        let mut file = nclr(None);
        file[0x18] = 7; // champ `depth` : ni 3 ni 4
        assert!(matches!(
            read_palette(&file),
            Err(FormatError::UnknownValue { value: 7, .. })
        ));
    }
}
