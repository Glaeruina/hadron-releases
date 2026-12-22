//! `camera` contre la vraie caméra d'EXP-017 (relevé 12, `tools/bizhawk-lua/camera_trace.lua`).
//!
//! Pour chacune des deux caméras du relevé, on lit **une seule fois** la fiche du jeu (premier
//! appel en mode 4), puis notre caméra avance seule : à chaque appel, elle ne reçoit que les
//! positions des deux Robos, et ses résultats doivent être ceux du jeu à la sortie.
//!
//! Journal local (hors dépôt) : `traces/camera_trace.log` ; sans lui, le test s'arrête.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::camera::{Camera, CameraParams, CameraView, Subject};

/// Les 38 mots de la fiche (`0x98` octets), lus à partir du champ `first`.
fn words(fields: &[&str], first: usize) -> Vec<i32> {
    fields[first..first + 38]
        .iter()
        .map(|f| f.parse::<i64>().expect("nombre") as i32)
        .collect()
}

fn vec3(w: &[i32], offset: usize) -> Vec3 {
    Vec3::from_raw([w[offset / 4], w[offset / 4 + 1], w[offset / 4 + 2]])
}

/// Le demi-mot (u16) à `offset` dans la fiche.
fn half(w: &[i32], offset: usize) -> u16 {
    (w[offset / 4] as u32 >> (8 * (offset % 4))) as u16
}

/// Le point visé sur un Robo : position + (0, hauteur `[Robo + 0x324]`, 0).
fn subject(fields: &[&str], first: usize) -> Subject {
    let n = |i: usize| fields[first + i].parse::<i32>().expect("nombre");
    Subject {
        position: Vec3::from_raw([n(0), n(1), n(2)]),
        height: Fx32::from_raw(n(3)),
    }
}

/// Ce que l'on compare à la sortie : les champs écrits par le mode 4.
fn observed(camera: &Camera) -> [i64; 10] {
    let [ex, ey, ez] = camera.eye.raw();
    let [tx, ty, tz] = camera.target.raw();
    [
        ex.into(),
        ey.into(),
        ez.into(),
        tx.into(),
        ty.into(),
        tz.into(),
        camera.angle.raw().into(),
        camera.yaw.raw().into(),
        camera.yaw_speed.into(),
        camera.distance.raw().into(),
    ]
}

fn from_record(w: &[i32]) -> Camera {
    Camera {
        eye: vec3(w, 0x14),
        target: vec3(w, 0x20),
        pitch: Angle::from_raw(half(w, 0x78)),
        angle: Angle::from_raw(half(w, 0x72)),
        yaw: Angle::from_raw(half(w, 0x76)),
        yaw_speed: half(w, 0x88) as i16,
        distance: Fx32::from_raw(w[0x6C / 4]),
        view: CameraView::Overhead,
        fade: Fx32::from_raw(w[0x90 / 4]),
        clock: Fx32::from_raw(w[0x8C / 4]),
    }
}

#[test]
fn camera_follows_the_game_step_by_step() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/camera_trace.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("traces/camera_trace.log absent : test ignoré.");
        return;
    };
    // Par caméra : notre état (créé au premier appel en mode 4) et le nombre de pas vérifiés.
    let mut ours: BTreeMap<String, (Camera, usize)> = BTreeMap::new();
    let mut pending: Option<(String, CameraParams, Subject, Subject)> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "C" if f[3] == "4" => {
                let w = words(&f, 14);
                assert_eq!(
                    w[0x90 / 4],
                    0,
                    "transition d'entrée non écrite, image {}",
                    f[1]
                );
                let params = CameraParams {
                    fov_sin: Fx32::from_raw(w[0]),
                    fov_cos: Fx32::from_raw(w[1]),
                    margin: Fx32::from_raw(w[0x94 / 4]),
                    yaw_max: f[4].parse().expect("borne"),
                    yaw_min: f[5].parse().expect("borne"),
                };
                ours.entry(f[2].to_string())
                    .or_insert_with(|| (from_record(&w), 0));
                pending = Some((f[2].to_string(), params, subject(&f, 6), subject(&f, 10)));
            }
            "D" => {
                let Some((cam, params, a, b)) = pending.take() else {
                    continue;
                };
                let w = words(&f, 3);
                let (camera, checked) = ours.get_mut(&cam).expect("caméra connue");
                camera.step(&params, a, b);
                assert_eq!(
                    observed(camera),
                    observed(&from_record(&w)),
                    "caméra {cam}, image {}, pas {checked}",
                    f[1]
                );
                *checked += 1;
            }
            _ => {}
        }
    }
    for (cam, (_, n)) in &ours {
        eprintln!("caméra {cam} : {n} pas identiques au jeu");
    }
    assert!(
        ours.values().all(|(_, n)| *n > 100),
        "trop peu de pas comparés"
    );
}
