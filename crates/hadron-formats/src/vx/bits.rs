//! Le lecteur de bits de la vidéo VX [CRA][code lu : `VxBitsReadUe`, `VxBitsReadSe`].
//!
//! Image : une bande de papier perforé qu'on lit de gauche à droite. Le fichier la donne par
//! morceaux de 16 trous (des mots de 16 bits petit-boutistes), et dans chaque morceau on lit
//! le trou de poids fort d'abord.

/// Un curseur sur la vidéo d'une image.
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// Nombre de bits déjà lus.
    pos: usize,
}

impl<'a> Bits<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Bits déjà lus depuis le début de l'image.
    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    /// Le bit `i` du flux : bit `15 − i % 16` du mot `i / 16`. Au-delà de la fin : 0 (le jeu
    /// lit alors ce qui suit en mémoire ; un film valide n'y va pas).
    fn bit_at(&self, i: usize) -> u32 {
        let word = match self.data.get(2 * (i / 16)..2 * (i / 16) + 2) {
            Some(b) => u32::from(u16::from_le_bytes([b[0], b[1]])),
            None => 0,
        };
        (word >> (15 - i % 16)) & 1
    }

    /// Lit un bit.
    pub(crate) fn bit(&mut self) -> u32 {
        let b = self.bit_at(self.pos);
        self.pos += 1;
        b
    }

    /// Lit `n` bits (0 à 32), le premier lu devenant le poids fort.
    pub(crate) fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |acc, _| acc << 1 | self.bit())
    }

    /// Regarde les 32 bits suivants sans les lire (le tampon de 32 bits du jeu).
    pub(crate) fn peek32(&self) -> u32 {
        (0..32).fold(0, |acc, k| acc << 1 | self.bit_at(self.pos + k))
    }

    /// Avance de `n` bits.
    pub(crate) fn skip(&mut self, n: u32) {
        self.pos += n as usize;
    }

    /// Un code exp-Golomb non signé : n zéros, un 1, n bits b → 2ⁿ − 1 + b.
    pub(crate) fn ue(&mut self) -> u32 {
        let mut n = 0;
        while self.bit() == 0 && n < 31 {
            n += 1;
        }
        (1 << n) - 1 + self.bits(n)
    }

    /// Un code exp-Golomb signé : la même lecture (v = code + 1), puis v pair → v / 2,
    /// v impair → (1 − v) / 2 : 0, 1, −1, 2, −2…
    pub(crate) fn se(&mut self) -> i32 {
        let v = self.ue() as i32 + 1;
        if v & 1 == 1 { (1 - v) >> 1 } else { v >> 1 }
    }
}
