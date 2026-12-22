//! Animations de matériau NitroSystem `BMA0` (fichiers `.nsbma`, bloc `MAT0`)
//! [DS][COMMUNAUTÉ décompilations de la NitroSystem] ; même lecture dans CRA [CRA][code lu].
//!
//! Image : un variateur de lumière branché sur la peinture d'un matériau. Le modèle ne bouge
//! pas et sa texture non plus ; ce sont ses **couleurs** (diffuse, ambiante, spéculaire,
//! émise) et son **opacité** qui changent d'une image à l'autre : l'anneau de la Fusion pure
//! qui s'efface (`SB_RING`), le fond qui passe du noir au blanc (`SB_BG`), l'effet de charge
//! qui devient opaque (`charge`).
//!
//! Forme :
//! - l'en-tête commun, un bloc `MAT0` ; à `MAT0 + 8`, la liste nommée des animations (une par
//!   fichier dans CRA), adresse de chacune depuis `MAT0` ;
//! - l'animation : signature `M` `\0` `A` `M`, nombre d'images (`u16`), un `u16` (rôle
//!   [INCONNU]), puis la liste nommée des **matériaux animés** ; chaque entrée (20 octets) =
//!   cinq pistes d'**un seul mot** : diffuse, ambiante, spéculaire, émise, opacité ;
//! - une piste = un mot : constante (bit 29) et sa valeur dans les 16 bits du bas, ou bien
//!   l'adresse des valeurs (16 bits du bas, depuis le début de l'animation), le pas (bits 30
//!   et 31) et la « dernière image interpolée » (bits 16 à 28). Couleurs : un `u16` BGR555 par
//!   échantillon ; opacité : un octet (0 à 31) par échantillon.
//!
//! Lecture d'une image : celle du jeu (`main` `0x020A8E68` `MatColorAnimCalc`, `0x020A90D4`
//! `MatColorValueAt`, `0x020A8FE0` `MatAlphaValueAt`), décrite dans `docs/re/formats/nsbma.md`
//! avec les preuves. Les pas de 1, 2 ou 4 images suivent la même règle que les animations de
//! texture (`nsbta.rs`, [`Sampling`]).

use binrw::binread;

use crate::gx_state::{DiffuseAmbient, MaterialLight, SpecularEmission};
use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::nsbta::{Sampling, Taps};
use crate::{FormatError, text};

/// Une animation de matériau : un nom, un nombre d'images, les matériaux qu'elle anime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatColorAnimation {
    pub name: String,
    pub frame_count: u16,
    /// Les deux octets `+0x06` de l'en-tête de l'animation : 1 pour `charge`, 0 ailleurs ;
    /// rôle [INCONNU] (le code de lecture d'une image ne les lit pas).
    pub flag: u16,
    /// Les matériaux animés, chacun nommé comme un matériau du modèle (`mat_1`, `PART_1`…).
    pub materials: Vec<MatColorMaterial>,
}

/// Les cinq pistes d'un matériau animé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatColorMaterial {
    /// Nom du matériau du modèle que cette entrée anime.
    pub name: String,
    pub diffuse: MatColorTrack,
    pub ambient: MatColorTrack,
    pub specular: MatColorTrack,
    pub emission: MatColorTrack,
    pub alpha: MatAlphaTrack,
}

/// Une piste de couleur : constante, ou une couleur BGR555 (`u16` brut) par échantillon.
///
/// Brut : le bit 15 d'un échantillon pris tel quel (sans mélange) serait recopié par le jeu
/// dans le mot du matériau (bit 15 ou 31 de `DIF_AMB` / `SPE_EMI`) ; il vaut 0 dans toute la
/// ROM de CRA [CRA][relevé, `tests/rom_mat_color.rs`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatColorTrack {
    Constant(u16),
    Samples {
        sampling: Sampling,
        values: Vec<u16>,
    },
}

/// Une piste d'opacité : constante, ou un octet par échantillon (0 à 31 ; 31 = opaque).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatAlphaTrack {
    Constant(u16),
    Samples { sampling: Sampling, values: Vec<u8> },
}

