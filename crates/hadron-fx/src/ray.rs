//! Le rayon sous le stylet, au bit près (`HubViewTouchRay`, `ScrPosToWorldLine`, EXP-067 G6).
//!
//! Image : on remonte du point touché sur l'écran jusqu'au monde, en défaisant la caméra et la
//! perspective ; on obtient un segment qui va du plan proche au plan lointain. Le jeu fait tout
//! en fx32, avec deux divisions par le diviseur matériel ; on refait les mêmes arrondis, parce
//! que le point visé finit dans la pose du Robo, donc dans la sauvegarde.

use crate::billboard::inverse_4x3;
use crate::hardware::div_trunc;
use crate::view::{Lens, look_at, perspective_w};
use crate::{Fx32, Vec3};

/// `FX_InvFx64c`, `FX_InvAsync` puis `FX_GetDivResultFx64` : `2⁴⁴ / x` sur 64 bits (le
/// diviseur matériel, arrondi vers zéro ; par 0 : la valeur du matériel).
fn inv64(x: i32) -> i64 {
    div_trunc(0x1000_i64 << 32, i64::from(x))
}

/// `v × r` (un fx32 fois un inverse 64 bits) : la partie haute arrondie sur le bit 31.
fn mul_inv64(v: i32, r: i64) -> i32 {
    ((i128::from(v) * i128::from(r) + (1 << 31)) >> 32) as i32
}

/// `(a × b) >> 12` sur 64 bits, tronqué vers −∞.
fn mul12(a: i32, b: i32) -> i32 {
    ((i64::from(a) * i64::from(b)) >> 12) as i32
}

/// `MTX_Inverse44` (`0x020A32BC`) : l'inverse par pivot de Gauss ; `None` si une colonne n'a
/// plus de pivot. Le pivot est la plus grande valeur absolue de la colonne (la première à
/// égalité) ; sa ligne est multipliée par l'inverse 64 bits du pivot ; les autres lignes en
/// retranchent leur multiple.
pub fn inverse_4x4(src: &[i32; 16]) -> Option<[i32; 16]> {
    let mut t = *src;
    let mut inv = [0i32; 16];
    for k in 0..4 {
        inv[5 * k] = 0x1000;
    }
    for i in 0..4 {
        let mut best = 0;
        let mut p = i;
        for j in i..4 {
            let v = t[4 * j + i].wrapping_abs();
            if best < v {
                p = j;
                best = v;
            }
        }
        if best == 0 {
            return None;
        }
        if p != i {
            for k in 0..4 {
                t.swap(4 * i + k, 4 * p + k);
                inv.swap(4 * i + k, 4 * p + k);
            }
        }
        let r = inv64(t[5 * i]);
        for k in 0..4 {
            t[4 * i + k] = mul_inv64(t[4 * i + k], r);
            inv[4 * i + k] = mul_inv64(inv[4 * i + k], r);
        }
        for j in (0..4).filter(|&j| j != i) {
            let f = t[4 * j + i];
            for k in 0..4 {
                t[4 * j + k] = t[4 * j + k].wrapping_sub(mul12(t[4 * i + k], f));
                inv[4 * j + k] = inv[4 * j + k].wrapping_sub(mul12(inv[4 * i + k], f));
            }
        }
    }
    Some(inv)
}

/// `MTX_Concat44` : `a × b`, chaque case sommée sur 64 bits puis décalée une fois.
pub fn concat_4x4(a: &[i32; 16], b: &[i32; 16]) -> [i32; 16] {
    std::array::from_fn(|n| {
        let (i, j) = (n / 4, n % 4);
        let s: i64 = (0..4)
            .map(|k| i64::from(a[4 * i + k]) * i64::from(b[4 * k + j]))
            .sum();
        (s >> 12) as i32
    })
}

