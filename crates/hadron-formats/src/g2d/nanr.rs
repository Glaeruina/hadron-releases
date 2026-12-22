//! NANR : les animations de cellules (« quelle cellule montrer, et combien d'images »).
//!
//! Bloc `ABNK` : des **séquences** (une par animation), chacune une liste d'**images clés**
//! (n° de cellule, durée en images, et parfois un déplacement, une rotation, une échelle).
//! Un NMAR (animation de multicellules) a la même forme : il est lu ici aussi.

use binrw::binread;

use super::{Container, read_labels, slice_at};
use crate::FormatError;
use crate::nitro::read_at;

/// La partie fixe du bloc `ABNK` (après ses 8 octets d'en-tête) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct AbnkHead {
    sequence_count: u16,
    /// Nombre total d'images clés (chaque séquence donne aussi le sien).
    #[br(temp)]
    _frame_count: u16,
    /// Les trois tables, comptées depuis le contenu du bloc.
    sequence_offset: u32,
    frame_offset: u32,
    element_offset: u32,
}

/// Une séquence telle qu'écrite (16 octets) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct SequenceEntry {
    frame_count: u16,
    loop_start: u16,
    /// 16 bits faibles : sorte d'élément ; 16 bits forts : cellule (1) ou multicellule (2).
    kind: u32,
    play_mode: u32,
    /// Première image, comptée depuis la table des images.
    first_frame: u32,
}

/// Une image clé telle qu'écrite (8 octets) [DS][COMMUNAUTÉ].
#[binread]
#[br(little)]
struct FrameEntry {
    /// L'élément, compté depuis la table des éléments.
    element: u32,
    /// Durée, en images de 1/60 s [DS][COMMUNAUTÉ] ; ce que CRA en fait est [INCONNU].
    duration: u16,
    #[br(temp)]
    _padding: u16,
}

/// Ce que porte chaque image clé d'une séquence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementKind {
    /// Le n° de cellule seul (2 octets).
    Index,
    /// N° de cellule, rotation, échelle, déplacement (16 octets).
    Srt,
    /// N° de cellule et déplacement (8 octets).
    Translation,
}

/// Comment une séquence se joue (`NNSG2dAnimationPlayMode`) [DS][COMMUNAUTÉ].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PlayMode {
    /// Une fois, puis arrêt sur la dernière image.
    Forward,
    /// En boucle (à partir de `loop_start`).
    ForwardLoop,
    /// Aller puis retour, une fois.
    PingPong,
    /// Aller-retour en boucle.
    PingPongLoop,
}

/// Rotation, échelle et déplacement d'une image clé `Srt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Srt {
    /// Angle sur 16 bits (65 536 = un tour) [DS][COMMUNAUTÉ].
    pub rotation: u16,
    /// Échelles en virgule fixe 20.12 (4 096 = 1).
    pub scale_x: i32,
    pub scale_y: i32,
    /// Déplacement en pixels.
    pub x: i16,
    pub y: i16,
}

/// Ce que montre une image clé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameElement {
    Index { cell: u16 },
    Srt { cell: u16, srt: Srt },
    Translation { cell: u16, x: i16, y: i16 },
}

impl FrameElement {
    /// Le n° de cellule montré.
    pub fn cell(&self) -> u16 {
        match *self {
            FrameElement::Index { cell }
            | FrameElement::Srt { cell, .. }
            | FrameElement::Translation { cell, .. } => cell,
        }
    }
}

/// Une image clé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// Durée en images.
    pub duration: u16,
    pub element: FrameElement,
}

/// Une séquence (une animation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// 1 = cellules (NCER), 2 = multicellules (NMCR) [DS][COMMUNAUTÉ].
    pub kind: u16,
    pub element: ElementKind,
    pub play_mode: PlayMode,
    /// Image où reprend la boucle.
    pub loop_start: u16,
    pub frames: Vec<Frame>,
}

