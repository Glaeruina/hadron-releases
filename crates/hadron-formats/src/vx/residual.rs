//! Le résidu d'un bloc 4 × 4 : ses coefficients (codés façon CAVLC de H.264), leur
//! déquantification et la transformée inverse, ajoutée aux pixels déjà prédits
//! [CRA][code lu : `VxResidual4x4DecodeAdd`, `VxResidualCoeffTokenFixed`].
//!
//! Image : la prédiction est un brouillon ; le résidu est la liste des retouches. Au lieu de
//! retoucher pixel par pixel, on donne des « ingrédients » (16 coefficients, la plupart nuls)
//! qu'une recette fixe (la transformée) remélange en 16 retouches.

use super::VxTables;
use super::bits::Bits;

/// Les tables du jeton en DTCM : classe et longueurs par nC (`0x027E00CC`), arbres lus 4 bits
/// à la fois (`0x027E01A8`), zéros totaux (`0x027E0060`), suites de zéros (`0x027E00AC`).
const TOKEN_CLASS: usize = 0xCC;
const TOKEN_TREES: usize = 0x1A8;
const TOTAL_ZEROS: usize = 0x60;
const RUN_BEFORE: usize = 0xAC;
/// Les tables se désignent entre elles par leur adresse en mémoire.
const DTCM_BASE: u32 = 0x027E_0000;

/// Les seuils d'allongement du suffixe des niveaux (`0x01FFD984`) [CRA][code lu].
const LEVEL_THRESHOLDS: [i32; 6] = [2, 5, 11, 23, 47, 0x8000];

/// Les multiplicateurs de déquantification par `quantificateur % 6`, décalés ensuite de
/// `quantificateur / 6` : 4 pour les lignes paires (colonnes 0 à 3), 4 pour les impaires
/// (table d'ov003 `0x02157324`, posée par `VxDecoderAllocBuffers` ; ce sont les valeurs de
/// H.264) [CRA][code lu ; vérifié octet par octet, EXP-068 g2].
const DEQUANT: [[i32; 8]; 6] = [
    [10, 13, 10, 13, 13, 16, 13, 16],
    [11, 14, 11, 14, 14, 18, 14, 18],
    [13, 16, 13, 16, 16, 20, 16, 20],
    [14, 18, 14, 18, 18, 23, 18, 23],
    [16, 20, 16, 20, 20, 25, 20, 25],
    [18, 23, 18, 23, 23, 29, 23, 29],
];

/// Les 8 multiplicateurs d'un film.
pub(crate) fn dequant(quantizer: u32) -> [i32; 8] {
    DEQUANT[(quantizer % 6) as usize].map(|m| m << (quantizer / 6))
}

/// Pour la passe p de la transformée, le rang dans le balayage des 4 coefficients d0..d3
/// qu'elle lit (le zigzag de H.264 vu par colonnes) [CRA][code lu].
const PASS_SCAN: [[usize; 4]; 4] = [[0, 2, 3, 9], [1, 4, 8, 10], [5, 7, 11, 14], [6, 12, 13, 15]];

impl VxTables {
    fn byte(&self, offset: usize) -> u8 {
        self.dtcm[offset]
    }

    /// Un mot de la DTCM qui désigne une autre table : sa place dans la DTCM.
    fn pointer(&self, offset: usize) -> usize {
        let b = &self.dtcm[offset..offset + 4];
        (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) - DTCM_BASE) as usize
    }

    /// Une table « longueurs puis valeurs » : on regarde `len` bits d'avance, la valeur est
    /// dans la case `16 + motif`, et le vrai nombre de bits du code dans la case `valeur`.
    fn peek_table(&self, bits: &mut Bits, table: usize, len: u32) -> u32 {
        let pattern = (bits.peek32() >> (32 - len)) as usize;
        let value = self.byte(table + 16 + pattern);
        bits.skip(u32::from(self.byte(table + value as usize)));
        u32::from(value)
    }
}

