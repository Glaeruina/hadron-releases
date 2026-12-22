//! Listes d'affichage du processeur 3D de la DS (« GX ») : des commandes de dessin.
//!
//! Image : une dictée pour un dessinateur. « Commence des quadrilatères. Couleur rouge.
//! Point en (1, 2, 3). Point en (1, 5, 3)… Fini. » Le processeur 3D les reçoit telles
//! quelles ; les morceaux des modèles NSBMD en sont faits.
//!
//! Écrit à la main, pas avec `binrw` (écart assumé à l'ADR-0006) : les paramètres sont des
//! champs de 10 ou 16 bits taillés dans des mots de 32 bits, ce que `binrw` ne découpe pas.
//!
//! Description : `docs/re/formats/nsbmd.md`, section « Géométrie » ; codes et formats
//! [DS][SOURCE GBATEK, « DS 3D Geometry Commands »].

use crate::FormatError;

/// La façon dont une suite de sommets forme des faces (paramètre de `BEGIN_VTXS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveKind {
    /// Chaque groupe de 3 sommets = un triangle.
    Triangles,
    /// Chaque groupe de 4 sommets = un quadrilatère.
    Quads,
    /// Bande : chaque nouveau sommet forme un triangle avec les 2 précédents.
    TriangleStrip,
    /// Bande : chaque nouvelle paire de sommets forme un quadrilatère avec la paire précédente.
    QuadStrip,
}

/// Un sommet, avec l'état courant au moment où il a été donné. Valeurs **exactes** du
/// fichier (entiers), unités ci-dessous ; `None` si la commande n'a pas encore été vue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vertex {
    /// x, y, z en virgule fixe 4.12 (4 096 = 1,0).
    pub position: [i32; 3],
    /// s, t en texels, virgule fixe 12.4 (16 = 1 texel).
    pub texcoord: Option<[i16; 2]>,
    /// x, y, z en virgule fixe 1.9 (512 = 1,0).
    pub normal: Option<[i16; 3]>,
    /// Couleur `BGR555`.
    pub color: Option<u16>,
}

/// Une suite de sommets ouverte par `BEGIN_VTXS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Primitive {
    pub kind: PrimitiveKind,
    pub vertices: Vec<Vertex>,
}

