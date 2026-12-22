//! Animations squelettiques NitroSystem `BCA0` (fichiers `.nsbca`) [DS][COMMUNAUTÉ apicula].
//!
//! Image : un dessin animé pour marionnette. On ne stocke pas les sommets à chaque image,
//! mais la **pose des os** (déplacement, rotation, échelle), image par image. Chaque os a sa
//! **piste** ; chaque piste dit, pour chaque transformation, si elle est absente, prise au
//! modèle, constante, ou variable (une « courbe » de valeurs).
//!
//! Étape 3.1 : on lit les pistes et les valeurs constantes ; les courbes sont gardées sous
//! forme d'adresses, décodées aux étapes 3.2 et 3.3.
//!
//! Description et preuves : `docs/re/formats/nsbca.md`.

use binrw::binread;

use crate::nitro::{Dict, OffsetEntry, find_block, read_at, read_header};
use crate::nsbmd::{from_ds_order, pivot_matrix};
use crate::{Affine, Bone, fx_to_f32};
use crate::{FormatError, text};

/// Une animation : un nom, un nombre d'images, une piste par os.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    pub name: String,
    pub frame_count: u16,
    /// Options de l'animation (`+0x08` de son en-tête). Bit 0 : interpoler entre deux images
    /// (sinon, l'image entière inférieure) `[CRA][CONFIRMÉ EXP-025]` (relevé 9 : à 1 pour les
    /// animations de `SP_07`, à 0 pour `TRF_LT01_E`, dont le jeu ne mélange jamais les images).
    pub options: u32,
    /// Une piste par os du modèle, dans l'ordre des os.
    pub tracks: Vec<Track>,
    /// Adresse de l'animation dans le fichier (les courbes sont rangées par rapport à elle).
    pub start: usize,
    /// Adresses (depuis `start`) des deux tables de rotations : formes compressées, puis
    /// matrices complètes (étape 3.3).
    pub pivot_table: u32,
    pub matrix_table: u32,
}

/// D'où vient une transformation d'un os, pour cette animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part<T> {
    /// Absente : l'identité (pas de déplacement, pas de rotation, échelle 1).
    Identity,
    /// Celle du modèle, inchangée (la pose de repos de l'os).
    FromModel,
    /// Des valeurs propres à l'animation.
    Values(T),
}

/// Une coordonnée de déplacement (`fx32`) : constante, ou courbe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Constant(i32),
    Curve(Curve),
}

/// Une coordonnée d'échelle : constante (avec son inverse, précalculé par le jeu), ou courbe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleChannel {
    Constant { value: i32, inverse: i32 },
    Curve(Curve),
}

/// Une rotation : constante (un mot qui désigne une rotation des tables), ou courbe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationChannel {
    Constant(u32),
    Curve(Curve),
}

/// Une courbe : un mot d'informations (images couvertes, pas, taille des valeurs : étape 3.2)
/// et l'adresse de ses valeurs, depuis le début de l'animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Curve {
    pub info: u32,
    pub offset: u32,
}

/// La piste d'un os.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Numéro de l'os (octet 3 de la piste).
    pub bone: u8,
    /// Octet 2 de la piste : 0 dans les exemples relevés ; rôle [INCONNU].
    pub unknown: u8,
    /// Les 16 interrupteurs bruts (voir `RawTrack`).
    pub flags: u16,
    pub translation: Part<[Channel; 3]>,
    pub rotation: Part<RotationChannel>,
    pub scale: Part<[ScaleChannel; 3]>,
}

impl Curve {
    /// Première image couverte (bits 0 à 15) [DS][COMMUNAUTÉ apicula] ; toujours 0 dans CRA.
    pub fn start_frame(&self) -> u16 {
        (self.info & 0xFFFF) as u16
    }

    /// Bits 16 à 28 : avec un pas de 1, le nombre d'images ; sinon, l'image qui suit le
    /// dernier échantillon (628 pour 314 échantillons au pas de 2) [CRA][relevé du 2026-11-14].
    pub fn end_frame(&self) -> u16 {
        ((self.info >> 16) & 0x1FFF) as u16
    }

    /// Bit 29 : valeurs sur 16 bits au lieu de 32 (déplacements et échelles).
    pub fn is_16_bits(&self) -> bool {
        self.info >> 29 & 1 == 1
    }

    /// Bits 30 et 31 : un échantillon toutes les 1, 2 ou 4 images.
    pub fn step(&self) -> u16 {
        1 << (self.info >> 30)
    }

