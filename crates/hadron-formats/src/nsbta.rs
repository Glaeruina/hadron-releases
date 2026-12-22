//! Animations de texture NitroSystem `BTA0` (fichiers `.nsbta`, bloc `SRT0`)
//! [DS][COMMUNAUTÉ décompilations de la NitroSystem] ; même lecture dans CRA [CRA][code lu].
//!
//! Image : une diapositive qu'on fait glisser, tourner ou grossir **derrière un cadre fixe**.
//! Le modèle ne bouge pas ; seule l'image peinte dessus change de place, image par image
//! (flammes qui défilent, tapis roulant, explosion qui tourne). Le jeu le fait avec la
//! « matrice de texture » de la puce 3D, qui transforme les coordonnées de texture (S, T).
//!
//! Forme :
//! - l'en-tête commun, un bloc `SRT0` ; à `SRT0 + 8`, la liste nommée des animations (une par
//!   fichier dans CRA), adresse de chacune depuis `SRT0` ;
//! - l'animation : signature `M` `\0` `A` `T`, nombre d'images (`u16`), deux octets
//!   (`flag`, `tex_matrix_mode` : rôle [INCONNU]), puis la liste nommée des **matériaux
//!   animés** ; chaque entrée (40 octets) = cinq pistes de deux mots : échelle S, échelle T,
//!   rotation, déplacement S, déplacement T ;
//! - une piste = un mot d'informations (constante ou non, valeurs sur 16 ou 32 bits, pas
//!   de 1, 2 ou 4 images, dernière image interpolée) et un mot qui est **la valeur** (piste
//!   constante) ou l'adresse des valeurs depuis le début de l'animation.
//!
//! Lecture d'une image : celle du jeu (`main` `0x020A9358` `TexSrtAnimAt`, `0x020A9454`,
//! `0x020A9560`), décrite dans `docs/re/formats/nsbta.md` avec les preuves.

use binrw::binread;

use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::{FormatError, text};

/// Une animation de texture : un nom, un nombre d'images, les matériaux qu'elle anime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexSrtAnimation {
    pub name: String,
    pub frame_count: u16,
    /// Octet `+0x06` de l'en-tête de l'animation : rôle [INCONNU] (voir `nsbta.md`).
    pub flag: u8,
    /// Octet `+0x07` : nommé `texMtxMode` par les décompilations ; rôle [INCONNU] dans CRA.
    pub tex_matrix_mode: u8,
    /// Les matériaux animés, chacun nommé comme un matériau du modèle (`mat_gunfire`…).
    pub materials: Vec<TexSrtMaterial>,
}

/// Les cinq pistes d'un matériau animé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexSrtMaterial {
    /// Nom du matériau du modèle que cette entrée anime.
    pub name: String,
    pub scale_s: TexSrtTrack,
    pub scale_t: TexSrtTrack,
    pub rotation: TexSrtRotation,
    pub translation_s: TexSrtTrack,
    pub translation_t: TexSrtTrack,
}

/// Une rotation rangée comme le jeu la range : son sinus et son cosinus, en `fx16`
/// (virgule fixe 4.12 : 1,0 = 4 096). Pas d'angle : le jeu ne fait jamais le calcul inverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SinCos {
    pub sin: i16,
    pub cos: i16,
}

impl SinCos {
    /// Pas de rotation : sinus 0, cosinus 1,0. Le jeu la reconnaît au mot `0x1000_0000`.
    pub const ZERO: SinCos = SinCos { sin: 0, cos: 4096 };

    /// Le mot rangé : sinus dans les 16 bits du bas, cosinus dans ceux du haut.
    fn from_word(word: u32) -> SinCos {
        SinCos {
            sin: word as u16 as i16,
            cos: (word >> 16) as u16 as i16,
        }
    }
}

/// Comment une piste range ses valeurs le long des images (commun à toutes les pistes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sampling {
    /// Un échantillon toutes les 1, 2 ou 4 images.
    pub step: u16,
    /// Les 16 bits du bas du mot d'informations : au-delà de cette image, les échantillons ne
    /// sont plus espacés de `step` mais rangés un par image (voir [`Sampling::taps`]).
    pub last_interpolated: u16,
}

