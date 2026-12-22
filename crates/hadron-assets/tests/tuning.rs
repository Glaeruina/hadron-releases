//! Les réglages de déplacement calculés depuis les fiches de la ROM, contre ceux du jeu
//! (EXP-017, relevé 19).
//!
//! - `traces/params_trace.log` (`tools/bizhawk-lua/params_trace.lua`) : le bloc
//!   `S + 0x39F0..0x3AC0` du Ray Mk II avec les Standard Legs, après sa création.
//! - `traces/params_mod.log` (`params_mod.lua`) : le même Robo, jambes remplacées en RAM par
//!   les CARAT juste avant le calcul, puis un saut A tenu.
//! - `traces/{walk,jump,airdash,real}_trace.log` : les réglages lus en RAM à chaque pas par
//!   `crates/hadron-sim/tests/walk_chain.rs`.
//!
//! Sans ROM ou sans trace, le test l'annonce et se termine sans rien vérifier.

use std::collections::BTreeMap;

use hadron_fx::{Fx32, Vec3};
use hadron_rom::Rom;
use hadron_sim::tuning::{CommonTuning, RoboTuning};
use hadron_sim::vertical::{JumpParams, Vertical, gravity, jump_impulse};
use hadron_sim::{Buttons, Pad};

use crate::files::{rom, trace};

const BODY: &str = "perform/body/SP_07.bin";
/// Ce que la fiche de `SP_07` change au mouvement : rien (type 0, élan sans inclinaison).
const SP_07_TYPE: hadron_sim::tuning::BodyTraits = hadron_sim::tuning::BodyTraits {
    body_type: hadron_sim::tuning::BodyType(0),
    airdash_tilt: 0,
    frozen_rush: false,
    bubble_radius: 15974,
};
const STANDARD: &str = "perform/leg/leg001.bin";
const CARAT: &str = "perform/leg/leg017.bin";
/// Hauteur du sol de l'arène de test (0,1).
const FLOOR: Fx32 = Fx32::from_raw(410);

/// Les lignes d'une trace, découpées aux `;`.
fn trace_lines(name: &str) -> Option<Vec<Vec<String>>> {
    let text = trace(format!("traces/{name}"))?;
    Some(
        text.lines()
            .map(|l| l.split(';').map(str::to_owned).collect())
            .collect(),
    )
}

/// Le bloc relevé (lignes `F;décalage;mot`, en hexadécimal) relu champ par champ, avec la
/// taille et le signe que le jeu utilise.
fn traced_tuning(lines: &[Vec<String>]) -> RoboTuning {
    let words: BTreeMap<u32, u32> = lines
        .iter()
        .filter(|f| f[0] == "F")
        .map(|f| {
            let hex = |s: &str| u32::from_str_radix(s, 16).expect("hexadécimal");
            (hex(&f[1]), hex(&f[2]))
        })
        .collect();
    let word = |offset: u32| words[&offset] as i32;
    let half = |offset: u32| (words[&(offset & !3)] >> (8 * (offset & 2))) as u16;
    let fx = |offset: u32| Fx32::from_raw(word(offset));
    RoboTuning {
        ground_max_speed: fx(0x39F8),
        ground_accel: fx(0x3A00),
        max_turn: half(0x3A04) as i16,
        value_3a06: half(0x3A06) as i16,
        jump_height: fx(0x3A08),
        jump_pushes: half(0x3A0C) as i16,
        air_max_speed: half(0x3A0E),
        air_accel: fx(0x3A10),
        max_landing_lag: half(0x3A14) as i16,
        gravity_factor: half(0x3A16),
        airdash_prep: half(0x3A18) as i16,
        airdash_lag_bonus: half(0x3A1A) as i16,
        value_3a1c: fx(0x3A1C),
        airdash_steps: half(0x3A20),
        airdash_speed: fx(0x3A24),
        airdash_count: half(0x3A28) as i16,
        extra_count: half(0x3A2A) as i16,
    }
}

