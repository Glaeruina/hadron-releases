//! NFTR : les polices de la NitroSystem (« à quoi ressemble la lettre n »).
//!
//! Image : un cahier de lettres. Chaque lettre est dessinée dans une case de taille fixe
//! (bloc `CGLP`, 1 ou 2 bits par pixel) ; une table dit, pour chaque lettre, où commence son
//! dessin dans la case, sa largeur dessinée et de combien avancer ensuite (blocs `CWDH`) ; une
//! autre table traduit un code de caractère en numéro de case (blocs `CMAP`).
//!
//! Format `[DS][COMMUNAUTÉ]` (documentation communautaire des fichiers de la NitroSystem),
//! vérifié sur `msg/nitro_font_latin_L.lz` de CRA : les dessins de « $ », « 6 », « . », « 5 »,
//! « 0 », « 2 », « 1 » retrouvés dans la mémoire des sprites du jeu (EXP-041, pas C3b-2).
//!
//! Bloc `FINF` (renseignements) : sorte de police, interligne, case de remplacement, largeurs
//! par défaut, codage, puis des pointeurs vers les autres blocs (inutiles ici : on lit les blocs
//! dans l'ordre du fichier). Les blocs `CWDH` et `CMAP` peuvent être plusieurs ; chacun couvre
//! une plage.

use std::collections::BTreeMap;

use binrw::binread;

use super::{Container, slice_at};
use crate::FormatError;
use crate::nitro::read_at;

/// Le début du bloc `FINF` (après ses 8 octets d'en-tête) `[DS][COMMUNAUTÉ]`.
#[binread]
#[br(little)]
struct FinfHead {
    _font_type: u8,
    line_feed: u8,
    alternate: u16,
    default_width: GlyphWidth,
    _encoding: u8,
}

/// La partie fixe du bloc `CGLP` `[DS][COMMUNAUTÉ]`.
#[binread]
#[br(little)]
struct CglpHead {
    cell_width: u8,
    cell_height: u8,
    /// Octets par case.
    cell_size: u16,
    baseline: i8,
    _max_width: u8,
    /// 1 ou 2 bits par pixel.
    bpp: u8,
    _flags: u8,
}

/// La partie fixe d'un bloc `CWDH` : la plage de cases couverte (bornes comprises).
#[binread]
#[br(little)]
struct CwdhHead {
    first: u16,
    last: u16,
    _next: u32,
}

/// La partie fixe d'un bloc `CMAP` : la plage de codes, la méthode (0 directe : case = début +
/// écart ; 1 table : une case par code, `0xFFFF` = aucune ; 2 liste de couples code, case).
#[binread]
#[br(little)]
struct CmapHead {
    first: u16,
    last: u16,
    method: u16,
    _reserved: u16,
    _next: u32,
}

/// Les largeurs d'une lettre : décalage du dessin dans la case, largeur dessinée, avance.
#[binread]
#[br(little)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphWidth {
    pub left: i8,
    pub glyph: u8,
    pub advance: u8,
}

/// Une police décodée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    /// Interligne, en pixels.
    pub line_feed: u8,
    /// La case montrée pour un code absent.
    pub alternate: u16,
    pub cell_width: u8,
    pub cell_height: u8,
    /// La ligne de base, comptée depuis le haut de la case.
    pub baseline: i8,
    /// 1 ou 2 bits par pixel.
    pub bpp: u8,
    cell_size: usize,
    glyphs: Vec<u8>,
    default_width: GlyphWidth,
    widths: BTreeMap<u16, GlyphWidth>,
    map: BTreeMap<u16, u16>,
}

impl Font {
    /// La case du caractère `code` (sa case de remplacement s'il est absent).
    pub fn index(&self, code: u16) -> u16 {
        self.map.get(&code).copied().unwrap_or(self.alternate)
    }

    /// Les largeurs de la case `index` (celles par défaut si la table ne la couvre pas).
    pub fn width(&self, index: u16) -> GlyphWidth {
        self.widths
            .get(&index)
            .copied()
            .unwrap_or(self.default_width)
    }

    /// La valeur du pixel `(x, y)` de la case `index` (0 = transparent ; 1 à 3) : les pixels
    /// sont rangés ligne par ligne, le premier dans les bits de poids fort du premier octet.
    pub fn pixel(&self, index: u16, x: u32, y: u32) -> u8 {
        let (w, h) = (u32::from(self.cell_width), u32::from(self.cell_height));
        if x >= w || y >= h {
            return 0;
        }
        let bpp = u32::from(self.bpp);
        let bit = (y * w + x) * bpp;
        let start = usize::from(index) * self.cell_size;
        let Some(&byte) = self.glyphs.get(start + (bit / 8) as usize) else {
            return 0;
        };
        let shift = 8 - bpp - bit % 8;
        (byte >> shift) & ((1 << bpp) - 1) as u8
    }
}