impl Primitive {
    /// Les faces découpées en triangles : 3 numéros de sommets (dans `vertices`) chacun.
    ///
    /// L'ordre des 3 sommets dit quel côté de la face est l'endroit ; on garde celui de la
    /// DS, vérifié contre apicula (`tests/rom_models.rs`).
    /// - triangles : (0, 1, 2), (3, 4, 5)… ;
    /// - quadrilatère (a, b, c, d) : deux triangles (a, b, c) et (a, c, d) ;
    /// - bande de triangles : un triangle par nouveau sommet ; un sur deux est retourné,
    ///   sinon l'endroit et l'envers alterneraient ;
    /// - bande de quadrilatères : sommets 0, 1, 2, 3 = quadrilatère (0, 1, 3, 2), puis la
    ///   paire suivante [DS][SOURCE GBATEK].
    pub fn triangles(&self) -> Vec<[usize; 3]> {
        let n = self.vertices.len();
        let quad = |a, b, c, d| [[a, b, c], [a, c, d]];
        match self.kind {
            PrimitiveKind::Triangles => (0..n / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
            PrimitiveKind::Quads => (0..n / 4)
                .flat_map(|i| quad(4 * i, 4 * i + 1, 4 * i + 2, 4 * i + 3))
                .collect(),
            PrimitiveKind::TriangleStrip => (0..n.saturating_sub(2))
                .map(|i| {
                    if i % 2 == 0 {
                        [i, i + 1, i + 2]
                    } else {
                        [i + 1, i, i + 2]
                    }
                })
                .collect(),
            PrimitiveKind::QuadStrip => (0..n.saturating_sub(2) / 2)
                .flat_map(|k| quad(2 * k, 2 * k + 1, 2 * k + 3, 2 * k + 2))
                .collect(),
        }
    }

    /// Nombre de faces formées : (triangles, quadrilatères).
    pub fn face_count(&self) -> (usize, usize) {
        let n = self.vertices.len();
        match self.kind {
            PrimitiveKind::Triangles => (n / 3, 0),
            PrimitiveKind::Quads => (0, n / 4),
            PrimitiveKind::TriangleStrip => (n.saturating_sub(2), 0),
            PrimitiveKind::QuadStrip => (0, n.saturating_sub(2) / 2),
        }
    }
}

/// Nombre de mots de paramètres de chaque commande employée par CRA [DS][SOURCE GBATEK].
/// `None` : commande que CRA n'emploie pas (relevé du 2026-11-14), donc refusée.
fn param_words(code: u8) -> Option<usize> {
    match code {
        0x00 | 0x41 => Some(0), // NOP (bourrage), END_VTXS
        0x20..=0x22 => Some(1), // COLOR, NORMAL, TEXCOORD
        0x23 => Some(2),        // VTX_16
        0x24..=0x28 => Some(1), // VTX_10, VTX_XY, VTX_XZ, VTX_YZ, VTX_DIFF
        0x40 => Some(1),        // BEGIN_VTXS
        _ => None,
    }
}

/// Étend un champ signé de `bits` bits (complément à deux) en `i32`.
///
/// Exemple sur 10 bits : `0x3FF` (tous à 1) vaut -1. On pousse le champ tout à gauche du
/// mot, puis on le ramène avec un décalage **arithmétique**, qui recopie le bit de signe.
fn signed(value: u32, bits: u32) -> i32 {
    ((value << (32 - bits)) as i32) >> (32 - bits)
}

/// Décode une liste d'affichage en suites de sommets.
///
/// La liste est faite de **paquets** : un mot de 32 bits porte jusqu'à 4 codes de commande
/// (octet du bas d'abord), suivis des paramètres de chacune, dans le même ordre. Les codes
/// `0x00` complètent un paquet incomplet.
pub fn decode_display_list(bytes: &[u8]) -> Result<Vec<Primitive>, FormatError> {
    let (words, _rest) = bytes.as_chunks::<4>();
    let mut words = words.iter().map(|w| u32::from_le_bytes(*w));

    let mut primitives: Vec<Primitive> = Vec::new();
    // L'état courant, recopié dans chaque sommet.
    let mut position = [0i32; 3];
    let (mut texcoord, mut normal, mut color) = (None, None, None);

    while let Some(packed) = words.next() {
        for code in packed.to_le_bytes() {
            let count = param_words(code).ok_or(FormatError::UnsupportedGxCommand(code))?;
            // Les paramètres de cette commande : les `count` mots suivants.
            let params: Vec<u32> = words.by_ref().take(count).collect();
            if params.len() != count {
                return Err(FormatError::OutOfBounds("paramètres de commande GX"));
            }
            let p = |i: usize| params[i];
            match code {
                0x40 => primitives.push(Primitive {
                    kind: match p(0) & 3 {
                        0 => PrimitiveKind::Triangles,
                        1 => PrimitiveKind::Quads,
                        2 => PrimitiveKind::TriangleStrip,
                        _ => PrimitiveKind::QuadStrip,
                    },
                    vertices: Vec::new(),
                }),
                // COLOR : couleur BGR555 dans les bits 0 à 14.
                0x20 => color = Some((p(0) & 0x7FFF) as u16),
                // NORMAL : trois champs signés de 10 bits.
                0x21 => {
                    normal = Some([0, 10, 20].map(|shift| signed(p(0) >> shift, 10) as i16));
                }
                // TEXCOORD : s (bits 0 à 15), t (bits 16 à 31), signés.
                0x22 => texcoord = Some([p(0) as u16 as i16, (p(0) >> 16) as u16 as i16]),
                0x23..=0x28 => {
                    position = match code {
                        // VTX_16 : x, y dans le 1er mot, z dans le 2d ; 16 bits signés, 4.12.
                        0x23 => [signed(p(0), 16), signed(p(0) >> 16, 16), signed(p(1), 16)],
                        // VTX_10 : 3 champs de 10 bits en 4.6 ; × 64 (<< 6) pour passer en 4.12.
                        0x24 => [0, 10, 20].map(|s| signed(p(0) >> s, 10) << 6),
                        // VTX_XY, VTX_XZ, VTX_YZ : deux coordonnées 16 bits, la 3ᵉ inchangée.
                        0x25 => [signed(p(0), 16), signed(p(0) >> 16, 16), position[2]],
                        0x26 => [signed(p(0), 16), position[1], signed(p(0) >> 16, 16)],
                        0x27 => [position[0], signed(p(0), 16), signed(p(0) >> 16, 16)],
                        // VTX_DIFF : écart au sommet précédent, 3 champs de 10 bits, en
                        // unités 4.12 [DS][SOURCE GBATEK] ; unité vérifiée à l'étape 2.4.
                        _ => {
                            let d = [0, 10, 20].map(|s| signed(p(0) >> s, 10));
                            [position[0] + d[0], position[1] + d[1], position[2] + d[2]]
                        }
                    };
                    let current = primitives
                        .last_mut()
                        .ok_or(FormatError::OutOfBounds("sommet hors de BEGIN_VTXS"))?;
                    current.vertices.push(Vertex {
                        position,
                        texcoord,
                        normal,
                        color,
                    });
                }
                _ => {} // NOP, END_VTXS : rien à faire.
            }
        }
    }
    Ok(primitives)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assemble des mots de 32 bits en octets little-endian.
    fn words(list: &[u32]) -> Vec<u8> {
        list.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn sign_extension() {
        assert_eq!(signed(0x3FF, 10), -1);
        assert_eq!(signed(0x1FF, 10), 511);
        assert_eq!(signed(0x200, 10), -512);
        assert_eq!(signed(0xFFFF_8000, 16), -32768);
    }

    #[test]
    fn packed_triangle() {
        // Paquet : BEGIN_VTXS (0x40), TEXCOORD (0x22), VTX_16 (0x23), VTX_XY (0x25).
        // Paramètres, dans l'ordre : triangles ; s = 16, t = -16 ; (1, 2, -1) ; (3, 4, z inchangé).
        // Puis un second paquet : VTX_DIFF (0x28), END_VTXS (0x41), deux NOP.
        let one = 4096u32;
        let bytes = words(&[
            0x25_23_22_40,
            0,
            (0xFFF0 << 16) | 16,
            (2 * one) << 16 | one,
            (-4096i32 as u32) & 0xFFFF, // -1,0 sur 16 bits
            (4 * one) << 16 | (3 * one),
            0x00_00_41_28,
            (1 << 20) | (0x3FF << 10) | 2, // dx = 2, dy = -1, dz = 1
        ]);
        let prims = decode_display_list(&bytes).unwrap();
        assert_eq!(prims.len(), 1);
        assert_eq!(prims[0].kind, PrimitiveKind::Triangles);
        let v = &prims[0].vertices;
        assert_eq!(v[0].position, [4096, 8192, -4096]);
        assert_eq!(v[0].texcoord, Some([16, -16]));
        assert_eq!(v[1].position, [12288, 16384, -4096]); // z repris du précédent
        assert_eq!(v[2].position, [12290, 16383, -4095]); // + (2, -1, 1)
        assert_eq!(v[2].normal, None);
        assert_eq!(prims[0].face_count(), (1, 0));
    }

    #[test]
    fn vtx10_and_normal() {
        // NORMAL (0x21) puis VTX_10 (0x24), dans un BEGIN_VTXS « bande de quads » (3).
        let bytes = words(&[
            0x00_24_21_40,
            3,
            (0x3FF << 20) | (511 << 10) | 1, // normale (1, 511, -1)
            (1 << 20) | (0x3FF << 10) | 2,   // position (2, -1, 1) en 4.6
        ]);
        let prims = decode_display_list(&bytes).unwrap();
        assert_eq!(prims[0].kind, PrimitiveKind::QuadStrip);
        let v = prims[0].vertices[0];
        assert_eq!(v.normal, Some([1, 511, -1]));
        assert_eq!(v.position, [128, -64, 64]); // × 64
    }

    #[test]
    fn strip_face_counts() {
        let strip = |kind, n| Primitive {
            kind,
            vertices: vec![
                Vertex {
                    position: [0; 3],
                    texcoord: None,
                    normal: None,
                    color: None
                };
                n
            ],
        };
        assert_eq!(strip(PrimitiveKind::TriangleStrip, 5).face_count(), (3, 0));
        assert_eq!(strip(PrimitiveKind::QuadStrip, 6).face_count(), (0, 2));
    }

    #[test]
    fn errors() {
        // MTX_PUSH (0x11) : commande que CRA n'emploie pas.
        assert!(matches!(
            decode_display_list(&words(&[0x11])),
            Err(FormatError::UnsupportedGxCommand(0x11))
        ));
        // Un sommet sans BEGIN_VTXS.
        assert!(decode_display_list(&words(&[0x24, 0])).is_err());
        // VTX_16 sans ses deux mots de paramètres.
        assert!(decode_display_list(&words(&[0x23, 0])).is_err());
    }
}