/// Les échantillons que lit le jeu pour une image, et comment il les mélange.
///
/// `pub(crate)` : la même règle sert aux animations de matériau (`nsbma.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Taps {
    /// Un seul échantillon, tel quel.
    One(usize),
    /// La moyenne de deux échantillons : `(a + b) >> 1`.
    Half(usize, usize),
    /// Trois quarts du plus proche, un quart de l'autre : `(3 × proche + loin) >> 2`.
    Quarter { near: usize, far: usize },
}

impl Sampling {
    /// Les échantillons de l'image `frame`, selon la règle du jeu
    /// [CRA][code lu : `0x020A9454`, `0x020A9560`], la même que les décompilations de la
    /// NitroSystem [DS][COMMUNAUTÉ] :
    /// - pas de 1 : l'échantillon `frame` ;
    /// - pas de 2 : image paire → l'échantillon `frame / 2` ; impaire → moyenne de
    ///   `frame / 2` et du suivant, sauf au-delà de `last_interpolated` : l'échantillon
    ///   `last_interpolated / 2 + 1` ;
    /// - pas de 4 : multiple de 4 → `frame / 4` ; reste 2 → moyenne de `frame / 4` et du
    ///   suivant ; reste 1 ou 3 → trois quarts du plus proche ; au-delà de
    ///   `last_interpolated` (reste non nul) → l'échantillon `last_interpolated / 4 + reste`.
    pub(crate) fn taps(&self, frame: u16) -> Taps {
        let (f, last) = (usize::from(frame), usize::from(self.last_interpolated));
        match self.step {
            2 if f & 1 == 1 && f > last => Taps::One(last / 2 + 1),
            2 if f & 1 == 1 => Taps::Half(f / 2, f / 2 + 1),
            2 => Taps::One(f / 2),
            4 if f & 3 != 0 && f > last => Taps::One(last / 4 + (f & 3)),
            4 if f & 3 == 2 => Taps::Half(f / 4, f / 4 + 1),
            4 if f & 3 == 1 => Taps::Quarter {
                near: f / 4,
                far: f / 4 + 1,
            },
            4 if f & 3 == 3 => Taps::Quarter {
                near: f / 4 + 1,
                far: f / 4,
            },
            4 => Taps::One(f / 4),
            _ => Taps::One(f),
        }
    }

    /// Combien d'échantillons le jeu lit au plus pour une animation de `frame_count` images :
    /// le fichier ne le dit pas, on le déduit de la règle de lecture.
    pub(crate) fn sample_count(&self, frame_count: u16) -> usize {
        (0..frame_count)
            .map(|f| match self.taps(f) {
                Taps::One(i) => i,
                Taps::Half(a, b) => a.max(b),
                Taps::Quarter { near, far } => near.max(far),
            })
            .max()
            .map_or(0, |i| i + 1)
    }
}

/// Une piste d'échelle ou de déplacement : constante, ou une valeur par échantillon.
///
/// Valeurs brutes en virgule fixe 4.12 (1,0 = 4 096), même rangées sur 16 bits (élargies
/// alors en gardant leur signe, comme le fait le jeu) : échelle 1,0 = 4 096. Pour un
/// déplacement, 1,0 = **toute la texture** (sa largeur pour S, sa hauteur pour T)
/// [CRA][CONFIRMÉ EXP-046] : les textures qui défilent bouclent toutes sur un multiple de
/// 4 096, quelle que soit leur taille (tapis 64 × 64 de `stage024`, flammes 32 × 128).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TexSrtTrack {
    Constant(i32),
    Samples {
        sampling: Sampling,
        values: Vec<i32>,
    },
}

impl TexSrtTrack {
    /// La valeur brute à l'image `frame` (au-delà des échantillons rangés : le dernier).
    pub fn at(&self, frame: u16) -> i32 {
        match self {
            TexSrtTrack::Constant(v) => *v,
            TexSrtTrack::Samples { sampling, values } => {
                let get = |i: usize| values.get(i).or(values.last()).copied().unwrap_or(0);
                // `wrapping_*` : le calcul du jeu sur 32 bits, débordement compris.
                match sampling.taps(frame) {
                    Taps::One(i) => get(i),
                    Taps::Half(a, b) => get(a).wrapping_add(get(b)) >> 1,
                    Taps::Quarter { near, far } => {
                        get(near).wrapping_mul(3).wrapping_add(get(far)) >> 2
                    }
                }
            }
        }
    }
}