/// Un fichier NANR décodé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationBank {
    pub version: u16,
    pub sequences: Vec<Sequence>,
    /// Noms des séquences (bloc `LABL`), s'il y en a.
    pub labels: Vec<String>,
    /// Signatures des blocs, à l'endroit.
    pub blocks: Vec<String>,
}

/// Lit un fichier NANR (déjà décompressé).
pub fn read_animation_bank(bytes: &[u8]) -> Result<AnimationBank, FormatError> {
    read_bank(bytes, b"NANR")
}

/// Lit un fichier NMAR (animation de multicellules, déjà décompressé).
///
/// Même bloc `ABNK` qu'un NANR [DS][COMMUNAUTÉ] : seule la signature change, et chaque image
/// clé désigne une **multicellule** du NMCR voisin au lieu d'une cellule (`Sequence::kind`
/// vaut 2, `FrameElement::cell` rend alors le n° de multicellule) [CRA][CONFIRMÉ EXP-067].
pub fn read_multi_cell_animation_bank(bytes: &[u8]) -> Result<AnimationBank, FormatError> {
    read_bank(bytes, b"NMAR")
}

/// La lecture commune des NANR et des NMAR, signature `magic` à l'endroit.
fn read_bank(bytes: &[u8], magic: &[u8; 4]) -> Result<AnimationBank, FormatError> {
    let container = Container::read(bytes, magic)?;
    let block = container.require(b"ABNK", "ABNK")?;
    let head: AbnkHead = read_at(block, 0)?;
    let (frames_at, elements_at) = (head.frame_offset as usize, head.element_offset as usize);

    let mut sequences = Vec::with_capacity(usize::from(head.sequence_count));
    for i in 0..usize::from(head.sequence_count) {
        let entry: SequenceEntry = read_at(block, head.sequence_offset as usize + 16 * i)?;
        let element = match entry.kind & 0xFFFF {
            0 => ElementKind::Index,
            1 => ElementKind::Srt,
            2 => ElementKind::Translation,
            value => {
                return Err(FormatError::UnknownValue {
                    field: "NANR : sorte d'élément",
                    value,
                });
            }
        };
        let play_mode = match entry.play_mode {
            1 => PlayMode::Forward,
            2 => PlayMode::ForwardLoop,
            3 => PlayMode::PingPong,
            4 => PlayMode::PingPongLoop,
            value => {
                return Err(FormatError::UnknownValue {
                    field: "NANR : mode de lecture",
                    value,
                });
            }
        };
        let mut frames = Vec::with_capacity(usize::from(entry.frame_count));
        for k in 0..usize::from(entry.frame_count) {
            let frame: FrameEntry = read_at(block, frames_at + entry.first_frame as usize + 8 * k)?;
            frames.push(Frame {
                duration: frame.duration,
                element: read_element(block, elements_at + frame.element as usize, element)?,
            });
        }
        sequences.push(Sequence {
            kind: (entry.kind >> 16) as u16,
            element,
            play_mode,
            loop_start: entry.loop_start,
            frames,
        });
    }

    Ok(AnimationBank {
        version: container.version,
        labels: read_labels(&container, sequences.len()),
        sequences,
        blocks: container.names(),
    })
}

