//! Le glissé des pièces dans *Pose Robo* (EXP-067, Garage, G6 partie c) : la saisie d'un os
//! (`0x020E9858`), le point visé sous le stylet (tables `0x02115A68`), le mouvement de l'os
//! (tables `0x021159B4`) ; fiche `docs/re/systems/garage-diorama.md`.
//!
//! Image : on attrape un membre du mannequin et on le tire. Le jeu choisit selon l'os touché et
//! la façon dont on le voit une « poignée » : quel os tourne, autour de quel axe, et sur quel
//! plan on lit le stylet. Chaque tour, le point du stylet sur ce plan donne un angle.

use super::pose_robo::{Bone, PoseRobo, concat33, mult_vec33, rotation_of};
use hadron_fx::{Angle, Fx32, Matrix33, Vec3};

/// La caméra d'un geste (copiée à la saisie, `+0x68`) : œil, haut, point visé.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureCam {
    pub eye: [i32; 3],
    pub up: [i32; 3],
    pub target: [i32; 3],
}

impl GestureCam {
    /// La rotation de la matrice de la caméra (`g_nnsGlbCamera`, `MTX_LookAt`).
    pub fn rotation(&self) -> [i32; 9] {
        let m = hadron_fx::view::look_at(
            Vec3::from_raw(self.eye),
            Vec3::from_raw(self.up),
            Vec3::from_raw(self.target),
        );
        std::array::from_fn(|k| m[k])
    }
}

/// Un geste en cours (`GaragePose` : `+4` la poignée, `+0x30` l'os, `+0x38` le point saisi,
/// `+0x44` le point visé, `+0x50` le point du plan, `+0x5C` sa normale, `+0x13C` le membre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grab {
    pub handle: usize,
    pub joint: usize,
    pub grabbed: [i32; 3],
    pub aim: [i32; 3],
    pub plane: [i32; 3],
    pub normal: [i32; 3],
    /// Le membre (0 à 3 : bras gauche, bras droit, jambe gauche, jambe droite) qui a une
    /// contrainte, sinon `0x7FFF`.
    pub limb: i32,
    pub cam: GestureCam,
    /// Le tour sauté après la saisie (`+0x148`).
    pub wait: i32,
}

/// Ce que fait un mouvement d'os : rien (0), tourné sans contrainte (1), tourné et à
/// contraindre (2).
pub type Moved = i32;

/// `MTX_RotX33`, `MTX_RotY33` d'un angle de 16 bits (table des sinus).
pub(super) fn rot_x(angle: u16) -> [i32; 9] {
    let a = Angle::from_raw(angle);
    Matrix33::rot_x(a.sin(), a.cos()).0
}
pub(super) fn rot_z(angle: u16) -> [i32; 9] {
    let a = Angle::from_raw(angle);
    Matrix33::rot_z(a.sin(), a.cos()).0
}
fn rot_y(angle: u16) -> [i32; 9] {
    let a = Angle::from_raw(angle);
    Matrix33::rot_y(a.sin(), a.cos()).0
}