/// Une piste de rotation : constante, ou un couple sinus-cosinus par échantillon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TexSrtRotation {
    Constant(SinCos),
    Samples {
        sampling: Sampling,
        values: Vec<SinCos>,
    },
}

impl TexSrtRotation {
    /// Le sinus et le cosinus à l'image `frame`. Entre deux échantillons, le jeu mélange
    /// sinus et cosinus **séparément** (le résultat n'est plus exactement de longueur 1).
    pub fn at(&self, frame: u16) -> SinCos {
        match self {
            TexSrtRotation::Constant(v) => *v,
            TexSrtRotation::Samples { sampling, values } => {
                let get = |i: usize| values.get(i).or(values.last()).copied().unwrap_or_default();
                // Le mélange se fait sur 32 bits puis le résultat est tronqué à 16 bits.
                let mix = |a: i16, b: i16, near_weight: i32, shift: u32| {
                    ((i32::from(a) * near_weight + i32::from(b)) >> shift) as i16
                };
                match sampling.taps(frame) {
                    Taps::One(i) => get(i),
                    Taps::Half(a, b) => {
                        let (a, b) = (get(a), get(b));
                        SinCos {
                            sin: mix(a.sin, b.sin, 1, 1),
                            cos: mix(a.cos, b.cos, 1, 1),
                        }
                    }
                    Taps::Quarter { near, far } => {
                        let (a, b) = (get(near), get(far));
                        SinCos {
                            sin: mix(a.sin, b.sin, 3, 2),
                            cos: mix(a.cos, b.cos, 3, 2),
                        }
                    }
                }
            }
        }
    }
}

/// La transformation de texture d'un matériau à une image, en valeurs brutes du jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TexSrtFrame {
    /// Échelle S, T (4.12).
    pub scale: [i32; 2],
    pub rotation: SinCos,
    /// Déplacement S, T (4.12).
    pub translation: [i32; 2],
}

impl TexSrtMaterial {
    /// Les cinq valeurs à l'image `frame`, comme les calcule le jeu (`0x020A9358`).
    pub fn at(&self, frame: u16) -> TexSrtFrame {
        TexSrtFrame {
            scale: [self.scale_s.at(frame), self.scale_t.at(frame)],
            rotation: self.rotation.at(frame),
            translation: [self.translation_s.at(frame), self.translation_t.at(frame)],
        }
    }
}

/// Bits du mot d'informations d'une piste.
const CONSTANT: u32 = 0x2000_0000;
const VALUES_16_BITS: u32 = 0x1000_0000;

/// Une piste telle que rangée : le mot d'informations, puis la valeur ou l'adresse.
#[binread]
#[br(little)]
#[derive(Clone, Copy)]
struct RawTrack {
    info: u32,
    data: u32,
}

impl RawTrack {
    fn is_constant(&self) -> bool {
        self.info & CONSTANT != 0
    }

    /// Bits 30 et 31 : 0 → pas de 1, 1 → pas de 2, 2 → pas de 4 (3 : jamais vu, lu 4 comme
    /// le jeu, qui ne teste que le bit 30).
    fn sampling(&self) -> Sampling {
        let step = match self.info >> 30 {
            0 => 1,
            1 => 2,
            _ => 4,
        };
        Sampling {
            step,
            last_interpolated: self.info as u16,
        }
    }
}

/// L'entrée d'un matériau dans la liste : cinq pistes, 40 octets.
#[binread]
#[br(little)]
struct RawMaterial {
    scale_s: RawTrack,
    scale_t: RawTrack,
    rotation: RawTrack,
    translation_s: RawTrack,
    translation_t: RawTrack,
}

/// L'en-tête d'une animation, jusqu'à sa liste de matériaux comprise.
#[binread]
#[br(little, magic = b"M\0AT")]
struct AnimationHeader {
    frame_count: u16,
    flag: u8,
    tex_matrix_mode: u8,
    materials: Dict<RawMaterial>,
}

