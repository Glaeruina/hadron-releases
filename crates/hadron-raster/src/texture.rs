//! La lecture d'un texel dans la mémoire vidéo des textures `[DS]`.
//!
//! Image : une texture est une petite image rangée dans la mémoire vidéo, sous l'un de sept
//! formats (des « codes » plus ou moins serrés). Pour un pixel du polygone, la puce a calculé
//! des coordonnées s et t ; elle les ramène dans l'image (répétition, miroir ou bord bloqué),
//! lit le code du texel, et le traduit en couleur (15 bits) et en opacité (0 à 31) par la
//! palette.
//!
//! Les sept formats (bits 26 à 28 de `TEXIMAGE_PARAM`) :
//! 1. A3I5 : un octet, 5 bits de couleur (palette de 32) et 3 bits d'opacité ;
//! 2. 4 couleurs : 2 bits par texel ;
//! 3. 16 couleurs : 4 bits par texel ;
//! 4. 256 couleurs : un octet par texel ;
//! 5. compressé : blocs de 4 × 4 texels, 2 bits par texel, plus un mot de palette par bloc
//!    rangé dans le « slot 1 » de la mémoire, avec des mélanges de deux couleurs ;
//! 6. A5I3 : un octet, 3 bits de couleur et 5 bits d'opacité ;
//! 7. couleur directe : 16 bits par texel, le bit 15 dit opaque ou transparent.
//!
//! Règles `[DS][SOURCE melonDS]` (rendu logiciel, `TextureLookup`), `[DS][SOURCE GBATEK]`
//! pour la description des formats ; écrites en nos mots ; ADR-0012 (code dérivé de melonDS).

/// La taille de la mémoire des textures vue par la puce 3D (4 slots de 128 Kio).
pub const TEXTURE_SIZE: usize = 0x80000;
/// La taille de la mémoire des palettes de textures (128 Kio au plus, vue à plat).
pub const PALETTE_SIZE: usize = 0x20000;

/// La mémoire vidéo telle que la puce 3D la voit pendant le dessin : textures et palettes,
/// « à plat » (les bancs de mémoire vidéo déjà rangés à leur place, comme les tableaux
/// `VRAMFlat_Texture` et `VRAMFlat_TexPal` de melonDS).
#[derive(Clone, Copy, Debug)]
pub struct TextureMemory<'a> {
    texture: &'a [u8],
    palette: &'a [u8],
}

impl<'a> TextureMemory<'a> {
    /// `texture` : exactement [`TEXTURE_SIZE`] octets ; `palette` : exactement
    /// [`PALETTE_SIZE`] octets. Rend `None` si une taille ne va pas.
    pub fn new(texture: &'a [u8], palette: &'a [u8]) -> Option<Self> {
        (texture.len() == TEXTURE_SIZE && palette.len() == PALETTE_SIZE)
            .then_some(Self { texture, palette })
    }

    /// Un octet de la mémoire des textures ; l'adresse fait le tour après 512 Kio.
    fn tex8(&self, addr: u32) -> u8 {
        self.texture[(addr & 0x7FFFF) as usize]
    }

    /// Un mot de 16 bits de la mémoire des textures. Les lectures de 16 bits sont toujours à
    /// une adresse paire ici (couleur directe, mots de palette du format compressé, image
    /// d'arrière-plan) : le second octet suit sans faire le tour.
    pub(crate) fn tex16(&self, addr: u32) -> u16 {
        let a = (addr & 0x7FFFF) as usize;
        u16::from_le_bytes([self.texture[a], self.texture[(a + 1) & 0x7FFFF]])
    }

    /// Une couleur de palette (16 bits) ; l'adresse fait le tour après 128 Kio.
    fn pal16(&self, addr: u32) -> u16 {
        let a = (addr & 0x1FFFF) as usize;
        u16::from_le_bytes([self.palette[a], self.palette[(a + 1) & 0x1FFFF]])
    }
}

/// Un texel lu : sa couleur (15 bits, rouge dans les bits 0 à 4) et son opacité (0 à 31).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texel {
    pub color: u16,
    pub alpha: u8,
}

/// Ramène une coordonnée de texel dans l'image, selon `repeat` et `mirror` ; `size` est une
/// puissance de 2.
///
/// - Répétition sans miroir : on garde les bits bas (`s & (taille − 1)`), comme un motif de
///   carrelage.
/// - Répétition en miroir : une fois sur deux, l'image est retournée (le bit `taille` dit
///   laquelle).
/// - Sans répétition : bloquée au premier ou au dernier texel.
fn wrap(c: i32, size: i32, repeat: bool, mirror: bool) -> i32 {
    if repeat {
        if mirror && c & size != 0 {
            (size - 1) - (c & (size - 1))
        } else {
            c & (size - 1)
        }
    } else {
        c.clamp(0, size - 1)
    }
}