pub(super) fn sub(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn dot(a: [i32; 3], b: [i32; 3]) -> i32 {
    Vec3::from_raw(a).dot(Vec3::from_raw(b)).raw()
}

pub(super) fn normalize(a: [i32; 3]) -> [i32; 3] {
    Vec3::from_raw(a).normalize().raw()
}

/// Le départ du geste de l'os : l'origine (translation de `+0x114`).
fn origin(b: &Bone) -> [i32; 3] {
    [b.base_draw[9], b.base_draw[10], b.base_draw[11]]
}

/// `PoseJointYawToward` (`0x02108988`) : vus par la caméra (z mis à 0), le déplacement du
/// stylet projeté sur l'axe de l'os (tourné de −90° autour de Z si `quarter`) donne l'angle y.
pub fn move_yaw(
    b: &mut Bone,
    axis: [i32; 3],
    quarter: bool,
    grab: [i32; 3],
    aim: [i32; 3],
    r: &[i32; 9],
) -> Moved {
    let mut a = mult_vec33(axis, r);
    if quarter {
        a = mult_vec33(a, &Matrix33::rot_z(Fx32::from_raw(-0x1000), Fx32::ZERO).0);
    }
    let p0 = origin(b);
    let mut d1 = mult_vec33(sub(grab, p0), r);
    let mut d2 = mult_vec33(sub(aim, p0), r);
    d1[2] = 0;
    d2[2] = 0;
    if d2[0] == 0 && d2[1] == 0 {
        return 0;
    }
    let d = sub(d2, d1);
    let v = dot(d, a);
    if v == 0 {
        return 0;
    }
    let angle = v as u16;
    b.angles[1] = b.base_angles[1].wrapping_add(angle);
    b.rot = concat33(&rot_y(angle), &b.base_rot);
    1
}

/// `0x02108408` (bras : poignées 7 à 11, 17 à 21) : vu par la caméra, l'axe (z mis à 0,
/// normalisé) et le déplacement donnent `−v`, borné à ±`0x8000` ; l'angle x (départ + `−v`)
/// ne s'arrête pas entre `0x1000` et `0x8E39` : il y est ramené du côté d'où il vient.
pub fn move_arm(
    b: &mut Bone,
    axis: [i32; 3],
    grab: [i32; 3],
    aim: [i32; 3],
    r: &[i32; 9],
) -> Moved {
    let mut a = mult_vec33(axis, r);
    a[2] = 0;
    if a[0] == 0 && a[1] == 0 {
        return 0;
    }
    let p0 = origin(b);
    let d1 = mult_vec33(sub(grab, p0), r);
    let d2 = mult_vec33(sub(aim, p0), r);
    if d2 == [0; 3] {
        return 0;
    }
    let d = sub(d2, d1);
    let a = normalize(a);
    let v = dot(d, a).wrapping_neg();
    if v == 0 {
        return 0;
    }
    let up = v > 0;
    let v = v.clamp(-0x8000, 0x8000) as u16;
    let base = b.base_angles[0];
    let mut ang = v.wrapping_add(base);
    if ang > 0x1000 && ang < 0x8E39 {
        ang = if up { 0x1000 } else { 0x8E39 };
    }
    b.angles[0] = ang;
    let delta = ang.wrapping_sub(base);
    b.rot = concat33(&rot_x(delta), &b.base_rot);
    1
}

/// `0x021087B0` : l'axe z de l'os (`+0x1C0`) vu par la caméra (z mis à 0) ; le déplacement y
/// donne l'angle x (départ − v) ; à contraindre.
pub fn move_pitch(b: &mut Bone, grab: [i32; 3], aim: [i32; 3], r: &[i32; 9]) -> Moved {
    let mut a = mult_vec33(b.axes[2], r);
    a[2] = 0;
    if a[0] == 0 && a[1] == 0 {
        return 0;
    }
    let p0 = origin(b);
    let d1 = mult_vec33(sub(grab, p0), r);
    let d2 = mult_vec33(sub(aim, p0), r);
    let d = sub(d2, d1);
    if d == [0; 3] {
        return 0;
    }
    let a = normalize(a);
    let v = dot(d, a);
    let neg = v.wrapping_neg() as u16;
    b.angles[0] = b.base_angles[0].wrapping_add(neg);
    b.rot = concat33(&rot_x(neg), &b.base_rot);
    2
}

/// `0x02107DCC` (coudes et genoux : poignées 5, 15, 25, 35) : l'axe x de l'os vu par la
/// caméra (z mis à 0, normalisé) et le déplacement donnent l'angle z ; à contraindre.
pub fn move_roll(b: &mut Bone, grab: [i32; 3], aim: [i32; 3], r: &[i32; 9]) -> Moved {
    let mut a = mult_vec33(b.axes[0], r);
    a[2] = 0;
    if a[0] == 0 && a[1] == 0 {
        return 0;
    }
    let p0 = origin(b);
    let d1 = mult_vec33(sub(grab, p0), r);
    let d2 = mult_vec33(sub(aim, p0), r);
    let d = sub(d2, d1);
    if d == [0; 3] {
        return 0;
    }
    let angle = dot(d, normalize(a)) as u16;
    b.angles[2] = b.base_angles[2].wrapping_add(angle);
    b.rot = concat33(&rot_z(angle), &b.base_rot);
    2
}

/// `0x0210809C` (genoux et talons : poignées 27 à 31, 37 à 41) : vus par la caméra (z mis à
/// 0), l'axe (non normalisé) et le déplacement donnent `v`, borné à ±`0x8000` ; l'angle x
/// (départ + `v`) ne s'arrête pas entre `0x71C7` et `0xF000`.
pub fn move_leg(
    b: &mut Bone,
    axis: [i32; 3],
    grab: [i32; 3],
    aim: [i32; 3],
    r: &[i32; 9],
) -> Moved {
    let mut a = mult_vec33(axis, r);
    a[2] = 0;
    if a[0] == 0 && a[1] == 0 {
        return 0;
    }
    let p0 = origin(b);
    let mut d1 = mult_vec33(sub(grab, p0), r);
    let mut d2 = mult_vec33(sub(aim, p0), r);
    d1[2] = 0;
    d2[2] = 0;
    if d2[0] == 0 && d2[1] == 0 {
        return 0;
    }
    let v = dot(sub(d2, d1), a);
    if v == 0 {
        return 0;
    }
    let up = v > 0;
    let v = v.clamp(-0x8000, 0x8000) as u16;
    let base = b.base_angles[0];
    let mut ang = v.wrapping_add(base);
    if ang > 0x71C7 && ang < 0xF000 {
        ang = if up { 0x71C7 } else { 0xF000 };
    }
    b.angles[0] = ang;
    b.rot = concat33(&rot_x(ang.wrapping_sub(base)), &b.base_rot);
    1
}

/// `0x02108E54` (la poitrine, poignée 42) : les axes y et x du parent (le ventre, os 1) vus
/// par la caméra (z mis à 0), tournés de −90° et de +90° autour de Z s'ils ne sont pas trop
/// courts (carré d'au moins `0x10`) ; le déplacement tourne le parent en y, et la poitrine en
/// x, sans s'arrêter entre `0x71C7` et `0xC000` (ramené du côté d'où il vient).
pub fn move_chest(
    robo: &mut PoseRobo,
    joint: usize,
    grab: [i32; 3],
    aim: [i32; 3],
    r: &[i32; 9],
) -> Moved {
    let parent = super::skeleton::PARENTS[joint].unwrap_or(0);
    let quarter =
        |v: [i32; 3], s: i32| mult_vec33(v, &Matrix33::rot_z(Fx32::from_raw(s), Fx32::ZERO).0);
    let mut ay = mult_vec33(robo.bones[parent].axes[1], r);
    let mut ax = mult_vec33(robo.bones[parent].axes[0], r);
    ay[2] = 0;
    ax[2] = 0;
    let turn_y = dot(ay, ay) >= 0x10;
    if turn_y {
        ay = quarter(ay, -0x1000);
    }
    let turn_x = dot(ax, ax) >= 0x10;
    if turn_x {
        ax = quarter(ax, 0x1000);
    }
    if !turn_y && !turn_x {
        return 0;
    }
    let p0 = origin(&robo.bones[joint]);
    let d1 = mult_vec33(sub(grab, p0), r);
    let d2 = mult_vec33(sub(aim, p0), r);
    let d = sub(d2, d1);
    if d == [0; 3] {
        return 0;
    }
    if turn_y {
        let v = dot(d, normalize(ay)) as u16;
        let b = &mut robo.bones[parent];
        b.angles[1] = b.base_angles[1].wrapping_add(v);
        b.rot = concat33(&rot_y(v), &b.base_rot);
    }
    if turn_x {
        let v = dot(d, normalize(ax)).wrapping_neg();
        let up = v > 0;
        let v = v.clamp(-0x8000, 0x8000) as u16;
        let b = &mut robo.bones[joint];
        let base = b.base_angles[0];
        let mut ang = v.wrapping_add(base);
        if ang > 0x71C7 && ang < 0xC000 {
            ang = if up { 0x71C7 } else { 0xC000 };
        }
        b.angles[0] = ang;
        b.rot = concat33(&rot_x(ang.wrapping_sub(base)), &b.base_rot);
    }
    1
}

/// `0x02109198` (le cou, poignée 1) `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` : l'axe y du parent
/// et l'axe x du cou vus par la caméra (z mis à 0), tournés de −90° et de +90° autour de Z
/// s'ils ne sont pas trop courts (carré d'au moins `0x10`). Le déplacement donne l'angle y
/// (départ + v) et l'angle x (départ − v, borné à ±`0x8000`, sans s'arrêter entre `0x1555` et
/// `0xC71C` : ramené du côté d'où il vient) ; un axe trop court garde son angle courant. La
/// rotation est refaite depuis les deux angles : `RotX · RotY` sur la rotation de l'animation
/// de l'os (`+0x1C`), l'identité au Garage dans tous les films relevés.
pub fn move_neck(
    robo: &mut PoseRobo,
    joint: usize,
    grab: [i32; 3],
    aim: [i32; 3],
    r: &[i32; 9],
) -> Moved {
    let parent = super::skeleton::PARENTS[joint].unwrap_or(0);
    let quarter =
        |v: [i32; 3], s: i32| mult_vec33(v, &Matrix33::rot_z(Fx32::from_raw(s), Fx32::ZERO).0);
    let mut ay = mult_vec33(robo.bones[parent].axes[1], r);
    let mut ax = mult_vec33(robo.bones[joint].axes[0], r);
    ay[2] = 0;
    ax[2] = 0;
    let turn_y = dot(ay, ay) >= 0x10;
    if turn_y {
        ay = quarter(ay, -0x1000);
    }
    let turn_x = dot(ax, ax) >= 0x10;
    if turn_x {
        ax = quarter(ax, 0x1000);
    }
    if !turn_y && !turn_x {
        return 0;
    }
    let b = &mut robo.bones[joint];
    let p0 = origin(b);
    let d1 = mult_vec33(sub(grab, p0), r);
    let d2 = mult_vec33(sub(aim, p0), r);
    let d = sub(d2, d1);
    if d == [0; 3] {
        return 0;
    }
    if turn_y {
        b.angles[1] = b.base_angles[1].wrapping_add(dot(d, normalize(ay)) as u16);
    }
    if turn_x {
        let v = dot(d, normalize(ax));
        let up = v < 0;
        let u = v.wrapping_neg().clamp(-0x8000, 0x8000) as u16;
        let mut ang = u.wrapping_add(b.base_angles[0]);
        if ang > 0x1555 && ang < 0xC71C {
            ang = if up { 0x1555 } else { 0xC71C };
        }
        b.angles[0] = ang;
    }
    b.rot = concat33(&rot_x(b.angles[0]), &rot_y(b.angles[1]));
    1
}

/// `ProjectOnPlane` : où la demi-droite `(origine, direction)` perce le plan `(point,
/// normale)` ; `None` si elle lui est parallèle.
pub fn project_on_plane(o: [i32; 3], d: [i32; 3], p: [i32; 3], n: [i32; 3]) -> Option<[i32; 3]> {
    let num = dot(sub(p, o), n);
    let den = dot(d, n);
    if den == 0 {
        return None;
    }
    let t = Fx32::from_raw(num).div(Fx32::from_raw(den)).raw();
    let m = |c: i32| ((i64::from(c) * i64::from(t) + 0x800) >> 12) as i32;
    Some([o[0] + m(d[0]), o[1] + m(d[1]), o[2] + m(d[2])])
}

impl Grab {
    /// La table A : le point visé sous le stylet `(x, y)`, sur le plan face à la caméra
    /// (`PoseGrabOnViewPlane`) ou sur le plan de l'os (`PoseGrabOnJointPlane`, poignées 4 à 6,
    /// 14 à 16, 24 à 26, 34 à 36).
    pub fn aim_at(&mut self, x: i32, y: i32) -> bool {
        let Some((near, _, dir)) =
            hadron_fx::ray::touch_ray(x, y, self.cam.eye, self.cam.up, self.cam.target)
        else {
            return false;
        };
        let normal = if matches!(self.handle % 10, 4..=6) && (4..=36).contains(&self.handle) {
            self.normal
        } else {
            normalize(sub(self.cam.target, self.cam.eye))
        };
        match project_on_plane(near, dir, self.plane, normal) {
            Some(p) => {
                self.aim = p;
                true
            }
            None => false,
        }
    }

    /// La table B : le mouvement de l'os pour la poignée.
    pub fn move_joint(&self, robo: &mut PoseRobo) -> Moved {
        let r = self.cam.rotation();
        let j = self.joint;
        let parent = super::skeleton::PARENTS[j].unwrap_or(0);
        let axis_parent_y = robo.bones[parent].axes[1];
        let axis_y = robo.bones[j].axes[1];
        let axis_x = robo.bones[j].axes[0];
        let axis_z = robo.bones[j].axes[2];
        let neg = |v: [i32; 3]| {
            [
                v[0].wrapping_neg(),
                v[1].wrapping_neg(),
                v[2].wrapping_neg(),
            ]
        };
        let (g, a) = (self.grabbed, self.aim);
        match self.handle {
            1 => return move_neck(robo, j, g, a, &r),
            42 => return move_chest(robo, j, g, a, &r),
            _ => {}
        }
        let b = &mut robo.bones[j];
        match self.handle {
            2 | 12 | 22 | 32 => move_yaw(b, axis_y, true, g, a, &r),
            3 | 13 | 23 | 33 => move_yaw(b, axis_x, false, g, a, &r),
            4 | 14 | 24 | 34 => move_pitch(b, g, a, &r),
            5 | 15 | 25 | 35 => move_roll(b, g, a, &r),
            7 | 9 | 17 | 19 => move_arm(b, axis_parent_y, g, a, &r),
            8 | 18 => move_arm(b, neg(axis_y), g, a, &r),
            10 | 20 => move_arm(b, neg(axis_z), g, a, &r),
            11 | 21 => move_arm(b, axis_z, g, a, &r),
            27 | 29 | 37 | 39 => move_leg(b, axis_parent_y, g, a, &r),
            28 | 38 => move_leg(b, neg(axis_y), g, a, &r),
            30 | 40 => move_leg(b, axis_z, g, a, &r),
            31 | 41 => move_leg(b, neg(axis_z), g, a, &r),
            _ => 0,
        }
    }
}

/// Un membre : épaule (ou hanche), coude (ou genou), main (ou talon), la première de ses dix
/// poignées et son numéro de contrainte (`+0x13C`).
const LIMBS: [(usize, usize, usize, usize, i32); 4] = [
    (5, 6, 7, 2, 0),
    (8, 9, 10, 12, 1),
    (14, 15, 16, 22, 2),
    (17, 18, 19, 32, 3),
];

/// La pièce dont le modèle porte la lueur (`+0x15C`) : 0 corps, 1 gun, 2 bombe, 4 jambes.
pub fn glow_part(bone: usize) -> u8 {
    match bone {
        6 | 7 => 2,
        9 | 10 => 1,
        15 | 16 | 18 | 19 => 4,
        _ => 0,
    }
}

fn pos(b: &Bone) -> [i32; 3] {
    [b.draw[9], b.draw[10], b.draw[11]]
}

/// `0x020EA86C` : le genre d'une articulation vue par la caméra : 3 ou 2 si son axe y fait
/// face à la visée (produit scalaire d'au moins `0xC43`, ou sous `−0xC42`) ; sinon 0 ou 1 selon
/// l'angle de la visée dans le plan de l'os (`FX_Atan2(−z, x)`, dans les quarts de 0x2000 à
/// 0x6000 et de 0xA000 à 0xE000 : 1).
pub fn joint_kind(b: &Bone, cam: &GestureCam) -> u8 {
    let view = sub(cam.target, cam.eye);
    let f = dot(normalize(view), b.axes[1]);
    if f >= 0xC43 {
        return 3;
    }
    if f < -0xC42 {
        return 2;
    }
    let mut m = [0i32; 12];
    m[..9].copy_from_slice(&rotation_of(&b.draw));
    let Some(inv) = hadron_fx::billboard::inverse_4x3(&m) else {
        return 0;
    };
    let v = mult_vec33(view, &std::array::from_fn(|k| inv[k]));
    let a = Angle::atan2(Fx32::from_raw(v[2].wrapping_neg()), Fx32::from_raw(v[0])).raw();
    if a < 0x2000 || (0x6000..0xA000).contains(&a) || a >= 0xE000 {
        0
    } else {
        1
    }
}

/// La saisie (`0x020E9858`) : l'os touché `bone` au point `point`, vu par `cam` ; `None` si
/// l'os ne se saisit pas (bassin, tête, dos, ventre, hanches du corps).
pub fn grab(
    robo: &PoseRobo,
    bone: usize,
    point: [i32; 3],
    cam: GestureCam,
) -> Option<(Grab, usize)> {
    let bones = &robo.bones;
    let mk = |handle: usize,
              joint: usize,
              plane: [i32; 3],
              normal: [i32; 3],
              aim: [i32; 3],
              limb: i32| Grab {
        handle,
        joint,
        grabbed: point,
        aim,
        plane,
        normal,
        limb,
        cam,
        wait: 1,
    };
    const NONE: i32 = 0x7FFF;
    match bone {
        2 => Some((mk(42, 2, pos(&bones[2]), [0; 3], point, NONE), 2)),
        3 => Some((mk(1, 3, pos(&bones[3]), [0; 3], point, NONE), 3)),
        _ => {
            let &(s, e, h, base, limb) = LIMBS.iter().find(|l| [l.0, l.1, l.2].contains(&bone))?;
            let kind = |j: usize| joint_kind(&bones[j], &cam);
            let ps = pos(&bones[s]);
            let pe = pos(&bones[e]);
            if bone == s {
                let handle = if matches!(kind(s), 2 | 3) {
                    base + 1
                } else {
                    base
                };
                Some((mk(handle, s, ps, [0; 3], point, NONE), s))
            } else if bone == e {
                Some(match kind(e) {
                    1 => (mk(base + 3, s, ps, bones[e].axes[2], pe, limb), e),
                    2 => (mk(base + 8, e, pe, [0; 3], point, NONE), h),
                    3 => (mk(base + 9, e, pe, [0; 3], point, NONE), h),
                    _ => (mk(base + 2, s, ps, bones[s].axes[0], pe, limb), e),
                })
            } else {
                let handle = match kind(e) {
                    1 if matches!(kind(s), 2 | 3) => base + 6,
                    2 if matches!(kind(s), 2 | 3) => base + 8,
                    1 | 2 => base + 5,
                    3 => base + 9,
                    _ => base + 7,
                };
                Some((mk(handle, e, pe, [0; 3], point, NONE), h))
            }
        }
    }
}
