//! Notre mémoire vidéo des textures, pour le rastériseur logiciel (Phase 9, EXP-038, pas 3g).
//!
//! Image : sur la console, avant de dessiner, le jeu recopie les textures de chaque modèle
//! dans une mémoire spéciale (512 Kio pour les pixels, 96 Kio pour les palettes), et chaque
//! polygone dit où lire sa texture (`TEXIMAGE_PARAM`) et sa palette (`PLTT_BASE`). Notre
//! rastériseur lit exactement la même chose (`hadron_raster::texture`). On range donc ici les
//! octets des textures **tels qu'ils sont dans la ROM**, dans leur format DS, et on calcule pour
//! chaque matériau ses deux mots.
//!
//! Les adresses sont les nôtres (rangement à la suite) : elles peuvent différer de celles du
//! jeu sans changer un pixel, la puce ne lisant que le contenu `[DS][SOURCE GBATEK]` (sauf une
//! lecture hors de la texture, que CRA ne fait pas : textures répétées ou bornées).

use hadron_formats::{Material, TextureFormat, TextureSet};

/// Taille de la mémoire des pixels de texture (4 emplacements de 128 Kio).
pub const TEXTURE_MEMORY: usize = 0x80000;
/// Taille de la mémoire des palettes de texture telle que le rastériseur la reçoit (6
/// emplacements de 16 Kio, plus 32 Kio jamais affectés, lus comme 0).
pub const PALETTE_MEMORY: usize = 0x20000;
/// Les palettes réellement présentes : 6 × 16 Kio.
const PALETTE_USED: usize = 0x18000;

/// Les deux mots qu'un polygone envoie pour sa texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureBinding {
    /// `TEXIMAGE_PARAM` : adresse ÷ 8 (bits 0 à 15), répétition et miroir (16 à 19), taille
    /// (20 à 25), format (26 à 28), couleur 0 transparente (29), mode des coordonnées (30, 31).
    /// 0 : pas de texture.
    pub tex_param: u32,
    /// `PLTT_BASE` : adresse de la palette ÷ 16 (÷ 8 pour le format à 4 couleurs).
    pub palette_base: u32,
}

/// Une erreur de rangement.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum VramError {
    #[error("mémoire des textures pleine ({0} octets demandés)")]
    TexturesFull(usize),
    #[error("mémoire des palettes pleine ({0} octets demandés)")]
    PalettesFull(usize),
    #[error("texture {0} : format {1:?} non géré (CRA ne l'emploie pas)")]
    Unsupported(String, TextureFormat),
    #[error("texture {0} : données hors du fichier")]
    OutOfFile(String),
    #[error("texture {0} : {1} octets de remplacement, pas la taille de la texture")]
    SwapSize(String, usize),
}

/// La mémoire vidéo en cours de remplissage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoMemory {
    pub textures: Vec<u8>,
    pub palettes: Vec<u8>,
    texture_end: usize,
    palette_end: usize,
    /// Ce que la zone des palettes tenait avant le modèle, par décalage dans son bloc de
    /// palettes (vide : des zéros) : une palette lue au-delà de la fin du bloc du fichier y lit
    /// ces octets, laissés par le modèle d'avant chargé à la même place ([`Self::leftover`]).
    palette_underlay: Vec<u8>,
    /// La zone des palettes telle que la console la tient après le dernier modèle rangé : son
    /// bloc de palettes, puis le reste de `palette_underlay`.
    palette_area: Vec<u8>,
    /// Les textures remplacées (`upload_model_with`), dans l'ordre de leur rangement : la
    /// scène de fin les verse ensuite par tranches, comme le jeu.
    pub swapped: Vec<SwappedTexture>,
}

/// Une texture remplacée et sa palette, là où elles sont rangées.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwappedTexture {
    pub name: String,
    pub texels: std::ops::Range<usize>,
    /// Vide si la texture n'a pas de palette.
    pub palette: std::ops::Range<usize>,
}

impl Default for VideoMemory {
    fn default() -> Self {
        Self::new()
    }
}