    /// Nombre d'échantillons rangés : `(fin − début) / pas`.
    pub fn sample_count(&self) -> usize {
        usize::from(self.end_frame().saturating_sub(self.start_frame()) / self.step())
    }
}

/// Une coordonnée prête à être lue à n'importe quelle image : constante, ou échantillons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Axis {
    Constant(i32),
    Samples {
        start: u16,
        step: u16,
        /// L'image après le dernier échantillon (bits 16 à 28 du mot d'informations) :
        /// au-delà, une image impaire ne mélange plus (voir [`crate::Sampling::taps`]).
        last_interpolated: u16,
        /// La moyenne de deux échantillons se fait par moitiés tronquées séparément,
        /// `(a >> 1) + (b >> 1)` : déplacement sur 32 bits seulement ; sinon `(a + b) >> 1`.
        halve_first: bool,
        values: Vec<i32>,
    },
}

impl Axis {
    /// La valeur brute (`fx32`, 1,0 = 4 096) à l'image entière `frame`, selon la règle du jeu
    /// `[CRA][code lu : JntTransAt 0x020A8620, JntScaleAt 0x020A8298]` : les échantillons de
    /// [`crate::Sampling::taps`] (comme les rotations, EXP-047 ; l'image n'est pas décalée du
    /// début de la courbe), puis :
    /// - deux échantillons (image impaire au pas de 2, reste 2 au pas de 4) : `(a + b) >> 1`,
    ///   sauf le déplacement sur 32 bits, `(a >> 1) + (b >> 1)` (piliers de `stage027`,
    ///   `[CONFIRMÉ EXP-036]`) ; le déplacement sur 16 bits de la caméra des pages *Enemy*
    ///   `[CONFIRMÉ EXP-073]` ;
    /// - trois quarts (reste 1 ou 3 au pas de 4) : `(3 × proche + loin) >> 2`, sur 64 bits ;
    /// - au-delà des échantillons lus : le dernier.
    pub fn raw_at(&self, frame: u16) -> i32 {
        match self {
            Axis::Constant(v) => *v,
            Axis::Samples {
                step,
                last_interpolated,
                halve_first,
                values,
                ..
            } => {
                let get = |i: usize| values.get(i).or(values.last()).copied().unwrap_or(0);
                let sampling = crate::Sampling {
                    step: *step,
                    last_interpolated: *last_interpolated,
                };
                match sampling.taps(frame) {
                    crate::nsbta::Taps::One(i) => get(i),
                    crate::nsbta::Taps::Half(a, b) if *halve_first => (get(a) >> 1) + (get(b) >> 1),
                    crate::nsbta::Taps::Half(a, b) => get(a).wrapping_add(get(b)) >> 1,
                    crate::nsbta::Taps::Quarter { near, far } => {
                        ((3 * i64::from(get(near)) + i64::from(get(far))) >> 2) as i32
                    }
                }
            }
        }
    }

    /// La valeur (virgule fixe 4.12 convertie) à l'image `frame`.
    ///
    /// Entre deux échantillons (pas de 2 ou 4), interpolation **linéaire** ; après le dernier,
    /// on le garde. Avec un pas de 1, aucune interpolation : c'est l'échantillon de l'image.
    /// La règle des pas 2 et 4 est une hypothèse [CRA][HYPOTHÈSE H-025] : elle ne sert qu'aux
    /// décors (dioramas, arènes, caméra), aucune animation de Robo ne l'emploie.
    pub fn at(&self, frame: u16) -> f64 {
        let fx = |v: i32| f64::from(v) / 4096.0;
        match self {
            Axis::Constant(v) => fx(*v),
            Axis::Samples {
                start,
                step,
                values,
                ..
            } => {
                let Some(&last) = values.last() else {
                    return 0.0;
                };
                let position = frame.saturating_sub(*start);
                let (index, rest) = (usize::from(position / step), position % step);
                match (values.get(index), values.get(index + 1)) {
                    (Some(&a), Some(&b)) if rest != 0 => {
                        let t = f64::from(rest) / f64::from(*step);
                        fx(a) + (fx(b) - fx(a)) * t
                    }
                    (Some(&a), _) => fx(a),
                    (None, _) => fx(last),
                }
            }
        }
    }
}

impl Animation {
    /// Les échantillons d'une courbe de déplacement (`paired = false`) ou d'échelle
    /// (`paired = true` : chaque valeur est suivie de son inverse, qu'on saute)
    /// [CONFIRMÉ, relevé du 2026-11-14 : 142 courbes de la famille `BB` égales à apicula].
    pub fn curve_axis(
        &self,
        bytes: &[u8],
        curve: &Curve,
        paired: bool,
    ) -> Result<Axis, FormatError> {
        self.curve_values(bytes, curve, paired, false)
    }