fn load(rom: &Rom, leg: &str) -> (RoboTuning, CommonTuning) {
    hadron_assets::load_tuning(rom, BODY, leg).expect("fiches lisibles")
}

#[test]
fn standard_legs_give_the_games_block() {
    let (Some(rom), Some(lines)) = (rom(), trace_lines("params_trace.log")) else {
        return;
    };
    let (tuning, common) = load(rom, STANDARD);
    assert_eq!(tuning, traced_tuning(&lines));
    // Quelques valeurs déjà connues des relevés 3 à 17, pour lire le test d'un coup d'œil.
    assert_eq!(tuning.ground_max_speed.raw(), 8356);
    assert_eq!(tuning.air_max_speed, 11316);
    assert_eq!(tuning.jump_height.raw(), 0xE000);
    assert_eq!(
        common,
        CommonTuning {
            sharp_threshold: 0x8000,
            gravity_base: 430,
            reference_fall: Fx32::from_int(16),
            // 0,75 : la descente d'un tir en l'air, relevée en RAM (EXP-019, relevé 6).
            shot_descent: Fx32::from_raw(3072),
            pod_gesture: 3,
            // EXP-037 : la pause de la bombe et le geste du pod de type 2 (Hadron).
            hadron_pod_gesture: 15,
            hadron_bomb_pause: 38,
        }
    );
}

#[test]
fn carat_legs_give_the_games_block() {
    let (Some(rom), Some(lines)) = (rom(), trace_lines("params_mod.log")) else {
        return;
    };
    let (tuning, _) = load(rom, CARAT);
    assert_eq!(tuning, traced_tuning(&lines));
    assert_eq!(tuning.ground_max_speed.raw(), 9017);
    assert_eq!(tuning.jump_pushes, 3);
}

/// Les réglages qu'une ligne `X` donne à `walk_chain.rs` (même découpage que son
/// `walker_from`, voir l'en-tête de `walk_trace.lua`), comparés à ceux des fiches.
fn check_against_x_line(params: &hadron_sim::walk::MoverParams, f: &[String], at: &str) {
    let n = |i: usize| f[i].parse::<i32>().expect("décimal");
    let fx = |i: usize| Fx32::from_raw(n(i));
    let w = &params.walk;
    assert_eq!(
        (w.max_speed, w.accel, w.turn.sharp_blend, w.coefficient),
        (fx(25), fx(26), fx(26), fx(17)),
        "{at} : marche"
    );
    assert_eq!(
        (
            i32::from(w.turn.max_turn),
            i32::from(w.turn.sharp_threshold)
        ),
        (n(27), n(28)),
        "{at} : virage"
    );
    let push = Vec3::from_raw([n(19), n(20), n(21)]);
    assert_eq!(
        (
            w.motion.limit,
            w.motion.blend,
            w.motion.slope_gravity,
            w.motion.push
        ),
        (fx(15), fx(16), fx(18), push),
        "{at} : IntegrateMotion"
    );
    assert_eq!(
        (params.air.accel, params.air.max_speed),
        (fx(37), fx(38)),
        "{at} : en l'air"
    );
    let a = &params.airdash;
    assert_eq!(
        (
            i32::from(a.prep_steps),
            i32::from(a.lag_bonus),
            i32::from(a.dash_steps),
            a.dash_speed,
            i32::from(a.count),
        ),
        (n(39), n(40), n(41), fx(42), n(43)),
        "{at} : airdash"
    );
}