/// Lit le résidu d'un 4 × 4 de contexte `nc` et l'ajoute aux pixels du plan : la ligne g,
/// colonne p est en `at + g × 0x100 + p × step` (`step` = 1 en luminance, 2 en chrominance
/// entrelacée). Rend le nombre de coefficients (rangé ensuite dans la carte nC).
pub(crate) fn residual_4x4(
    bits: &mut Bits,
    tables: &VxTables,
    nc: u8,
    dequant: &[i32; 8],
    plane: &mut [u8],
    at: usize,
    step: usize,
) -> u8 {
    // 1. Le jeton : combien de coefficients (total), dont combien de « ±1 » en fin (ones).
    let (total, ones) = if nc >= 8 {
        // 6 bits fixes `xxxxyy` : total = xxxx + 1, ones = yy ; `000011` = aucun.
        let v = bits.bits(6);
        let (total, ones) = ((v >> 2) + 1, v & 3);
        if ones > total { (0, 0) } else { (total, ones) }
    } else {
        let class = TOKEN_CLASS + nc as usize;
        let lengths = TOKEN_CLASS + tables.byte(class + 8) as usize;
        // Descente dans l'arbre, 4 bits à la fois : un octet négatif mène au nœud −v.
        let ahead = bits.peek32();
        let mut node = tables.byte(class) as usize;
        let mut shift = 28;
        let leaf = loop {
            let v = tables.byte(TOKEN_TREES + 16 * node + ((ahead >> shift) & 15) as usize) as i8;
            if v >= 0 {
                break v as u8;
            }
            node = (-i32::from(v)) as usize;
            shift -= 4;
        };
        bits.skip(u32::from(tables.byte(lengths + leaf as usize)));
        (u32::from(leaf >> 2), u32::from(leaf & 3))
    };
    if total == 0 {
        return 0;
    }

    // 2. Les coefficients, du dernier (haute fréquence) au premier, dans l'ordre du balayage.
    let mut coef = [0i32; 16];
    let mut k = 16; // prochaine case à remplir, en descendant
    let mut zeros = if total == 16 {
        0
    } else {
        // Une longueur d'avance par total (octets), puis un pointeur par total (mots).
        let i = total as usize - 1;
        let len = u32::from(tables.byte(TOTAL_ZEROS + i));
        let table = tables.pointer(TOTAL_ZEROS + 16 + 4 * i);
        tables.peek_table(bits, table, len).min(16 - total)
    };
    // Les zéros d'après le dernier coefficient.
    k -= 16 - (total + zeros) as usize;
    let mut suffix = 0; // longueur du suffixe des niveaux
    for n in 0..total {
        let level = if n < ones {
            // Un « ±1 » de fin : un bit de signe.
            if bits.bit() == 1 { -1 } else { 1 }
        } else {
            // Préfixe : les zéros avant un 1.
            let mut prefix = 0;
            while bits.bit() == 0 {
                prefix += 1;
            }
            let code = if prefix == 15 {
                (15 << suffix) + bits.bits(11) as i32
            } else {
                (prefix << suffix) + bits.bits(suffix as u32) as i32
            };
            if code > LEVEL_THRESHOLDS[suffix as usize] {
                suffix += 1;
            }
            // Puis un bit de signe (1 = négatif) : niveau = code + 1.
            if bits.bit() == 1 {
                -(code + 1)
            } else {
                code + 1
            }
        };
        k -= 1;
        coef[k] = level;
        // Entre deux coefficients : la suite de zéros qui les sépare.
        if n + 1 < total && zeros > 0 {
            let run = (if zeros >= 7 {
                // `111` → 0 … `001` → 6, puis `0001` → 7, `00001` → 8…
                let lead = bits.peek32().leading_zeros() + 1;
                if lead >= 4 {
                    bits.skip(lead);
                    lead + 3
                } else {
                    7 - bits.bits(3)
                }
            } else {
                let i = zeros as usize - 1;
                let len = u32::from(tables.byte(RUN_BEFORE + i));
                tables.peek_table(bits, tables.pointer(RUN_BEFORE + 8 + 4 * i), len)
            })
            .min(zeros);
            k -= run as usize;
            zeros -= run;
        }
    }
    // Les zéros restants vont vers le DC (cases déjà à 0).

    // 3. Déquantification et première passe : pour chaque passe p, d0..d3 (multiplicateurs
    //    `m[p]` pour d0 et d2, `m[p + 4]` pour d1 et d3, produits sur 16 bits comme `smulbb`).
    let mul = |c: i32, m: i32| i32::from(c as i16) * i32::from(m as i16);
    let mut t = [[0i32; 4]; 4]; // t[g][p] : sortie g de la passe p
    for (p, scan) in PASS_SCAN.iter().enumerate() {
        let d0 = mul(coef[scan[0]], dequant[p]);
        let d1 = mul(coef[scan[1]], dequant[p + 4]);
        let d2 = mul(coef[scan[2]], dequant[p]);
        let d3 = mul(coef[scan[3]], dequant[p + 4]);
        let (a, b) = (d0 + d2, d0 - d2);
        let (c, d) = ((d1 >> 1) - d3, d1 + (d3 >> 1));
        t[0][p] = a + d;
        t[1][p] = b + c;
        t[2][p] = b - c;
        t[3][p] = a - d;
    }
    // 4. Seconde passe : la ligne g des pixels, colonne p ; (x + 32) >> 6 ajouté, saturé.
    for (g, row) in t.iter().enumerate() {
        let (e, f) = (row[0] + row[2], row[0] - row[2]);
        let (h, i) = ((row[1] >> 1) - row[3], row[1] + (row[3] >> 1));
        for (p, delta) in [e + i, f + h, f - h, e - i].into_iter().enumerate() {
            let px = &mut plane[at + g * super::VX_PITCH + p * step];
            *px = (i32::from(*px) + ((delta + 32) >> 6)).clamp(0, 255) as u8;
        }
    }
    total as u8
}
