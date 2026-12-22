//! NCER : les cellules de sprites (« un sprite fait de plusieurs morceaux »).
//!
//! Le matériel de la DS dessine des **OBJ** : des rectangles de 8 × 8 à 64 × 64 pixels,
//! décrits chacun par trois mots de 16 bits (attributs OAM). Une cellule est une liste de
//! ces OBJ, placés autour d'un point d'origine : « P1 », un chiffre, un panneau…

use binrw::binread;

use super::{Container, read_labels, slice_at};
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `CEBK` (après ses 8 octets d'en-tête) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct CebkHead {
    /// Nombre de cellules.
    cell_count: u16,
    /// Bit 0 : chaque cellule porte un rectangle englobant (entrée de 16 octets au lieu de 8).
    bank_attributes: u16,
    /// Début de la table des cellules, compté depuis le contenu du bloc (24 en pratique).
    cell_offset: u32,
    /// Mappage des tuiles : 0 à 3 = 1D, écart 32 à 256 octets ; 4 = 2D.
    mapping: u32,
    /// Données de transfert en mémoire vidéo (0 = aucune).
    vram_transfer: u32,
    #[br(temp)]
    _unused: u32,
    /// Données étendues de l'utilisateur (0 = aucune).
    user_extended: u32,
}

/// Une entrée de la table des cellules [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct CellEntry {
    obj_count: u16,
    attributes: u16,
    /// Début des OBJ de la cellule, compté depuis le début de la zone des OBJ.
    obj_offset: u32,
}

/// Mappage des tuiles d'après le fichier NCER (`NNSG2dCharacterDataMapingType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CellMapping {
    /// 1D : le numéro de tuile compte des pas de `boundary` octets (32, 64, 128, 256).
    OneD { boundary: u32 },
    /// 2D : image de 32 tuiles de large.
    TwoD,
}

/// Les quatre emplois d'un OBJ (attribut 0, bits 10–11) [DS][SOURCE GBATEK].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ObjMode {
    Normal,
    /// Mélangé à ce qui est derrière.
    SemiTransparent,
    /// Fenêtre (masque), jamais dessiné.
    Window,
    /// Pixels directs (bitmap 16 bits).
    Bitmap,
}

/// Un morceau de sprite : les trois attributs OAM, bruts, avec leurs lectures.
///
/// Sens des bits : [DS][SOURCE GBATEK, « LCD OBJ - OAM Attributes »].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obj {
    pub attributes: [u16; 3],
}

/// Taille en pixels selon (forme, taille) [DS][SOURCE GBATEK].
const OBJ_SIZES: [[(u32, u32); 4]; 3] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)], // carré
    [(16, 8), (32, 8), (32, 16), (64, 32)], // large
    [(8, 16), (8, 32), (16, 32), (32, 64)], // haut
];

impl Obj {
    /// Position verticale : 8 bits signés (−128 à 127), autour de l'origine de la cellule.
    pub fn y(&self) -> i32 {
        i32::from(self.attributes[0] as u8 as i8)
    }

    /// Position horizontale : 9 bits signés (−256 à 255).
    pub fn x(&self) -> i32 {
        let raw = i32::from(self.attributes[1] & 0x1FF);
        if raw >= 0x100 { raw - 0x200 } else { raw }
    }

    /// Attribut 0, bit 8 : OBJ tourné / agrandi (affine).
    pub fn affine(&self) -> bool {
        self.attributes[0] & 0x100 != 0
    }

    /// Attribut 0, bit 9 : pour un OBJ affine, zone de dessin doublée ; sinon, OBJ caché.
    pub fn bit9(&self) -> bool {
        self.attributes[0] & 0x200 != 0
    }

    /// Attribut 0, bits 10–11.
    pub fn mode(&self) -> ObjMode {
        match (self.attributes[0] >> 10) & 3 {
            0 => ObjMode::Normal,
            1 => ObjMode::SemiTransparent,
            2 => ObjMode::Window,
            _ => ObjMode::Bitmap,
        }
    }

    /// Attribut 0, bit 12 : mosaïque.
    pub fn mosaic(&self) -> bool {
        self.attributes[0] & 0x1000 != 0
    }

    /// Attribut 0, bit 13 : 256 couleurs (sinon 16).
    pub fn colors_256(&self) -> bool {
        self.attributes[0] & 0x2000 != 0
    }

    /// Largeur et hauteur en pixels (attribut 0 bits 14–15 = forme, attribut 1 bits 14–15 =
    /// taille). `None` pour la forme 3, interdite.
    pub fn size(&self) -> Option<(u32, u32)> {
        let shape = usize::from(self.attributes[0] >> 14);
        let size = usize::from(self.attributes[1] >> 14);
        OBJ_SIZES.get(shape).map(|row| row[size])
    }