/// Lit l'élément d'une image clé à l'octet `at` du bloc.
fn read_element(block: &[u8], at: usize, kind: ElementKind) -> Result<FrameElement, FormatError> {
    let size = match kind {
        ElementKind::Index => 2,
        ElementKind::Srt => 16,
        ElementKind::Translation => 8,
    };
    let b = slice_at(block, at, size, "NANR : élément")?;
    let u16_at = |k: usize| u16::from_le_bytes([b[k], b[k + 1]]);
    let i16_at = |k: usize| i16::from_le_bytes([b[k], b[k + 1]]);
    let i32_at = |k: usize| i32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
    let cell = u16_at(0);
    Ok(match kind {
        ElementKind::Index => FrameElement::Index { cell },
        ElementKind::Srt => FrameElement::Srt {
            cell,
            srt: Srt {
                rotation: u16_at(2),
                scale_x: i32_at(4),
                scale_y: i32_at(8),
                x: i16_at(12),
                y: i16_at(14),
            },
        },
        // Octets 2–3 : bourrage.
        ElementKind::Translation => FrameElement::Translation {
            cell,
            x: i16_at(4),
            y: i16_at(6),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::{build_file, le};
    use super::*;

    #[test]
    fn reads_a_looping_sequence_of_two_cells() {
        // En-tête : 1 séquence, 2 images ; tables à 24, 40 et 56 (+ 2 mots inutilisés).
        let mut block = le(&[(1, 2), (2, 2), (24, 4), (40, 4), (56, 4), (0, 4), (0, 4)]);
        // Séquence : 2 images, boucle à l'image 1, cellules + index, en boucle, image 0.
        block.extend(le(&[(2, 2), (1, 2), (0x0001_0000, 4), (2, 4), (0, 4)]));
        // Images : élément 0 pendant 4 images, élément 4 pendant 6.
        block.extend(le(&[
            (0, 4),
            (4, 2),
            (0xBEEF, 2),
            (4, 4),
            (6, 2),
            (0xBEEF, 2),
        ]));
        // Éléments : cellule 7 (+ bourrage), cellule 9.
        block.extend(le(&[(7, 2), (0xBEEF, 2), (9, 2), (0, 2)]));
        let bank = read_animation_bank(&build_file(b"NANR", &[(b"ABNK", block)])).unwrap();

        let sequence = &bank.sequences[0];
        assert_eq!(sequence.kind, 1);
        assert_eq!(sequence.play_mode, PlayMode::ForwardLoop);
        assert_eq!(sequence.loop_start, 1);
        let cells: Vec<_> = sequence
            .frames
            .iter()
            .map(|f| (f.element.cell(), f.duration))
            .collect();
        assert_eq!(cells, [(7, 4), (9, 6)]);
    }

    #[test]
    fn reads_a_multi_cell_animation() {
        // Un NMAR : 1 séquence de 1 image, multicellules (2) + index, en boucle ; la
        // multicellule n° 3 pendant 360 images.
        let mut block = le(&[(1, 2), (1, 2), (24, 4), (40, 4), (48, 4), (0, 4), (0, 4)]);
        block.extend(le(&[(1, 2), (0, 2), (0x0002_0000, 4), (2, 4), (0, 4)]));
        block.extend(le(&[(0, 4), (360, 2), (0xBEEF, 2), (3, 2), (0xCCCC, 2)]));
        let file = build_file(b"NMAR", &[(b"ABNK", block)]);
        let bank = read_multi_cell_animation_bank(&file).unwrap();
        let sequence = &bank.sequences[0];
        assert_eq!(sequence.kind, 2);
        assert_eq!(
            (
                sequence.frames[0].element.cell(),
                sequence.frames[0].duration
            ),
            (3, 360)
        );
        // La signature compte : un NMAR n'est pas un NANR.
        assert!(matches!(
            read_animation_bank(&file),
            Err(FormatError::WrongMagic { .. })
        ));
    }

    #[test]
    fn reads_srt_element() {
        let mut b = le(&[(3, 2), (0x4000, 2), (0x1000, 4), (0x2000, 4)]);
        b.extend(le(&[((-5i16) as u16 as u32, 2), (12, 2)]));
        let element = read_element(&b, 0, ElementKind::Srt).unwrap();
        assert_eq!(
            element,
            FrameElement::Srt {
                cell: 3,
                srt: Srt {
                    rotation: 0x4000,
                    scale_x: 0x1000,
                    scale_y: 0x2000,
                    x: -5,
                    y: 12,
                },
            }
        );
    }
}