/// Mélange deux couleurs de 15 bits, canal par canal : `(c0 · k0 + c1 · k1) >> shift`, en
/// gardant chaque canal dans ses propres bits (le vert et le bleu calculés en place, puis
/// masqués) `[DS][SOURCE melonDS]`.
fn mix(c0: u16, c1: u16, k0: u32, k1: u32, shift: u32) -> u16 {
    let (c0, c1) = (u32::from(c0), u32::from(c1));
    let r = ((c0 & 0x001F) * k0 + (c1 & 0x001F) * k1) >> shift;
    let g = (((c0 & 0x03E0) * k0 + (c1 & 0x03E0) * k1) >> shift) & 0x03E0;
    let b = (((c0 & 0x7C00) * k0 + (c1 & 0x7C00) * k1) >> shift) & 0x7C00;
    (r | g | b) as u16
}

/// Le texel aux coordonnées `s`, `t` (12.4, la fraction est jetée) de la texture décrite par
/// `tex_param` (`TEXIMAGE_PARAM`) et `tex_palette` (`PLTT_BASE`). Le format 0 (pas de
/// texture) n'est jamais demandé : il rend un texel noir transparent.
///
/// Détails `[DS][SOURCE melonDS]` :
/// - adresse de la texture : `(tex_param & 0xFFFF) << 3` ; taille `8 << n` (n sur 3 bits) ;
/// - la couleur 0 des formats à palette (4, 16, 256 couleurs) est transparente si le bit 29
///   est à 1 ;
/// - adresse de la palette : `PLTT_BASE << 4`, sauf 4 couleurs : `<< 3` ;
/// - A3I5 : opacité 3 bits étirée sur 5 (`(a << 2) + (a >> 1)`) ;
/// - compressé : le texel est lu dans le slot 0 ou 2, le mot de palette du bloc dans le slot 1
///   (`0x20000 + adresse / 2`, plus `0x10000` pour le slot 2) ; un texel lu dans le slot 1
///   vaut 0 ; le mot de palette donne l'adresse (bits 0 à 13, par pas de 4 octets) et le mode
///   (bits 14, 15) ; modes 1 et 3 : couleurs 2 et 3 mélangées des couleurs 0 et 1 (moitié ;
///   5/8 et 3/8) ; mode 0 et 2 : couleur 3 transparente (mode 0) ou lue (mode 2).
#[inline(always)]
pub fn lookup(mem: &TextureMemory, tex_param: u32, tex_palette: u32, s: i16, t: i16) -> Texel {
    let mut addr = (tex_param & 0xFFFF) << 3;
    let width = 8i32 << ((tex_param >> 20) & 0x7);
    let height = 8i32 << ((tex_param >> 23) & 0x7);
    let s = wrap(
        i32::from(s >> 4),
        width,
        tex_param & (1 << 16) != 0,
        tex_param & (1 << 18) != 0,
    );
    let t = wrap(
        i32::from(t >> 4),
        height,
        tex_param & (1 << 17) != 0,
        tex_param & (1 << 19) != 0,
    );
    let alpha0 = if tex_param & (1 << 29) != 0 { 0 } else { 31 };
    // Rang du texel dans l'image (toujours positif ici).
    let index = (t * width + s) as u32;
    let opaque_unless_zero = |code: u32| if code == 0 { alpha0 } else { 31 };

    match (tex_param >> 26) & 0x7 {
        1 => {
            let code = mem.tex8(addr.wrapping_add(index));
            Texel {
                color: mem.pal16((tex_palette << 4) + (u32::from(code & 0x1F) << 1)),
                alpha: ((code >> 3) & 0x1C) + (code >> 6),
            }
        }
        2 => {
            let byte = mem.tex8(addr.wrapping_add(index >> 2));
            let code = u32::from((byte >> ((s & 0x3) << 1)) & 0x3);
            Texel {
                color: mem.pal16((tex_palette << 3) + (code << 1)),
                alpha: opaque_unless_zero(code),
            }
        }
        3 => {
            let byte = mem.tex8(addr.wrapping_add(index >> 1));
            let code = u32::from(if s & 0x1 != 0 { byte >> 4 } else { byte & 0xF });
            Texel {
                color: mem.pal16((tex_palette << 4) + (code << 1)),
                alpha: opaque_unless_zero(code),
            }
        }
        4 => {
            let code = u32::from(mem.tex8(addr.wrapping_add(index)));
            Texel {
                color: mem.pal16((tex_palette << 4) + (code << 1)),
                alpha: opaque_unless_zero(code),
            }
        }
        5 => {
            // Le bloc de 4 × 4 : une ligne de blocs = `largeur` octets (4 octets par bloc),
            // puis l'octet de la ligne du texel dans le bloc.
            addr = addr.wrapping_add(((t & 0x3FC) * (width >> 2) + (s & 0x3FC)) as u32);
            addr = addr.wrapping_add((t & 0x3) as u32);
            // L'adresse fait le tour après le slot 3, pour tous les calculs qui suivent.
            addr &= 0x7FFFF;
            let mut slot1 = 0x20000 + ((addr & 0x1FFFC) >> 1);
            if addr >= 0x40000 {
                slot1 += 0x10000;
            }
            let code = if (0x20000..0x40000).contains(&addr) {
                0
            } else {
                mem.tex8(addr) >> (2 * (s & 0x3))
            };
            let info = mem.tex16(slot1);
            let base = (tex_palette << 4) + (u32::from(info & 0x3FFF) << 2);
            let mode = info >> 14;
            let c0 = || mem.pal16(base);
            let c1 = || mem.pal16(base + 2);
            let (color, alpha) = match code & 0x3 {
                0 => (c0(), 31),
                1 => (c1(), 31),
                2 => match mode {
                    1 => (mix(c0(), c1(), 1, 1, 1), 31),
                    3 => (mix(c0(), c1(), 5, 3, 3), 31),
                    _ => (mem.pal16(base + 4), 31),
                },
                _ => match mode {
                    2 => (mem.pal16(base + 6), 31),
                    3 => (mix(c0(), c1(), 3, 5, 3), 31),
                    _ => (0, 0),
                },
            };
            Texel { color, alpha }
        }
        6 => {
            let code = mem.tex8(addr.wrapping_add(index));
            Texel {
                color: mem.pal16((tex_palette << 4) + (u32::from(code & 0x7) << 1)),
                alpha: code >> 3,
            }
        }
        7 => {
            let color = mem.tex16(addr.wrapping_add(index << 1));
            Texel {
                color,
                alpha: if color & 0x8000 != 0 { 31 } else { 0 },
            }
        }
        _ => Texel { color: 0, alpha: 0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une mémoire vide, à remplir par le test.
    fn memory() -> (Vec<u8>, Vec<u8>) {
        (vec![0; TEXTURE_SIZE], vec![0; PALETTE_SIZE])
    }

    fn put16(m: &mut [u8], addr: usize, v: u16) {
        m[addr..addr + 2].copy_from_slice(&v.to_le_bytes());
    }

    /// `TEXIMAGE_PARAM` d'une texture 8 × 8 au début de la mémoire.
    fn param(format: u32) -> u32 {
        format << 26
    }

    /// Les coordonnées du texel (sx, ty) en 12.4.
    fn at(sx: i16, ty: i16) -> (i16, i16) {
        (sx << 4, ty << 4)
    }

    #[test]
    fn wrapping_rules() {
        assert_eq!(wrap(9, 8, true, false), 1);
        assert_eq!(wrap(-1, 8, true, false), 7);
        assert_eq!(wrap(9, 8, true, true), 6, "second passage : retourné");
        assert_eq!(wrap(3, 8, true, true), 3);
        assert_eq!(wrap(-1, 8, true, true), 0, "-1 a le bit 8 : retourné");
        assert_eq!(wrap(12, 8, false, false), 7);
        assert_eq!(
            wrap(-3, 8, false, true),
            0,
            "miroir sans répétition : bloqué"
        );
    }

    #[test]
    fn direct_color() {
        let (mut tex, pal) = memory();
        // Texel (2, 1) d'une image de 8 de large : rang 10, 2 octets par texel.
        put16(&mut tex, 20, 0x801F);
        put16(&mut tex, 22, 0x03E0);
        let mem = TextureMemory::new(&tex, &pal).unwrap();
        let (s, t) = at(2, 1);
        assert_eq!(
            lookup(&mem, param(7), 0, s, t),
            Texel {
                color: 0x801F,
                alpha: 31
            }
        );
        let (s, t) = at(3, 1);
        assert_eq!(lookup(&mem, param(7), 0, s, t).alpha, 0, "bit 15 à 0");
        // La fraction est jetée : 2,9 → texel 2.
        assert_eq!(lookup(&mem, param(7), 0, (2 << 4) + 15, t).color, 0x801F);
    }

    #[test]
    fn palette_formats_and_transparent_zero() {
        let (mut tex, mut pal) = memory();
        // Palette à l'adresse 0x10 × 16 = 0x100 (formats 16 et 256 couleurs).
        put16(&mut pal, 0x100, 0x1111);
        put16(&mut pal, 0x100 + 2 * 5, 0x5555);
        // 16 couleurs : texel (1, 0) dans les 4 bits hauts de l'octet 0.
        tex[0] = 0x50;
        let mem = TextureMemory::new(&tex, &pal).unwrap();
        let (s, t) = at(1, 0);
        assert_eq!(lookup(&mem, param(3), 0x10, s, t).color, 0x5555);
        // Texel (0, 0) : code 0, opaque sauf si le bit 29 est mis.
        let (s, t) = at(0, 0);
        assert_eq!(lookup(&mem, param(3), 0x10, s, t).alpha, 31);
        assert_eq!(lookup(&mem, param(3) | 1 << 29, 0x10, s, t).alpha, 0);
        // 4 couleurs : la palette est à PLTT_BASE << 3 = 0x80 ; code de (1, 0) = bits 2, 3.
        let (mut tex, mut pal) = memory();
        tex[0] = 0b0000_1100;
        put16(&mut pal, 0x80 + 2 * 3, 0x7FFF);
        let mem = TextureMemory::new(&tex, &pal).unwrap();
        let (s, t) = at(1, 0);
        assert_eq!(lookup(&mem, param(2), 0x10, s, t).color, 0x7FFF);
    }

    #[test]
    fn alpha_formats() {
        let (mut tex, mut pal) = memory();
        // A3I5 : opacité 3 bits = 5 → (5 << 2) + (5 >> 1) = 22 ; couleur 7.
        tex[0] = (5 << 5) | 7;
        // A5I3 : opacité 5 bits = 19 ; couleur 3.
        tex[1] = (19 << 3) | 3;
        put16(&mut pal, 2 * 7, 0x0123);
        put16(&mut pal, 2 * 3, 0x0456);
        let mem = TextureMemory::new(&tex, &pal).unwrap();
        let (s, t) = at(0, 0);
        assert_eq!(
            lookup(&mem, param(1), 0, s, t),
            Texel {
                color: 0x0123,
                alpha: 22
            }
        );
        let (s, t) = at(1, 0);
        assert_eq!(
            lookup(&mem, param(6), 0, s, t),
            Texel {
                color: 0x0456,
                alpha: 19
            }
        );
    }

    #[test]
    fn compressed_blocks() {
        let (mut tex, mut pal) = memory();
        // Bloc (0, 0), ligne 0 : texels 0 à 3 = codes 0, 1, 2, 3.
        tex[0] = 0b11_10_01_00;
        // Mot de palette du bloc : slot 1, adresse 0x20000 ; palette 0x40 (× 4 = 0x100).
        let c0 = 0x001F; // rouge
        let c1 = 0x7C00; // bleu
        put16(&mut pal, 0x100, c0);
        put16(&mut pal, 0x102, c1);
        put16(&mut pal, 0x104, 0x03E0);
        put16(&mut pal, 0x106, 0x7FFF);
        let mem_with = |mode: u16, tex: &mut Vec<u8>| {
            put16(tex, 0x20000, (mode << 14) | 0x40);
        };
        let get = |tex: &Vec<u8>, sx| {
            let mem = TextureMemory::new(tex, &pal).unwrap();
            let (s, t) = at(sx, 0);
            lookup(&mem, param(5), 0, s, t)
        };
        mem_with(0, &mut tex);
        assert_eq!(get(&tex, 0).color, c0);
        assert_eq!(get(&tex, 2).color, 0x03E0);
        assert_eq!(get(&tex, 3), Texel { color: 0, alpha: 0 });
        mem_with(1, &mut tex);
        // Moitié de rouge 31 et de rouge 0 : 15 ; moitié de bleu 31 : 15.
        assert_eq!(get(&tex, 2).color, 15 | (15 << 10));
        mem_with(2, &mut tex);
        assert_eq!(get(&tex, 3).color, 0x7FFF);
        mem_with(3, &mut tex);
        // 5/8 de rouge (31 · 5 >> 3 = 19), 3/8 de bleu (31 · 3 >> 3 = 11).
        assert_eq!(get(&tex, 2).color, 19 | (11 << 10));
        assert_eq!(get(&tex, 3).color, 11 | (19 << 10));
    }

    #[test]
    fn wrong_sizes_are_refused() {
        assert!(TextureMemory::new(&[0; 16], &[0; 16]).is_none());
    }
}