/// Moyenne de deux couleurs, composante par composante, arrondie vers le bas. Le jeu fait
/// le vert d'un côté (masque `0x03E0`) et le rouge et le bleu ensemble (masque `0x7C1F` :
/// leurs sommes ne se chevauchent pas) ; le bit 15 est perdu.
fn color_half(a: u16, b: u16) -> u16 {
    let (a, b) = (u32::from(a), u32::from(b));
    let green = ((a & 0x03E0) + (b & 0x03E0)) >> 1 & 0x03E0;
    let red_blue = ((a & 0x7C1F) + (b & 0x7C1F)) >> 1 & 0x7C1F;
    (green | red_blue) as u16
}

/// Trois quarts de `near`, un quart de `far`, composante par composante, vers le bas.
fn color_quarter(near: u16, far: u16) -> u16 {
    let (n, f) = (u32::from(near), u32::from(far));
    let green = ((n & 0x03E0) * 3 + (f & 0x03E0)) >> 2 & 0x03E0;
    let red_blue = ((n & 0x7C1F) * 3 + (f & 0x7C1F)) >> 2 & 0x7C1F;
    (green | red_blue) as u16
}

/// L'échantillon `i`, ou le dernier au-delà des échantillons rangés (le jeu, lui, lirait
/// plus loin dans le fichier ; ça n'arrive pas pour une image de 0 à `frame_count − 1`).
fn sample<T: Copy + Default>(values: &[T], i: usize) -> T {
    values.get(i).or(values.last()).copied().unwrap_or_default()
}

impl MatColorTrack {
    /// La couleur brute à l'image `frame`, comme `MatColorValueAt` (`0x020A90D4`).
    pub fn at(&self, frame: u16) -> u16 {
        match self {
            MatColorTrack::Constant(v) => *v,
            MatColorTrack::Samples { sampling, values } => match sampling.taps(frame) {
                Taps::One(i) => sample(values, i),
                Taps::Half(a, b) => color_half(sample(values, a), sample(values, b)),
                Taps::Quarter { near, far } => {
                    color_quarter(sample(values, near), sample(values, far))
                }
            },
        }
    }
}

impl MatAlphaTrack {
    /// L'opacité à l'image `frame`, comme `MatAlphaValueAt` (`0x020A8FE0`) : moyenne
    /// `(a + b) >> 1` ou `(3 × proche + loin) >> 2`, arrondies vers le bas.
    pub fn at(&self, frame: u16) -> u16 {
        match self {
            MatAlphaTrack::Constant(v) => *v,
            MatAlphaTrack::Samples { sampling, values } => {
                let get = |i: usize| u16::from(sample(values, i));
                match sampling.taps(frame) {
                    Taps::One(i) => get(i),
                    Taps::Half(a, b) => (get(a) + get(b)) >> 1,
                    Taps::Quarter { near, far } => (get(near) * 3 + get(far)) >> 2,
                }
            }
        }
    }
}

/// Les cinq valeurs d'un matériau à une image, brutes, comme le jeu les calcule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatColorFrame {
    /// BGR555 (bit 15 brut, voir [`MatColorTrack`]).
    pub diffuse: u16,
    pub ambient: u16,
    pub specular: u16,
    pub emission: u16,
    /// Opacité, 0 à 31 dans CRA.
    pub alpha: u16,
}

impl MatColorFrame {
    /// Les mots du matériau une fois l'animation passée, comme `MatColorAnimCalc`
    /// (`0x020A8E68`) les écrit dans le bloc résultat du matériau [CRA][code lu] :
    /// - `DIF_AMB` = son bit 15 gardé (« diffuse = couleur de sommet »), diffuse en bits 0
    ///   à 14, ambiante en bits 16 à 30 ;
    /// - `SPE_EMI` = son bit 15 gardé (« table SHININESS »), spéculaire en bits 0 à 14,
    ///   émise en bits 16 à 30 ;
    /// - `POLYGON_ATTR` = bits 16 à 20 (opacité) remplacés, le reste gardé.
    ///
    /// Les cinq pistes sont **toujours** écrites, constantes comprises : une animation dont
    /// seule l'opacité varie impose aussi ses quatre couleurs. Ensuite, si l'opacité vaut 0,
    /// le jeu **ne dessine pas** les morceaux de ce matériau (pas de fil de fer) : voir
    /// `nsbma.md`, « Après l'animation ».
    pub fn apply(&self, light: MaterialLight, polygon_attr: u32) -> (MaterialLight, u32) {
        let pack =
            |keep: u32, low: u16, high: u16| keep & 0x8000 | u32::from(low) | u32::from(high) << 16;
        let light = MaterialLight {
            diffuse_ambient: DiffuseAmbient(pack(
                light.diffuse_ambient.0,
                self.diffuse,
                self.ambient,
            )),
            specular_emission: SpecularEmission(pack(
                light.specular_emission.0,
                self.specular,
                self.emission,
            )),
        };
        let polygon_attr = polygon_attr & !0x001F_0000 | u32::from(self.alpha) << 16;
        (light, polygon_attr)
    }
}

