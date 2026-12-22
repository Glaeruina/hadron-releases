//! La pose spéciale de *Pose Robo* (M6-c0, lot f, EXP-074) : la transformation des neuf corps qui
//! en ont une (`GarageDelayedSpecialPose`, `0x0210C110`) ; fiche
//! `docs/re/systems/garage-diorama.md`.
//!
//! Image : la figurine se déplie en avion. Ses membres glissent d'abord de la pose réglée à la
//! main vers le début du film de la transformation (20 images), le film est joué, puis sa
//! dernière image tenue. Au second toucher, le film du retour, puis le glissement vers la pose
//! réglée, gardée de côté tout ce temps.

use super::pose_robo::PoseRobo;
use super::skeleton::ONE;
use crate::pose::{Clip, ROTATION_ZERO};
use hadron_fx::{Angle, Fx32};

/// La durée d'un glissement (`0x14` images).
const TWEEN: i32 = 20;

/// Les trois mouvements de la transformation (fiche `perform/body_motion_hi`, cases 8 à 10 : les
/// poses n° 9, 10 et 11) : l'aller, la tenue, le retour ; et l'os du modèle de chaque nœud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialClips {
    pub clips: [Clip; 3],
    pub bones: [Option<usize>; 20],
}

/// Le mouvement joué : l'aller, la tenue, le retour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Go,
    Hold,
    Back,
}

/// Un nœud qui glisse (`0x2C` octets dans le jeu) : l'angle entre les deux rotations, son sinus,
/// les deux quaternions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slerp {
    angle: u16,
    sin: i32,
    from: [i32; 4],
    to: [i32; 4],
}

/// Un glissement en cours (`HiRobo + 0x2BA0`) vers la transformation, ou au retour (`back`), et la
/// pose réglée à la main mise de côté (`+0x2BA4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tween {
    clock: i32,
    back: bool,
    bones: [Option<Slerp>; 20],
    saved: [[i32; 9]; 20],
}

/// Où en est la transformation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Special {
    tween: Option<Tween>,
    /// Le mouvement et son image (20.12) ; le corps est alors dessiné par lui, pas par la pose.
    pub motion: Option<(Stage, i32)>,
}

const fn round(v: i64) -> i32 {
    ((v + 0x800) >> 12) as i32
}

fn times(a: i32, b: i32) -> i32 {
    round(i64::from(a) * i64::from(b))
}

/// `0x0203299C` : une rotation en quaternion (x, y, z, w). Sans trace positive, le jeu écrit en w
/// une somme de plus (et non la différence attendue) : repris tel quel.
fn quaternion(m: &[i32; 9]) -> [i32; 4] {
    let fx = Fx32::from_raw;
    let half = |v: i32| fx(0x800).div(fx(v).sqrt()).raw();
    let trace = m[0] + m[4] + m[8] + ONE;
    if trace >= ONE {
        let k = half(trace);
        return [
            times(m[7] - m[5], k),
            times(m[2] - m[6], k),
            times(m[3] - m[1], k),
            fx(0x400).div(fx(k)).raw(),
        ];
    }
    let mut big = usize::from(m[4] > m[0]);
    if m[8] > m[4 * big] {
        big = 2;
    }
    let (a, b, c, d) = (m[3] + m[1], m[2] + m[6], m[5] + m[7], m[4 * big]);
    let side = d - (m[0] + m[4] + m[8] - d) + ONE;
    let k = half(side);
    let first = times(fx(side).sqrt().raw(), 0x800);
    let rest = match big {
        0 => [a, b, c],
        1 => [c, a, b],
        _ => [b, c, a],
    };
    [
        first,
        times(rest[0], k),
        times(rest[1], k),
        times(rest[2], k),
    ]
}

/// `QuatToMtx33` (`0x02032818`).
fn matrix([x, y, z, w]: [i32; 4]) -> [i32; 9] {
    let (xx, yy, zz) = (times(x, x), times(y, y), times(z, z));
    let (xy, xz, yz) = (times(x, y), times(x, z), times(y, z));
    let (xw, yw, zw) = (times(x, w), times(y, w), times(z, w));
    [
        ONE - 2 * (yy + zz),
        2 * (xy - zw),
        2 * (xz + yw),
        2 * (xy + zw),
        ONE - 2 * (xx + zz),
        2 * (yz - xw),
        2 * (xz - yw),
        2 * (yz + xw),
        ONE - 2 * (xx + yy),
    ]
}

impl Slerp {
    /// `0x0204F9BC` : `None` si les deux rotations sont les mêmes (sinus nul).
    fn new(from: &[i32; 9], to: &[i32; 9]) -> Option<Self> {
        let (from, to) = (quaternion(from), quaternion(to));
        let dot: i32 = (0..4).map(|k| times(from[k], to[k])).sum();
        let sin = Fx32::from_raw(ONE - times(dot, dot)).sqrt().raw();
        (sin != 0).then(|| Self {
            angle: Angle::acos(Fx32::from_raw(dot)).raw(),
            sin,
            from,
            to,
        })
    }

