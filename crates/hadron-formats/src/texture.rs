//! Décodage des pixels d'une texture : des numéros de couleur aux couleurs `RGBA`.
//!
//! Trois formats seulement, ceux qu'emploie CRA (Phase 3, choix du développeur) :
//! 256 couleurs, 16 couleurs et A3I5. Description et preuves : `docs/re/formats/nsbmd.md`,
//! section « Pixels ».

use crate::color::{Rgba, expand5};
use crate::{FormatError, TextureFormat, TextureInfo};

/// Décode les pixels d'une texture en couleurs `RGBA`.
///
/// - `pixels` : les octets de la texture (voir `TextureSet::texture_bytes`) ;
/// - `palette` : les couleurs de sa palette, déjà converties (voir `decode_colors`).
///
/// Le résultat contient `largeur × hauteur` couleurs, rangées ligne par ligne, de haut
/// en bas et de gauche à droite (pas de tuiles pour les textures 3D) [DS][SOURCE GBATEK].
pub fn decode_texture(
    info: &TextureInfo,
    pixels: &[u8],
    palette: &[Rgba],
) -> Result<Vec<Rgba>, FormatError> {
    let pixels = pixels
        .get(..info.data_len())
        .ok_or_else(|| FormatError::TextureTooShort {
            texture: info.name.clone(),
        })?;

    // Étape 1 : pour chaque pixel, un couple (numéro de couleur, opacité).
    let samples: Vec<(usize, u8)> = match info.format {
        // Un octet = un pixel = un numéro de 0 à 255.
        TextureFormat::Palette256 => pixels.iter().map(|&b| (usize::from(b), 255)).collect(),
        // Un octet = deux pixels : le demi-octet du bas d'abord, puis celui du haut
        // [CONFIRMÉ, relevé du 2026-11-14 contre apicula : 4 096 pixels sur 4 096].
        TextureFormat::Palette16 => pixels
            .iter()
            .flat_map(|&b| [b & 0x0F, b >> 4])
            .map(|index| (usize::from(index), 255))
            .collect(),
        // Un octet = un pixel : bits 0 à 4 = numéro (0 à 31), bits 5 à 7 = opacité (0 à 7).
        TextureFormat::A3I5 => pixels
            .iter()
            .map(|&b| (usize::from(b & 0x1F), expand_alpha3(b >> 5)))
            .collect(),
        other => return Err(FormatError::UnsupportedTextureFormat(other)),
    };

    // Étape 2 : chaque numéro devient la couleur de la palette.
    samples
        .into_iter()
        .map(|(index, alpha)| {
            let &[r, g, b, _] = palette
                .get(index)
                .ok_or_else(|| FormatError::PaletteTooShort {
                    texture: info.name.clone(),
                    index,
                })?;
            // « Couleur 0 transparente » ne vaut que pour les formats à palette pure
            // [DS][SOURCE GBATEK] ; A3I5 porte sa propre opacité.
            let transparent =
                info.color0_transparent && index == 0 && info.format != TextureFormat::A3I5;
            Ok([r, g, b, if transparent { 0 } else { alpha }])
        })
        .collect()
}

/// Opacité de 3 bits (0 à 7) → 0 à 255, en passant par 5 bits comme le matériel :
/// `a × 4 + a / 2` [DS][SOURCE GBATEK], puis la même mise à l'échelle que les couleurs.
///
/// Donne 0, 33, 74, 107, 148, 181, 222, 255 : les valeurs des PNG d'apicula
/// [CONFIRMÉ, relevé du 2026-11-14 sur 12 288 pixels A3I5].
fn expand_alpha3(a: u8) -> u8 {
    let a5 = (u16::from(a) << 2) | (u16::from(a) >> 1);
    expand5(a5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une fausse texture 2×1 (le format exige 8×8 au moins, mais le décodeur ne regarde
    /// que `data_len`, calculé depuis largeur et hauteur).
    fn info(format: TextureFormat, color0_transparent: bool) -> TextureInfo {
        TextureInfo {
            name: "essai".into(),
            format,
            width: 2,
            height: 1,
            used_width: 2,
            used_height: 1,
            color0_transparent,
            data_offset: 0,
            palette: None,
            materials: Vec::new(),
        }
    }

    const RED: Rgba = [255, 0, 0, 255];
    const GREEN: Rgba = [0, 255, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 255];

    #[test]
    fn palette256_one_byte_per_pixel() {
        let out = decode_texture(
            &info(TextureFormat::Palette256, false),
            &[2, 1],
            &[RED, GREEN, BLUE],
        );
        assert_eq!(out.unwrap(), vec![BLUE, GREEN]);
    }

    #[test]
    fn palette16_low_nibble_first() {
        // 0x21 : demi-octet du bas = 1 (vert), du haut = 2 (bleu).
        let out = decode_texture(
            &info(TextureFormat::Palette16, false),
            &[0x21],
            &[RED, GREEN, BLUE],
        );
        assert_eq!(out.unwrap(), vec![GREEN, BLUE]);
    }

    #[test]
    fn color0_transparent_keeps_rgb() {
        let out = decode_texture(
            &info(TextureFormat::Palette256, true),
            &[0, 1],
            &[RED, GREEN],
        );
        assert_eq!(out.unwrap(), vec![[255, 0, 0, 0], GREEN]);
    }

    #[test]
    fn a3i5_alpha_and_index() {
        // 0b111_00010 : opacité 7, couleur 2 ; 0b001_00001 : opacité 1, couleur 1.
        let out = decode_texture(
            &info(TextureFormat::A3I5, true),
            &[0b111_00010, 0b001_00001],
            &[RED, GREEN, BLUE],
        );
        assert_eq!(out.unwrap(), vec![BLUE, [0, 255, 0, 33]]);
    }

    #[test]
    fn alpha3_table() {
        let table: Vec<u8> = (0..8).map(expand_alpha3).collect();
        assert_eq!(table, [0, 33, 74, 107, 148, 181, 222, 255]);
    }

    #[test]
    fn errors() {
        let i = info(TextureFormat::Palette256, false);
        assert!(matches!(
            decode_texture(&i, &[0], &[RED]),
            Err(FormatError::TextureTooShort { .. })
        ));
        assert!(matches!(
            decode_texture(&i, &[0, 5], &[RED]),
            Err(FormatError::PaletteTooShort { index: 5, .. })
        ));
        assert!(matches!(
            decode_texture(&info(TextureFormat::Direct, false), &[0; 4], &[]),
            Err(FormatError::UnsupportedTextureFormat(TextureFormat::Direct))
        ));
    }
}
