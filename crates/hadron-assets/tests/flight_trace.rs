//! Le vol des dés contre le jeu (EXP-034, palier 3, pas 3c) : les huit lancements du relevé 3
//! (`tools/bizhawk-lua/cube_flight.lua`), du premier tour jusqu'aux deux dés posés.
//!
//! Comme `hadron-sim/tests/die_trace.rs`, mais avec l'arène des collisions de `stage001` et le
//! squelette du canon lus dans la ROM, et jusqu'au bout du vol : avant chaque mise à jour d'un
//! dé, **tous** ses champs sont comparés aux octets du jeu (la place de repos seulement avant
//! le tir : après, le canon disparaît en flottants, affichage non simulé). Le générateur est mis
//! à l'état relevé avant chaque dé (l'IA du jeu y tire entre deux mises à jour : Phase 10).
//!
//! Sans ROM ou sans `traces/cube_flight.log`, le test l'annonce et s'arrête.

use crate::common;

use common::{Dump, die_differences as differences, hex};
use hadron_fx::Fx32;
use hadron_sim::collision::CollisionWorld;
use hadron_sim::die::Surroundings;
use hadron_sim::launch::{CANNON_TURNS, Launcher, Stage};
use hadron_sim::{Buttons, Rand};

use crate::files::{rom, trace};

/// Tailles des corps (`body + 0x248`) : `SP_07` (3,5), `TF_01` (6,0).
const SIZES: [Fx32; 2] = [Fx32::from_raw(0x3800), Fx32::from_raw(0x6000)];

/// Rejoue une scène jusqu'aux dés posés ; rend (dés comparés, faces finales).
fn replay(
    scene: &str,
    lines: &[Vec<&str>],
    world: &CollisionWorld,
    launcher: Launcher,
) -> (usize, [i8; 2]) {
    let mut launcher = launcher;
    let mut compared = 0;
    let mut open_call = false;
    for f in lines.iter().filter(|f| f[1] == scene) {
        match f[0] {
            "I" => {
                if open_call {
                    launcher.refresh();
                }
                let game_stage = f[3].parse::<i32>().expect("état");
                if game_stage == Stage::Cannon.code() && launcher.stage == Stage::Free {
                    launcher.start_cannon(CANNON_TURNS);
                }
                if game_stage == Stage::Landed.code() {
                    // Le test met les dés à jour un par un (pas par `step_dice`, qui passe
                    // l'état à 8) : les deux doivent être posés.
                    let modes = launcher.dice.map(|d| d.mode);
                    assert_eq!(modes, [9, 9], "{scene} image {} : dés pas posés", f[2]);
                    break;
                }
                // Les états 6 et 7 du jeu (le canon disparaît) restent « tir » chez nous.
                let ours = launcher.stage.code();
                let same = ours == game_stage || (ours == 5 && (6..=7).contains(&game_stage));
                assert!(
                    same,
                    "{scene} image {} : état {ours} contre {game_stage}",
                    f[2]
                );
                launcher.manage(
                    [
                        Buttons::from_bits(hex(f[4]) as u16),
                        Buttons::from_bits(hex(f[5]) as u16),
                    ],
                    &mut Vec::new(),
                );
                open_call = true;
            }
            "D" => {
                let index: usize = f[3].parse().expect("dé");
                let game = Dump::parse(&f[5..]);
                let gaps = differences(&launcher.dice[index], &game);
                assert!(
                    gaps.is_empty(),
                    "{scene} image {} dé {index} (mode {}) différent du jeu : {gaps:#?}",
                    f[2],
                    launcher.dice[index].mode
                );
                compared += 1;
                let other_damping = launcher.dice[1 - index].damping;
                let mut rand = Rand::from_seed(hex(f[4]));
                launcher.dice[index].update(
                    &mut Surroundings {
                        world: Some(world),
                        rand: &mut rand,
                        other_damping,
                    },
                    index,
                    &mut Vec::new(),
                );
            }
            _ => {}
        }
    }
    (compared, [launcher.dice[0].face, launcher.dice[1].face])
}

#[test]
fn the_dice_fly_like_the_game() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/cube_flight.log") else {
        return;
    };
    let world = hadron_assets::load_collision_world(rom, "stage/stage001_HIT.lz/stg.nsbmd")
        .expect("arène stage001");
    let rig = hadron_assets::load_cannon_rig(rom).expect("canon");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    for scene in scenes {
        let launcher = Launcher::new(SIZES).with_rig(rig);
        let (compared, faces) = replay(scene, &lines, &world, launcher);
        eprintln!("{scene} : {compared} dés identiques au jeu, faces {faces:?}");
    }
}
