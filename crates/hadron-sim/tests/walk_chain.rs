//! La marche et le saut branchés de bout en bout contre le jeu (EXP-017, relevés 15 et 16 :
//! `tools/bizhawk-lua/walk_trace.lua` et `jump_trace.lua`).
//!
//! On lit l'état du jeu **une seule fois**, au premier pas après le repère « début » : notre
//! Robo, notre caméra. Ensuite, le test ne donne plus que les **lectures de la manette** et la
//! **position de l'adversaire** (pour le cadrage) ; notre caméra et notre Robo avancent seuls,
//! et doivent retrouver à chaque pas les valeurs du jeu.
//!
//! Seule exception : les **collisions** (murs, obstacles : Phase 6). Un pas « poussé » se voit
//! dans la trace elle-même : en x et z, nouvelle position ≠ ancienne position + nouvel élan,
//! alors que le jeu finit chaque pas par `position += élan` (la hauteur n'est pas regardée :
//! l'atterrissage la ramène au sol). Pour ces pas-là seulement, le test reprend l'état du jeu
//! après la poussée, les compte, et continue. Un écart sur un pas **non** poussé fait échouer
//! le test.
//!
//! Journaux locaux (hors dépôt) : `traces/walk_trace.log`, `traces/jump_trace.log` ; sans eux,
//! le test les saute.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hadron_fx::{Angle, Fx32, Vec3};
use hadron_sim::camera::{Camera, CameraParams, CameraView, Subject};
use hadron_sim::direction::TurnParams;
use hadron_sim::motion::MotionParams;
use hadron_sim::vertical::{JumpParams, Vertical, gravity, jump_impulse};
use hadron_sim::walk::{AirParams, AirdashParams, Mover, MoverParams, WalkParams, Walker};
use hadron_sim::{Buttons, Pad};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}
fn fx(f: &str) -> Fx32 {
    Fx32::from_raw(n(f))
}
fn vec3(f: &[&str]) -> Vec3 {
    Vec3::from_raw([n(f[0]), n(f[1]), n(f[2])])
}