/// Les `count` mots de `size` octets (2 ou 4) rangés à l'octet `start`.
fn words(bytes: &[u8], start: usize, size: usize, count: usize) -> Result<Vec<u32>, FormatError> {
    (0..count)
        .map(|i| {
            let p = start + i * size;
            let raw = bytes.get(p..p + size).ok_or(FormatError::OutOfBounds(
                "valeurs d'une animation de texture",
            ))?;
            Ok(if size == 2 {
                // Valeur signée sur 16 bits, élargie en gardant son signe.
                i32::from(i16::from_le_bytes([raw[0], raw[1]])) as u32
            } else {
                u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
            })
        })
        .collect()
}

/// Une piste d'échelle ou de déplacement, ses valeurs lues (`start` : début de l'animation).
fn vector_track(
    bytes: &[u8],
    start: usize,
    raw: RawTrack,
    frame_count: u16,
) -> Result<TexSrtTrack, FormatError> {
    if raw.is_constant() {
        return Ok(TexSrtTrack::Constant(raw.data as i32));
    }
    let sampling = raw.sampling();
    let size = if raw.info & VALUES_16_BITS != 0 { 2 } else { 4 };
    let values = words(
        bytes,
        start + raw.data as usize,
        size,
        sampling.sample_count(frame_count),
    )?;
    Ok(TexSrtTrack::Samples {
        sampling,
        values: values.into_iter().map(|w| w as i32).collect(),
    })
}

/// Une piste de rotation : toujours un mot de 32 bits par échantillon (sinus, cosinus).
fn rotation_track(
    bytes: &[u8],
    start: usize,
    raw: RawTrack,
    frame_count: u16,
) -> Result<TexSrtRotation, FormatError> {
    if raw.is_constant() {
        return Ok(TexSrtRotation::Constant(SinCos::from_word(raw.data)));
    }
    let sampling = raw.sampling();
    let values = words(
        bytes,
        start + raw.data as usize,
        4,
        sampling.sample_count(frame_count),
    )?;
    Ok(TexSrtRotation::Samples {
        sampling,
        values: values.into_iter().map(SinCos::from_word).collect(),
    })
}