    /// Les échantillons d'une courbe : `paired` = deux nombres par échantillon (échelle, puis
    /// son inverse) ; `second` = lire le second (l'inverse) au lieu du premier.
    fn curve_values(
        &self,
        bytes: &[u8],
        curve: &Curve,
        paired: bool,
        second: bool,
    ) -> Result<Axis, FormatError> {
        let size = if curve.is_16_bits() { 2 } else { 4 };
        let stride = if paired { 2 * size } else { size };
        let start = self.start + curve.offset as usize + if second { size } else { 0 };
        let read = |i: usize| {
            let p = start + i * stride;
            // 16 bits : valeur signée en 4.12 elle aussi, élargie en `i32`.
            bytes.get(p..p + size).map(|raw| {
                if size == 2 {
                    i32::from(i16::from_le_bytes([raw[0], raw[1]]))
                } else {
                    i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
                }
            })
        };
        let mut values = (0..curve.sample_count())
            .map(|i| read(i).ok_or(FormatError::OutOfBounds("échantillons d'une courbe")))
            .collect::<Result<Vec<_>, FormatError>>()?;
        // Au pas de 2 ou 4, le jeu lit au-delà, jusqu'à l'échantillon `L / 2 + 1` (ou
        // `L / 4 + 3`), comme pour les rotations : ceux que le fichier contient encore.
        if curve.step() > 1 {
            let count = usize::from(curve.end_frame() / curve.step()) + usize::from(curve.step());
            values.extend((values.len()..count).map_while(read));
        }
        Ok(Axis::Samples {
            start: curve.start_frame(),
            step: curve.step(),
            last_interpolated: curve.end_frame(),
            halve_first: !paired && !curve.is_16_bits(),
            values,
        })
    }

    /// Les trois coordonnées de déplacement d'une piste, prêtes à lire (`None` si la piste
    /// n'a pas de valeurs propres : absente ou prise au modèle).
    pub fn translation_axes(
        &self,
        bytes: &[u8],
        track: &Track,
    ) -> Result<Option<[Axis; 3]>, FormatError> {
        let Part::Values(channels) = &track.translation else {
            return Ok(None);
        };
        let axis = |c: &Channel| match c {
            Channel::Constant(v) => Ok(Axis::Constant(*v)),
            Channel::Curve(curve) => self.curve_axis(bytes, curve, false),
        };
        Ok(Some([
            axis(&channels[0])?,
            axis(&channels[1])?,
            axis(&channels[2])?,
        ]))
    }

    /// Les trois coordonnées d'échelle d'une piste (même principe).
    pub fn scale_axes(
        &self,
        bytes: &[u8],
        track: &Track,
    ) -> Result<Option<[Axis; 3]>, FormatError> {
        let Part::Values(channels) = &track.scale else {
            return Ok(None);
        };
        let axis = |c: &ScaleChannel| match c {
            ScaleChannel::Constant { value, .. } => Ok(Axis::Constant(*value)),
            ScaleChannel::Curve(curve) => self.curve_axis(bytes, curve, true),
        };
        Ok(Some([
            axis(&channels[0])?,
            axis(&channels[1])?,
            axis(&channels[2])?,
        ]))
    }

    /// Les inverses des trois coordonnées d'échelle d'une piste : rangés à côté de chaque
    /// valeur, ils servent à la compensation d'échelle Maya, qui les lit tels quels
    /// `[CRA][code lu : JntScaleMaya 0x020AA014, EXP-053]`.
    pub fn scale_inverse_axes(
        &self,
        bytes: &[u8],
        track: &Track,
    ) -> Result<Option<[Axis; 3]>, FormatError> {
        let Part::Values(channels) = &track.scale else {
            return Ok(None);
        };
        let axis = |c: &ScaleChannel| match c {
            ScaleChannel::Constant { inverse, .. } => Ok(Axis::Constant(*inverse)),
            ScaleChannel::Curve(curve) => self.curve_values(bytes, curve, true, true),
        };
        Ok(Some([
            axis(&channels[0])?,
            axis(&channels[1])?,
            axis(&channels[2])?,
        ]))
    }
}