/// La fiche caméra (38 mots) d'une ligne C (à partir du champ 14) ou D (champ 3).
fn camera_words(f: &[&str], first: usize) -> Vec<i32> {
    f[first..first + 38].iter().map(|w| n(w)).collect()
}
fn half(w: &[i32], offset: usize) -> u16 {
    (w[offset / 4] as u32 >> (8 * (offset % 4))) as u16
}
fn camera_from(w: &[i32]) -> Camera {
    let v = |o: usize| Vec3::from_raw([w[o / 4], w[o / 4 + 1], w[o / 4 + 2]]);
    Camera {
        eye: v(0x14),
        target: v(0x20),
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

/// Le saut du Ray Mk II avec les Standard Legs (mêmes réglages que `vertical_trace.rs`).
fn ray_mk2_jump() -> JumpParams {
    let g = gravity(430, 0x100);
    JumpParams {
        impulse: jump_impulse(g, 4, Fx32::from_raw(0xE000)),
        height: Fx32::from_raw(0xE000),
        gravity: g,
        base_gravity: g,
        extra_pushes: 4,
        floor: Fx32::from_raw(410),
        reference_fall: Fx32::from_int(16),
        max_landing_lag: 8,
    }
}

/// L'état horizontal de notre Robo et ses réglages, lus sur une ligne X (voir l'en-tête de
/// `walk_trace.lua` pour l'ordre des champs).
fn walker_from(f: &[&str]) -> (Walker, MoverParams) {
    let walker = Walker {
        position: vec3(&f[4..7]),
        velocity: vec3(&f[7..10]),
        direction: vec3(&f[10..13]),
        speed: fx(f[13]),
        flag: n(f[14]) as u8,
        ground: vec3(&f[22..25]),
    };
    let walk = WalkParams {
        turn: TurnParams {
            sharp_threshold: n(f[28]) as u16,
            max_turn: n(f[27]) as i16,
            sharp_blend: fx(f[26]),
        },
        max_speed: fx(f[25]),
        accel: fx(f[26]),
        coefficient: fx(f[17]),
        motion: MotionParams {
            limit: fx(f[15]),
            blend: fx(f[16]),
            slope_gravity: fx(f[18]),
            push: vec3(&f[19..22]),
        },
    };
    let air = AirParams {
        accel: fx(f[37]),
        max_speed: fx(f[38]),
    };
    let airdash = AirdashParams {
        prep_steps: n(f[39]) as i16,
        lag_bonus: n(f[40]) as i16,
        dash_steps: n(f[41]) as u16,
        dash_speed: fx(f[42]),
        count: n(f[43]) as i8,
        // `SP_07` : type 0.
        body_type: hadron_sim::tuning::BodyType(0),
        // Sans effet pour le type 0.
        double_jump_height: Fx32::from_int(16),
        tilt: hadron_fx::Angle::ZERO,
        frozen_rush: false,
        transform_turn: 910,
    };
    let params = MoverParams {
        walk,
        air,
        jump: ray_mk2_jump(),
        airdash,
        // Ces relevés ne tirent pas : la descente d'un tir en l'air ne sert pas.
        shot_descent: Fx32::from_raw(3072),
        pod_gesture: 3,
        hadron_pod_gesture: 15,
        hadron_bomb_pause: 38,
        // `SP_07` : 3,9.
        bubble_radius: Fx32::from_raw(15974),
        ice: hadron_sim::walk::ice_motion(Fx32::ONE, Fx32::ZERO),
        belt_speed: Fx32::ZERO,
        soil: Default::default(),
    };
    (walker, params)
}

/// Vrai si ce pas du jeu est dans un sous-état `S + 4` que nous ne simulons pas encore (autre
/// que 0 = normal et 6 = airdash) : coup reçu, recul… (relevé 18 : 9 = touché) ; ou posé sur un
/// obstacle.
fn out_of_model(f: &[&str]) -> bool {
    // Posé ailleurs que sur le sol plat (hauteur ≠ 410 = 0,10 hors du vol) : relief, Phase 6.
    !matches!(n(f[35]), 0 | 6) || (n(f[14]) != 2 && n(f[5]) != 410)
}

/// Vrai si le Robo du jeu est revenu au calme : sous-état normal, au sol, sans reprise ni
/// atterrissage en attente.
fn calm(f: &[&str]) -> bool {
    // Ni reprise en cours (S+0x24), ni atterrissage en attente (intensité S+0x38, supplément S+0x26).
    n(f[35]) == 0
        && n(f[14]) != 2
        && n(f[5]) == 410
        && n(f[30]) == 0
        && n(f[32]) == 0
        && n(f[33]) == 0
}

/// Notre simulation : le Robo, ses réglages, l'adresse de sa caméra, la caméra.
struct Sim {
    mover: Mover,
    params: MoverParams,
    cam: String,
    camera: Camera,
}

/// Rejoue un journal ; rend (pas comparés, pas poussés par une collision).
fn replay(name: &str) -> Option<(usize, usize)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../traces")
        .join(name);
    let text = std::fs::read_to_string(path).ok()?;
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    // Pour chaque ligne : l'indice de la prochaine ligne X ; pour chaque ligne X : vrai si ce
    // pas a été poussé (comparé à la ligne X précédente, en x et z).
    let mut next_x = vec![usize::MAX; lines.len() + 1];
    for i in (0..lines.len()).rev() {
        next_x[i] = if lines[i][0] == "X" { i } else { next_x[i + 1] };
    }
    let mut pushed = vec![false; lines.len()];
    let mut previous: Option<Vec3> = None;
    for (i, f) in lines.iter().enumerate().filter(|(_, f)| f[0] == "X") {
        let (position, velocity) = (vec3(&f[4..7]), vec3(&f[7..10]));
        pushed[i] = previous
            .is_some_and(|p| p.x + velocity.x != position.x || p.z + velocity.z != position.z);
        previous = Some(position);
    }

    let mut started = false;
    let mut pad = Pad::default();
    let mut last_d: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    let mut sim: Option<Sim> = None;
    let mut camera_input: Option<(CameraParams, Subject)> = None;
    // La position de l'adversaire (B de notre caméra) : la cible d'un airdash sans direction.
    let mut enemy = Vec3::ZERO;
    let (mut steps, mut pushed_steps, mut camera_changes) = (0, 0, 0);
    // Pause pendant un passage hors modèle (coup reçu) : la caméra suit la vraie position du
    // Robo, la comparaison reprend quand il est revenu au calme.
    let (mut paused, mut hits, mut paused_steps) = (false, 0, 0);
    for (i, f) in lines.iter().enumerate() {
        let f = f.as_slice();
        match f[0] {
            "#" if f[1] == "début" => started = true,
            "K" => pad = pad.read(Buttons::from_bits(n(f[2]) as u16)),
            "D" => {
                let w = camera_words(f, 3);
                if let Some(s) = sim.as_mut()
                    && f[2] == s.cam.as_str()
                {
                    let (params, other) = camera_input.take().expect("C avant D");
                    // La caméra cadre notre Robo (position simulée + hauteur) et l'adversaire.
                    let ours = Subject {
                        position: s.mover.walker.position,
                        height: Fx32::from_raw(30473),
                    };
                    s.camera.step(&params, ours, other);
                    let game = camera_from(&w);
                    assert_eq!(
                        (s.camera.eye, s.camera.target, s.camera.angle),
                        (game.eye, game.target, game.angle),
                        "{name} : caméra, image {}",
                        f[1]
                    );
                }
                last_d.insert(f[2].to_string(), w);
            }
            "C" => {
                if let Some(s) = sim.as_mut()
                    && f[2] == s.cam.as_str()
                {
                    let w = camera_words(f, 14);
                    let params = CameraParams {
                        fov_sin: Fx32::from_raw(w[0]),
                        fov_cos: Fx32::from_raw(w[1]),
                        margin: Fx32::from_raw(w[0x94 / 4]),
                        yaw_max: n(f[4]) as u16,
                        yaw_min: n(f[5]) as u16,
                    };
                    // Le jeu donne notre Robo en A : il doit être là où notre simulation l'a mis.
                    let game_a = Vec3::from_raw([n(f[6]), n(f[7]), n(f[8])]);
                    let x = next_x[i];
                    if paused {
                        s.mover.walker.position = game_a;
                    } else if game_a != s.mover.walker.position
                        && x < lines.len()
                        && out_of_model(&lines[x])
                    {
                        paused = true;
                        hits += 1;
                        s.mover.walker.position = game_a;
                    } else if game_a != s.mover.walker.position {
                        // Seule autre excuse admise : une collision au pas précédent.
                        assert!(
                            x < lines.len() && pushed[x],
                            "{name} : Robo vu par la caméra, image {} : {game_a:?} (jeu) contre {:?} (nous), sans collision",
                            f[1],
                            s.mover.walker.position
                        );
                        s.mover.walker = walker_from(&lines[x]).0;
                        s.mover.vertical.y = s.mover.walker.position.y;
                        s.mover.vertical.vy = s.mover.walker.velocity.y;
                        pushed_steps += 1;
                    }
                    // Réglages de la caméra changés par le déroulé du match entre deux pas (relevé
                    // 18 : le lacet se met à tourner au vrai début du combat) : adoptés et comptés.
                    // L'œil et la cible, eux, doivent toujours être les nôtres.
                    let game = camera_from(&w);
                    let c = &mut s.camera;
                    assert_eq!(
                        (c.eye, c.target),
                        (game.eye, game.target),
                        "{name} : caméra avant le pas, image {}",
                        f[1]
                    );
                    if (c.yaw, c.yaw_speed, c.pitch) != (game.yaw, game.yaw_speed, game.pitch) {
                        (c.yaw, c.yaw_speed, c.pitch) = (game.yaw, game.yaw_speed, game.pitch);
                        camera_changes += 1;
                    }
                    enemy = Vec3::from_raw([n(f[10]), n(f[11]), n(f[12])]);
                    let other = Subject {
                        position: enemy,
                        height: Fx32::from_raw(n(f[13])),
                    };
                    camera_input = Some((params, other));
                }
            }
            "X" if started => {
                let (game, params) = walker_from(f);
                let orientation = vec3(&f[45..48]);
                if sim.is_some() && !paused && out_of_model(f) {
                    paused = true;
                    hits += 1;
                }
                if paused {
                    if !calm(f) {
                        paused_steps += 1;
                        continue;
                    }
                    // Revenu au calme : on reprend l'état du jeu.
                    let s = sim.as_mut().expect("créée");
                    s.mover = Mover {
                        walker: game,
                        vertical: Vertical::on_floor(&params.jump),
                        airdashes: n(f[34]) as i8,
                        airdash: None,
                        orientation,
                        shooting: None,
                        bombing: None,
                        podding: None,
                        pausing: None,
                        charging: None,
                        halted_speed: None,
                        cut_recovery: None,
                        cut: Default::default(),
                        down_flag: false,
                        closed_flag: false,
                        charge_flag: false,
                        rush_flag: false,
                        show_flags: 0,
                        soiling: Default::default(),
                        sounds: Default::default(),
                        reaction: None,
                        wall: Vec3::ZERO,
                        blind_look: None,
                        surface: hadron_sim::walk::Surface::default(),
                    };
                    paused = false;
                }
                match sim.as_mut() {
                    None => {
                        sim = Some(Sim {
                            mover: Mover {
                                walker: game,
                                vertical: Vertical::on_floor(&params.jump),
                                airdashes: n(f[34]) as i8,
                                airdash: None,
                                orientation,
                                shooting: None,
                                bombing: None,
                                podding: None,
                                pausing: None,
                                charging: None,
                                halted_speed: None,
                                cut_recovery: None,
                                cut: Default::default(),
                                down_flag: false,
                                closed_flag: false,
                                charge_flag: false,
                                rush_flag: false,
                                show_flags: 0,
                                soiling: Default::default(),
                                sounds: Default::default(),
                                reaction: None,
                                wall: Vec3::ZERO,
                                blind_look: None,
                                surface: hadron_sim::walk::Surface::default(),
                            },
                            params,
                            cam: f[3].to_string(),
                            camera: camera_from(&last_d[f[3]]),
                        });
                    }
                    Some(s) => {
                        assert_eq!(
                            s.mover.walker, game,
                            "{name} : Robo, image {}, pas {steps}",
                            f[1]
                        );
                        let m = &s.mover;
                        assert_eq!(
                            (
                                i32::from(m.countdown()),
                                i32::from(m.airdashes),
                                m.orientation
                            ),
                            (n(f[30]), n(f[34]), orientation),
                            "{name} : (compte à rebours S+0x24, airdashes, orientation), image {}",
                            f[1]
                        );
                        if let Some(a) = m.airdash {
                            assert_eq!(
                                i32::from(a.dash_left),
                                n(f[44]),
                                "{name} : élan, image {}",
                                f[1]
                            );
                        }
                    }
                }
                let s = sim.as_mut().expect("créée");
                s.mover.step(pad, s.camera.angle, enemy, &s.params);
                steps += 1;
            }
            "W" if sim.is_some() => {
                let s = sim.as_ref().expect("créée");
                assert_eq!(
                    n(f[2]) as u16 & 0xF0,
                    pad.held.bits() & 0xF0,
                    "{name} : croix, image {}",
                    f[1]
                );
                assert_eq!(
                    n(f[3]) as u16,
                    s.camera.angle.raw(),
                    "{name} : angle vu, image {}",
                    f[1]
                );
            }
            _ => {}
        }
    }
    if hits > 0 {
        eprintln!(
            "{name} : {hits} passages hors modèle (coups reçus), {paused_steps} pas en pause"
        );
    }
    if camera_changes > 0 {
        eprintln!(
            "{name} : réglages de la caméra changés par le match {camera_changes} fois (adoptés)"
        );
    }
    Some((steps, pushed_steps))
}

fn check(name: &str, minimum: usize) {
    let Some((steps, pushed)) = replay(name) else {
        eprintln!("traces/{name} absent : test ignoré.");
        return;
    };
    eprintln!(
        "{name} : {steps} pas, {} identiques au jeu depuis la manette seule, {pushed} poussés par une collision (repris du jeu)",
        steps - pushed
    );
    assert!(
        steps - pushed > minimum,
        "{name} : trop peu de pas comparés"
    );
}

/// Relevé 15 : marche seule.
#[test]
fn walking_follows_the_game_from_the_pad_alone() {
    check("walk_trace.log", 150);
}

/// Relevé 16 : marche et sauts (sans airdash).
#[test]
fn walking_and_jumping_follow_the_game_from_the_pad_alone() {
    check("jump_trace.log", 150);
}

/// Relevé 18 : vrai combat (adversaire qui bouge et attaque), depuis `vrai-combat-deploye.State`.
#[test]
fn real_combat_follows_the_game_from_the_pad_alone() {
    check("real_trace.log", 150);
}

/// Relevé 17 : airdashes (avec et sans direction, deux de suite, un de trop).
#[test]
fn airdashes_follow_the_game_from_the_pad_alone() {
    check("airdash_trace.log", 150);
}