/// `MTX_Copy43To44` : la 4e colonne (0, 0, 0, 1).
pub fn copy_4x3_to_4x4(m: &[i32; 12]) -> [i32; 16] {
    let mut out = [0; 16];
    for r in 0..4 {
        out[4 * r..4 * r + 3].copy_from_slice(&m[3 * r..3 * r + 3]);
    }
    out[15] = 0x1000;
    out
}

/// `ScrPosToWorldLine` (`0x020A658C`) : le point `(x, y)` de la fenêtre `(x0, y0, x1, y1)`
/// changé en points proche et lointain du monde par `inv_vp` (inverse de la caméra puis de la
/// projection) ; faux si le point sort de la fenêtre (les points sont calculés quand même).
pub fn scr_pos_to_world_line(
    x: i32,
    y: i32,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    m: &[i32; 16],
) -> (bool, [i32; 3], [i32; 3]) {
    let sx = Fx32::from_raw((x - x0) << 12)
        .div(Fx32::from_raw((x1 - x0) << 12))
        .raw();
    let sy = Fx32::from_raw((y + y0 - 0xBF) << 12)
        .div(Fx32::from_raw((y1 - y0) * -0x1000))
        .raw();
    let inside = !(sx < 0 || sy < 0 || sx > 0x1000 || sy > 0x1000);
    let nx = (sx - 0x800) * 2;
    let ny = (sy - 0x800) * 2;
    let row = |a: usize, b: usize, c: usize| {
        m[c].wrapping_add(
            ((i64::from(m[a]) * i64::from(nx) + i64::from(ny) * i64::from(m[b])) >> 12) as i32,
        )
    };
    let w = row(3, 7, 15);
    let px = row(0, 4, 12);
    let py = row(1, 5, 13);
    let pz = row(2, 6, 14);
    let rn = inv64(w.wrapping_sub(m[11]));
    let near = [
        mul_inv64(px.wrapping_sub(m[8]), rn),
        mul_inv64(py.wrapping_sub(m[9]), rn),
        mul_inv64(pz.wrapping_sub(m[10]), rn),
    ];
    let rf = inv64(w.wrapping_add(m[11]));
    let far = [
        mul_inv64(px.wrapping_add(m[8]), rf),
        mul_inv64(py.wrapping_add(m[9]), rf),
        mul_inv64(pz.wrapping_add(m[10]), rf),
    ];
    (inside, near, far)
}

/// La perspective de `HubViewTouchRay` : 30° (`0x424`, `0xF74`), 4/3 (`0x1555`), près 1,0,
/// loin 100,0, échelle W 2,0.
const TOUCH_LENS: Lens = Lens {
    sin: Fx32::from_raw(0x424),
    cos: Fx32::from_raw(0xF74),
    aspect: Fx32::from_raw(0x1555),
    near: Fx32::from_raw(0x1000),
    far: Fx32::from_raw(0x64000),
};

/// `HubViewTouchRay` (`0x0204FC7C`) : le point `(x, y)` de l'écran du bas vu par la caméra
/// (`eye`, `up`, `target`) : les points proche et lointain et la direction normalisée ; `None`
/// hors de la fenêtre (0, 0, 255, 191).
pub fn touch_ray(
    x: i32,
    y: i32,
    eye: [i32; 3],
    up: [i32; 3],
    target: [i32; 3],
) -> Option<([i32; 3], [i32; 3], [i32; 3])> {
    let proj = perspective_w(&TOUCH_LENS, Fx32::from_raw(0x2000));
    let camera = look_at(
        Vec3::from_raw(eye),
        Vec3::from_raw(up),
        Vec3::from_raw(target),
    );
    let inv_cam = copy_4x3_to_4x4(&inverse_4x3(&camera)?);
    let inv_vp = concat_4x4(&inverse_4x4(&proj)?, &inv_cam);
    let (inside, near, far) = scr_pos_to_world_line(x, y, (0, 0, 255, 191), &inv_vp);
    if !inside {
        return None;
    }
    let d = Vec3::from_raw([far[0] - near[0], far[1] - near[1], far[2] - near[2]]);
    Some((near, far, d.normalize().raw()))
}