/// Une rotation prête à lire : constante, ou un numéro par échantillon. Chaque numéro
/// désigne une entrée des tables de l'animation (`Animation::rotation_matrix`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotationAxis {
    Constant(u16),
    Samples {
        start: u16,
        step: u16,
        /// Bits 16 à 28 du mot d'informations : la dernière image interpolée (`L`).
        last_interpolated: u16,
        values: Vec<u16>,
    },
}

/// Les rotations que lit le jeu pour une image, et comment il les mélange (voir
/// [`RotationAxis::pick`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationPick {
    /// Une seule rotation, telle quelle.
    One(u16),
    /// Deux rotations, lignes additionnées à poids égaux puis normalisées.
    Half(u16, u16),
    /// Trois fois la plus proche plus l'autre, puis normalisées.
    Quarter { near: u16, far: u16 },
}

impl RotationAxis {
    /// Les rotations de l'image `frame` (entière), selon la règle de `0x020A7CFC` (rotation
    /// d'une courbe d'os) `[CRA][code lu ; CONFIRMÉ EXP-047]` : la même que les animations de
    /// texture et de matériau ([`crate::Sampling`]) : pas de 1, l'échantillon de l'image ; pas
    /// de 2, image paire `f / 2`, impaire le mélange de `f / 2` et du suivant, sauf au-delà de
    /// `L` : `L / 2 + 1` ; pas de 4, de même en quarts. L'image n'est **pas** décalée du début
    /// de la courbe (le jeu ne le lit pas ; 0 dans toutes les courbes de la ROM vues).
    pub fn pick(&self, frame: u16) -> RotationPick {
        let (step, last, values) = match self {
            RotationAxis::Constant(i) => return RotationPick::One(*i),
            RotationAxis::Samples {
                step,
                last_interpolated,
                values,
                ..
            } => (*step, *last_interpolated, values),
        };
        let get = |i: usize| values.get(i).or(values.last()).copied().unwrap_or(0);
        let sampling = crate::Sampling {
            step,
            last_interpolated: last,
        };
        match sampling.taps(frame) {
            crate::nsbta::Taps::One(i) => RotationPick::One(get(i)),
            crate::nsbta::Taps::Half(a, b) => RotationPick::Half(get(a), get(b)),
            crate::nsbta::Taps::Quarter { near, far } => RotationPick::Quarter {
                near: get(near),
                far: get(far),
            },
        }
    }

    /// Une seule rotation pour l'image `frame` : celle de [`RotationAxis::pick`], la plus
    /// proche quand le jeu en mélange deux (l'export glTF, approché, s'en contente).
    pub fn index_at(&self, frame: u16) -> u16 {
        match self.pick(frame) {
            RotationPick::One(i) | RotationPick::Half(i, _) => i,
            RotationPick::Quarter { near, .. } => near,
        }
    }
}

impl Animation {
    /// La rotation d'une piste, prête à lire (`None` si absente ou prise au modèle).
    ///
    /// Une courbe de rotation contient un `u16` par échantillon (toujours 16 bits)
    /// [CONFIRMÉ, relevé du 2026-11-14 : 7 932 rotations de `BB_01` égales à apicula].
    pub fn rotation_axis(
        &self,
        bytes: &[u8],
        track: &Track,
    ) -> Result<Option<RotationAxis>, FormatError> {
        let Part::Values(channel) = &track.rotation else {
            return Ok(None);
        };
        Ok(Some(match channel {
            // Le mot constant : son numéro est dans les 16 bits du bas.
            RotationChannel::Constant(word) => RotationAxis::Constant((*word & 0xFFFF) as u16),
            RotationChannel::Curve(curve) => {
                let start = self.start + curve.offset as usize;
                // Au pas de 2 ou 4, le jeu lit jusqu'à l'échantillon `L / 2 + 1` (ou
                // `L / 4 + 3`) : deux (ou quatre) de plus que `(fin − début) / pas`
                // (`stage017` : `L` = 3 598, 1 801 échantillons lus) `[CRA][code lu ;
                // CONFIRMÉ EXP-047]`.
                let count = match curve.step() {
                    1 => curve.sample_count(),
                    step => usize::from(curve.end_frame() / step) + usize::from(step),
                };
                let values = (0..count)
                    .map(|i| {
                        let p = start + 2 * i;
                        let raw = bytes
                            .get(p..p + 2)
                            .ok_or(FormatError::OutOfBounds("échantillons de rotation"))?;
                        Ok(u16::from_le_bytes([raw[0], raw[1]]))
                    })
                    .collect::<Result<_, FormatError>>()?;
                RotationAxis::Samples {
                    start: curve.start_frame(),
                    step: curve.step(),
                    last_interpolated: curve.end_frame(),
                    values,
                }
            }
        }))
    }

