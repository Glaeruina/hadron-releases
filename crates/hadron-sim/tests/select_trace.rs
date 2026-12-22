//! Phase 5, sous-étape 5 (EXP-017, relevé 20) : les deux vues de la caméra et le fondu.
//!
//! `traces/select_trace.log` (tools/bizhawk-lua/select_trace.lua) : vue de dessus, Select,
//! marche et saut en vue REAR, Select, retour. On lit la fiche de notre caméra **une seule
//! fois** (premier pas en mode 4), puis notre caméra avance seule : positions des deux Robos
//! et lectures de la manette (Select bascule la vue après le pas, H-029).

use std::path::PathBuf;

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::camera::{Camera, CameraParams, CameraView, Subject};
use hadron_sim::{Buttons, Pad};

/// Notre caméra dans l'arène de test : `S + 0x9258`, `S = 0x021C0248`.
const OUR_CAMERA: &str = "35427488";

fn n(s: &str) -> i32 {
    s.parse::<i64>().expect("nombre") as i32
}
fn words(fields: &[&str], first: usize) -> Vec<i32> {
    fields[first..first + 38].iter().map(|f| n(f)).collect()
}
fn half(w: &[i32], offset: usize) -> u16 {
    (w[offset / 4] as u32 >> (8 * (offset % 4))) as u16
}
fn vec3(w: &[i32], offset: usize) -> Vec3 {
    Vec3::from_raw([w[offset / 4], w[offset / 4 + 1], w[offset / 4 + 2]])
}
fn subject(f: &[&str], first: usize) -> Subject {
    Subject {
        position: Vec3::from_raw([n(f[first]), n(f[first + 1]), n(f[first + 2])]),
        height: Fx32::from_raw(n(f[first + 3])),
    }
}
fn view_of(mode: &str) -> CameraView {
    match mode {
        "4" => CameraView::Overhead,
        "5" => CameraView::Rear,
        other => panic!("mode {other} inattendu"),
    }
}
fn from_record(w: &[i32], view: CameraView) -> Camera {
    Camera {
        eye: vec3(w, 0x14),
        target: vec3(w, 0x20),
        pitch: Angle::from_raw(half(w, 0x78)),
        angle: Angle::from_raw(half(w, 0x72)),
        yaw: Angle::from_raw(half(w, 0x76)),
        yaw_speed: half(w, 0x88) as i16,
        distance: Fx32::from_raw(w[0x6C / 4]),
        view,
        fade: Fx32::from_raw(w[0x90 / 4]),
        clock: Fx32::from_raw(w[0x8C / 4]),
    }
}

#[test]
fn both_views_and_the_fade_follow_the_game() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/select_trace.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("traces/select_trace.log absent : test ignoré.");
        return;
    };
    let mut camera: Option<Camera> = None;
    let mut pad = Pad::default();
    // Ce qu'il faut pour le pas en cours : réglages, Robos, et la lecture qu'il utilise.
    let mut pending: Option<(CameraParams, Subject, Subject, Pad)> = None;
    let (mut checked, mut rear_steps, mut toggles) = (0, 0, 0);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "K" => pad = pad.read(Buttons::from_bits(n(f[2]) as u16)),
            "C" if f[2] == OUR_CAMERA => {
                let w = words(&f, 15);
                if camera.is_none() && f[3] == "4" {
                    camera = Some(from_record(&w, CameraView::Overhead));
                }
                let Some(ours) = camera.as_ref() else {
                    continue;
                };
                assert_eq!(ours.view, view_of(f[3]), "vue, image {}", f[1]);
                let params = CameraParams {
                    fov_sin: Fx32::from_raw(w[0]),
                    fov_cos: Fx32::from_raw(w[1]),
                    margin: Fx32::from_raw(w[0x94 / 4]),
                    yaw_max: f[5].parse().expect("borne"),
                    yaw_min: f[6].parse().expect("borne"),
                };
                pending = Some((params, subject(&f, 7), subject(&f, 11), pad));
            }
            "D" if f[2] == OUR_CAMERA => {
                let (Some(ours), Some((params, a, b, step_pad))) =
                    (camera.as_mut(), pending.take())
                else {
                    continue;
                };
                let view = ours.view;
                ours.step(&params, a, b);
                assert_eq!(
                    *ours,
                    from_record(&words(&f, 3), view),
                    "image {}, pas {checked} ({view:?})",
                    f[1]
                );
                if view == CameraView::Rear {
                    rear_steps += 1;
                }
                // Select tout juste appuyé : la bascule suit le pas de caméra.
                if step_pad.pressed.contains(Buttons::SELECT) {
                    ours.toggle_view();
                    toggles += 1;
                }
                checked += 1;
            }
            _ => {}
        }
    }
    eprintln!("{checked} pas identiques, dont {rear_steps} en vue REAR ; {toggles} bascules");
    assert_eq!(toggles, 2, "deux appuis sur Select dans le parcours");
    assert!(rear_steps > 100, "{rear_steps} pas en vue REAR seulement");
}
