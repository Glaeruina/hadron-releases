//! Décompression LZ10 (la compression « LZ77 » du BIOS de la DS).
//!
//! Format [DS][SOURCE GBATEK] :
//!
//! - **En-tête** : 4 octets. Octet 0 = `0x10` (le type). Octets 1 à 3 = taille
//!   décompressée, sur 24 bits little-endian.
//! - **Blocs** : un octet de **drapeaux**, puis 8 éléments. Les bits des drapeaux
//!   se lisent du plus fort (bit 7) au plus faible (bit 0), un par élément :
//!   - bit à 0 : **littéral**, un octet recopié tel quel ;
//!   - bit à 1 : **référence arrière**, 2 octets `b0 b1` :
//!     longueur = `(b0 >> 4) + 3` (3 à 18 octets),
//!     recul = `((b0 & 0x0F) << 8 | b1) + 1` (1 à 4 096 octets en arrière).
//! - On s'arrête quand la taille annoncée est atteinte.
//!
//! [CRA][CONFIRMÉ EXP-004] : les fichiers compressés du jeu (suffixe `lz`) commencent
//! tous par `0x10`.

use crate::bytes::read_u32_le;

/// Octet de type d'un flux LZ10 [DS][SOURCE GBATEK].
pub const LZ10_MAGIC: u8 = 0x10;

/// Taille de l'en-tête d'un flux LZ10 : type + taille sur 24 bits.
const HEADER_SIZE: usize = 4;

/// Ce qui peut empêcher de décompresser.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecompressError {
    /// Moins de 4 octets : pas même un en-tête.
    #[error("données trop courtes pour un en-tête de compression ({len} octets)")]
    TooShort { len: usize },

    /// Le premier octet n'est pas le type attendu.
    #[error("type de compression 0x{found:02X} au lieu de 0x{expected:02X}")]
    WrongMagic { found: u8, expected: u8 },

    /// Les données compressées s'arrêtent avant la taille annoncée.
    #[error("flux tronqué : {produced} octets produits sur {expected} annoncés")]
    Truncated { produced: usize, expected: usize },

    /// Une référence arrière recule plus loin que le début de la sortie.
    #[error("référence arrière invalide : recul de {distance} octets après {produced} octets")]
    BadBackReference { produced: usize, distance: usize },

    /// Le flux finit trop tôt : il reste plus d'octets que le simple bourrage.
    #[error("{unread} octets restent après la fin du flux (bourrage attendu : 3 au plus)")]
    TrailingData { unread: usize },
}

/// Bourrage maximal après un flux : la taille est arrondie au multiple de 4 suivant.
///
/// [CRA][CONFIRMÉ EXP-003] : les 4 081 fichiers `*lz` de la ROM USA laissent 0 à 3
/// octets non lus.
const MAX_PADDING: usize = 3;

/// Décompresse un flux LZ10 complet (en-tête compris).
///
/// Les octets qui restent après la fin du flux sont ignorés.
pub fn decompress_lz10(input: &[u8]) -> Result<Vec<u8>, DecompressError> {
    decode_lz10(input).map(|(out, _unread)| out)
}

/// Comme [`decompress_lz10`], mais exige que le flux occupe **tout** `input`, à 3
/// octets de bourrage près.
///
/// Utile pour deviner si des octets sans nom sont du LZ10 : un fichier qui commence
/// par `0x10` par hasard se décompresse rarement en tombant pile sur sa fin.
pub fn decompress_lz10_strict(input: &[u8]) -> Result<Vec<u8>, DecompressError> {
    let (out, unread) = decode_lz10(input)?;
    if unread > MAX_PADDING {
        return Err(DecompressError::TrailingData { unread });
    }
    Ok(out)
}

