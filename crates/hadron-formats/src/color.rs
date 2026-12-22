//! Couleurs de la DS : du format `BGR555` (2 octets) au format `RGBA` (4 octets).
//!
//! Description et preuves : `docs/re/formats/nsbmd.md`, section « Couleurs ».

/// Une couleur prête pour une image PNG : rouge, vert, bleu, opacité, de 0 à 255 chacun.
pub type Rgba = [u8; 4];

/// Convertit une couleur `BGR555` en `RGBA` opaque.
///
/// Le mot de 16 bits range trois nombres de 5 bits (0 à 31) [DS][SOURCE GBATEK] :
/// bits 0 à 4 = rouge, 5 à 9 = vert, 10 à 14 = bleu ; le bit 15 ne sert pas ici.
pub fn bgr555_to_rgba(value: u16) -> Rgba {
    [
        expand5(value & 0x1F),
        expand5((value >> 5) & 0x1F),
        expand5((value >> 10) & 0x1F),
        255,
    ]
}

/// Passe un nombre de 0 à 31 à l'échelle 0 à 255 : `(c << 3) | (c >> 2)`.
///
/// `c << 3` multiplie par 8 (31 → 248) ; `| (c >> 2)` recopie les 3 bits du haut dans
/// les 3 bits du bas, pour que 31 donne bien 255. C'est la formule d'apicula
/// [CONFIRMÉ, relevé du 2026-11-14 : 137 couleurs sur 137 d'un de ses PNG].
pub(crate) fn expand5(c: u16) -> u8 {
    ((c << 3) | (c >> 2)) as u8
}

/// Lit une suite de couleurs `BGR555` (2 octets chacune, little-endian).
///
/// Un octet seul à la fin (nombre impair) est ignoré.
pub fn decode_colors(bytes: &[u8]) -> Vec<Rgba> {
    // `as_chunks::<2>()` coupe en paires `[u8; 2]` (le `.0`) et met à part le reste (le `.1`).
    let (pairs, _leftover) = bytes.as_chunks::<2>();
    pairs
        .iter()
        .map(|&pair| bgr555_to_rgba(u16::from_le_bytes(pair)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extremes_and_primaries() {
        assert_eq!(bgr555_to_rgba(0x0000), [0, 0, 0, 255]); // noir
        assert_eq!(bgr555_to_rgba(0x7FFF), [255, 255, 255, 255]); // blanc
        assert_eq!(bgr555_to_rgba(0x001F), [255, 0, 0, 255]); // rouge : bits 0 à 4
        assert_eq!(bgr555_to_rgba(0x03E0), [0, 255, 0, 255]); // vert : bits 5 à 9
        assert_eq!(bgr555_to_rgba(0x7C00), [0, 0, 255, 255]); // bleu : bits 10 à 14
    }

    #[test]
    fn bit_15_is_ignored() {
        assert_eq!(bgr555_to_rgba(0x8000), bgr555_to_rgba(0x0000));
    }

    #[test]
    fn middle_value() {
        // 16 = 0b10000 → 0b10000_100 = 132 (et non 128 = 16 × 8).
        assert_eq!(bgr555_to_rgba(16), [132, 0, 0, 255]);
    }

    #[test]
    fn decodes_little_endian_pairs() {
        // `1F 00` = 0x001F (rouge), puis `E0 03` = 0x03E0 (vert) ; le `FF` final est seul.
        assert_eq!(
            decode_colors(&[0x1F, 0x00, 0xE0, 0x03, 0xFF]),
            vec![[255, 0, 0, 255], [0, 255, 0, 255]]
        );
    }
}