#[test]
fn file_params_are_the_ones_walk_chain_reads_at_every_step() {
    let Some(rom) = rom() else { return };
    let (tuning, common) = load(rom, STANDARD);
    let params = tuning.mover_params(&common, FLOOR, SP_07_TYPE);
    // Le saut que `walk_chain.rs` et `vertical_trace.rs` écrivaient à la main.
    let g = gravity(430, 0x100);
    assert_eq!(
        params.jump,
        JumpParams {
            impulse: jump_impulse(g, 4, Fx32::from_raw(0xE000)),
            height: Fx32::from_raw(0xE000),
            gravity: g,
            base_gravity: g,
            extra_pushes: 4,
            floor: FLOOR,
            reference_fall: Fx32::from_int(16),
            max_landing_lag: 8,
        }
    );
    let mut steps = 0;
    for name in [
        "walk_trace.log",
        "jump_trace.log",
        "airdash_trace.log",
        "real_trace.log",
    ] {
        let Some(lines) = trace_lines(name) else {
            continue;
        };
        for (i, f) in lines.iter().enumerate().filter(|(_, f)| f[0] == "X") {
            check_against_x_line(&params, f, &format!("{name}, ligne {}", i + 1));
            steps += 1;
        }
    }
    eprintln!("réglages identiques sur {steps} pas");
}

/// Le saut A tenu avec les jambes CARAT (`n` = 3) : simulé pas à pas depuis les réglages de
/// la fiche, il suit la hauteur et la vitesse verticale du jeu jusqu'après l'atterrissage.
#[test]
fn carat_jump_follows_the_game() {
    let (Some(rom), Some(lines)) = (rom(), trace_lines("params_mod.log")) else {
        return;
    };
    let (tuning, common) = load(rom, CARAT);
    let jump = tuning.mover_params(&common, FLOOR, SP_07_TYPE).jump;
    // Lignes `J;image;y;vy;sous-état` : l'état au début de chaque pas.
    let game: Vec<(Fx32, Fx32)> = lines
        .iter()
        .filter(|f| f[0] == "J")
        .map(|f| {
            let n = |i: usize| Fx32::from_raw(f[i].parse().expect("décimal"));
            (n(2), n(3))
        })
        .collect();
    // Le pas du saut : celui qui mène à la première vitesse non nulle.
    let jump_step = game
        .iter()
        .position(|&(_, vy)| vy != Fx32::ZERO)
        .expect("un saut")
        - 1;
    let mut v = Vertical::on_floor(&jump);
    let (mut pushes, mut landed) = (0, false);
    for (k, pair) in game.windows(2).enumerate() {
        let held = if (jump_step..jump_step + 10).contains(&k) {
            Buttons::A
        } else {
            Buttons::default()
        };
        let pressed = if k == jump_step {
            Buttons::A
        } else {
            Buttons::default()
        };
        let pad = Pad {
            held,
            pressed,
            released: Buttons::default(),
            ..Pad::default()
        };
        let before = v.vy;
        v.step(pad, &jump);
        // Une poussée : la vitesse remonte **en l'air** (à l'atterrissage, elle remonte
        // aussi, jusqu'à 0, mais ce n'est pas une poussée).
        if k > jump_step && v.airborne && v.vy > before {
            pushes += 1;
        }
        landed |= k > jump_step && !v.airborne;
        assert_eq!((v.y, v.vy), pair[1], "pas {k} après le début du relevé");
    }
    assert!(landed, "le relevé doit aller jusqu'à l'atterrissage");
    assert_eq!(pushes, 3, "poussées après la première (n = 3)");
}

/// Les réglages de l'attaque chargée de `SP_07` propre (EXP-031, relevé 2) : dégâts effectifs
/// 161 (la valeur de la boîte aux lettres du film `charge`), trois phases, boule de 5,0.
#[test]
fn charge_params_of_sp07() {
    let Some(rom) = rom() else {
        return;
    };
    let params = hadron_assets::load_charge_params(rom, BODY, hadron_assets::CLEAN)
        .expect("fiches body et cmn001");
    assert_eq!(params.damage, 161);
    assert_eq!(params.phase_steps, [1, 7, 13]);
    assert_eq!(params.phase_speed.map(Fx32::raw), [6554, 23757, 1638]);
    assert_eq!(params.max_turn, 182);
    assert_eq!(params.sphere_radius.raw(), 20480);
    assert_eq!(params.animation_state(), hadron_sim::charge::ATTACK_STATE);
}