    /// La matrice de rotation désignée par un numéro, dans la convention habituelle
    /// (`m[ligne][colonne]`, comme `Rotation::to_matrix`).
    ///
    /// - bit 15 à 1 : entrée `numéro & 0x7FFF` de la table des rotations **compressées**,
    ///   6 octets : `u16` (bits 0–3 pivot, bits 4–7 signes : les mêmes champs que dans les
    ///   drapeaux d'un os, décalés de 4 bits), puis `a` et `b` (`fx16`) ;
    /// - bit 15 à 0 : entrée de la table des **matrices**, 10 octets : voir `matrix_entry`.
    pub fn rotation_matrix(&self, bytes: &[u8], index: u16) -> Result<[[f32; 3]; 3], FormatError> {
        Ok(from_ds_order(
            self.rotation_raw(bytes, index)?.map(fx_to_f32),
        ))
    }

    /// La même rotation en virgule fixe 20.12 (`fx32`), **dans l'ordre de la DS** (ligne par
    /// ligne, sans transposer) : les valeurs que le jeu calcule (`hadron_sim::pose`).
    pub fn rotation_raw(&self, bytes: &[u8], index: u16) -> Result<[i32; 9], FormatError> {
        let entry = |table: u32, size: usize, i: u16| {
            let p = self.start + table as usize + size * usize::from(i);
            bytes
                .get(p..p + size)
                .ok_or(FormatError::OutOfBounds("table des rotations"))
        };
        let ds = if index & 0x8000 != 0 {
            let e = entry(self.pivot_table, 6, index & 0x7FFF)?;
            let word = u16::from_le_bytes([e[0], e[1]]);
            let a = i16::from_le_bytes([e[2], e[3]]);
            let b = i16::from_le_bytes([e[4], e[5]]);
            pivot_matrix((word & 0xF) as u8, (word >> 4 & 0xF) as u8, a, b)
                .ok_or(FormatError::OutOfBounds("pivot de rotation au-delà de 8"))?
        } else {
            let e = entry(self.matrix_table, 10, index)?;
            matrix_entry(std::array::from_fn(|k| {
                u16::from_le_bytes([e[2 * k], e[2 * k + 1]])
            }))
        };
        Ok(ds)
    }
}

/// Une matrice de rotation compressée en 10 octets (5 `u16`), rangée par la DS.
///
/// Image : une rotation est un repère de trois flèches perpendiculaires, de longueur 1. Il
/// suffit d'en stocker deux : la troisième est forcément perpendiculaire aux deux autres
/// (« produit vectoriel »).
///
/// En vrai [CRA][CONFIRMÉ, relevé du 2026-11-14 sur 5 585 rotations ; décodage déduit des
/// valeurs d'apicula] :
/// - les bits 3 à 15 de chaque `u16` donnent 5 nombres de 13 bits signés (4.12) : la
///   ligne 0 entière, puis les deux premiers nombres de la ligne 1 ;
/// - le 6ᵉ nombre (fin de la ligne 1), 13 bits signés aussi, est fait des bits restants :
///   bit 0 du 5ᵉ `u16` (le bit de poids fort, donc le signe), puis les 3 bits du bas des
///   `u16` n° 0, 1, 2 et 3 ; les bits 1 et 2 du 5ᵉ valent 0 partout (rôle [INCONNU]) ;
/// - ligne 2 = ligne 0 × ligne 1 (produit vectoriel), en virgule fixe : chaque différence
///   de deux produits est calculée sur 64 bits puis décalée de 12 bits (troncature vers
///   −∞) `[CRA][vérifiée : poses identiques au jeu, `hadron-assets/tests/pose_trace.rs`, EXP-019]`.
///
/// Les nombres rendus sont des `fx32` (1,0 = 4 096), dans l'ordre de la DS.
fn matrix_entry(d: [u16; 5]) -> [i32; 9] {
    // Un champ de 13 bits signé (rangé dans les bits 0 à 12) → `i32` (4.12) : on le pousse
    // à gauche puis on le ramène avec un décalage arithmétique, qui recopie le signe.
    let fx13 = |v: u16| i32::from(((v << 3) as i16) >> 3);
    let sixth = (d[4] & 1) << 12 | (d[0] & 7) << 9 | (d[1] & 7) << 6 | (d[2] & 7) << 3 | (d[3] & 7);
    let r0 = [fx13(d[0] >> 3), fx13(d[1] >> 3), fx13(d[2] >> 3)];
    let r1 = [fx13(d[3] >> 3), fx13(d[4] >> 3), fx13(sixth)];
    // a × d − b × c, sur 64 bits, ramené en 20.12.
    let cross = |a: i32, d: i32, b: i32, c: i32| {
        ((i64::from(a) * i64::from(d) - i64::from(b) * i64::from(c)) >> 12) as i32
    };
    let r2 = [
        cross(r0[1], r1[2], r0[2], r1[1]),
        cross(r0[2], r1[0], r0[0], r1[2]),
        cross(r0[0], r1[1], r0[1], r1[0]),
    ];
    [
        r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2],
    ]
}