/// Le numéro du format dans `TEXIMAGE_PARAM` (bits 26 à 28).
fn format_number(format: TextureFormat) -> u32 {
    match format {
        TextureFormat::A3I5 => 1,
        TextureFormat::Palette4 => 2,
        TextureFormat::Palette16 => 3,
        TextureFormat::Palette256 => 4,
        TextureFormat::Compressed4x4 => 5,
        TextureFormat::A5I3 => 6,
        TextureFormat::Direct => 7,
    }
}

/// Le nombre de couleurs de la palette qu'un format emploie.
fn palette_colors(format: TextureFormat) -> usize {
    match format {
        TextureFormat::Palette4 => 4,
        TextureFormat::Palette16 => 16,
        TextureFormat::Palette256 => 256,
        TextureFormat::A3I5 => 32,
        TextureFormat::A5I3 => 8,
        TextureFormat::Compressed4x4 | TextureFormat::Direct => 0,
    }
}

/// Le code de taille (bits 20 à 22 ou 23 à 25) : 8 << code = côté en texels.
fn size_code(side: u32) -> u32 {
    (side / 8).max(1).trailing_zeros()
}

impl VideoMemory {
    /// Une mémoire vide.
    pub fn new() -> Self {
        Self {
            textures: vec![0; TEXTURE_MEMORY],
            palettes: vec![0; PALETTE_MEMORY],
            texture_end: 0,
            palette_end: 0,
            palette_underlay: Vec::new(),
            palette_area: Vec::new(),
            swapped: Vec::new(),
        }
    }

    /// La mémoire où se charge un modèle rangé à la place du dernier de celle-ci : la console
    /// ne vide rien, le nouveau modèle écrit par-dessus. Les textures et les palettes lues
    /// au-delà de ses propres données y trouvent celles du modèle d'avant `[CRA][CONFIRMÉ
    /// M6-c0 : mémoire vidéo relevée du second diorama du président, DIO15_6 sur DIO20_2]`.
    pub fn leftover(&self) -> Self {
        Self {
            textures: self.textures.clone(),
            palette_underlay: self.palette_area.clone(),
            ..Self::new()
        }
    }

    /// Range les textures et les palettes du modèle (fichier `file`, déjà décompressé, son
    /// bloc `TEX0` décodé en `set`) et rend, pour chaque matériau de `materials`, ses deux mots
    /// (ou un mot nul pour un matériau sans texture). Les bits du matériau (répétition, miroir,
    /// mode des coordonnées : masque `0xC00F0000`) sont gardés ; le reste vient de la texture.
    pub fn upload_model(
        &mut self,
        file: &[u8],
        set: &TextureSet,
        materials: &[Material],
    ) -> Result<Vec<TextureBinding>, VramError> {
        self.upload_model_with(file, set, materials, |_, _| None)
    }

