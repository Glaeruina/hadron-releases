//! La vidéo VX d'Actimagine (`movie/*.avivx`) : l'en-tête, les paquets d'images et la
//! conversion d'une image décodée en pixels de la DS.
//!
//! Description et preuves : `docs/re/formats/vx.md` (EXP-068, partie g).
//!
//! Image : un film est une liasse d'enveloppes. L'en-tête dit combien il y en a et la taille
//! de l'écran ; chaque enveloppe porte sa taille sur le dessus, et dedans les consignes pour
//! peindre une image. Ce module ouvre les enveloppes et sait mettre une image peinte en
//! couleurs de la DS ; le décodeur (les consignes) viendra ensuite.

mod bits;
mod decode;
mod residual;

pub use decode::VxDecoder;

use std::io::Cursor;

use binrw::BinRead;

use crate::FormatError;

/// Le pas d'une ligne dans les plans d'une image décodée, en octets, quelle que soit sa
/// largeur [CRA][code lu : `VxDecoderAllocBuffers`, plans de `hauteur << 8` octets].
pub const VX_PITCH: usize = 0x100;

/// L'en-tête d'un film (`0x30` octets, mots de 32 bits petit-boutistes)
/// [DS][COMMUNAUTÉ : MultimediaWiki] [CRA][code lu : `VxPlayerSetupFromStream`].
#[derive(BinRead, Debug, Clone, Copy, PartialEq, Eq)]
#[br(little, magic = b"VXDS")]
pub struct VxHeader {
    /// Nombre d'images.
    pub frame_count: u32,
    /// Largeur en pixels (le jeu refuse plus de 256).
    pub width: u32,
    /// Hauteur en pixels.
    pub height: u32,
    /// Images par seconde, en virgule fixe 16.16 (`0xF0000` = 15).
    pub frame_rate: u32,
    /// Le quantificateur : choisit les multiplicateurs du résidu.
    pub quantizer: u32,
    /// Fréquence de l'audio : 0 dans tous les films de CRA.
    pub audio_rate: u32,
    /// Nombre de pistes audio : 0 dans tous les films de CRA.
    pub audio_streams: u32,
    /// Taille maximale d'une image (le jeu taille ses tampons de paquets dessus).
    pub max_frame_size: u32,
    /// Position des données de l'audio (0 sans audio).
    pub audio_data_offset: u32,
    /// Position de la table de recherche, juste après la dernière image.
    pub seek_table_offset: u32,
    /// Nombre d'entrées de la table de recherche (8 octets chacune).
    pub seek_entries: u32,
}

/// Taille de l'en-tête, en octets.
const HEADER_SIZE: usize = 0x30;

/// Un film ouvert : son en-tête et la vidéo de chaque image, empruntée au fichier.
///
/// `'a` : le film ne copie rien, il garde des tranches du fichier (comme un `std::span` de
/// C++, mais le compilateur vérifie que le fichier vit plus longtemps que le film).
#[derive(Debug, Clone)]
pub struct VxFilm<'a> {
    /// L'en-tête.
    pub header: VxHeader,
    /// La vidéo de chaque image (sans les 4 octets d'en-tête du paquet).
    frames: Vec<&'a [u8]>,
}

impl<'a> VxFilm<'a> {
    /// Ouvre un film : lit l'en-tête et découpe les paquets.
    ///
    /// Un paquet [CRA][code lu ; CONFIRMÉ EXP-068 g2 : les 14 films] : un mot de 16 bits
    /// « taille », puis `taille` octets : le nombre de trames audio (16 bits, toujours 0) et
    /// la vidéo de l'image. Le paquet suivant commence juste après.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, FormatError> {
        if !bytes.starts_with(b"VXDS") {
            return Err(FormatError::WrongMagic {
                expected: "VXDS".into(),
            });
        }
        let header = VxHeader::read(&mut Cursor::new(bytes))?;
        // Ce que le décodeur sait faire : des macroblocs entiers, des lignes de 256 au plus.
        let (width, height) = (header.width, header.height);
        if width == 0 || width > VX_PITCH as u32 || width % 16 != 0 || height % 16 != 0 {
            return Err(FormatError::UnknownValue {
                field: "taille d'image VX",
                value: width << 16 | height,
            });
        }
        let mut frames = Vec::with_capacity(header.frame_count as usize);
        let mut at = HEADER_SIZE;
        for _ in 0..header.frame_count {
            let size = bytes
                .get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
                .ok_or(FormatError::OutOfBounds("paquet VX"))?;
            // `get` rend `None` si la tranche sort du fichier ou si la taille est < 2.
            let video = bytes
                .get(at + 4..at + 2 + size)
                .ok_or(FormatError::OutOfBounds("image VX"))?;
            frames.push(video);
            at += 2 + size;
        }
        Ok(Self { header, frames })
    }

    /// La vidéo de chaque image, dans l'ordre.
    pub fn frames(&self) -> &[&'a [u8]] {
        &self.frames
    }
}

