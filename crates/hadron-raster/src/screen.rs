//! De la position après la matrice de découpe à la place sur l'écran : le cadre (`VIEWPORT`),
//! la normalisation de W et la profondeur d'un polygone `[DS]`.
//!
//! Image : après la matrice de découpe, un sommet a quatre nombres (x, y, z, w). w joue le rôle
//! de la distance : diviser x et y par w fait rapetisser ce qui est loin (la perspective). La
//! puce le fait avec un diviseur de 32 bits : quand w est grand, elle jette un bit de chaque
//! côté avant de diviser, et perd un peu de précision. Puis chaque polygone ramène les w de
//! ses sommets sur 16 bits (la « normalisation »), qui servent ensuite aux interpolations et,
//! dans CRA, à la profondeur (tampon W).
//!
//! Règles `[DS][SOURCE melonDS]` (copie de BizHawk 2.11.1, `GPU3D::SubmitPolygon`), écrites en
//! nos mots ; vérifiées contre la table des sommets de melonDS (`tests/screen_trace.rs`).

/// Le cadre de l'écran où la puce pose les polygones, tel que la puce le garde après la
/// commande `VIEWPORT` (y retourné : 0 en haut de l'écran).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    /// Bord gauche, en pixels.
    pub left: u32,
    /// Bord du haut (le y1 de la commande, retourné).
    pub top: u32,
    /// Largeur et hauteur, en pixels.
    pub width: u32,
    pub height: u32,
}

impl Viewport {
    /// Le cadre de la commande `VIEWPORT` (`x1` bits 0 à 7, `y1` 8 à 15, `x2` 16 à 23, `y2`
    /// 24 à 31 ; y compté depuis le bas de l'écran).
    pub fn from_word(word: u32) -> Self {
        let x1 = word & 0xFF;
        let y1 = 191u32.wrapping_sub((word >> 8) & 0xFF) & 0xFF;
        let x2 = (word >> 16) & 0xFF;
        let y2 = (191u32.wrapping_sub(word >> 24)) & 0xFF;
        Self {
            left: x1,
            top: y2,
            width: (x2.wrapping_sub(x1) + 1) & 0x1FF,
            height: (y1.wrapping_sub(y2) + 1) & 0xFF,
        }
    }

    /// L'écran entier, 256 × 192 (mot `BFFF0000`, celui de CRA : relevé `vertex_probe.lua`).
    pub fn full() -> Self {
        Self::from_word(0xBFFF_0000)
    }
}

/// La place d'un sommet sur l'écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenPoint {
    /// x de 0 à 511 (9 bits), y de 0 à 255 (8 bits), 0 en haut.
    pub x: u32,
    pub y: u32,
    /// La même place avec 4 bits de fraction (13 et 12 bits) : melonDS la calcule pour son
    /// rendu sur carte graphique ; gardée ici pour la comparer.
    pub fine: [u32; 2],
}

/// La position `clip` (x, y, z, w, après la matrice de découpe) posée sur l'écran par le cadre
/// `viewport`.
///
/// Étapes : w gardé sur 24 bits ; si w est nul, le sommet va en (0, 0) ; sinon
/// `x = ((x + w) · largeur) / (2w) + gauche` et `y = ((−y + w) · hauteur) / (2w) + haut`, en
/// 32 bits sans signe (débordements compris) ; si w dépasse `0xFFFF`, numérateurs et w perdent
/// d'abord leur bit du bas (le diviseur de la puce n'a que 32 bits).
pub fn place(clip: [i32; 4], viewport: &Viewport) -> ScreenPoint {
    let w = (clip[3] as u32) & 0x00FF_FFFF;
    if w == 0 {
        return ScreenPoint {
            x: 0,
            y: 0,
            fine: [0, 0],
        };
    }
    let mut x = (clip[0] as u32).wrapping_add(w);
    let mut y = (clip[1].wrapping_neg() as u32).wrapping_add(w);
    let mut den = w;
    if w > 0xFFFF {
        x >>= 1;
        y >>= 1;
        den >>= 1;
    }
    den <<= 1;
    let x = x.wrapping_mul(viewport.width) / den + viewport.left;
    let y = y.wrapping_mul(viewport.height) / den + viewport.top;
    // La place fine : mêmes sommes (32 bits sans signe), puis calcul sur 64 bits, sans perte.
    let fine = |sum: u32, size: u32, start: u32, mask: u32| {
        let n = (i64::from(sum) * i64::from(size)) << 4;
        ((n / (i64::from(w) << 1)) as u32).wrapping_add(start << 4) & mask
    };
    ScreenPoint {
        x: x & 0x1FF,
        y: y & 0xFF,
        fine: [
            fine(
                (clip[0] as u32).wrapping_add(w),
                viewport.width,
                viewport.left,
                0x1FFF,
            ),
            fine(
                (clip[1].wrapping_neg() as u32).wrapping_add(w),
                viewport.height,
                viewport.top,
                0xFFF,
            ),
        ],
    }
}