/// Lit les animations de texture d'un fichier `BTA0` (une par fichier dans CRA).
pub fn read_tex_srt_animations(bytes: &[u8]) -> Result<Vec<TexSrtAnimation>, FormatError> {
    let header = read_header(bytes, b"BTA0")?;
    let srt0 =
        find_block(bytes, &header, b"SRT0").ok_or(FormatError::OutOfBounds("bloc SRT0 absent"))?;
    let list: Dict<OffsetEntry> = read_at(bytes, srt0 + 8)?;
    list.entries
        .iter()
        .zip(&list.names)
        .map(|(entry, name)| {
            let start = srt0 + entry.offset as usize;
            let h: AnimationHeader = read_at(bytes, start)?;
            let n = h.frame_count;
            let materials = h
                .materials
                .entries
                .iter()
                .zip(&h.materials.names)
                .map(|(m, name)| {
                    Ok(TexSrtMaterial {
                        name: text(name),
                        scale_s: vector_track(bytes, start, m.scale_s, n)?,
                        scale_t: vector_track(bytes, start, m.scale_t, n)?,
                        rotation: rotation_track(bytes, start, m.rotation, n)?,
                        translation_s: vector_track(bytes, start, m.translation_s, n)?,
                        translation_t: vector_track(bytes, start, m.translation_t, n)?,
                    })
                })
                .collect::<Result<_, FormatError>>()?;
            Ok(TexSrtAnimation {
                name: text(name),
                frame_count: n,
                flag: h.flag,
                tex_matrix_mode: h.tex_matrix_mode,
                materials,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fichier `BTA0` d'une animation de 4 images et d'un matériau `mat_a` : échelles
    /// constantes à 1,0 sur 16 bits, rotation nulle, déplacement S constant à 0, déplacement T
    /// variable (0, 0,25, 0,5, 0,75 sur 16 bits). La même forme que les petits effets de CRA.
    fn tiny_file() -> Vec<u8> {
        let mut f = Vec::new();
        let u16le = |f: &mut Vec<u8>, v: u16| f.extend_from_slice(&v.to_le_bytes());
        let u32le = |f: &mut Vec<u8>, v: u32| f.extend_from_slice(&v.to_le_bytes());
        // Une liste nommée d'une entrée de `entry_size` octets (arbre de 16 octets, sauté).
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
        f.extend_from_slice(b"BTA0");
        u16le(&mut f, 0xFEFF);
        u16le(&mut f, 1);
        u32le(&mut f, 0); // taille du fichier (non lue)
        u16le(&mut f, 16);
        u16le(&mut f, 1);
        u32le(&mut f, 0x14);
        // Bloc SRT0 (à 0x14), liste des animations : l'animation à SRT0 + 0x30.
        f.extend_from_slice(b"SRT0");
        u32le(&mut f, 0);
        dict(&mut f, &0x30u32.to_le_bytes(), b"ANIM");
        assert_eq!(f.len(), 0x14 + 0x30);
        let start = f.len();
        f.extend_from_slice(b"M\0AT");
        u16le(&mut f, 4);
        f.extend_from_slice(&[1, 0]);
        // Les valeurs du déplacement T suivront la liste : 8 + 76 octets après le début.
        let mut entry = Vec::new();
        for (info, data) in [
            (0x3000_0004u32, 0x1000u32),
            (0x3000_0004, 0x1000),
            (0x2000_0004, 0x1000_0000),
            (0x3000_0004, 0),
            (0x1000_0004, 8 + 76),
        ] {
            entry.extend_from_slice(&info.to_le_bytes());
            entry.extend_from_slice(&data.to_le_bytes());
        }
        dict(&mut f, &entry, b"mat_a");
        assert_eq!(f.len() - start, 8 + 76);
        for v in [0u16, 0x400, 0x800, 0xC00] {
            u16le(&mut f, v);
        }
        f
    }

    #[test]
    fn a_tiny_file_reads() {
        let list = read_tex_srt_animations(&tiny_file()).expect("lisible");
        assert_eq!(list.len(), 1);
        let a = &list[0];
        assert_eq!((a.name.as_str(), a.frame_count, a.flag), ("ANIM", 4, 1));
        let m = &a.materials[0];
        assert_eq!(m.name, "mat_a");
        assert_eq!(m.scale_s, TexSrtTrack::Constant(4096));
        assert_eq!(m.rotation, TexSrtRotation::Constant(SinCos::ZERO));
        let values: Vec<i32> = (0..4).map(|f| m.at(f).translation[1]).collect();
        assert_eq!(values, [0, 1024, 2048, 3072]);
    }

    #[test]
    fn steps_of_2_and_4_mix_like_the_game() {
        // Pas de 2, 5 images, interpolation jusqu'à l'image 2 : échantillons aux images 0 et 2,
        // puis l'image 4 (paire) en 2 et l'image 3 (impaire, au-delà) en 2 / 2 + 1 = 2.
        let s2 = Sampling {
            step: 2,
            last_interpolated: 2,
        };
        assert_eq!(s2.sample_count(5), 3);
        let t = TexSrtTrack::Samples {
            sampling: s2,
            values: vec![0, 100, 300],
        };
        let got: Vec<i32> = (0..5).map(|f| t.at(f)).collect();
        assert_eq!(got, [0, 50, 100, 300, 300]);
        // Pas de 4 : reste 1 → (3 × a + b) >> 2 ; reste 3 → (3 × b + a) >> 2 ; reste 2 → moyenne.
        let t = TexSrtTrack::Samples {
            sampling: Sampling {
                step: 4,
                last_interpolated: 4,
            },
            values: vec![0, 400],
        };
        let got: Vec<i32> = (0..5).map(|f| t.at(f)).collect();
        assert_eq!(got, [0, 100, 200, 300, 400]);
        // Rotation : sinus et cosinus moyennés chacun de leur côté.
        let r = TexSrtRotation::Samples {
            sampling: s2,
            values: vec![SinCos::ZERO, SinCos { sin: 4096, cos: 0 }],
        };
        assert_eq!(
            r.at(1),
            SinCos {
                sin: 2048,
                cos: 2048
            }
        );
    }
}