/// Une animation « prête à jouer » : ses courbes décodées une fois, pour donner ensuite la
/// pose de n'importe quelle image.
///
/// `<'a>` : la structure **emprunte** l'animation et les octets du fichier au lieu de les
/// copier. Le compilateur vérifie qu'elle ne vit pas plus longtemps qu'eux, comme une
/// référence C++ membre d'une classe, mais vérifiée à la compilation.
pub struct AnimationPlayer<'a> {
    animation: &'a Animation,
    bytes: &'a [u8],
    tracks: Vec<DecodedTrack>,
}

/// Les trois parties de la pose d'un os à une image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneParts {
    pub translation: [f64; 3],
    /// `m[ligne][colonne]`, convention habituelle.
    pub rotation: [[f64; 3]; 3],
    pub scale: [f64; 3],
}

/// Une piste aux courbes décodées.
struct DecodedTrack {
    translation: Part<[Axis; 3]>,
    rotation: Part<RotationAxis>,
    scale: Part<[Axis; 3]>,
}

/// Reprend la forme d'une `Part` (absente, modèle, valeurs) avec des valeurs décodées.
fn decoded<T, U>(part: &Part<T>, values: Option<U>) -> Part<U> {
    match (part, values) {
        (Part::Identity, _) => Part::Identity,
        (Part::FromModel, _) => Part::FromModel,
        (Part::Values(_), Some(v)) => Part::Values(v),
        (Part::Values(_), None) => Part::Identity,
    }
}

impl<'a> AnimationPlayer<'a> {
    /// Décode toutes les courbes de `animation`, lue dans `bytes`.
    pub fn new(animation: &'a Animation, bytes: &'a [u8]) -> Result<Self, FormatError> {
        let tracks = animation
            .tracks
            .iter()
            .map(|track| {
                Ok(DecodedTrack {
                    translation: decoded(
                        &track.translation,
                        animation.translation_axes(bytes, track)?,
                    ),
                    rotation: decoded(&track.rotation, animation.rotation_axis(bytes, track)?),
                    scale: decoded(&track.scale, animation.scale_axes(bytes, track)?),
                })
            })
            .collect::<Result<_, FormatError>>()?;
        Ok(AnimationPlayer {
            animation,
            bytes,
            tracks,
        })
    }

    /// Nombre d'images de l'animation.
    pub fn frame_count(&self) -> u16 {
        self.animation.frame_count
    }

    /// Les trois parties de la pose de l'os n° `index` à l'image `frame` : déplacement,
    /// rotation (`m[ligne][colonne]`), échelle.
    ///
    /// `model_bone` (l'os du modèle) sert quand la piste dit « prise au modèle », et pour un
    /// os que l'animation ne couvre pas (il garde alors sa pose de repos).
    pub fn bone_parts(
        &self,
        index: usize,
        model_bone: &Bone,
        frame: u16,
    ) -> Result<BoneParts, FormatError> {
        let fx = |v: i32| f64::from(fx_to_f32(v));
        let to_f64 = |m: [[f32; 3]; 3]| m.map(|row| row.map(f64::from));
        let model_rotation = || {
            model_bone
                .rotation
                .as_ref()
                .and_then(|r| r.to_matrix())
                .map_or(Affine::IDENTITY.m, to_f64)
        };
        let Some(track) = self.tracks.get(index) else {
            return Ok(BoneParts {
                translation: model_bone.translation.map_or([0.0; 3], |v| v.map(fx)),
                rotation: model_rotation(),
                scale: model_bone.scale.map_or([1.0; 3], |v| v.map(fx)),
            });
        };
        let translation = match &track.translation {
            Part::Identity => [0.0; 3],
            Part::FromModel => model_bone.translation.map_or([0.0; 3], |v| v.map(fx)),
            Part::Values(axes) => [axes[0].at(frame), axes[1].at(frame), axes[2].at(frame)],
        };
        let scale = match &track.scale {
            Part::Identity => [1.0; 3],
            Part::FromModel => model_bone.scale.map_or([1.0; 3], |v| v.map(fx)),
            Part::Values(axes) => [axes[0].at(frame), axes[1].at(frame), axes[2].at(frame)],
        };
        let rotation = match &track.rotation {
            Part::Identity => Affine::IDENTITY.m,
            Part::FromModel => model_rotation(),
            Part::Values(axis) => to_f64(
                self.animation
                    .rotation_matrix(self.bytes, axis.index_at(frame))?,
            ),
        };
        Ok(BoneParts {
            translation,
            rotation,
            scale,
        })
    }

