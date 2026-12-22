//! La contrainte des membres de *POSE* (M6-c0, lot f, EXP-074) : `PoseJointConstrain`
//! (`0x020FE81C`) et `PoseJointLimitSolve` (`0x020FE1A0`) ; fiche
//! `docs/re/systems/garage-diorama.md`.
//!
//! Image : contre chaque épaule et chaque hanche, une petite planche invisible tient lieu de
//! corps. À chaque tour du geste, un fil est tendu de l'épaule vers le coude : s'il perce la
//! planche, le bras entrerait dans le corps. Le jeu cherche alors, en quatre essais, un angle
//! entre la dernière bonne pose et celle demandée, puis couche le bras contre la planche.

use super::pose_edit::{Grab, dot, normalize, rot_x, rot_z, sub};
use super::pose_robo::{PoseRobo, concat33, mult_vec33, rot_axis, rotation_of};
use super::skeleton::{IDENTITY, Joint, PARENTS, concat43, scale_rows};
use crate::collision::{Triangle, mult_vec43, ray_pick_shape};
use hadron_fx::billboard::inverse_4x3;
use hadron_fx::{Angle, Fx32, Vec3};

/// Une rotule (`model_hi/ball_jnt/Jnt…`, `0x114` octets dans le jeu) : sa matrice au repos dans
/// le repère du parent (`+0x60`), son demi-quart de tour (`+0x90` : ± 45° aux jambes), et sa
/// planche.
///
/// Les jambes ont une seconde planche, que le jeu n'essaie **jamais** : le rappel du premier
/// carré laisse levé le drapeau qui fait sauter le suivant `[CRA][CONFIRMÉ EXP-074 : relevé
/// tmp_ray, un seul carré par essai]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Socket {
    pub rest: [i32; 12],
    pub turn: [i32; 12],
    /// La planche dans le repère de la rotule ; la même matrice sans l'échelle (celle des
    /// vecteurs de la puce), pour la normale.
    pub matrix: [i32; 12],
    pub rotation: [i32; 9],
    pub triangles: Vec<Triangle>,
}

/// L'épaule ou la hanche de chaque rotule : bras gauche, bras droit, jambe gauche, jambe droite.
pub const SOCKET_JOINTS: [usize; 4] = [5, 8, 14, 17];

/// La longueur du fil : 1 000,0 fois la direction (`0x0202EA78`).
const REACH: i32 = 0x3E_8000;
/// Sous ce produit (0,34), la planche est dans l'axe de la charnière : rien à chercher.
const HINGE: i32 = 0x579;

impl Socket {
    /// `0x0202EA78` : le fil `from` → `from + 1000 · dir` contre la planche ; sa normale si le fil
    /// la perce.
    fn hit(&self, from: [i32; 3], dir: [i32; 3]) -> Option<[i32; 3]> {
        let near = Vec3::from_raw(from);
        let far = Vec3::mul_add(Fx32::from_raw(REACH), Vec3::from_raw(dir), near);
        let (_, _, normal) = ray_pick_shape(&self.matrix, &self.triangles, near, far)?;
        Some(mult_vec33(normal.raw(), &self.rotation))
    }
}

impl PoseRobo {
    /// `0x020FEA80` : les rotules `which` reposées sur leur parent (la poitrine ou les hanches).
    pub fn update_sockets(&mut self, sockets: &[Socket; 4], which: std::ops::Range<usize>) {
        for k in which {
            let parent = PARENTS[SOCKET_JOINTS[k]].unwrap_or(0);
            let m = concat43(&sockets[k].rest, &self.bones[parent].draw);
            self.sockets[k] = concat43(&sockets[k].turn, &m);
        }
    }

