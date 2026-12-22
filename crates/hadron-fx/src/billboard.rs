//! Les « panneaux » (billboards) de la NitroSystem : les commandes `0x07` et `0x08` du
//! programme d'un modèle, telles que CRA les exécute `[CRA][code lu : SbcBillboard
//! 0x020A4DD8, SbcBillboardY 0x020A4A48]`.
//!
//! Image : une affiche en carton plantée dans le décor, que quelqu'un retourne sans cesse vers
//! le spectateur. Elle garde sa place et sa taille, mais oublie dans quel sens on l'avait
//! posée : elle regarde toujours l'écran. La version « verticale » (`0x08`) est une affiche
//! sur un piquet : elle pivote seulement autour du piquet (l'axe Y du modèle).
//!
//! Ce que fait le jeu, dans le cas de `GlbFlushP` (caméra multipliée dans la matrice de
//! **projection**, drapeau 2 du bloc global en + 0xFC) :
//! 1. il relit la matrice courante : projection mise de côté (`MTX_PUSH`), remplacée par
//!    l'identité ; la matrice de découpe relue vaut alors la matrice de position seule, P ;
//! 2. il passe dans le repère de la caméra : V = P × caméra (`MTX_Concat44`, produits tronqués) ;
//! 3. il garde la place V₃ (ligne 3) et la longueur de chaque axe Vᵢ (`VEC_Mag`) ;
//! 4. il renvoie à la puce, projection reprise (`MTX_POP`), en mode 2 (position et
//!    directions) : `MTX_LOAD_4x3(caméra⁻¹)`, `MTX_MULT_4x3([R | V₃])`, `MTX_SCALE(longueurs)`.
//!
//! Avec la caméra déjà dans la projection, on obtient au bout du compte « échelle, puis R, puis
//! placé en V₃ dans le repère de la caméra » : la rotation d'origine a disparu.
//! - `0x07` : R = identité, l'objet est parallèle à l'écran ;
//! - `0x08` : R garde la direction de l'axe Y du modèle vu de la caméra (ligne 1 de V,
//!   normalisée) ; la ligne 2 lui est perpendiculaire dans le plan (Y, Z) de la caméra ; la
//!   ligne 0 reste (1, 0, 0).
//!
//! Non reproduit (jamais vu dans nos dessins) : le cas `GlbFlushVP` (caméra dans la matrice de
//! position : le jeu charge directement `[R | V₃]`), le cas du drapeau 1 (base et caméra
//! combinées : `GlbGetWV`, `GlbGetInvWV`), les rappels de la NitroSystem, les variantes `0x27`
//! / `0x47` / `0x67` (rangement et reprise de case autour du panneau : absentes de la ROM).

use crate::Vec3;
use crate::geometry::{GeometryEngine, Matrix44};

/// Les deux sortes de panneaux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billboard {
    /// `0x07` : face à l'écran.
    Full,
    /// `0x08` : face à l'écran en ne tournant qu'autour de l'axe Y du modèle.
    YAxis,
}

/// `(x + 0x800) >> 12` sur 64 bits : un produit arrondi au plus proche.
fn round12(x: i64) -> i32 {
    (x.wrapping_add(0x800) >> 12) as i32
}

/// `x >> 12` sur 64 bits : un produit tronqué (vers −∞).
fn trunc12(x: i64) -> i32 {
    (x >> 12) as i32
}

/// Le produit de deux `fx32` sur 64 bits, sans décalage.
fn mul(a: i32, b: i32) -> i64 {
    i64::from(a) * i64::from(b)
}