    /// Comme [`VideoMemory::upload_model`], certaines textures remplacées : `swap(rang, nom)`
    /// rend la variante à ranger à la place de la texture du fichier (texels et palette : la
    /// saleté du Robo « hi », [`crate::dirt_texture`]), ou `None` pour garder celle du fichier.
    /// Les texels donnés doivent avoir la taille de ceux qu'ils remplacent (même format, mêmes
    /// côtés) ; la palette donnée est rangée à part, pour cette texture seule.
    pub fn upload_model_with(
        &mut self,
        file: &[u8],
        set: &TextureSet,
        materials: &[Material],
        swap: impl Fn(usize, &str) -> Option<crate::DirtTexture>,
    ) -> Result<Vec<TextureBinding>, VramError> {
        let mut bindings = vec![TextureBinding::default(); materials.len()];
        let (start, len) = set.palette_data;
        let mut area = file.get(start..start + len).unwrap_or_default().to_vec();
        if let Some(rest) = self.palette_underlay.get(area.len()..) {
            area.extend_from_slice(rest);
        }
        self.palette_area = area;
        // Une palette rangée une seule fois, même partagée par plusieurs textures.
        let mut palette_at: Vec<Option<usize>> = vec![None; set.palettes.len()];
        for (rank, texture) in set.textures.iter().enumerate() {
            if matches!(texture.format, TextureFormat::Compressed4x4) {
                return Err(VramError::Unsupported(texture.name.clone(), texture.format));
            }
            let pixels = set
                .texture_bytes(file, texture)
                .ok_or_else(|| VramError::OutOfFile(texture.name.clone()))?;
            let swapped = swap(rank, &texture.name);
            if let Some(other) = &swapped
                && other.texels.len() != pixels.len()
            {
                return Err(VramError::SwapSize(
                    texture.name.clone(),
                    other.texels.len(),
                ));
            }
            let address =
                self.push_texture(swapped.as_ref().map_or(pixels, |s| s.texels.as_slice()))?;
            // La palette (si le format en a une) : seulement les couleurs utiles, ou ce qui
            // reste de la zone des couleurs s'il y en a moins.
            let colors = palette_colors(texture.format);
            let palette_address = match (colors, texture.palette, &swapped) {
                (0, _, _) | (_, None, _) => 0,
                (_, Some(_), Some(s)) => {
                    let bytes = &s.palette[..s.palette.len().min(2 * colors)];
                    self.push_palette(bytes)?
                }
                (_, Some(index), None) => match palette_at[index] {
                    Some(at) => at,
                    None => {
                        let bytes = set
                            .palette_bytes(file, &set.palettes[index])
                            .ok_or_else(|| VramError::OutOfFile(texture.name.clone()))?;
                        let mut bytes = bytes[..bytes.len().min(2 * colors)].to_vec();
                        let end = set.palettes[index].data_offset + bytes.len();
                        if let Some(under) = self.palette_underlay.get(end..) {
                            let more = (2 * colors - bytes.len()).min(under.len());
                            bytes.extend_from_slice(&under[..more]);
                        }
                        let at = self.push_palette(&bytes)?;
                        palette_at[index] = Some(at);
                        at
                    }
                },
            };
            if let Some(s) = &swapped {
                let colors = 2 * palette_colors(texture.format);
                let palette = match (colors, texture.palette) {
                    (0, _) | (_, None) => 0..0,
                    _ => palette_address..palette_address + s.palette.len().min(colors),
                };
                self.swapped.push(SwappedTexture {
                    name: texture.name.clone(),
                    texels: address..address + s.texels.len(),
                    palette,
                });
            }
            let palette_base = if matches!(texture.format, TextureFormat::Palette4) {
                palette_address / 8
            } else {
                palette_address / 16
            } as u32;
            let base = (address / 8) as u32
                | size_code(texture.width) << 20
                | size_code(texture.height) << 23
                | format_number(texture.format) << 26
                | u32::from(texture.color0_transparent) << 29;
            for &m in &texture.materials {
                if let Some(material) = materials.get(usize::from(m)) {
                    bindings[usize::from(m)] = TextureBinding {
                        tex_param: base | (material.texture_params & 0xC00F_0000),
                        palette_base,
                    };
                }
            }
        }
        Ok(bindings)
    }

    /// Recopie des pixels à la suite (adresses multiples de 8) ; rend leur adresse.
    fn push_texture(&mut self, bytes: &[u8]) -> Result<usize, VramError> {
        let at = self.texture_end.next_multiple_of(8);
        let end = at + bytes.len();
        if end > TEXTURE_MEMORY {
            return Err(VramError::TexturesFull(bytes.len()));
        }
        self.textures[at..end].copy_from_slice(bytes);
        self.texture_end = end;
        Ok(at)
    }

    /// Recopie des couleurs à la suite (adresses multiples de 16) ; rend leur adresse.
    fn push_palette(&mut self, bytes: &[u8]) -> Result<usize, VramError> {
        let at = self.palette_end.next_multiple_of(16);
        let end = at + bytes.len();
        if end > PALETTE_USED {
            return Err(VramError::PalettesFull(bytes.len()));
        }
        self.palettes[at..end].copy_from_slice(bytes);
        self.palette_end = end;
        Ok(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_codes_follow_the_ds() {
        assert_eq!(
            [8, 16, 32, 64, 128, 256, 512, 1024].map(size_code),
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
    }

    #[test]
    fn pushes_are_aligned() {
        let mut v = VideoMemory::new();
        assert_eq!(v.push_texture(&[1, 2, 3]), Ok(0));
        assert_eq!(v.push_texture(&[4]), Ok(8));
        assert_eq!(v.push_palette(&[0; 6]), Ok(0));
        assert_eq!(v.push_palette(&[0; 2]), Ok(16));
        assert_eq!(v.textures[8], 4);
    }
}
