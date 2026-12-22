//! Les os du Robo pendant *Pose Robo* (EXP-067, Garage, G6 partie c) : ce que l'éditeur de pose
//! lit et écrit dans chacun des 20 nœuds (`HiRoboJoint`, `0x1F0` octets dès `HiRobo + 0x6C`).
//!
//! Image : chaque os garde deux états, celui qu'on est en train de plier (rotation, angles,
//! matrice de dessin) et celui du départ du geste (la copie faite au dernier lâcher du stylet).
//! Plier ne touche que le premier ; lâcher recopie le premier dans le second.

use super::skeleton::{IDENTITY, Joint, draw_matrices};
use hadron_fx::{Angle, Matrix33, Vec3};

/// Un os pendant la pose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bone {
    /// Les drapeaux (`+0`) : bit 0, l'os existe.
    pub flags: u32,
    /// La rotation de la pose (`+0x8C`) et ses angles (`+0xB0` : x, y, et deux autres).
    pub rot: [i32; 9],
    pub angles: [u16; 4],
    /// La matrice de dessin (`+0xB8`).
    pub draw: [i32; 12],
    /// Le départ du geste : rotation (`+0xE8`), angles (`+0x10C`), matrice de dessin (`+0x114`).
    pub base_rot: [i32; 9],
    pub base_angles: [u16; 4],
    pub base_draw: [i32; 12],
    /// La dernière pose que la contrainte a acceptée (`+0x17C`, `+0x1A0`).
    pub good_rot: [i32; 9],
    pub good_angles: [u16; 4],
    /// Les trois axes de la rotation de dessin, normalisés (`+0x1A8`, `RoboJointAxesUpdate`).
    pub axes: [[i32; 3]; 3],
}

/// Le Robo de la pose : ses os au repos (le modèle), ses 20 os, sa matrice de placement
/// (`+0x275C`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseRobo {
    pub rest: [Joint; 20],
    pub bones: [Bone; 20],
    pub placement: [i32; 12],
    /// Les matrices des quatre rotules ([`super::pose_limit`]).
    pub sockets: [[i32; 12]; 4],
}

/// `MTX_MultVec33` : le vecteur ligne `v` fois la matrice `m`, chaque somme décalée une fois.
pub fn mult_vec33(v: [i32; 3], m: &[i32; 9]) -> [i32; 3] {
    std::array::from_fn(|j| {
        let s = i64::from(v[0]) * i64::from(m[j])
            + i64::from(v[1]) * i64::from(m[3 + j])
            + i64::from(v[2]) * i64::from(m[6 + j]);
        (s >> 12) as i32
    })
}

/// `CopyBaseRotation` : la partie 3 × 3 d'une matrice 4 × 3.
pub fn rotation_of(m: &[i32; 12]) -> [i32; 9] {
    std::array::from_fn(|k| m[k])
}

/// `MTX_RotAxis33` d'un angle de 16 bits (table des sinus).
pub fn rot_axis(axis: [i32; 3], angle: u16) -> [i32; 9] {
    let a = Angle::from_raw(angle);
    Matrix33::rot_axis(Vec3::from_raw(axis), a.sin(), a.cos()).0
}

/// `MTX_Concat33`.
pub fn concat33(a: &[i32; 9], b: &[i32; 9]) -> [i32; 9] {
    Matrix33(*a).concat(Matrix33(*b)).0
}

impl PoseRobo {
    /// Le Robo tel que la fiche d'équipement le pose : pour chaque os, la rotation et les 4
    /// angles rangés (`LoadoutRecordStoreSection`, section 4) ; `exists` : les os du modèle.
    pub fn new(rest: [Joint; 20], pose: &[([i32; 9], [u16; 4]); 20], exists: [bool; 20]) -> Self {
        // Les axes de départ (à l'entrée du Garage) : les lignes de la rotation de la pose,
        // normalisées `[CRA][CONFIRMÉ EXP-067 G6 c : os relevés à l'entrée]`.
        let bones = std::array::from_fn(|k| {
            let r = pose[k].0;
            Bone {
                flags: u32::from(exists[k]),
                rot: r,
                angles: pose[k].1,
                axes: std::array::from_fn(|i| {
                    Vec3::from_raw([r[3 * i], r[3 * i + 1], r[3 * i + 2]])
                        .normalize()
                        .raw()
                }),
                ..Bone::default()
            }
        });
        let mut robo = Self {
            rest,
            bones,
            placement: IDENTITY,
            sockets: [IDENTITY; 4],
        };
        robo.update_draw();
        robo.commit();
        robo
    }

    /// `EndRoboJointsUpdateDrawMtx` : les matrices de dessin depuis les rotations.
    pub fn update_draw(&mut self) {
        let rots = std::array::from_fn(|k| self.bones[k].rot);
        let draw = draw_matrices(&self.rest, &rots, &self.placement);
        for (b, d) in self.bones.iter_mut().zip(draw) {
            b.draw = d;
        }
    }

    /// `RoboJointAxesUpdate` : pour chaque os qui existe, ses trois axes, les lignes de sa
    /// rotation de dessin, normalisées.
    pub fn update_axes(&mut self) {
        for b in self.bones.iter_mut().filter(|b| b.flags & 1 != 0) {
            let r = rotation_of(&b.draw);
            for (k, axis) in b.axes.iter_mut().enumerate() {
                let mut e = [0; 3];
                e[k] = 0x1000;
                *axis = Vec3::from_raw(mult_vec33(e, &r)).normalize().raw();
            }
        }
    }

    /// `RoboJointPoseCommit` : pour chaque os qui existe, la pose courante devient le départ
    /// du geste.
    pub fn commit(&mut self) {
        for b in self.bones.iter_mut().filter(|b| b.flags & 1 != 0) {
            b.base_draw = b.draw;
            b.base_rot = b.rot;
            b.base_angles = b.angles;
            b.good_rot = b.rot;
            b.good_angles = b.angles;
        }
    }

    /// `RoboTurnByDrag` (*TURN*) : le stylet a bougé de `(dx, dy)` depuis le toucher (au moins
    /// 2 pixels) ; l'os de base tourne de `0xA0` par pixel autour des axes vertical et
    /// horizontal de la caméra (lignes de son inverse `inv_camera`), depuis son départ.
    pub fn turn(&mut self, dx: i32, dy: i32, inv_camera: &[i32; 12]) -> bool {
        if dx * dx + dy * dy < 4 {
            return false;
        }
        let b = &mut self.bones[0];
        let ax = (dx as i16).wrapping_mul(0xA0) as u16;
        let ay = (dy as i16).wrapping_mul(0xA0) as u16;
        b.angles[1] = b.base_angles[1].wrapping_add(ax);
        b.angles[0] = b.base_angles[0].wrapping_add(ay);
        let inv = rotation_of(inv_camera);
        let up = mult_vec33([0, 0x1000, 0], &inv);
        let side = mult_vec33([0x1000, 0, 0], &inv);
        let r = concat33(&rot_axis(up, ax), &rot_axis(side, ay));
        b.rot = concat33(&b.base_rot, &r);
        self.update_draw();
        true
    }
}