/// Les tables du décodeur que le jeu range en DTCM (`0x027E0000`, données statiques du
/// programme ARM9 : `Rom::arm9_autoload`) [CRA][code lu].
///
/// On garde la DTCM entière et on lit aux adresses du jeu : les tables sont exactes par
/// construction, pièges compris (voir `to_rgb555`).
#[derive(Debug, Clone)]
pub struct VxTables {
    dtcm: Vec<u8>,
}

/// La table des couleurs : `0x027E0B40` dans la DTCM, lue de −`0x104` à +`0x4FD`.
const COLOR_TABLE: i32 = 0xB40;
/// Taille de la DTCM lue par les tables (fin de la table des couleurs).
const DTCM_SIZE: usize = 0x1040;

impl VxTables {
    /// Les tables, depuis les octets de la DTCM.
    pub fn from_dtcm(dtcm: &[u8]) -> Result<Self, FormatError> {
        let dtcm = dtcm.get(..DTCM_SIZE).ok_or(FormatError::WrongSize {
            expected: DTCM_SIZE,
            found: dtcm.len(),
        })?;
        Ok(Self {
            dtcm: dtcm.to_vec(),
        })
    }

    /// Une case de la table des couleurs : 5 bits de rouge ou de vert pour k de 0 à 255
    /// (k >> 3, saturé) ; le bleu cherche à k + `0x300`, où les cases portent en plus le bit
    /// `0x20` (le bit 15 « visible » du pixel).
    fn color(&self, k: i32) -> u16 {
        u16::from(self.dtcm[(COLOR_TABLE + k) as usize])
    }

    /// Met une image décodée en pixels de la DS (RGB555, bit 15 = visible), comme
    /// `VxFrameToRgb555` [CRA][code lu].
    ///
    /// `luma` : `width × height` octets au pas de `VX_PITCH` ; `chroma` : U et V entrelacés
    /// (octet pair U, impair V), une paire pour 2 × 2 pixels, au même pas. `out` : `width ×
    /// height` pixels, rangée après rangée.
    ///
    /// Le jeu traite chaque carré de 2 × 2 pixels avec sa paire (u, v) et **trame** : les
    /// pixels (1, 0) et (0, 1) prennent y − 4. Piège gardé par la table : un bleu d'indice
    /// `0x1FC` à `0x1FF` tombe dans la zone du rouge (31, sans le bit 15).
    pub fn to_rgb555(
        &self,
        luma: &[u8],
        chroma: &[u8],
        width: usize,
        height: usize,
        out: &mut [u16],
    ) {
        for y in (0..height).step_by(2) {
            for x in (0..width).step_by(2) {
                // La paire de chrominance du carré : à la même colonne en octets que x (deux
                // octets par paire, une paire pour deux pixels).
                let pair = (y / 2) * VX_PITCH + x;
                let u = i32::from(chroma[pair]) - 128;
                let v = i32::from(chroma[pair + 1]) - 128;
                // (dx, dy, tramage) : les quatre pixels du carré.
                for (dx, dy, dither) in [(0, 0, 0), (1, 0, 4), (0, 1, 4), (1, 1, 0)] {
                    let l = i32::from(luma[(y + dy) * VX_PITCH + x + dx]) - dither;
                    let red = self.color(l + 2 * v);
                    let green = self.color(l - v - (u >> 1));
                    let blue = self.color(l + 2 * u + 0x300);
                    out[(y + dy) * width + x + dx] = red | green << 5 | blue << 10;
                }
            }
        }
    }
}