    /// Attribut 1, bits 9–13 : n° des paramètres de rotation (OBJ affine seulement).
    pub fn affine_parameter(&self) -> u8 {
        ((self.attributes[1] >> 9) & 0x1F) as u8
    }

    /// Attribut 1, bit 12 : miroir horizontal (OBJ non affine seulement).
    pub fn hflip(&self) -> bool {
        !self.affine() && self.attributes[1] & 0x1000 != 0
    }

    /// Attribut 1, bit 13 : miroir vertical (OBJ non affine seulement).
    pub fn vflip(&self) -> bool {
        !self.affine() && self.attributes[1] & 0x2000 != 0
    }

    /// Attribut 2, bits 0–9 : numéro de la première tuile.
    pub fn tile(&self) -> u16 {
        self.attributes[2] & 0x3FF
    }

    /// Attribut 2, bits 10–11 : priorité (0 = devant).
    pub fn priority(&self) -> u8 {
        ((self.attributes[2] >> 10) & 3) as u8
    }

    /// Attribut 2, bits 12–15 : palette (16 couleurs).
    pub fn palette(&self) -> u8 {
        (self.attributes[2] >> 12) as u8
    }
}

/// Le rectangle englobant d'une cellule, s'il est rangé (bit 0 des attributs du bloc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellBounds {
    pub max_x: i16,
    pub max_y: i16,
    pub min_x: i16,
    pub min_y: i16,
}

/// Une cellule : ses OBJ et ses attributs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Attributs bruts de la cellule : bits 0–5 = rayon englobant ÷ 4 [DS][COMMUNAUTÉ] ;
    /// le reste (retournements ?) [INCONNU].
    pub attributes: u16,
    /// Rectangle englobant, si le fichier en range.
    pub bounds: Option<CellBounds>,
    /// Les morceaux, dans l'ordre du fichier (le premier est dessiné devant).
    pub objs: Vec<Obj>,
}

/// Un fichier NCER décodé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellBank {
    /// Version du fichier.
    pub version: u16,
    /// Mappage des tuiles.
    pub mapping: CellMapping,
    /// Mot brut du mappage (0 à 4).
    pub mapping_word: u32,
    /// Données de transfert en mémoire vidéo présentes (adresse non nulle).
    pub vram_transfer: bool,
    /// Données étendues de l'utilisateur présentes (adresse non nulle).
    pub user_extended: bool,
    /// Le premier attribut de l'utilisateur de chaque cellule (bloc `TACU`,
    /// `NNSG2dUserExCellAttrBank`), vide sans bloc [DS][COMMUNAUTÉ] ; CRA y range les sons des
    /// pages (`AnimCellFrameSePlay`) [CRA][CONFIRMÉ EXP-073].
    pub user_attributes: Vec<u32>,
    /// Les cellules.
    pub cells: Vec<Cell>,
    /// Noms du bloc `LABL`. Ce ne sont **pas** des noms de cellules : dans CRA, ce sont ceux
    /// des séquences du NANR de même nom [CRA][CONFIRMÉ, `tests/rom_2d.rs` : 582 paires
    /// NCER / NANR sur 592 ont la même liste].
    pub labels: Vec<String>,
    /// Signatures des blocs, à l'endroit.
    pub blocks: Vec<String>,
}

/// Lit un fichier NCER (déjà décompressé).
pub fn read_cell_bank(bytes: &[u8]) -> Result<CellBank, FormatError> {
    let container = Container::read(bytes, b"NCER")?;
    let block = container.require(b"CEBK", "CEBK")?;
    let head: CebkHead = read_at(block, 0)?;
    let mapping = match head.mapping {
        n @ 0..=3 => CellMapping::OneD { boundary: 32 << n },
        4 => CellMapping::TwoD,
        value => {
            return Err(FormatError::UnknownValue {
                field: "NCER : mappage",
                value,
            });
        }
    };
    let with_bounds = head.bank_attributes & 1 != 0;
    let entry_size = if with_bounds { 16 } else { 8 };
    let table = head.cell_offset as usize;
    // La zone des OBJ suit la table des cellules.
    let objs_start = table + usize::from(head.cell_count) * entry_size;

    let mut cells = Vec::with_capacity(usize::from(head.cell_count));
    for i in 0..usize::from(head.cell_count) {
        let at = table + i * entry_size;
        let entry: CellEntry = read_at(block, at)?;
        let bounds = if with_bounds {
            let b = slice_at(block, at + 8, 8, "NCER : rectangle")?;
            let s = |k: usize| i16::from_le_bytes([b[2 * k], b[2 * k + 1]]);
            Some(CellBounds {
                max_x: s(0),
                max_y: s(1),
                min_x: s(2),
                min_y: s(3),
            })
        } else {
            None
        };
        // Chaque OBJ : 6 octets, trois mots de 16 bits.
        let raw = slice_at(
            block,
            objs_start + entry.obj_offset as usize,
            usize::from(entry.obj_count) * 6,
            "NCER : OBJ",
        )?;
        let objs = raw
            .as_chunks::<6>()
            .0
            .iter()
            .map(|b| Obj {
                attributes: [
                    u16::from_le_bytes([b[0], b[1]]),
                    u16::from_le_bytes([b[2], b[3]]),
                    u16::from_le_bytes([b[4], b[5]]),
                ],
            })
            .collect();
        cells.push(Cell {
            attributes: entry.attributes,
            bounds,
            objs,
        });
    }

    let user_attributes = match head.user_extended as usize {
        0 => Vec::new(),
        at => read_user_attributes(block, at)?,
    };
    Ok(CellBank {
        version: container.version,
        mapping,
        mapping_word: head.mapping,
        vram_transfer: head.vram_transfer != 0,
        user_extended: head.user_extended != 0,
        user_attributes,
        labels: read_labels(&container, cells.len()),
        cells,
        blocks: container.names(),
    })
}