impl MatColorMaterial {
    /// Les cinq valeurs à l'image `frame`. L'image est entière : le jeu prend le compteur de
    /// l'objet d'animation (20.12) décalé de 12 bits, **sans** le borner au nombre d'images.
    pub fn at(&self, frame: u16) -> MatColorFrame {
        MatColorFrame {
            diffuse: self.diffuse.at(frame),
            ambient: self.ambient.at(frame),
            specular: self.specular.at(frame),
            emission: self.emission.at(frame),
            alpha: self.alpha.at(frame),
        }
    }
}

/// Bit du mot d'une piste : piste constante, valeur dans les 16 bits du bas.
const CONSTANT: u32 = 0x2000_0000;

/// Une piste telle que rangée : un seul mot.
#[binread]
#[br(little)]
#[derive(Clone, Copy)]
struct RawTrack {
    word: u32,
}

impl RawTrack {
    fn is_constant(&self) -> bool {
        self.word & CONSTANT != 0
    }

    /// Les 16 bits du bas : la valeur (piste constante) ou l'adresse des valeurs.
    fn low(&self) -> u16 {
        self.word as u16
    }

    /// Bits 30 et 31 : pas de 1, 2 ou 4 (3 se lit 4 : le jeu ne teste que le bit 30) ;
    /// bits 16 à 28 (masque `0x1FFF_0000`) : la dernière image interpolée.
    fn sampling(&self) -> Sampling {
        let step = match self.word >> 30 {
            0 => 1,
            1 => 2,
            _ => 4,
        };
        Sampling {
            step,
            last_interpolated: (self.word >> 16 & 0x1FFF) as u16,
        }
    }
}

/// L'entrée d'un matériau dans la liste : cinq pistes, 20 octets.
#[binread]
#[br(little)]
struct RawMaterial {
    diffuse: RawTrack,
    ambient: RawTrack,
    specular: RawTrack,
    emission: RawTrack,
    alpha: RawTrack,
}

/// L'en-tête d'une animation, jusqu'à sa liste de matériaux comprise.
#[binread]
#[br(little, magic = b"M\0AM")]
struct AnimationHeader {
    frame_count: u16,
    flag: u16,
    materials: Dict<RawMaterial>,
}

/// Les `len` octets des valeurs d'une piste, rangés à l'octet `start`.
fn bytes_at(bytes: &[u8], start: usize, len: usize) -> Result<&[u8], FormatError> {
    bytes
        .get(start..start + len)
        .ok_or(FormatError::OutOfBounds(
            "valeurs d'une animation de matériau",
        ))
}

/// Une piste de couleur, ses valeurs lues (`start` : début de l'animation).
fn color_track(
    bytes: &[u8],
    start: usize,
    raw: RawTrack,
    frame_count: u16,
) -> Result<MatColorTrack, FormatError> {
    if raw.is_constant() {
        return Ok(MatColorTrack::Constant(raw.low()));
    }
    let sampling = raw.sampling();
    let count = sampling.sample_count(frame_count);
    let raw_values = bytes_at(bytes, start + usize::from(raw.low()), count * 2)?;
    Ok(MatColorTrack::Samples {
        sampling,
        // `as_chunks::<2>()` : les octets regroupés par paires (`&[[u8; 2]]`).
        values: raw_values
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect(),
    })
}