/// L'inverse d'une matrice 4 × 3 (`MTX_Inverse43`, `0x020695B0`) `[DS][code lu dans CRA]`, ou
/// `None` si son déterminant vaut 0 (le jeu rend alors −1 sans rien écrire).
///
/// Image : la marche arrière d'un déplacement. Si la caméra fait « tourner puis avancer »,
/// son inverse fait « reculer puis tourner dans l'autre sens ».
///
/// Arithmétique exacte, lue dans le code (a = la source, d = l'inverse, `aLC` = ligne L,
/// colonne C) :
/// - trois cofacteurs de la ligne 0, chacun **arrondi** (+ 0x800, puis >> 12) ;
/// - le déterminant, a₀₀·c₀ − a₀₁·c₁ + a₀₂·c₂, **arrondi** aussi ;
/// - son inverse par le diviseur matériel (`FX_Inv`, comme [`crate::Fx32::inv`]) ;
/// - les six autres cofacteurs **tronqués** ;
/// - chaque case de la rotation inverse = inverse × cofacteur, **tronqué**, signe alterné ;
/// - la translation inverse = −(a₃ · colonne de la rotation inverse), somme de trois produits
///   sur 64 bits **tronquée**, puis changée de signe.
pub fn inverse_4x3(a: &[i32; 12]) -> Option<[i32; 12]> {
    // Les cofacteurs de la ligne 0 (arrondis).
    let c0 = round12(mul(a[4], a[8]) - mul(a[5], a[7]));
    let c1 = round12(mul(a[3], a[8]) - mul(a[5], a[6]));
    let c2 = round12(mul(a[3], a[7]) - mul(a[4], a[6]));
    let det = round12(mul(a[0], c0) - mul(a[1], c1) + mul(a[2], c2));
    if det == 0 {
        return None;
    }
    let inv = crate::Fx32::from_raw(det).inv().raw();
    // Les autres cofacteurs (tronqués).
    let t01 = trunc12(mul(a[1], a[8]) - mul(a[7], a[2]));
    let t02 = trunc12(mul(a[1], a[5]) - mul(a[4], a[2]));
    let t11 = trunc12(mul(a[0], a[8]) - mul(a[6], a[2]));
    let t12 = trunc12(mul(a[0], a[5]) - mul(a[3], a[2]));
    let t21 = trunc12(mul(a[0], a[7]) - mul(a[6], a[1]));
    let t22 = trunc12(mul(a[0], a[4]) - mul(a[3], a[1]));
    let scaled = |c: i32| trunc12(mul(inv, c));
    let mut d = [0i32; 12];
    d[0] = scaled(c0);
    d[1] = scaled(t01).wrapping_neg();
    d[2] = scaled(t02);
    d[3] = scaled(c1).wrapping_neg();
    d[4] = scaled(t11);
    d[5] = scaled(t12).wrapping_neg();
    d[6] = scaled(c2);
    d[7] = scaled(t21).wrapping_neg();
    d[8] = scaled(t22);
    // La translation : −(a₃₀·d₀ⱼ + a₃₁·d₁ⱼ + a₃₂·d₂ⱼ) pour chaque colonne j.
    for j in 0..3 {
        let sum = mul(d[j], a[9]) + mul(d[3 + j], a[10]) + mul(d[6 + j], a[11]);
        d[9 + j] = trunc12(sum).wrapping_neg();
    }
    Some(d)
}

/// La ligne `i` d'une matrice 4 × 4, sans sa 4ᵉ colonne.
fn row(m: &Matrix44, i: usize) -> Vec3 {
    Vec3::from_raw([m.0[4 * i], m.0[4 * i + 1], m.0[4 * i + 2]])
}

/// La rotation R du panneau, d'après V (la matrice courante dans le repère de la caméra).
///
/// Pour `0x08`, le jeu écrit dans une matrice gardée d'un appel à l'autre (au départ
/// l'identité) ; deux cases n'y sont pas réécrites à chaque fois (x de la ligne 2 dans le cas
/// ordinaire, x de la ligne 1 dans l'autre). On les suppose à leur valeur de départ, 0 :
/// juste tant que le cas « axe Y du modèle exactement selon l'axe X de la caméra » ne s'est
/// jamais produit `[HYPOTHÈSE, hors d'atteinte : cas jamais relevé]` (il faudrait une caméra tournée de 90° sur le côté).
fn rotation(kind: Billboard, view: &Matrix44) -> [i32; 9] {
    match kind {
        Billboard::Full => [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000],
        Billboard::YAxis => {
            let y = row(view, 1);
            if y.y.raw() != 0 || y.z.raw() != 0 {
                // Cas ordinaire : ligne 1 = l'axe Y normalisé ; ligne 2 = (0, −z, y).
                let n = y.normalize().raw();
                [0x1000, 0, 0, n[0], n[1], n[2], 0, n[2].wrapping_neg(), n[1]]
            } else {
                // L'axe Y n'a ni hauteur ni profondeur : on part de l'axe Z.
                let n = row(view, 2).normalize().raw();
                [0x1000, 0, 0, 0, n[2], n[1].wrapping_neg(), n[0], n[1], n[2]]
            }
        }
    }
}

