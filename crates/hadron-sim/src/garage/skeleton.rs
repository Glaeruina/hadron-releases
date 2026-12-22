//! Le squelette du Robo des menus (`EndRoboJointsUpdateDrawMtx`, EXP-065, EXP-067) : 20 nœuds
//! enchaînés en 9 chaînes, chaque matrice de dessin composée en fx32 comme le jeu.
//!
//! Image : un mannequin articulé ; chaque os part de la matrice de son parent, s'y décale de sa
//! longueur au repos, tourne de sa pose, puis s'étire de son échelle.

/// Les 20 articulations, dans l'ordre des nœuds (`EndRoboFindBodyNodes`).
pub const JOINTS: [&str; 20] = [
    "jnt_base",
    "jnt_mizo",
    "jnt_mune",
    "jnt_kubi",
    "jnt_atama",
    "jnt_kataL",
    "jnt_hijiL",
    "jnt_teL",
    "jnt_kataR",
    "jnt_hijiR",
    "jnt_teR",
    "jnt_senaka",
    "jnt_heso",
    "jnt_kosi",
    "jnt_momoL",
    "jnt_hizaL",
    "jnt_kakatoL",
    "jnt_momoR",
    "jnt_hizaR",
    "jnt_kakatoR",
];

/// Le parent de chaque nœud (`EndRoboInitJointTree`).
pub const PARENTS: [Option<usize>; 20] = [
    None,
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(2),
    Some(5),
    Some(6),
    Some(2),
    Some(8),
    Some(9),
    Some(2),
    Some(0),
    Some(12),
    Some(13),
    Some(14),
    Some(15),
    Some(13),
    Some(17),
    Some(18),
];

/// Les 9 chaînes (premier et dernier nœud), dans l'ordre du calcul.
pub const CHAINS: [(usize, usize); 9] = [
    (0, 0),
    (1, 2),
    (3, 4),
    (5, 7),
    (8, 10),
    (11, 11),
    (12, 13),
    (14, 16),
    (17, 19),
];

/// `0x1000` : 1,0 en fx32.
pub const ONE: i32 = 0x1000;
pub const IDENTITY: [i32; 12] = [ONE, 0, 0, 0, ONE, 0, 0, 0, ONE, 0, 0, 0];

/// `MTX_Concat43(a, b)` : `a × b` (vecteurs en ligne : `a` s'applique d'abord), chaque terme
/// sommé sur 64 bits puis décalé de 12 ; la translation de `b` entre avant le décalage.
pub fn concat43(a: &[i32; 12], b: &[i32; 12]) -> [i32; 12] {
    let mut out = [0; 12];
    for r in 0..4 {
        for c in 0..3 {
            let mut s: i64 = (0..3)
                .map(|k| i64::from(a[3 * r + k]) * i64::from(b[3 * k + c]))
                .sum();
            if r == 3 {
                s += i64::from(b[9 + c]) << 12;
            }
            out[3 * r + c] = (s >> 12) as i32;
        }
    }
    out
}

/// `MTX_ScaleApply43` : les trois lignes de la rotation multipliées par x, y, z (`>> 12`), la
/// translation gardée.
pub fn scale_rows(m: &[i32; 12], s: [i32; 3]) -> [i32; 12] {
    let mut out = *m;
    for (r, f) in s.iter().enumerate() {
        for c in 0..3 {
            out[3 * r + c] = ((i64::from(m[3 * r + c]) * i64::from(*f)) >> 12) as i32;
        }
    }
    out
}

/// Un nœud au repos : sa matrice locale, son échelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joint {
    pub local: [i32; 12],
    pub scale: [i32; 3],
}

/// Les matrices de dessin des 20 nœuds (`+0xB8`) depuis la matrice de placement `placement`.
pub fn draw_matrices(
    joints: &[Joint; 20],
    rotations: &[[i32; 9]; 20],
    placement: &[i32; 12],
) -> [[i32; 12]; 20] {
    let mut out = [IDENTITY; 20];
    for (first, last) in CHAINS {
        let mut m = match PARENTS[first] {
            Some(p) => out[p],
            None => *placement,
        };
        for k in first..=last {
            let mut rotation = IDENTITY;
            rotation[..9].copy_from_slice(&rotations[k]);
            m = concat43(&joints[k].local, &m);
            m = concat43(&rotation, &m);
            m = scale_rows(&m, joints[k].scale);
            out[k] = m;
        }
    }
    out
}