/// Une piste d'opacité : un octet par échantillon.
fn alpha_track(
    bytes: &[u8],
    start: usize,
    raw: RawTrack,
    frame_count: u16,
) -> Result<MatAlphaTrack, FormatError> {
    if raw.is_constant() {
        return Ok(MatAlphaTrack::Constant(raw.low()));
    }
    let sampling = raw.sampling();
    let count = sampling.sample_count(frame_count);
    let values = bytes_at(bytes, start + usize::from(raw.low()), count)?.to_vec();
    Ok(MatAlphaTrack::Samples { sampling, values })
}

/// Lit les animations de matériau d'un fichier `BMA0` (une par fichier dans CRA).
pub fn read_mat_color_animations(bytes: &[u8]) -> Result<Vec<MatColorAnimation>, FormatError> {
    let header = read_header(bytes, b"BMA0")?;
    let mat0 =
        find_block(bytes, &header, b"MAT0").ok_or(FormatError::OutOfBounds("bloc MAT0 absent"))?;
    let list: Dict<OffsetEntry> = read_at(bytes, mat0 + 8)?;
    list.entries
        .iter()
        .zip(&list.names)
        .map(|(entry, name)| {
            let start = mat0 + entry.offset as usize;
            let h: AnimationHeader = read_at(bytes, start)?;
            let n = h.frame_count;
            let materials = h
                .materials
                .entries
                .iter()
                .zip(&h.materials.names)
                .map(|(m, name)| {
                    Ok(MatColorMaterial {
                        name: text(name),
                        diffuse: color_track(bytes, start, m.diffuse, n)?,
                        ambient: color_track(bytes, start, m.ambient, n)?,
                        specular: color_track(bytes, start, m.specular, n)?,
                        emission: color_track(bytes, start, m.emission, n)?,
                        alpha: alpha_track(bytes, start, m.alpha, n)?,
                    })
                })
                .collect::<Result<_, FormatError>>()?;
            Ok(MatColorAnimation {
                name: text(name),
                frame_count: n,
                flag: h.flag,
                materials,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fichier `BMA0` d'une animation de 4 images et d'un matériau `mat_a` : diffuse
    /// constante `0x6739`, ambiante variable (noir, rouge, vert, blanc), spéculaire et émise
    /// constantes à 0, opacité variable (0, 10, 20, 31). La forme des effets de CRA.
    fn tiny_file() -> Vec<u8> {
        let mut f = Vec::new();
        let u16le = |f: &mut Vec<u8>, v: u16| f.extend_from_slice(&v.to_le_bytes());
        let u32le = |f: &mut Vec<u8>, v: u32| f.extend_from_slice(&v.to_le_bytes());
        // Une liste nommée d'une entrée (arbre de 16 octets, sauté par le lecteur).
        let dict = |f: &mut Vec<u8>, entry: &[u8], name: &[u8]| {
            let size = 8 + 8 + 4 + entry.len() + 16;
            f.extend_from_slice(&[0, 1]);
            f.extend_from_slice(&(size as u16).to_le_bytes());
            f.extend_from_slice(&8u16.to_le_bytes());
            f.extend_from_slice(&16u16.to_le_bytes());
            f.extend_from_slice(&[0; 8]); // reste de l'arbre
            f.extend_from_slice(&(entry.len() as u16).to_le_bytes());
            f.extend_from_slice(&((4 + entry.len()) as u16).to_le_bytes());
            f.extend_from_slice(entry);
            let mut n = [0u8; 16];
            n[..name.len()].copy_from_slice(name);
            f.extend_from_slice(&n);
        };
        // En-tête commun : 16 octets + l'adresse du seul bloc.
        f.extend_from_slice(b"BMA0");
        u16le(&mut f, 0xFEFF);
        u16le(&mut f, 1);
        u32le(&mut f, 0); // taille du fichier (non lue)
        u16le(&mut f, 16);
        u16le(&mut f, 1);
        u32le(&mut f, 0x14);
        // Bloc MAT0 (à 0x14), liste des animations : l'animation à MAT0 + 0x30.
        f.extend_from_slice(b"MAT0");
        u32le(&mut f, 0);
        dict(&mut f, &0x30u32.to_le_bytes(), b"ANIM");
        assert_eq!(f.len(), 0x14 + 0x30);
        let start = f.len();
        f.extend_from_slice(b"M\0AM");
        u16le(&mut f, 4);
        u16le(&mut f, 0);
        // Les valeurs suivront la liste, 0x40 octets après le début (comme dans la ROM).
        let mut entry = Vec::new();
        for word in [
            0x2004_6739u32, // diffuse constante
            0x0004_0040,    // ambiante : pas de 1, 4 couleurs à + 0x40
            0x2004_0000,    // spéculaire 0
            0x2004_0000,    // émise 0
            0x0004_0048,    // opacité : pas de 1, 4 octets à + 0x48
        ] {
            entry.extend_from_slice(&word.to_le_bytes());
        }
        dict(&mut f, &entry, b"mat_a");
        assert_eq!(f.len() - start, 0x40);
        for v in [0x0000u16, 0x001F, 0x03E0, 0x7FFF] {
            u16le(&mut f, v);
        }
        f.extend_from_slice(&[0, 10, 20, 31]);
        f
    }

    #[test]
    fn a_tiny_file_reads() {
        let list = read_mat_color_animations(&tiny_file()).expect("lisible");
        assert_eq!(list.len(), 1);
        let a = &list[0];
        assert_eq!((a.name.as_str(), a.frame_count, a.flag), ("ANIM", 4, 0));
        let m = &a.materials[0];
        assert_eq!(m.name, "mat_a");
        assert_eq!(m.diffuse, MatColorTrack::Constant(0x6739));
        assert_eq!(m.specular, MatColorTrack::Constant(0));
        let ambient: Vec<u16> = (0..4).map(|f| m.at(f).ambient).collect();
        assert_eq!(ambient, [0, 0x001F, 0x03E0, 0x7FFF]);
        let alpha: Vec<u16> = (0..4).map(|f| m.at(f).alpha).collect();
        assert_eq!(alpha, [0, 10, 20, 31]);
    }

    #[test]
    fn steps_of_2_and_4_mix_each_component() {
        // Pas de 2 : moyenne composante par composante (blanc et noir → 15, 15, 15).
        let s2 = Sampling {
            step: 2,
            last_interpolated: 2,
        };
        let t = MatColorTrack::Samples {
            sampling: s2,
            values: vec![0x7FFF, 0x0000],
        };
        assert_eq!(t.at(1), 15 | 15 << 5 | 15 << 10);
        // Pas de 4 : reste 1 → trois quarts du premier (rouge 31 → 23), reste 3 → un quart.
        let t = MatColorTrack::Samples {
            sampling: Sampling {
                step: 4,
                last_interpolated: 4,
            },
            values: vec![0x001F, 0x7C00],
        };
        assert_eq!(t.at(1), 23 | 7 << 10);
        assert_eq!(t.at(3), 7 | 23 << 10);
        // Le bit 15 se perd dans un mélange, pas dans un échantillon pris tel quel.
        let t = MatColorTrack::Samples {
            sampling: s2,
            values: vec![0x8000, 0x8000],
        };
        assert_eq!((t.at(0), t.at(1)), (0x8000, 0));
        // Opacité : (a + b) >> 1 et (3 × proche + loin) >> 2, vers le bas.
        let a = MatAlphaTrack::Samples {
            sampling: Sampling {
                step: 4,
                last_interpolated: 4,
            },
            values: vec![0, 31],
        };
        let got: Vec<u16> = (0..5).map(|f| a.at(f)).collect();
        assert_eq!(got, [0, 7, 15, 23, 31]);
    }

    #[test]
    fn apply_keeps_bit_15_and_the_rest_of_polygon_attr() {
        let frame = MatColorFrame {
            diffuse: 0x6739,
            ambient: 0x7FFF,
            specular: 0x0001,
            emission: 0x0002,
            alpha: 12,
        };
        let light = MaterialLight {
            diffuse_ambient: DiffuseAmbient(0xFFFF_FFFF),
            specular_emission: SpecularEmission(0x0000_0000),
        };
        let (light, attr) = frame.apply(light, 0x3F1F_F8FF);
        assert_eq!(light.diffuse_ambient.0, 0x7FFF_E739);
        assert_eq!(light.specular_emission.0, 0x0002_0001);
        assert_eq!(attr, 0x3F0C_F8FF);
    }
}