    /// La transformation de l'os n° `index` à l'image `frame`, sous la forme qu'attend
    /// `Model::draw_calls_with` : `T × R × S` des trois parties de `bone_parts`.
    pub fn bone_transform(
        &self,
        index: usize,
        model_bone: &Bone,
        frame: u16,
    ) -> Result<Affine, FormatError> {
        let p = self.bone_parts(index, model_bone, frame)?;
        Ok(Affine::from_parts(p.translation, p.rotation, p.scale))
    }
}

/// Lit les animations d'un fichier `BCA0` (une par fichier dans CRA).
pub fn read_animations(bytes: &[u8]) -> Result<Vec<Animation>, FormatError> {
    let header = read_header(bytes, b"BCA0")?;
    let jnt0 =
        find_block(bytes, &header, b"JNT0").ok_or(FormatError::OutOfBounds("bloc JNT0 absent"))?;
    // `JNT0` + 8 : la liste nommée des animations ; adresse de chacune depuis `JNT0`.
    let list: Dict<OffsetEntry> = read_at(bytes, jnt0 + 8)?;
    list.entries
        .iter()
        .zip(&list.names)
        .map(|(entry, name)| {
            let start = jnt0 + entry.offset as usize;
            let h: AnimationHeader = read_at(bytes, start)?;
            let tracks = h
                .track_offsets
                .iter()
                .map(|&offset| {
                    let raw: RawTrack = read_at(bytes, start + usize::from(offset))?;
                    Ok(raw.into_track())
                })
                .collect::<Result<_, FormatError>>()?;
            Ok(Animation {
                name: text(name),
                frame_count: h.frame_count,
                options: h.options,
                tracks,
                start,
                pivot_table: h.pivot_table,
                matrix_table: h.matrix_table,
            })
        })
        .collect()
}

/// L'en-tête d'une animation : signature `J` `\0` `A` `C`, puis les adresses des pistes.
#[binread]
#[br(little, magic = b"J\0AC")]
struct AnimationHeader {
    frame_count: u16,
    #[br(temp)]
    bone_count: u16,
    /// + 0x08 : options (bit 0 : interpoler), voir [`Animation::options`].
    options: u32,
    pivot_table: u32,
    matrix_table: u32,
    /// + 0x14 : adresse de chaque piste, depuis le début de l'animation.
    #[br(count = bone_count)]
    track_offsets: Vec<u16>,
}

/// Une piste telle que rangée : 4 octets d'en-tête, puis seulement les valeurs présentes
/// [DS][COMMUNAUTÉ apicula] ; tailles confirmées (relevé du 2026-11-14 : la taille prévue
/// par les interrupteurs égale l'écart à la piste suivante pour les 13 451 pistes).
///
/// Interrupteurs (`flags`) :
/// - bit 0 : l'os n'est pas animé, il est à l'identité (rien ne suit ; H-026 réfutée, voir
///   [`part`]) ;
/// - bits 1, 2 : déplacement absent, ou pris au modèle ; bits 3, 4, 5 : x, y, z constants ;
/// - bits 6, 7 : rotation absente, ou prise au modèle ; bit 8 : rotation constante ;
/// - bits 9, 10 : échelle absente, ou prise au modèle ; bits 11, 12, 13 : x, y, z constants.
#[binread]
#[br(little)]
struct RawTrack {
    flags: u16,
    unknown: u8,
    bone: u8,
    // `if(...)` : le champ n'existe que si la condition est vraie ; `args(...)` transmet au
    // type lu de quoi choisir sa forme (constante ou courbe).
    #[br(if(flags & 0b111 == 0), args(flags & 1 << 3 != 0))]
    tx: Option<RawChannel>,
    #[br(if(flags & 0b111 == 0), args(flags & 1 << 4 != 0))]
    ty: Option<RawChannel>,
    #[br(if(flags & 0b111 == 0), args(flags & 1 << 5 != 0))]
    tz: Option<RawChannel>,
    #[br(if(flags & 1 == 0 && flags & 0b11 << 6 == 0), args(flags & 1 << 8 != 0))]
    rotation: Option<RawRotation>,
    #[br(if(flags & 1 == 0 && flags & 0b11 << 9 == 0), args(flags & 1 << 11 != 0))]
    sx: Option<RawScale>,
    #[br(if(flags & 1 == 0 && flags & 0b11 << 9 == 0), args(flags & 1 << 12 != 0))]
    sy: Option<RawScale>,
    #[br(if(flags & 1 == 0 && flags & 0b11 << 9 == 0), args(flags & 1 << 13 != 0))]
    sz: Option<RawScale>,
}

