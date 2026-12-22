//! La caméra de la scène de fin (`hadron_sim::ending`) contre le jeu (EXP-041, relevé 3,
//! `tools/bizhawk-lua/end_camera.lua`) : victoire parfaite et défaite dans `stage001`, notre
//! Robo `SP_07`.
//!
//! Image : le relevé note, à chaque pas de la mise en scène, où en est la caméra du jeu. On
//! part de la même place (rail à l'image 0), on avance pas à pas, et chaque pas doit donner la
//! même étape, la même image du rail et le même œil, point visé et haut, au bit près.
//!
//! L'horloge de la pose de fin (`EndPose`) est comparée au relevé `end_robot.lua` (lignes `A`,
//! premier mot de l'objet d'animation, à quelques pas). On vérifie aussi les deux réglages : le cadrage tiré de la taille du corps (`body + 0x24`),
//! et la place du Robo, le point où un rayon vertical touche le sol au centre de l'arène
//! (règle réfutée en général, H-057 : la place est le repère `nul_win`, EXP-071 ; le rayon ne
//! retombe sur lui que dans `stage001`, seule arène de ce test).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_fx::{Fx32, Vec3};
use hadron_sim::ending::{EndCamera, EndPose, Framing, Stage};

use crate::files::{rom, trace};

/// La place du Robo de fin : le point touché par un rayon vertical, du haut de l'arène vers le
/// bas, au centre (x = z = 0), **sans** le recul de 0,1 du point rangé par `cast_ray`
/// (règle de `stage001` seulement : ailleurs la place est `nul_win`, H-057 réfutée, EXP-071).
fn spot(world: &hadron_sim::collision::CollisionWorld) -> Option<Vec3> {
    let top = Fx32::from_int(500);
    let hit = world.cast_ray(
        Vec3::new(Fx32::ZERO, top, Fx32::ZERO),
        Vec3::new(Fx32::ZERO, -top, Fx32::ZERO),
    )?;
    Some(Vec3::new(Fx32::ZERO, top - hit.distance, Fx32::ZERO))
}

#[test]
fn the_end_camera_matches_the_game() {
    let (Some(rom), Some(log), Some(robot_log)) = (
        rom(),
        trace("traces/end_film/end_camera.log"),
        trace("traces/end_film/end_robot.log"),
    ) else {
        return;
    };
    let body = hadron_assets::plain_file(rom, "perform/body/SP_07.bin").expect("fiche");
    let size = Fx32::from_raw(i32::from_le_bytes([
        body[0x24], body[0x25], body[0x26], body[0x27],
    ]));
    let framing = Framing::of(size);
    let world = hadron_assets::load_collision_world(rom, "stage/stage001_HIT.lz/stg.nsbmd")
        .expect("collisions");
    let place = spot(&world).expect("sol au centre");

    let mut compared = 0;
    let mut poses = 0;
    for (name, rail_name, defeat, pose_file) in [
        ("parfaite", "stage001_WIN", false, "WIN_SF"),
        ("defaite", "stageXXX_DOW", true, "DOWN_M"),
    ] {
        let rail = hadron_assets::load_intro_path(rom, rail_name).expect("rail");
        let clip =
            hadron_assets::plain_file(rom, &format!("model_hi/body_motion/{pose_file}.nsbcalz"))
                .expect("pose");
        let length = hadron_formats::read_animations(&clip).expect("animation")[0].frame_count;
        // L'horloge de la pose relevée, par pas de la scène (le pas s : l'état après s − 1 pas).
        let pose_at: std::collections::BTreeMap<usize, i32> = robot_log
            .lines()
            .filter(|l| l.starts_with("A;") && l.split(';').nth(2) == Some(name))
            .map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                (f[3].parse().unwrap(), f[5].parse().unwrap())
            })
            .collect();
        let mut pose = EndPose::default();
        let lines: Vec<Vec<i32>> = log
            .lines()
            .filter(|l| l.starts_with("E;") && l.split(';').nth(2) == Some(name))
            .map(|l| {
                l.split(';')
                    .skip(4)
                    .map(|v| v.parse().unwrap_or(0))
                    .collect()
            })
            .collect();
        assert!(!lines.is_empty(), "scène {name} absente du relevé");
        // Colonnes (après E;image;scène;obj) : 0 étape, 1 compteur, …, 7 image du rail,
        // 8–10 œil, 11–13 point visé, 14–16 haut, 18 distance, 19–21 visée, 22–24 place.
        let first = &lines[0];
        assert_eq!(
            first[18],
            framing.distance.raw(),
            "{name} : distance du cadrage"
        );
        assert_eq!(
            first[20],
            place.y.raw() + framing.aim_height.raw(),
            "{name} : hauteur visée"
        );
        assert_eq!(&first[22..25], &place.raw(), "{name} : place du Robo");

        let mut camera = EndCamera::new(defeat, place, framing);
        for (k, game) in lines.iter().enumerate().skip(1) {
            camera.step(&rail);
            pose.step(&camera, length);
            if let Some(&game_clock) = pose_at.get(&(k + 1)) {
                assert_eq!(
                    pose.clock.raw(),
                    game_clock,
                    "{name}, pas {k} : horloge de la pose"
                );
                poses += 1;
            }
            let stage = match camera.stage {
                Stage::Rail => (0, 0),
                Stage::Glide { n } => (1, n),
                Stage::Still => (2, game[1]),
            };
            let ours = (
                stage,
                camera.clock.raw(),
                camera.eye.raw(),
                camera.target.raw(),
                camera.up.raw(),
            );
            let v = |i: usize| [game[i], game[i + 1], game[i + 2]];
            let theirs = ((game[0], game[1]), game[7], v(8), v(11), v(14));
            assert_eq!(
                ours, theirs,
                "{name}, pas {k} : (étape, image, œil, visé, haut)"
            );
            compared += 1;
        }
        eprintln!("{name} : {} pas identiques au jeu", lines.len() - 1);
    }
    eprintln!("{poses} horloges de pose identiques au jeu");
    assert!(compared > 1000 && poses > 20);
}
