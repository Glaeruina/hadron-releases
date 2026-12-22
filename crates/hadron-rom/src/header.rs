//! En-tête d'une ROM Nintendo DS : les 0x200 premiers octets du fichier.
//!
//! Offsets et sens des champs : format général de l'en-tête DS [DS][SOURCE GBATEK].
//! Valeurs relevées sur la ROM USA de CRA : `docs/re/rom-identity.md` (EXP-001).

use crate::bytes::{read_u16_le, read_u32_le};

/// Taille de l'en-tête, en octets [DS][SOURCE GBATEK].
pub const HEADER_SIZE: usize = 0x200;

/// Un programme (ARM9 ou ARM7) : où il est rangé dans la ROM et où il est copié en RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuBinary {
    /// Position du programme dans le fichier ROM.
    pub rom_offset: u32,
    /// Adresse de la première instruction exécutée.
    pub entry_address: u32,
    /// Adresse en RAM où le programme est copié au démarrage.
    pub ram_address: u32,
    /// Taille du programme, en octets.
    pub size: u32,
}

/// Une zone de la ROM : position et taille (FNT, FAT, tables des overlays…).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub offset: u32,
    pub size: u32,
}

/// Les champs de l'en-tête utiles à Hadron.
///
/// Les champs sans intérêt pour nous (logo Nintendo, réglages du bus de la
/// cartouche, zone DSi…) ne sont pas lus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Titre en ASCII, sans les octets `00` de remplissage (0x000, 12 octets).
    pub title: String,
    /// Code de jeu, la dernière lettre indique la région (0x00C, 4 octets).
    pub game_code: String,
    /// Code de l'éditeur, `01` = Nintendo (0x010, 2 octets).
    pub maker_code: String,
    /// Console visée : 0 = DS seule (0x012).
    pub unit_code: u8,
    /// Capacité de la cartouche : 128 Kio × 2^n (0x014). Voir [`Header::capacity_bytes`].
    pub device_capacity: u8,
    /// Version de la ROM (0x01E).
    pub rom_version: u8,
    /// Programme du processeur principal (0x020 à 0x02F).
    pub arm9: CpuBinary,
    /// Programme du processeur secondaire (0x030 à 0x03F).
    pub arm7: CpuBinary,
    /// Table des noms de fichiers, la FNT (0x040).
    pub fnt: Region,
    /// Table d'allocation des fichiers, la FAT (0x048).
    pub fat: Region,
    /// Table des overlays de l'ARM9 (0x050).
    pub arm9_overlays: Region,
    /// Table des overlays de l'ARM7 (0x058).
    pub arm7_overlays: Region,
    /// Position de la bannière : icône et titres affichés par le menu DS (0x068).
    pub banner_offset: u32,
    /// Taille réellement utilisée de la ROM ; le reste du fichier est du remplissage (0x080).
    pub used_rom_size: u32,
    /// CRC16 des octets 0x000 à 0x15D de l'en-tête (0x15E).
    pub header_crc16: u16,
}

impl CpuBinary {
    /// La zone de la ROM occupée par le programme.
    pub fn region(&self) -> Region {
        Region {
            offset: self.rom_offset,
            size: self.size,
        }
    }
}

impl Header {
    /// Capacité de la cartouche en octets : 128 Kio décalés de `device_capacity` bits.
    pub fn capacity_bytes(&self) -> u64 {
        (128 * 1024_u64) << self.device_capacity
    }
}

/// Ce qui peut empêcher de lire un en-tête.
///
/// `thiserror::Error` écrit pour nous les implémentations de `Display` (à partir
/// du texte de `#[error(...)]`) et de `std::error::Error`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeaderError {
    /// Moins de [`HEADER_SIZE`] octets disponibles.
    #[error("en-tête incomplet : {len} octets disponibles, {HEADER_SIZE} attendus")]
    TooShort { len: usize },
}

impl TryFrom<&[u8]> for Header {
    type Error = HeaderError;

    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        if bytes.len() < HEADER_SIZE {
            return Err(HeaderError::TooShort { len: bytes.len() });
        }
        // À partir d'ici, tous les offsets ci-dessous sont < HEADER_SIZE : aucune panique possible.

        Ok(Header {
            title: read_ascii(bytes, 0x000, 12),
            game_code: read_ascii(bytes, 0x00C, 4),
            maker_code: read_ascii(bytes, 0x010, 2),
            unit_code: bytes[0x012],
            device_capacity: bytes[0x014],
            rom_version: bytes[0x01E],
            arm9: read_cpu_binary(bytes, 0x020),
            arm7: read_cpu_binary(bytes, 0x030),
            fnt: read_region(bytes, 0x040),
            fat: read_region(bytes, 0x048),
            arm9_overlays: read_region(bytes, 0x050),
            arm7_overlays: read_region(bytes, 0x058),
            banner_offset: read_u32_le(bytes, 0x068),
            used_rom_size: read_u32_le(bytes, 0x080),
            header_crc16: read_u16_le(bytes, 0x15E),
        })
    }
}

/// Quatre `u32` consécutifs : offset dans la ROM, point d'entrée, adresse RAM, taille.
fn read_cpu_binary(bytes: &[u8], offset: usize) -> CpuBinary {
    CpuBinary {
        rom_offset: read_u32_le(bytes, offset),
        entry_address: read_u32_le(bytes, offset + 4),
        ram_address: read_u32_le(bytes, offset + 8),
        size: read_u32_le(bytes, offset + 12),
    }
}

/// Deux `u32` consécutifs : offset puis taille.
fn read_region(bytes: &[u8], offset: usize) -> Region {
    Region {
        offset: read_u32_le(bytes, offset),
        size: read_u32_le(bytes, offset + 4),
    }
}

/// Texte ASCII de longueur fixe, sans les `00` de fin.
fn read_ascii(bytes: &[u8], offset: usize, len: usize) -> String {
    String::from_utf8_lossy(&bytes[offset..offset + len])
        .trim_end_matches('\0')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un en-tête fabriqué à la main : des zéros, plus quelques champs remplis.
    fn fake_header() -> Vec<u8> {
        let mut bytes = vec![0_u8; HEADER_SIZE];
        bytes[0x000..0x004].copy_from_slice(b"TEST");
        bytes[0x00C..0x010].copy_from_slice(b"ABCE");
        bytes[0x014] = 9;
        bytes[0x02C..0x030].copy_from_slice(&[0xD8, 0xC7, 0x0C, 0x00]); // taille ARM9
        bytes[0x15E..0x160].copy_from_slice(&[0x5E, 0x6D]); // CRC16
        bytes
    }

    #[test]
    fn parses_fields() {
        let header = Header::try_from(fake_header().as_slice()).unwrap();
        assert_eq!(header.title, "TEST"); // les 8 `00` de fin sont retirés
        assert_eq!(header.game_code, "ABCE");
        assert_eq!(header.arm9.size, 0xCC7D8);
        assert_eq!(header.header_crc16, 0x6D5E);
        assert_eq!(header.capacity_bytes(), 64 * 1024 * 1024);
    }

    #[test]
    fn rejects_short_input() {
        let bytes = [0_u8; 16];
        assert_eq!(
            Header::try_from(&bytes[..]),
            Err(HeaderError::TooShort { len: 16 })
        );
    }
}