/// Le bloc `TACU` à la place `at` du contenu de `CEBK` : `"TACU"`, sa taille, puis (depuis
/// `at + 8`) le nombre de cellules, le nombre d'attributs par cellule, la place de la table des
/// cellules ; chaque entrée de la table donne la place des attributs de sa cellule (toutes les
/// places comptées depuis `at + 8`) [DS][COMMUNAUTÉ]. Rend le premier attribut de chaque cellule.
fn read_user_attributes(block: &[u8], at: usize) -> Result<Vec<u32>, FormatError> {
    let head = slice_at(block, at, 16, "NCER : TACU")?;
    if &head[..4] != b"TACU" {
        return Err(FormatError::UnknownValue {
            field: "NCER : bloc des attributs",
            value: u32::from_le_bytes([head[0], head[1], head[2], head[3]]),
        });
    }
    let base = at + 8;
    let count = usize::from(u16::from_le_bytes([head[8], head[9]]));
    let table = base + u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
    let word = |p: usize| -> Result<u32, FormatError> {
        let b = slice_at(block, p, 4, "NCER : attribut")?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    (0..count)
        .map(|k| word(base + word(table + 4 * k)? as usize))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{build_file, le};
    use super::*;

    /// Un NCER d'une cellule de deux OBJ, mappage 1D 32 octets.
    pub(crate) fn ncer(objs: &[[u16; 3]]) -> Vec<u8> {
        let mut block = le(&[(1, 2), (0, 2), (24, 4), (0, 4), (0, 4), (0, 4), (0, 4)]);
        block.extend(le(&[(objs.len() as u32, 2), (0, 2), (0, 4)]));
        for obj in objs {
            block.extend(obj.iter().flat_map(|w| w.to_le_bytes()));
        }
        build_file(b"NCER", &[(b"CEBK", block)])
    }

    #[test]
    fn reads_cells_and_obj_attributes() {
        // OBJ 0 : y = −8 (0xF8), carré ; x = −16 (0x1F0), taille 1 → 16 × 16 ;
        // tuile 5, priorité 2, palette 3, miroir horizontal.
        let obj = [0x00F8, 0x41F0 | 0x1000, 5 | (2 << 10) | (3 << 12)];
        let bank = read_cell_bank(&ncer(&[obj, [0, 0, 0]])).unwrap();
        assert_eq!(bank.mapping, CellMapping::OneD { boundary: 32 });
        assert_eq!(bank.cells.len(), 1);
        let o = bank.cells[0].objs[0];
        assert_eq!((o.x(), o.y()), (-16, -8));
        assert_eq!(o.size(), Some((16, 16)));
        assert_eq!((o.tile(), o.priority(), o.palette()), (5, 2, 3));
        assert!(o.hflip() && !o.vflip() && !o.affine());
        assert_eq!(o.mode(), ObjMode::Normal);
    }

    #[test]
    fn obj_shapes_follow_gbatek() {
        let size = |shape: u16, size: u16| {
            Obj {
                attributes: [shape << 14, size << 14, 0],
            }
            .size()
        };
        assert_eq!(size(1, 3), Some((64, 32)));
        assert_eq!(size(2, 0), Some((8, 16)));
        assert_eq!(size(3, 0), None);
    }

    #[test]
    fn affine_obj_has_no_flip() {
        // Bit 8 (affine) et bit 12 de l'attribut 1 (qui devient un n° de paramètres).
        let obj = Obj {
            attributes: [0x0100, 0x1000, 0],
        };
        assert!(obj.affine() && !obj.hflip());
        assert_eq!(obj.affine_parameter(), 8);
    }
}
