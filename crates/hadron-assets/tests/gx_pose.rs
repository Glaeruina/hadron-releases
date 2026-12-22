//! La recette de la pose contre le jeu (EXP-019, relevé 11, `tools/bizhawk-lua/gx_probe.lua`).
//!
//! À chaque pas, on construit **notre** suite de commandes de matrices (`body_commands`,
//! `gun_commands`) à partir de l'animation et de l'image relevées (ligne `A`), de la position
//! du Robo (`P`) et de sa rotation `S + 0x104` (`L`), et on la compare **commande par
//! commande** à celle que la NitroSystem a envoyée à la puce (lignes `G`) : de `MTX_MODE 2`
//! (début de la base du second passage) jusqu'au pistolet. Puis on fait calculer notre recette
//! par [`GeometryEngine`] : la case 25 doit être la matrice du canon relue par le jeu (`M`).
//!
//! Sans ROM ou sans `traces/gx_probe.log`, le test l'annonce et se termine.

use std::collections::VecDeque;

use hadron_assets::{
    body_motion_names, load_body_clips, load_body_rig, load_gun_muzzle, plain_file,
};
use hadron_formats::read_animations;
use hadron_fx::geometry::{Command, GeometryEngine};
use hadron_sim::pose::{Base, MUZZLE_SLOT, body_commands, gun_commands, pelvis_offset};

use crate::files::{rom, trace};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Nombre de paramètres de chaque commande de la puce [DS][SOURCE GBATEK].
fn parameters(command: u8) -> usize {
    match command {
        0x11 | 0x15 | 0x41 => 0,
        0x16 | 0x18 => 16,
        0x17 | 0x19 => 12,
        0x1A => 9,
        0x1B | 0x1C | 0x70 => 3,
        0x23 | 0x71 => 2,
        0x34 => 32,
        _ => 1,
    }
}

/// La commande de matrice correspondante (`None` pour les autres : lumières, matériaux…).
fn matrix_command(command: u8, p: &[i32]) -> Option<Command> {
    let v3 = || [p[0], p[1], p[2]];
    Some(match command {
        0x10 => Command::Mode(p[0] as u32),
        0x13 => Command::Store(p[0] as u32),
        0x14 => Command::Restore(p[0] as u32),
        0x15 => Command::Identity,
        0x19 => Command::Mult43(p[..12].try_into().unwrap()),
        0x1A => Command::Mult33(p[..9].try_into().unwrap()),
        0x1B => Command::Scale(v3()),
        0x1C => Command::Translate(v3()),
        // `MTX_LOAD_4x4` (projection de la caméra) et le reste : hors de la recette du corps.
        _ => return None,
    })
}

/// Un pas du relevé : la recette du jeu, ce qu'il faut pour construire la nôtre, le canon.
#[derive(Default)]
struct Step {
    frame: u32,
    /// Commandes de matrices de la file, dans l'ordre ; `pass2` : indice de la première
    /// envoyée après le début du second passage (ligne `R`).
    commands: Vec<Command>,
    pass2: Option<usize>,
    animation: Option<([i32; 8], i32)>,
    position: [i32; 3],
    rotation: [i32; 9],
    body_scale: i32,
    translation: [i32; 3],
    muzzle: Option<Vec<i32>>,
}

