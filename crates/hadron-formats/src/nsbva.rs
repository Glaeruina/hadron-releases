//! Animations de visibilité NitroSystem `BVA0` (fichiers `.nsbva`) [DS][COMMUNAUTÉ apicula].
//!
//! Image : un tableau de cases à cocher, une ligne par image d'animation et une case par os :
//! cochée, l'os (et ce qu'il porte) est dessiné ; décochée, il disparaît. Dans CRA, deux
//! arènes en ont une (`stage027` : piliers de feu ; `stage033` : la bûche de la rivière).
//!
//! Forme (vérifiée sur les deux fichiers de CRA, EXP-036 pas 3e) :
//! - l'en-tête commun, un bloc `VIS0` ; à `VIS0 + 8`, la liste nommée des animations (une
//!   par fichier), adresse de chacune depuis `VIS0` ;
//! - l'animation : signature `V` `\0` `A` `V`, nombre d'images (`u16`), nombre d'os (`u16`),
//!   taille de l'animation (`u32`, en-tête compris), puis les cases, **un bit par (image, os)**,
//!   rangées en mots de 32 bits : la case de l'os `j` à l'image `f` est le bit
//!   `(f × os + j) mod 32` du mot `(f × os + j) / 32`.
//!
//! Description et preuves : `docs/re/formats/nsbva.md`.

use binrw::binread;

use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::{FormatError, text};

/// Une animation de visibilité : un nom, un nombre d'images et d'os, les cases en mots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visibility {
    pub name: String,
    pub frame_count: u16,
    pub bone_count: u16,
    /// Les cases, 32 par mot (voir l'en-tête du module).
    pub words: Vec<u32>,
}

impl Visibility {
    /// Le mot qui porte la case de l'os `bone` à l'image `frame`, **réduit à cette case** :
    /// 0 si l'os est caché, sinon une puissance de 2. C'est la valeur que CRA range dans le
    /// mot `+0x00` d'un objet de collision `[CRA][CONFIRMÉ EXP-036]` (relevé 14 : 603 tours
    /// identiques pour la bûche de `stage033`). Hors du tableau (image ou os trop grand) : 0.
    pub fn word(&self, frame: u16, bone: usize) -> u32 {
        if frame >= self.frame_count || bone >= usize::from(self.bone_count) {
            return 0;
        }
        let index = usize::from(frame) * usize::from(self.bone_count) + bone;
        self.words
            .get(index / 32)
            .map_or(0, |word| word & (1 << (index % 32)))
    }

    /// L'os `bone` est-il dessiné à l'image `frame` ?
    pub fn is_visible(&self, frame: u16, bone: usize) -> bool {
        self.word(frame, bone) != 0
    }
}

/// L'en-tête d'une animation de visibilité.
#[binread]
#[br(little, magic = b"V\0AV")]
struct VisibilityHeader {
    frame_count: u16,
    bone_count: u16,
    /// Taille de l'animation, ces 12 octets compris (`stage033` : 0x1524 = 12 + 5 400).
    #[br(temp)]
    size: u32,
    #[br(count = size.saturating_sub(12) / 4)]
    words: Vec<u32>,
}

/// Lit les animations d'un fichier `BVA0` (une par fichier dans CRA).
pub fn read_visibilities(bytes: &[u8]) -> Result<Vec<Visibility>, FormatError> {
    let header = read_header(bytes, b"BVA0")?;
    let vis0 =
        find_block(bytes, &header, b"VIS0").ok_or(FormatError::OutOfBounds("bloc VIS0 absent"))?;
    let list: Dict<OffsetEntry> = read_at(bytes, vis0 + 8)?;
    list.entries
        .iter()
        .zip(&list.names)
        .map(|(entry, name)| {
            let h: VisibilityHeader = read_at(bytes, vis0 + entry.offset as usize)?;
            // Assez de cases pour chaque (image, os) : sinon le fichier est tronqué.
            let needed = (usize::from(h.frame_count) * usize::from(h.bone_count)).div_ceil(32);
            if h.words.len() < needed {
                return Err(FormatError::OutOfBounds("cases de visibilité tronquées"));
            }
            Ok(Visibility {
                name: text(name),
                frame_count: h.frame_count,
                bone_count: h.bone_count,
                words: h.words,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_one_bit_of_the_word() {
        // 3 images × 12 os = 36 cases : 2 mots. Os 11 à l'image 0 = bit 11 ; à l'image 1 =
        // bit 23 ; à l'image 2 = case 35 = bit 3 du 2ᵉ mot.
        let v = Visibility {
            name: String::new(),
            frame_count: 3,
            bone_count: 12,
            words: vec![1 << 11 | 1 << 23, 0],
        };
        assert_eq!(v.word(0, 11), 2048);
        assert_eq!(v.word(1, 11), 1 << 23);
        assert!(!v.is_visible(2, 11));
        assert_eq!(v.word(3, 11), 0, "hors du tableau");
    }
}