/// La profondeur et le w normalisé d'un sommet, dans son polygone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depth {
    /// La valeur rangée dans le tampon de profondeur (24 bits).
    pub z: u32,
    /// Le w ramené sur 16 bits pour le polygone (interpolations).
    pub w: u32,
}

/// La profondeur des sommets d'un polygone, à partir de leurs positions `clips` (après la
/// matrice de découpe ; w gardé sur 24 bits ici). `w_buffer` : la profondeur suit w (bit 1 de
/// `SWAP_BUFFERS` : CRA l'emploie, `FlushAttributes` = 3), sinon z / w.
///
/// Étapes : on cherche la taille de w (par pas de 4 bits) pour le polygone entier, puis chaque
/// w est ramené à 16 bits (décalé à gauche s'il est plus petit, à droite s'il est plus grand) ;
/// la profondeur en tampon W est ce w ramené puis remis à son échelle (les bits perdus restent
/// perdus) ; en tampon Z, `((z · 2¹⁴) / w + 0x3FFF) · 2⁹`. Le tout borné à 0 … `0xFFFFFF`.
pub fn depths(clips: &[[i32; 4]], w_buffer: bool) -> Vec<Depth> {
    let w_of = |c: &[i32; 4]| (c[3] as u32) & 0x00FF_FFFF;
    let mut size = 0u32;
    for c in clips {
        let w = w_of(c);
        while w.checked_shr(size).unwrap_or(0) != 0 && size < 32 {
            size += 4;
        }
    }
    clips
        .iter()
        .map(|c| {
            let raw = w_of(c) as i32;
            let (w, shifted) = if size < 16 {
                let w = raw << (16 - size);
                (w, w >> (16 - size))
            } else {
                let w = raw >> (size - 16);
                (w, w << (size - 16))
            };
            let z = if w_buffer {
                i64::from(shifted)
            } else if raw != 0 {
                ((i64::from(c[2]) * 0x4000) / i64::from(raw) + 0x3FFF) * 0x200
            } else {
                0x7F_FE00
            };
            Depth {
                z: z.clamp(0, 0xFF_FFFF) as u32,
                w: w as u32,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_screen_viewport() {
        let v = Viewport::full();
        assert_eq!((v.left, v.top, v.width, v.height), (0, 0, 256, 192));
    }

    #[test]
    fn centre_of_view_lands_in_the_middle() {
        // x = y = 0 : le milieu de l'écran.
        let p = place([0, 0, 100, 4096], &Viewport::full());
        assert_eq!((p.x, p.y), (128, 96));
        // x = w : le bord droit ; y = w : le haut.
        let p = place([4096, 4096, 0, 4096], &Viewport::full());
        assert_eq!((p.x, p.y), (256, 0));
    }

    #[test]
    fn w_is_brought_to_16_bits() {
        // w de 8 bits (taille 8) : ramené à 16 bits par un décalage de 8.
        let d = depths(&[[0, 0, 0, 0xAB], [0, 0, 0, 0x12]], true);
        assert_eq!(d[0].w, 0xAB00);
        assert_eq!(d[0].z, 0xAB);
        // w de 20 bits (taille 20) : décalé de 4 à droite ; la profondeur perd ses 4 bits bas.
        let d = depths(&[[0, 0, 0, 0xABCDE]], true);
        assert_eq!((d[0].w, d[0].z), (0xABCD, 0xABCD0));
    }
}