/// Lit le relevé pas par pas (un pas commence à la ligne `P`).
fn steps(text: &str) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let mut pending: VecDeque<(u8, Vec<i32>)> = VecDeque::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "P" => out.push(Step {
                frame: f[1].parse().unwrap(),
                position: [n(f[2]), n(f[3]), n(f[4])],
                ..Step::default()
            }),
            _ if out.is_empty() => {}
            "R" if f[2] == "2" => {
                let s = out.last_mut().unwrap();
                s.pass2 = Some(s.commands.len());
            }
            "A" if f[2] == "2" => {
                out.last_mut().unwrap().animation =
                    Some((std::array::from_fn(|k| n(f[10 + k])), n(f[5])));
            }
            "L" => {
                let s = out.last_mut().unwrap();
                let w: Vec<i32> = f[3..].iter().map(|v| n(v)).collect();
                match f[2] {
                    "echelle" => s.body_scale = w[0],
                    "rotation" => s.rotation = w[..9].try_into().unwrap(),
                    _ => s.translation = w[..3].try_into().unwrap(),
                }
            }
            "M" if f[2] == "canon" => {
                out.last_mut().unwrap().muzzle = Some(f[3..15].iter().map(|v| n(v)).collect());
            }
            // La file de commandes, depuis le programme principal (voir geometry_trace.rs).
            "G" if f[2] == "00" && f[4].starts_with("02") => {
                let value = n(f[3]);
                if pending.is_empty() {
                    for k in 0..4 {
                        let c = (value as u32 >> (8 * k)) as u8;
                        if c != 0 {
                            pending.push_back((c, Vec::new()));
                        }
                    }
                } else {
                    pending.front_mut().unwrap().1.push(value);
                }
                while let Some((c, p)) = pending.front() {
                    if p.len() < parameters(*c) {
                        break;
                    }
                    let (c, p) = pending.pop_front().unwrap();
                    if let Some(command) = matrix_command(c, &p) {
                        out.last_mut().unwrap().commands.push(command);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
fn our_recipe_is_the_game_recipe() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/gx_probe.log") else {
        return;
    };
    let rig = load_body_rig(rom, "SP_07").expect("corps");
    let clips = load_body_clips(rom, "SP_07").expect("animations");
    let muzzle = load_gun_muzzle(rom, "model_lo/gun_parts/LGU_BASIC.nsbmdlz").expect("canon");
    // Les animations de la table, repérées par leurs 8 premiers mots (comme pose_trace.rs).
    let heads: Vec<(usize, [i32; 8])> = body_motion_names(rom, "SP_07")
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, name)| !name.is_empty())
        .map(|(slot, name)| {
            let file = plain_file(rom, &format!("model_lo/body_motion/{name}.nsbcalz")).unwrap();
            let a = read_animations(&file).unwrap().remove(0);
            let head = std::array::from_fn(|k| {
                let p = a.start + 4 * k;
                i32::from_le_bytes(file[p..p + 4].try_into().unwrap())
            });
            (slot, head)
        })
        .collect();

    let mut checked = 0;
    for step in steps(&text) {
        let (Some((head, frame)), Some(pass2), Some(game_muzzle)) =
            (step.animation, step.pass2, &step.muzzle)
        else {
            continue;
        };
        let slot = heads
            .iter()
            .find(|(_, h)| *h == head)
            .expect("animation connue")
            .0;
        let clip = clips[slot].as_ref().unwrap();
        let joint = |i: usize| clip.joint(i, frame);

        // La base : la position, montée de la correction du bassin.
        let animated = joint(0).translation;
        let offset = pelvis_offset(animated, step.body_scale, rig.pelvis_rest_height);
        let scaled_y = animated[1]; // échelle du corps 1,0 : la hauteur animée telle quelle
        let p = step.position;
        let base = Base {
            rotation: step.rotation,
            translation: [p[0], p[1] + offset[1] - scaled_y, p[2]],
            scale: [step.body_scale; 3],
        };
        assert_eq!(
            base.translation, step.translation,
            "base, image {}",
            step.frame
        );

        // Notre recette, comparée commande par commande à celle du jeu.
        let ours: Vec<Command> = body_commands(&rig, joint, &base, true)
            .into_iter()
            .chain(gun_commands(muzzle))
            .collect();
        // La recette du jeu : du dernier `MTX_MODE 2` avant le second passage…
        let start = step.commands[..pass2]
            .iter()
            .rposition(|c| *c == Command::Mode(2))
            .expect("base du second passage");
        // … jusqu'au pistolet, sans la pièce du coude gauche (`MTX_RESTORE 30`).
        let game: Vec<Command> = step.commands[start..]
            .iter()
            .copied()
            .filter(|c| *c != Command::Restore(30))
            .take(ours.len())
            .collect();
        for (k, (a, b)) in ours.iter().zip(&game).enumerate() {
            assert_eq!(a, b, "image {}, commande n° {k}", step.frame);
        }
        assert_eq!(ours.len(), game.len());

        // Notre recette, calculée par notre puce : le canon.
        let mut ge = GeometryEngine::default();
        for command in &ours {
            ge.execute(command);
        }
        assert_eq!(
            ge.position_stack[usize::from(MUZZLE_SLOT)]
                .to_4x3()
                .to_vec(),
            *game_muzzle,
            "canon, image {}",
            step.frame
        );
        checked += 1;
    }
    eprintln!("{checked} pas : recette et canon identiques au jeu");
    assert_eq!(checked, 35);
}
