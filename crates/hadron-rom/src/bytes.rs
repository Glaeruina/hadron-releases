//! Petits outils de lecture d'entiers little-endian, partagés par les modules de la crate.
//!
//! Ils paniquent si la tranche est trop courte : l'appelant vérifie la taille avant.

/// Entier de 4 octets en little-endian, à `offset` dans `bytes`.
pub(crate) fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    let four: [u8; 4] = bytes[offset..offset + 4]
        .try_into()
        .expect("la tranche fait exactement 4 octets");
    u32::from_le_bytes(four)
}

/// Entier de 2 octets en little-endian, à `offset` dans `bytes`.
pub(crate) fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    let two: [u8; 2] = bytes[offset..offset + 2]
        .try_into()
        .expect("la tranche fait exactement 2 octets");
    u16::from_le_bytes(two)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'exemple guidé de l'étape 0.4 : `D8 C7 0C 00` se lit 0x000CC7D8.
    #[test]
    fn reads_little_endian() {
        assert_eq!(read_u32_le(&[0xD8, 0xC7, 0x0C, 0x00], 0), 0xCC7D8);
        assert_eq!(read_u16_le(&[0x5E, 0x6D], 0), 0x6D5E);
    }
}
