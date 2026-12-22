//! La pose du Robo dans son dé contre le jeu (EXP-034, palier 4, pas 4c ; H-026) : relevé 7
//! (`tools/bizhawk-lua/cube_pose.lua`).
//!
//! Dans le dé, le rappel du dessin du coude gauche (`0x020FA820`) relit la case 30 de la pile de
//! la puce (le coude gauche, sous l'épaule `msh_kataL`). Les animations `DICE_*` marquent
//! justement `msh_kataL` (et `msh_momoR`) du bit 0, que nous lisons comme « pose du modèle »
//! (H-026) : lu comme « identité », l'épaule sauterait de 0,21 et le coude avec elle. On calcule
//! notre pose (`pose_points`, animation de la face à l'horloge relevée, position et rotation du
//! Robo relevées) et on compare la position de la case 30 à celle du jeu.
//!
//! Sans ROM ou sans `traces/cube_pose.log`, le test l'annonce et s'arrête.

use hadron_fx::Vec3;
use hadron_sim::pose::pose_points;
use hadron_sim::rider::DICE_FIRST_SLOT;

use crate::files::{rom, trace};

/// Les corps des deux Robos, selon la scène : `bb_01` équipe notre Robo de `BB_01`, dont la
/// pose `DICE_*` change selon la lecture du bit 0 (pas celle de `SP_07` ni de `TF_01`).
fn bodies(scene: &str) -> [&'static str; 2] {
    if scene == "bb_01" {
        ["BB_01", "TF_01"]
    } else {
        ["SP_07", "TF_01"]
    }
}

const ALL_BODIES: [&str; 3] = ["SP_07", "TF_01", "BB_01"];

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

#[test]
fn the_dice_pose_puts_the_left_elbow_where_the_game_does() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/cube_pose.log") else {
        return;
    };
    let clips = ALL_BODIES.map(|b| hadron_assets::load_body_clips(rom, b).expect("animations"));
    let rigs = ALL_BODIES.map(|b| hadron_assets::load_body_rig(rom, b).expect("squelette"));
    let scales = ALL_BODIES.map(|b| {
        hadron_assets::load_model_scale(rom, &format!("perform/body/{b}.bin")).expect("échelle")
    });
    let index = |body: &str| ALL_BODIES.iter().position(|b| *b == body).expect("corps");
    let muzzle = hadron_assets::load_gun_muzzle(rom, "model_lo/gun_parts/LGU_BASIC.nsbmdlz")
        .expect("pistolet");
    let (mut same, mut different) = (0, 0);
    let mut whole = 0;
    let mut whole_examples = Vec::new();
    let mut per_body = std::collections::BTreeMap::<&str, usize>::new();
    let mut examples = Vec::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        if f[0] != "M" || f[4] != "gauche" || f[5] != "2" {
            continue;
        }
        let robo: usize = f[3].parse::<usize>().expect("Robo") - 1;
        let clock = n(f[6]);
        let animation = n(f[7]);
        let position = Vec3::from_raw([n(f[8]), n(f[9]), n(f[10])]);
        let rotation: [i32; 9] = std::array::from_fn(|i| n(f[11 + i]));
        let game = [n(f[20 + 9]), n(f[20 + 10]), n(f[20 + 11])];
        let body = bodies(f[1])[robo];
        let b = index(body);
        let slot = (DICE_FIRST_SLOT + animation) as usize;
        let clip = clips[b][slot].as_ref().expect("animation de dé");
        let points = pose_points(
            &rigs[b], clip, clock, position, rotation, scales[b], muzzle, false,
        );
        // EXP-053 : la matrice entière de la case 30 par le chemin du dessin (`draw_engine`),
        // rotation comprise.
        let (_, ge) = hadron_sim::pose::draw_engine(
            &rigs[b], clip, clock, position, rotation, scales[b], false,
        );
        let ours: [i32; 12] = ge.position_stack[30].to_4x3();
        let theirs: [i32; 12] = std::array::from_fn(|i| n(f[20 + i]));
        if ours == theirs {
            whole += 1;
        } else if whole_examples.len() < 3 {
            whole_examples.push(format!(
                "{} image {} Robo {} horloge {clock} :\n      jeu  {theirs:?}\n      nous {ours:?}",
                f[1],
                f[2],
                robo + 1
            ));
        }
        if points.bomb_start.raw() == game {
            same += 1;
            *per_body.entry(body).or_default() += 1;
        } else {
            different += 1;
            if examples.len() < 5 {
                examples.push(format!(
                    "{} image {} Robo {} horloge {clock} : jeu {game:?}, nous {:?}",
                    f[1],
                    f[2],
                    robo + 1,
                    points.bomb_start.raw()
                ));
            }
        }
    }
    eprintln!("coude gauche dans le dé : {same} identiques au jeu, {different} différents");
    eprintln!("matrice entière de la case 30 (dessin) : {whole} identiques au jeu");
    for e in &whole_examples {
        eprintln!("    {e}");
    }
    eprintln!("identiques, par corps : {per_body:?}");
    for e in &examples {
        eprintln!("    {e}");
    }
    assert!(same > 100, "trop peu de poses comparées");
    assert_eq!(different, 0);
    // EXP-053 : la matrice entière, par le chemin du dessin (compensation Maya, échelle de
    // repos des os d'accroche selon l'animation).
    assert_eq!(
        whole,
        same + different,
        "matrices de la case 30 différentes du jeu"
    );
}