/// La décompression elle-même : rend la sortie et le nombre d'octets non lus.
fn decode_lz10(input: &[u8]) -> Result<(Vec<u8>, usize), DecompressError> {
    if input.len() < HEADER_SIZE {
        return Err(DecompressError::TooShort { len: input.len() });
    }
    if input[0] != LZ10_MAGIC {
        return Err(DecompressError::WrongMagic {
            found: input[0],
            expected: LZ10_MAGIC,
        });
    }

    // Les 4 octets de l'en-tête lus d'un coup ; `>> 8` jette l'octet de type.
    let size = (read_u32_le(input, 0) >> 8) as usize;
    let mut out = Vec::with_capacity(size);
    // Un « curseur » qui donne les octets compressés un par un.
    let mut bytes = input[HEADER_SIZE..].iter().copied();

    while out.len() < size {
        let flags = next_byte(&mut bytes, out.len(), size)?;

        // Bit 7 d'abord, bit 0 en dernier.
        for bit in (0..8).rev() {
            if out.len() == size {
                break;
            }

            if flags & (1 << bit) == 0 {
                // Littéral.
                out.push(next_byte(&mut bytes, out.len(), size)?);
            } else {
                // Référence arrière : « recopie `length` octets vus `distance` plus tôt ».
                let b0 = next_byte(&mut bytes, out.len(), size)?;
                let b1 = next_byte(&mut bytes, out.len(), size)?;
                let length = usize::from(b0 >> 4) + 3;
                let distance = (usize::from(b0 & 0x0F) << 8 | usize::from(b1)) + 1;

                if distance > out.len() {
                    return Err(DecompressError::BadBackReference {
                        produced: out.len(),
                        distance,
                    });
                }

                // Octet par octet, exprès : la copie peut relire ce qu'elle vient
                // d'écrire (recul plus court que la longueur), c'est voulu.
                // On ne dépasse jamais la taille annoncée.
                for _ in 0..length.min(size - out.len()) {
                    out.push(out[out.len() - distance]);
                }
            }
        }
    }

    // Le curseur sait combien d'octets il lui reste (`ExactSizeIterator`).
    Ok((out, bytes.len()))
}

/// L'octet compressé suivant, ou `Truncated` s'il n'y en a plus.
fn next_byte(
    bytes: &mut impl Iterator<Item = u8>,
    produced: usize,
    expected: usize,
) -> Result<u8, DecompressError> {
    bytes
        .next()
        .ok_or(DecompressError::Truncated { produced, expected })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le mode strict accepte 3 octets de bourrage, pas 4.
    #[test]
    fn strict_mode_checks_trailing_bytes() {
        let mut input = vec![0x10, 0x03, 0x00, 0x00, 0x00, b'a', b'b', b'c'];
        input.extend_from_slice(&[0, 0, 0]);
        assert_eq!(decompress_lz10_strict(&input).unwrap(), b"abc");
        input.push(0);
        assert_eq!(
            decompress_lz10_strict(&input),
            Err(DecompressError::TrailingData { unread: 4 })
        );
        // Le mode normal, lui, ignore la fin.
        assert_eq!(decompress_lz10(&input).unwrap(), b"abc");
    }

    /// Que des littéraux : drapeaux `00`, puis les octets tels quels.
    #[test]
    fn literals_only() {
        let input = [0x10, 0x03, 0x00, 0x00, 0x00, b'a', b'b', b'c'];
        assert_eq!(decompress_lz10(&input).unwrap(), b"abc");
    }

    /// « ab » puis une référence arrière qui se relit elle-même.
    ///
    /// Drapeaux `0x20` = `0010_0000` : littéral, littéral, référence.
    /// Référence `30 01` : longueur 3 + 3 = 6, recul 1 + 1 = 2.
    /// Résultat : `ab` + `ababab` = `abababab` (8 octets).
    #[test]
    fn overlapping_back_reference() {
        let input = [0x10, 0x08, 0x00, 0x00, 0x20, b'a', b'b', 0x30, 0x01];
        assert_eq!(decompress_lz10(&input).unwrap(), b"abababab");
    }

    /// Deux blocs : 8 littéraux, puis un nouvel octet de drapeaux.
    #[test]
    fn two_flag_blocks() {
        let mut input = vec![0x10, 0x09, 0x00, 0x00, 0x00];
        input.extend_from_slice(b"01234567");
        input.extend_from_slice(&[0x00, b'8']);
        assert_eq!(decompress_lz10(&input).unwrap(), b"012345678");
    }

    #[test]
    fn rejects_wrong_magic() {
        assert_eq!(
            decompress_lz10(&[0x11, 0x01, 0x00, 0x00, 0x00, 0x41]),
            Err(DecompressError::WrongMagic {
                found: 0x11,
                expected: 0x10
            })
        );
    }

    #[test]
    fn rejects_truncated_stream() {
        // 5 octets annoncés, 2 fournis.
        assert_eq!(
            decompress_lz10(&[0x10, 0x05, 0x00, 0x00, 0x00, b'a', b'b']),
            Err(DecompressError::Truncated {
                produced: 2,
                expected: 5
            })
        );
    }

    #[test]
    fn rejects_reference_before_start() {
        // Une référence dès le premier élément : rien à recopier.
        assert_eq!(
            decompress_lz10(&[0x10, 0x03, 0x00, 0x00, 0x80, 0x00, 0x00]),
            Err(DecompressError::BadBackReference {
                produced: 0,
                distance: 1
            })
        );
    }

    #[test]
    fn rejects_short_input() {
        assert_eq!(
            decompress_lz10(&[0x10, 0x00]),
            Err(DecompressError::TooShort { len: 2 })
        );
    }
}