/// Une coordonnée telle que rangée. `import(constant)` : le lecteur reçoit un booléen ;
/// `pre_assert` choisit la variante **avant** de lire, selon ce booléen (au lieu d'un
/// premier octet comme `magic`).
#[binread]
#[br(little, import(constant: bool))]
enum RawChannel {
    #[br(pre_assert(constant))]
    Constant(i32),
    #[br(pre_assert(!constant))]
    Curve { info: u32, offset: u32 },
}

#[binread]
#[br(little, import(constant: bool))]
enum RawScale {
    #[br(pre_assert(constant))]
    Constant { value: i32, inverse: i32 },
    #[br(pre_assert(!constant))]
    Curve { info: u32, offset: u32 },
}

#[binread]
#[br(little, import(constant: bool))]
enum RawRotation {
    #[br(pre_assert(constant))]
    Constant(u32),
    #[br(pre_assert(!constant))]
    Curve { info: u32, offset: u32 },
}

/// Une transformation : absente (bit 0, ou bit `none`), prise au modèle (bit `model`), ou
/// les valeurs lues.
///
/// Bit 0 (« l'os n'est pas animé ») = **l'identité**, et non la pose du modèle
/// `[CRA][CONFIRMÉ EXP-070]` (H-026 réfutée) : dans toute la ROM, les 1 829 pistes au bit 0
/// ont aussi les trois bits « absent » (1, 6, 9), jamais un bit « pris au modèle » ; et
/// `SV_01` dans son dé (`DICE_LEFT`, `msh_kosi` : translation de repos 0,275) n'est identique
/// au jeu, polygone pour polygone, qu'avec l'identité (relevés 4149 et 4199 du lancement).
///
/// Une fonction générique (`<T>`) et non une closure : une closure n'a qu'un seul type
/// d'argument, fixé par son premier appel ; ici `T` change (déplacement, rotation, échelle).
fn part<T>(flags: u16, none: u32, model: u32, values: T) -> Part<T> {
    if flags & (1 | 1 << none) != 0 {
        Part::Identity
    } else if flags & 1 << model != 0 {
        Part::FromModel
    } else {
        Part::Values(values)
    }
}

impl RawTrack {
    /// De la forme rangée à la forme utile.
    fn into_track(self) -> Track {
        let f = self.flags;
        let channel = |c: Option<RawChannel>| match c {
            Some(RawChannel::Constant(v)) => Channel::Constant(v),
            Some(RawChannel::Curve { info, offset }) => Channel::Curve(Curve { info, offset }),
            None => Channel::Constant(0),
        };
        let scale = |c: Option<RawScale>| match c {
            Some(RawScale::Constant { value, inverse }) => {
                ScaleChannel::Constant { value, inverse }
            }
            Some(RawScale::Curve { info, offset }) => ScaleChannel::Curve(Curve { info, offset }),
            None => ScaleChannel::Constant {
                value: 4096,
                inverse: 4096,
            },
        };
        let rotation = match self.rotation {
            Some(RawRotation::Constant(v)) => RotationChannel::Constant(v),
            Some(RawRotation::Curve { info, offset }) => {
                RotationChannel::Curve(Curve { info, offset })
            }
            None => RotationChannel::Constant(0),
        };
        Track {
            bone: self.bone,
            unknown: self.unknown,
            flags: f,
            translation: part(
                f,
                1,
                2,
                [channel(self.tx), channel(self.ty), channel(self.tz)],
            ),
            rotation: part(f, 6, 7, rotation),
            scale: part(f, 9, 10, [scale(self.sx), scale(self.sy), scale(self.sz)]),
        }
    }
}