    /// `0x02032604` : le mélange au poids `t` (20.12).
    fn at(&self, t: i32) -> [i32; 9] {
        let part = |t: i32| {
            let a = t.wrapping_mul(i32::from(self.angle as i16)).wrapping_shl(4) >> 16;
            Angle::from_raw(a as u16)
                .sin()
                .div(Fx32::from_raw(self.sin))
                .raw()
        };
        let (a, b) = (part(ONE - t), part(t));
        matrix(std::array::from_fn(|k| {
            times(self.from[k], a) + times(self.to[k], b)
        }))
    }
}

impl SpecialClips {
    pub fn clip(&self, stage: Stage) -> &Clip {
        &self.clips[stage as usize]
    }

    /// `0x020F968C` : les rotations des 20 nœuds à l'image `frame` du mouvement. Le nœud 0 n'est
    /// pas relevé (la base garde la sienne).
    fn rotations(&self, stage: Stage, frame: i32) -> [[i32; 9]; 20] {
        std::array::from_fn(|k| {
            let identity = [ONE, 0, 0, 0, ONE, 0, 0, 0, ONE];
            match self.bones[k] {
                Some(b) => {
                    let j = self.clip(stage).joint(b, frame);
                    if j.flags & ROTATION_ZERO != 0 {
                        identity
                    } else {
                        j.rotation
                    }
                }
                // Un os absent : le tampon du jeu est rempli de zéros.
                None => [0; 9],
            }
        })
    }
}

impl Special {
    /// `EndRoboPoseReturn` : le Robo repris dans sa pose, ou tenu dans la transformation.
    pub fn resume(&mut self, flag: bool) {
        *self = Self {
            tween: None,
            motion: flag.then_some((Stage::Hold, 0)),
        };
    }

    /// `GarageDelayedSpecialPose` : le départ (rend vrai : le drapeau levé) ou le retour.
    pub fn toggle(&mut self, robo: &PoseRobo, clips: &SpecialClips) -> bool {
        if self.motion.is_some() {
            self.motion = Some((Stage::Back, 0));
            return false;
        }
        let rots = std::array::from_fn(|k| robo.bones[k].rot);
        let to = clips.rotations(Stage::Go, 0);
        self.tween = Some(Tween::new(false, &rots, &to, rots));
        true
    }

    /// `GarageRoboPoseTweenStep` et `…Finish` : un tour du glissement ; rend vrai quand le retour
    /// est fini (une tâche rendue).
    pub fn step(&mut self, robo: &mut PoseRobo, frames: i32) -> bool {
        let Some(t) = self.tween.as_mut() else {
            return false;
        };
        t.clock += frames;
        let done = t.clock >= TWEEN;
        if !done {
            let weight = crate::ending::ease(t.clock, TWEEN);
            for (b, s) in robo.bones.iter_mut().zip(&t.bones) {
                if let Some(s) = s {
                    b.rot = s.at(weight);
                }
            }
            return false;
        }
        for (b, saved) in robo.bones.iter_mut().zip(&t.saved) {
            b.rot = *saved;
        }
        let back = t.back;
        self.tween = None;
        if !back {
            self.motion = Some((Stage::Go, 0));
        }
        back
    }

    /// `EndDrawBody`, avant le dessin : l'image avance d'une (`AnimAdvanceClamp`), bloquée à la
    /// dernière ; rend ce que le dessin montre.
    pub fn advance(&mut self, clips: &SpecialClips) -> Option<(Stage, i32)> {
        let (stage, frame) = self.motion.as_mut()?;
        let length = i32::from(clips.clip(*stage).frame_count) << 12;
        *frame = (*frame + ONE).min(length - 1);
        self.motion
    }

    /// `EndDrawBody`, après le dessin : l'aller fini passe à la tenue (rend vrai : une tâche
    /// rendue) ; le retour fini glisse vers la pose réglée (`GarageRoboPoseCaptureTween`).
    pub fn finish(&mut self, robo: &mut PoseRobo, clips: &SpecialClips) -> bool {
        let Some((stage, frame)) = self.motion else {
            return false;
        };
        if frame < (i32::from(clips.clip(stage).frame_count) << 12) - 1 {
            return false;
        }
        match stage {
            Stage::Hold => false,
            Stage::Go => {
                self.motion = Some((Stage::Hold, 0));
                true
            }
            Stage::Back => {
                let saved = std::array::from_fn(|k| robo.bones[k].rot);
                let from = clips.rotations(stage, frame);
                self.tween = Some(Tween::new(true, &from, &saved, saved));
                self.motion = None;
                for (b, r) in robo.bones.iter_mut().zip(from).skip(1) {
                    b.rot = r;
                }
                robo.update_draw();
                false
            }
        }
    }
}

impl Tween {
    fn new(back: bool, from: &[[i32; 9]; 20], to: &[[i32; 9]; 20], saved: [[i32; 9]; 20]) -> Self {
        Self {
            clock: 0,
            back,
            bones: std::array::from_fn(|k| {
                (k != 0).then(|| Slerp::new(&from[k], &to[k])).flatten()
            }),
            saved,
        }
    }
}
