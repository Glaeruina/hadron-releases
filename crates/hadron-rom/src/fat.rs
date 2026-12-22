//! FAT (File Allocation Table) : pour chaque fichier, où il commence et où il finit dans la ROM.
//!
//! Format [DS][SOURCE GBATEK] : une suite d'entrées de 8 octets, sans en-tête.
//! Chaque entrée = deux `u32` little-endian : adresse de début, adresse de fin
//! (la fin est exclue : taille = fin − début). Le numéro d'un fichier (son « ID »)
//! est simplement sa position dans la table.

use crate::bytes::read_u32_le;

/// Taille d'une entrée de la FAT, en octets [DS][SOURCE GBATEK].
pub const FAT_ENTRY_SIZE: usize = 8;

/// Une entrée de la FAT : la place d'un fichier dans la ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatEntry {
    /// Position du premier octet du fichier dans la ROM.
    pub start: u32,
    /// Position juste après le dernier octet (exclue).
    pub end: u32,
}

impl FatEntry {
    /// Taille du fichier, en octets. Suppose `start <= end` (vérifié par [`crate::Rom`]).
    pub fn len(&self) -> u32 {
        self.end - self.start
    }

    /// Vrai si le fichier est vide.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// Découpe la table en entrées de 8 octets.
///
/// Si la taille de la table n'est pas un multiple de 8, les octets restants sont
/// ignorés : ils ne peuvent pas former une entrée complète.
pub(crate) fn parse_fat(table: &[u8]) -> Vec<FatEntry> {
    // `entries` : des morceaux d'exactement 8 octets ; `_leftover` : le reste éventuel.
    let (entries, _leftover) = table.as_chunks::<FAT_ENTRY_SIZE>();
    entries
        .iter()
        .map(|entry| FatEntry {
            start: read_u32_le(entry, 0),
            end: read_u32_le(entry, 4),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_table_into_entries() {
        // Deux entrées : [0x100, 0x180) et [0x200, 0x200) (fichier vide).
        let table = [
            0x00, 0x01, 0x00, 0x00, 0x80, 0x01, 0x00, 0x00, //
            0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, //
        ];
        let fat = parse_fat(&table);
        assert_eq!(
            fat,
            vec![
                FatEntry {
                    start: 0x100,
                    end: 0x180
                },
                FatEntry {
                    start: 0x200,
                    end: 0x200
                },
            ]
        );
        assert_eq!(fat[0].len(), 0x80);
        assert!(fat[1].is_empty());
    }
}
