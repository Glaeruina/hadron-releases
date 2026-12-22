//! Les deux matrices de la vue que le jeu envoie à la puce avant de dessiner : la
//! **projection** (l'objectif de l'appareil photo) et la **caméra** (où il est posé, vers où
//! il regarde) `[CRA]`.
//!
//! Image : la caméra ramène le monde « devant l'œil » (l'œil à l'origine, la visée le long de
//! −z) ; la projection fait ensuite rapetisser ce qui est loin. Le jeu les calcule une fois par
//! pas (`CameraToGlb`, `0x02024304`, depuis la fiche de la caméra qui est dessinée), en
//! virgule fixe, avec les divisions de la console ; `GlbFlushP` charge la projection
//! (`LOAD_4x4`, mode 0) puis y multiplie la caméra (`MULT_4x3`) : c'est la puce qui fait ce
//! produit.
//!
//! Formules lues dans le code du jeu (`0x0206CBAC`, `0x0206CA14`, équivalents NitroSDK de
//! `MTX_PerspectiveW` et `MTX_LookAt` `[DS][HYPOTHÈSE, hors d'atteinte : l'équivalence de nom avec le SDK n'est pas vérifiable ici]`), confirmées au bit près
//! sur 674 appels `[CRA][CONFIRMÉ EXP-038]` (`tests/view_trace.rs`, relevé `matrix_probe.lua`).

use crate::{Fx32, Vec3, hardware};

/// L'objectif d'une caméra, tel que rangé en tête de sa fiche (`cam + 0x00..0x10`) : sinus et
/// cosinus de la moitié de l'angle vertical, format de l'image, plans proche et lointain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lens {
    pub sin: Fx32,
    pub cos: Fx32,
    pub aspect: Fx32,
    pub near: Fx32,
    pub far: Fx32,
}

/// La matrice de projection (16 mots, ligne par ligne, convention de la puce) de l'objectif
/// `lens`, avec l'échelle W `w` (1,0 en combat ; 2,0 dans un écran du garage).
///
/// Étapes :
/// 1. `cot = cos / sin` (`FX_Div`) ; si `w ≠ 1,0`, `cot = cot · w / 1,0` (32 bits, vers zéro) ;
/// 2. case 0 = `cot / format` (`FX_Div`), case 5 = `cot` ;
/// 3. `q = 2⁴⁴ / (proche − lointain)` gardé sur 64 bits (32 bits après la virgule), mis à
///    l'échelle W de même ;
/// 4. case 10 = partie haute de `q · (lointain + proche) + 2³¹` ; case 11 = `−w` ;
/// 5. case 14 = partie haute de `q · r + 2³¹`, avec `r = (2 · proche · lointain + 0x800) >> 12`
///    (deux arrondis au plus proche, l'un après l'autre) ;
/// 6. tout le reste à 0, la case 15 comprise.
pub fn perspective_w(lens: &Lens, w: Fx32) -> [i32; 16] {
    let one = Fx32::ONE.raw();
    let mut cot = lens.cos.div(lens.sin).raw();
    if w.raw() != one {
        cot = cot.wrapping_mul(w.raw()) / one;
    }
    let (n, f) = (i64::from(lens.near.raw()), i64::from(lens.far.raw()));
    let mut q = hardware::div_trunc(4096i64 << 32, n - f);
    if w.raw() != one {
        q = q * i64::from(w.raw()) / i64::from(one);
    }
    // La partie haute d'un produit sur 64 bits arrondi au plus proche.
    let high = |product: i64| (product.wrapping_add(1 << 31) >> 32) as i32;
    let r = i64::from((((2 * n * f) + 0x800) >> 12) as i32);
    let mut m = [0i32; 16];
    m[0] = Fx32::from_raw(cot).div(lens.aspect).raw();
    m[5] = cot;
    m[10] = high(q.wrapping_mul(f + n));
    m[11] = -w.raw();
    m[14] = high(q.wrapping_mul(r));
    m
}

/// La matrice de la caméra (4 × 3 mots, ligne par ligne) pour l'œil `eye`, le haut `up` et la
/// cible `target`.
///
/// Étapes : `z = normaliser(œil − cible)` ; `x = normaliser(haut × z)` ; `y = z × x` (**sans**
/// normaliser) ; translation `(−œil·x, −œil·y, −œil·z)` (un seul arrondi par produit
/// scalaire). Rangement : `(x.x, y.x, z.x)`, `(x.y, y.y, z.y)`, `(x.z, y.z, z.z)`, translation.
pub fn look_at(eye: Vec3, up: Vec3, target: Vec3) -> [i32; 12] {
    let z = (eye - target).normalize();
    let x = up.cross(z).normalize();
    let y = z.cross(x);
    let (xr, yr, zr) = (x.raw(), y.raw(), z.raw());
    [
        xr[0],
        yr[0],
        zr[0],
        xr[1],
        yr[1],
        zr[1],
        xr[2],
        yr[2],
        zr[2],
        -eye.dot(x).raw(),
        -eye.dot(y).raw(),
        -eye.dot(z).raw(),
    ]
}

/// La vue de l'écran (« viewport ») : coins `(x1, y1)` et `(x2, y2)` en pixels, rangés par le
/// jeu dans quatre octets de son bloc global (`0x020A30C4`) ; `(0, 0, 255, 191)` en combat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