    /// `0x020FE990` : l'articulation `joint` tournée de `rot` ; sa place et le vecteur (non
    /// normalisé) vers l'os suivant.
    fn limb(&self, joint: usize, rot: &[i32; 9]) -> ([i32; 3], [i32; 3]) {
        let step = |j: &Joint, rot: Option<&[i32; 9]>, m: &[i32; 12]| {
            let mut m = concat43(&j.local, m);
            if let Some(r) = rot {
                let mut full = IDENTITY;
                full[..9].copy_from_slice(r);
                m = concat43(&full, &m);
            }
            scale_rows(&m, j.scale)
        };
        let place = |m: &[i32; 12]| [m[9], m[10], m[11]];
        let parent = PARENTS[joint].unwrap_or(0);
        let m = step(&self.rest[joint], Some(rot), &self.bones[parent].draw);
        // La rotation de l'os suivant ne change pas sa propre place.
        let next = step(&self.rest[joint + 1], None, &m);
        (place(&m), sub(place(&next), place(&m)))
    }

    /// `PoseJointConstrain`, après un mouvement à contraindre : rend vrai si le geste repart de
    /// la dernière bonne pose (réponse 4).
    pub fn constrain(&mut self, sockets: &[Socket; 4], g: &Grab) -> bool {
        let Some(k) = usize::try_from(g.limb).ok().filter(|&k| k < 4) else {
            return false;
        };
        let Some(inv) = inverse_4x3(&self.sockets[k]) else {
            return false;
        };
        let inv_rot = rotation_of(&inv);
        let b = self.bones[g.joint];
        let (_, d) = self.limb(g.joint, &b.rot);
        let dir = mult_vec33(normalize(d), &inv_rot);
        let Some(normal) = sockets[k].hit([0; 3], dir) else {
            // Rien de percé : la pose du moment est la dernière bonne.
            let b = &mut self.bones[g.joint];
            (b.good_rot, b.good_angles) = (b.rot, b.angles);
            return false;
        };
        // La charnière du geste : l'axe x (poignées 4, 14, 24, 34) ou l'axe z (5, 15, 25, 35).
        let around_x = g.handle % 10 == 4;
        let axis = b.axes[if around_x { 0 } else { 2 }];
        if dot(axis, normal).wrapping_abs() < HINGE {
            let b = &mut self.bones[g.joint];
            (b.rot, b.angles) = (b.good_rot, b.good_angles);
            return true;
        }
        let a = if around_x { 0 } else { 2 };
        let delta = i32::from(b.angles[a].wrapping_sub(b.good_angles[a]) as i16);
        let mut best = b.good_rot;
        if delta.abs() > 4 {
            let mut angle = (delta / 2) as i16;
            for i in 0..4 {
                let turned = if around_x {
                    rot_x(angle as u16)
                } else {
                    rot_z(angle as u16)
                };
                let turned = concat33(&turned, &b.good_rot);
                let (p, d) = self.limb(g.joint, &turned);
                let from = mult_vec43(Vec3::from_raw(p), inv).raw();
                let blocked = sockets[k].hit(from, mult_vec33(d, &inv_rot)).is_some();
                let part = (delta / (4 << i)) as i16;
                // Percée, la recherche du jeu repart de la part seule (et non de `angle − part`).
                angle = if blocked {
                    part
                } else {
                    best = turned;
                    angle.wrapping_add(part)
                };
            }
        }
        // Le bras couché contre la planche : l'écart restant, autour de la normale.
        let (_, d) = self.limb(g.joint, &best);
        let now = mult_vec33(d, &inv_rot);
        let mut axis = mult_vec43(Vec3::from_raw(normal), sockets[k].turn).raw();
        let around = |v: [i32; 3]| {
            Angle::atan2(Fx32::from_raw(v[1]), Fx32::from_raw(v[2].wrapping_neg())).raw()
        };
        let rest = around(dir).wrapping_sub(around(now));
        if (rest as i16).unsigned_abs() > 4 {
            if matches!(k, 1 | 3) {
                axis = axis.map(i32::wrapping_neg);
            }
            best = concat33(&best, &rot_axis(axis, rest));
        }
        self.bones[g.joint].rot = best;
        false
    }
}
