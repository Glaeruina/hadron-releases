//! Table des overlays : la liste des morceaux de programme chargés à la demande.
//!
//! Format [DS][SOURCE GBATEK] : une suite d'entrées de 32 octets, sans en-tête.
//! Chaque entrée = huit `u32` little-endian :
//!
//! | Offset | Champ |
//! |---|---|
//! | 0x00 | ID de l'overlay |
//! | 0x04 | adresse RAM où il est copié |
//! | 0x08 | nombre d'octets copiés depuis la ROM |
//! | 0x0C | taille du BSS (zone mise à zéro juste après) |
//! | 0x10 | début de la liste des constructeurs statiques |
//! | 0x14 | fin de cette liste |
//! | 0x18 | ID du fichier dans la FAT (où sont rangés ses octets) |
//! | 0x1C | indicateurs : taille compressée (bits 0 à 23), « compressé » (bit 24) [DS][COMMUNAUTÉ] |
//!
//! La table de l'ARM9 est `y9.bin` chez ndstool, celle de l'ARM7 est `y7.bin`.

use crate::bytes::read_u32_le;

/// Taille d'une entrée de la table des overlays, en octets [DS][SOURCE GBATEK].
pub const OVERLAY_ENTRY_SIZE: usize = 32;

/// Bit 24 du mot d'indicateurs : l'overlay est compressé [DS][COMMUNAUTÉ].
const COMPRESSED_FLAG: u32 = 1 << 24;

/// Bits 0 à 23 du mot d'indicateurs : la taille compressée [DS][COMMUNAUTÉ].
const COMPRESSED_SIZE_MASK: u32 = 0x00FF_FFFF;

/// Une entrée de la table des overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overlay {
    /// Numéro de l'overlay, utilisé par le programme pour demander son chargement.
    pub id: u32,
    /// Adresse en RAM où ses octets sont copiés.
    pub ram_address: u32,
    /// Nombre d'octets copiés en RAM (une fois décompressés, s'il l'est).
    pub ram_size: u32,
    /// Taille du BSS : octets mis à zéro juste après la partie copiée.
    pub bss_size: u32,
    /// Début de la liste des constructeurs statiques (adresse RAM).
    pub static_init_start: u32,
    /// Fin de cette liste (exclue).
    pub static_init_end: u32,
    /// ID du fichier qui contient ses octets, dans la FAT.
    pub file_id: u32,
    /// Mot d'indicateurs brut (0x1C). Voir [`Overlay::is_compressed`].
    pub flags: u32,
}

impl Overlay {
    /// Première adresse après l'overlay en RAM, BSS compris.
    ///
    /// Calculée en `u64` : la somme de trois `u32` pourrait dépasser 4 Gio.
    pub fn ram_end(&self) -> u64 {
        u64::from(self.ram_address) + u64::from(self.ram_size) + u64::from(self.bss_size)
    }

    /// Vrai si les octets rangés dans la ROM sont compressés [DS][COMMUNAUTÉ].
    pub fn is_compressed(&self) -> bool {
        self.flags & COMPRESSED_FLAG != 0
    }

    /// Taille des octets compressés dans la ROM [DS][COMMUNAUTÉ].
    /// N'a de sens que si [`Overlay::is_compressed`] est vrai.
    pub fn compressed_size(&self) -> u32 {
        self.flags & COMPRESSED_SIZE_MASK
    }
}

/// Découpe la table en entrées de 32 octets.
///
/// Comme pour la FAT : les octets en trop à la fin (moins de 32) sont ignorés.
pub(crate) fn parse_overlay_table(table: &[u8]) -> Vec<Overlay> {
    let (entries, _leftover) = table.as_chunks::<OVERLAY_ENTRY_SIZE>();
    entries
        .iter()
        .map(|entry| Overlay {
            id: read_u32_le(entry, 0x00),
            ram_address: read_u32_le(entry, 0x04),
            ram_size: read_u32_le(entry, 0x08),
            bss_size: read_u32_le(entry, 0x0C),
            static_init_start: read_u32_le(entry, 0x10),
            static_init_end: read_u32_le(entry, 0x14),
            file_id: read_u32_le(entry, 0x18),
            flags: read_u32_le(entry, 0x1C),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une entrée fabriquée à la main, champ par champ.
    fn one_entry(flags: u32) -> Vec<u8> {
        [
            7,
            0x0210_0000,
            0x1000,
            0x80,
            0x0210_0F00,
            0x0210_0F04,
            42,
            flags,
        ]
        .iter()
        .flat_map(|field: &u32| field.to_le_bytes())
        .collect()
    }

    #[test]
    fn parses_entry() {
        let table = one_entry(0);
        let overlays = parse_overlay_table(&table);
        assert_eq!(
            overlays,
            vec![Overlay {
                id: 7,
                ram_address: 0x0210_0000,
                ram_size: 0x1000,
                bss_size: 0x80,
                static_init_start: 0x0210_0F00,
                static_init_end: 0x0210_0F04,
                file_id: 42,
                flags: 0,
            }]
        );
        assert_eq!(overlays[0].ram_end(), 0x0210_1080);
        assert!(!overlays[0].is_compressed());
    }

    #[test]
    fn decodes_compression_flags() {
        // Bit 24 levé, taille compressée 0x000ABC.
        let overlay = parse_overlay_table(&one_entry(0x0100_0ABC))[0];
        assert!(overlay.is_compressed());
        assert_eq!(overlay.compressed_size(), 0xABC);
    }

    #[test]
    fn empty_table_has_no_overlay() {
        assert!(parse_overlay_table(&[]).is_empty());
    }
}