/// Lit un fichier NFTR (déjà décompressé).
pub fn read_font(bytes: &[u8]) -> Result<Font, FormatError> {
    let container = Container::read(bytes, b"NFTR")?;
    let finf: FinfHead = read_at(container.require(b"FINF", "FINF")?, 0)?;
    let cglp = container.require(b"CGLP", "CGLP")?;
    let head: CglpHead = read_at(cglp, 0)?;
    if head.bpp == 0 || head.bpp > 8 {
        return Err(FormatError::UnknownValue {
            field: "NFTR : bits par pixel",
            value: head.bpp.into(),
        });
    }
    let mut widths = BTreeMap::new();
    let mut map = BTreeMap::new();
    for &(magic, content) in &container.blocks {
        match &magic {
            // Les signatures sont rangées à l'envers dans le fichier.
            b"HDWC" => {
                let h: CwdhHead = read_at(content, 0)?;
                for (k, index) in (h.first..=h.last).enumerate() {
                    let w: GlyphWidth = read_at(content, 8 + 3 * k)?;
                    widths.insert(index, w);
                }
            }
            b"PAMC" => {
                let h: CmapHead = read_at(content, 0)?;
                let info = 12;
                match h.method {
                    0 => {
                        let base = u16::from_le_bytes(
                            slice_at(content, info, 2, "NFTR : CMAP direct")?
                                .try_into()
                                .unwrap_or([0, 0]),
                        );
                        for code in h.first..=h.last {
                            map.insert(code, base + (code - h.first));
                        }
                    }
                    1 => {
                        for (k, code) in (h.first..=h.last).enumerate() {
                            let p = slice_at(content, info + 2 * k, 2, "NFTR : CMAP table")?;
                            let index = u16::from_le_bytes([p[0], p[1]]);
                            if index != 0xFFFF {
                                map.insert(code, index);
                            }
                        }
                    }
                    2 => {
                        let n = slice_at(content, info, 2, "NFTR : CMAP liste")?;
                        let n = usize::from(u16::from_le_bytes([n[0], n[1]]));
                        for k in 0..n {
                            let p = slice_at(content, info + 2 + 4 * k, 4, "NFTR : CMAP liste")?;
                            map.insert(
                                u16::from_le_bytes([p[0], p[1]]),
                                u16::from_le_bytes([p[2], p[3]]),
                            );
                        }
                    }
                    value => {
                        return Err(FormatError::UnknownValue {
                            field: "NFTR : méthode de CMAP",
                            value: value.into(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(Font {
        line_feed: finf.line_feed,
        alternate: finf.alternate,
        cell_width: head.cell_width,
        cell_height: head.cell_height,
        baseline: head.baseline,
        bpp: head.bpp,
        cell_size: usize::from(head.cell_size),
        glyphs: cglp.get(8..).unwrap_or_default().to_vec(),
        default_width: finf.default_width,
        widths,
        map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2d::build_file;

    /// Une police minuscule faite à la main : 2 cases de 4 × 2 à 1 bit, « A » (65) → case 1
    /// par une table directe.
    #[test]
    fn reads_a_tiny_handmade_font() {
        let mut finf = vec![0, 12, 0, 0, 0, 4, 4, 1];
        finf.extend([0u8; 12]);
        // Case 0 vide ; case 1 : 1001 / 0110 (un octet par case).
        let cglp = vec![4, 2, 1, 0, 1, 4, 1, 0, 0x00, 0b1001_0110];
        let mut cwdh = vec![1, 0, 1, 0, 0, 0, 0, 0];
        cwdh.extend([1, 2, 3]);
        let mut cmap = vec![65, 0, 65, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        cmap.extend([1, 0]);
        let file = build_file(
            b"NFTR",
            &[
                (b"FINF", finf),
                (b"CGLP", cglp),
                (b"CWDH", cwdh),
                (b"CMAP", cmap),
            ],
        );
        let font = read_font(&file).expect("police");
        assert_eq!(font.index(65), 1);
        assert_eq!(font.index(66), 0, "absent : case de remplacement");
        assert_eq!(
            font.width(1),
            GlyphWidth {
                left: 1,
                glyph: 2,
                advance: 3
            }
        );
        assert_eq!(font.width(0).advance, 4, "largeur par défaut");
        let row = |y| (0..4).map(|x| font.pixel(1, x, y)).collect::<Vec<_>>();
        assert_eq!((row(0), row(1)), (vec![1, 0, 0, 1], vec![0, 1, 1, 0]));
    }
}