/// Joue un panneau sur la puce `ge`, la caméra `camera` (4 × 3, celle du bloc global,
/// `g_nnsGlbCamera`) étant multipliée dans la matrice de projection (`GlbFlushP`).
///
/// Laisse la puce en mode 2 (position et directions), comme le jeu.
pub fn face_camera(ge: &mut GeometryEngine, kind: Billboard, camera: &[i32; 12]) {
    // 1. Relire la matrice de position : la projection mise de côté, remplacée par
    //    l'identité ; la matrice de découpe vaut alors exactement la position.
    ge.set_mode(0);
    ge.push();
    ge.identity();
    let position = ge.clip();
    // 2. Dans le repère de la caméra : V = position × caméra (`mult_4x4` fait `self = s ×
    //    self` : on part de la caméra et on multiplie par la position à gauche).
    let mut view = Matrix44::from_4x3(camera);
    view.mult_4x4(&position.0);
    // 3. La place et la longueur des trois axes.
    let place = [view.0[12], view.0[13], view.0[14]];
    let lengths = [0, 1, 2].map(|i| row(&view, i).length().raw());
    let r = rotation(kind, &view);
    // 4. Le renvoi à la puce. Une caméra dégénérée (jamais vue) laisserait au jeu une
    //    inverse ancienne : nous prenons la matrice nulle `[HYPOTHÈSE, hors d'atteinte : caméra dégénérée jamais vue]`.
    let inverse = inverse_4x3(camera).unwrap_or([0; 12]);
    ge.pop(1);
    ge.set_mode(2);
    ge.load_4x3(&inverse);
    ge.mult_4x3(&[
        r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], r[8], place[0], place[1], place[2],
    ]);
    ge.scale(lengths);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::look_at;

    const IDENTITY: [i32; 12] = [0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0x1000, 0, 0, 0];

    #[test]
    fn the_inverse_of_the_identity_is_the_identity() {
        assert_eq!(inverse_4x3(&IDENTITY), Some(IDENTITY));
    }

    #[test]
    fn a_flat_matrix_has_no_inverse() {
        let mut flat = IDENTITY;
        flat[4] = 0;
        assert_eq!(inverse_4x3(&flat), None);
    }

    #[test]
    fn the_inverse_undoes_a_camera() {
        // Caméra quelconque : caméra × inverse ≈ identité (à quelques traits près).
        let eye = Vec3::from_raw([0x3000, 0x8000, -0x14000]);
        let camera = look_at(eye, Vec3::from_raw([0, 0x1000, 0]), Vec3::from_raw([0; 3]));
        let inverse = inverse_4x3(&camera).unwrap();
        let mut product = Matrix44::from_4x3(&inverse);
        product.mult_4x3(&camera);
        for (got, want) in product.0.iter().zip(Matrix44::IDENTITY.0) {
            assert!((got - want).abs() <= 8, "{:?}", product.0);
        }
    }

    #[test]
    fn a_full_billboard_keeps_place_and_size_but_faces_the_screen() {
        // Un objet tourné, agrandi 2 fois, placé loin : après le panneau, position × caméra
        // n'a plus de rotation (diagonale ≈ 2, le reste ≈ 0) et la même place.
        let eye = Vec3::from_raw([0x3000, 0x8000, -0x14000]);
        let camera = look_at(eye, Vec3::from_raw([0, 0x1000, 0]), Vec3::from_raw([0; 3]));
        let mut ge = GeometryEngine::default();
        ge.set_mode(2);
        ge.identity();
        // Rotation d'un quart de tour autour de Z, place (1, 2, 3), échelle 2.
        ge.mult_4x3(&[
            0, 0x1000, 0, -0x1000, 0, 0, 0, 0, 0x1000, 0x1000, 0x2000, 0x3000,
        ]);
        ge.scale([0x2000; 3]);
        let mut before = Matrix44::from_4x3(&camera);
        before.mult_4x4(&ge.position.0);
        face_camera(&mut ge, Billboard::Full, &camera);
        let mut after = Matrix44::from_4x3(&camera);
        after.mult_4x4(&ge.position.0);
        for i in 0..3 {
            for j in 0..3 {
                let want = if i == j { 0x2000 } else { 0 };
                assert!((after.0[4 * i + j] - want).abs() <= 16, "{:?}", after.0);
            }
        }
        for j in 0..3 {
            assert!((after.0[12 + j] - before.0[12 + j]).abs() <= 16);
        }
        assert_eq!(ge.mode, crate::geometry::MatrixMode::PositionVector);
    }
}