impl Viewport {
    /// L'écran entier.
    pub const FULL: Viewport = Viewport {
        x1: 0,
        y1: 0,
        x2: 255,
        y2: 191,
    };
}

/// Le pixel où tombe le point `p` du monde, vu par la caméra `camera` (4 × 3, comme
/// [`look_at`]) et l'objectif `projection` (comme [`perspective_w`]), et s'il tombe dans
/// l'écran (`0x020A6820`, équivalent de `NNS_G3dWorldPosToScrPos`
/// `[DS][HYPOTHÈSE, hors d'atteinte : l'équivalence de nom avec le SDK n'est pas vérifiable ici]`) `[CRA][code lu]`.
///
/// Image : on fait à la main, pour un seul point, ce que la puce 3D fait pour chaque sommet :
/// on le ramène devant l'œil, on le rapetisse selon sa distance, puis on le pose sur la grille
/// des pixels.
///
/// Étapes (toutes les sommes sur 64 bits, gardées sur 32 bits après le décalage) :
/// 1. `v = p · caméra` : `v_j = (Σ p_i · c[3i + j]) >> 12 + c[9 + j]` (`0x020692DC`) ;
/// 2. `w = (Σ v_i · proj[4i + 3]) >> 12 + proj[15]` ; de même `x` avec la colonne 0 et
///    `proj[12]`, `y` avec la colonne 1 et `proj[13]` ;
/// 3. `q = 2⁴⁴ / w` par le diviseur de la console (64 bits sur 32, `DIVCNT` = 1) ;
/// 4. `nx = (partie haute de x · q + 2³¹, + 0x1000) / 2` (division vers zéro) : la place
///    entre 0 (bord gauche) et 0x1000 (bord droit) ; de même `ny` (0 = bas) ;
/// 5. pixel : `sx = x1 + ((nx · (x2 − x1) + 0x800) >> 12)` et
///    `sy = (191 − y1) − ((ny · (y2 − y1) + 0x800) >> 12)`.
///
/// Le pixel est rendu **même hors de l'écran** (le jeu l'écrit toujours) ; le booléen dit
/// s'il est dedans (`nx` et `ny` entre 0 et 0x1000 compris).
pub fn world_to_screen(
    p: Vec3,
    camera: &[i32; 12],
    projection: &[i32; 16],
    view: Viewport,
) -> ((i32, i32), bool) {
    let p = p.raw().map(i64::from);
    // Une somme de trois produits sur 64 bits, décalée de 12, gardée sur 32 bits (`lsr` +
    // `orr` : les 32 bits du bas du résultat décalé).
    let dot3 = |a: [i64; 3], b: [i32; 3]| -> i32 {
        ((a[0] * i64::from(b[0]) + a[1] * i64::from(b[1]) + a[2] * i64::from(b[2])) >> 12) as i32
    };
    let c = camera;
    let v: [i32; 3] =
        std::array::from_fn(|j| dot3(p, [c[j], c[3 + j], c[6 + j]]).wrapping_add(c[9 + j]));
    let v = v.map(i64::from);
    let m = projection;
    let column = |k: usize| dot3(v, [m[k], m[4 + k], m[8 + k]]).wrapping_add(m[12 + k]);
    let (x, y, w) = (column(0), column(1), column(3));
    let q = hardware::div_trunc(1i64 << 44, i64::from(w));
    // `hi32(a · q + 2³¹)`, puis `+ 0x1000`, puis la moitié vers zéro (`add r, r, r lsr 31` ;
    // `asr 1`).
    let place = |a: i32| {
        let high = (i64::from(a).wrapping_mul(q).wrapping_add(1 << 31) >> 32) as i32;
        high.wrapping_add(0x1000) / 2
    };
    let (nx, ny) = (place(x), place(y));
    let inside = (0..=0x1000).contains(&nx) && (0..=0x1000).contains(&ny);
    let sx = view.x1 + ((nx.wrapping_mul(view.x2 - view.x1) + 0x800) >> 12);
    let sy = (191 - view.y1) - ((ny.wrapping_mul(view.y2 - view.y1) + 0x800) >> 12);
    ((sx, sy), inside)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'objectif du combat (arène de test) : la projection relevée à l'image 4501.
    #[test]
    fn combat_projection_matches_the_probe() {
        let lens = Lens {
            sin: Fx32::from_raw(1380),
            cos: Fx32::from_raw(3857),
            aspect: Fx32::from_raw(5461),
            near: Fx32::from_raw(4096),
            far: Fx32::from_raw(4_505_600),
        };
        let m = perspective_w(&lens, Fx32::ONE);
        assert_eq!(
            m,
            [
                8587, 0, 0, 0, 0, 11448, 0, 0, 0, 0, -4103, -4096, 0, 0, -8199, 0
            ]
        );
    }

    /// La caméra relevée à l'image 4501.
    #[test]
    fn combat_camera_matches_the_probe() {
        let m = look_at(
            Vec3::from_raw([162_760, 546_025, 655_448]),
            Vec3::from_raw([0, 4096, 0]),
            Vec3::from_raw([162_058, 543_427, 652_362]),
        );
        assert_eq!(
            m,
            [
                3994, -576, 702, 0, 3166, 2599, -908, -2534, 3087, -13407, 6333, -868_346
            ]
        );
    }
}
