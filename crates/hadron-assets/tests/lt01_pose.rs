//! La pose de `LT_01` pendant le retour de sa transformation, os par os, contre le jeu
//! (EXP-025, relevé 9, `tools/bizhawk-lua/lt01_pose.lua` → `traces/lt01_pose.log`, même
//! format que `pose_probe.log`). Sans ROM ou sans relevé, le test l'annonce et se termine.

use hadron_assets::{body_motion_names, load_body_clips, plain_file};
use hadron_formats::read_animations;
use hadron_sim::pose::{JointResult, ROTATION_ZERO, SCALE_ONE, TRANSLATION_ZERO};

use crate::files::{rom, trace};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Les drapeaux 0 à 2 et les champs qu'ils déclarent présents (voir `pose_trace.rs`).
fn comparable(mut r: JointResult) -> JointResult {
    r.flags &= SCALE_ONE | ROTATION_ZERO | TRANSLATION_ZERO;
    // L'inverse de l'échelle n'est pas dans le tampon du jeu (EXP-053).
    r.inverse_scale = [0; 3];
    if r.flags & SCALE_ONE != 0 {
        r.scale = [0; 3];
    }
    if r.flags & ROTATION_ZERO != 0 {
        r.rotation = [0; 9];
    }
    if r.flags & TRANSLATION_ZERO != 0 {
        r.translation = [0; 3];
    }
    r
}

#[test]
fn lt01_transform_return_joints_match_the_game() {
    let (Some(rom), Some(text)) = (rom(), trace("traces/lt01_pose.log")) else {
        return;
    };
    let table = body_motion_names(rom, "LT_01").expect("table");
    let clips = load_body_clips(rom, "LT_01").expect("animations");
    // Les 8 premiers mots de chaque animation de la table, pour reconnaître la ressource.
    let heads: Vec<(usize, [i32; 8])> = table
        .iter()
        .enumerate()
        .filter(|(_, name)| !name.is_empty())
        .map(|(slot, name)| {
            let file = plain_file(rom, &format!("model_lo/body_motion/{name}.nsbcalz")).unwrap();
            let animation = read_animations(&file).expect("BCA0").remove(0);
            let head = std::array::from_fn(|k| {
                let p = animation.start + 4 * k;
                i32::from_le_bytes(file[p..p + 4].try_into().unwrap())
            });
            (slot, head)
        })
        .collect();

    let mut current: Option<(usize, i32)> = None;
    let mut differences = Vec::new();
    let mut compared = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "A" if f[2] == "2" => {
                let head: [i32; 8] = std::array::from_fn(|k| n(f[10 + k]));
                let slot = heads.iter().find(|(_, h)| *h == head).expect("connue").0;
                current = Some((slot, n(f[5])));
            }
            "J" => {
                let (slot, frame) = current.expect("ligne A avant les os");
                let clip = clips[slot].as_ref().expect("case pleine");
                let joint: usize = f[3].parse().unwrap();
                let w: Vec<i32> = f[5..27].iter().map(|s| n(s)).collect();
                let game = comparable(JointResult {
                    flags: w[0] as u32,
                    scale: [w[1], w[2], w[3]],
                    rotation: std::array::from_fn(|k| w[10 + k]),
                    translation: [w[19], w[20], w[21]],
                    inverse_scale: [0; 3],
                });
                let ours = comparable(clip.joint(joint, frame));
                compared += 1;
                if ours != game {
                    differences.push(format!(
                        "image {} (case {slot} {}, image {frame}) os {joint} :\n  nous {ours:?}\n  jeu  {game:?}",
                        f[1], table[slot]
                    ));
                }
            }
            _ => {}
        }
    }
    eprintln!("{compared} résultats d'os comparés");
    assert!(
        differences.is_empty(),
        "{} écarts :\n{}",
        differences.len(),
        differences.join("\n")
    );
}
