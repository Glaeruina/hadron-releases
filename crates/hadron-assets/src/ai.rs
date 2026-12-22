//! Le profil d'IA d'un adversaire : sa fiche `perform/commander/<nom>.bin`, préparée pour
//! `hadron_sim::ai` (Phase 10).

use hadron_formats::{COMMANDER_SIZE, Commander, text};
use hadron_rom::Rom;
use hadron_sim::ai::Profile;

use crate::tuning::read_sheet;
use crate::{AssetError, Loadout};

/// L'adversaire entier de la fiche `perform/commander/<name>.bin`, hors IA : son Robo (corps,
/// pistolet, bombe, pod, jambes : `+ 0x000`) et le nom de la fiche de son arène (`+ 0x050`),
/// ceux que `MatchSetupFromRequest` recopie dans la fiche de match `[CRA][CONFIRMÉ EXP-058]`.
pub fn load_commander_robo(rom: &Rom, name: &str) -> Result<(Loadout, String), AssetError> {
    let sheet: Commander = read_sheet(
        rom,
        &format!("perform/commander/{name}.bin"),
        COMMANDER_SIZE,
    )?;
    let [body, gun, bomb, pod, legs] = sheet.parts.map(|part| text(&part));
    Ok((
        Loadout {
            body,
            gun,
            bomb,
            pod,
            legs,
        },
        text(&sheet.stage),
    ))
}

/// La classe du barème des gains de l'adversaire `name` (`perform/commander/<name>.bin` +
/// `0xA8`), celle que `ComputeCombatRewards` passe à [`crate::load_reward_tables`]
/// `[CRA][code lu ; CONFIRMÉ EXP-071]`.
pub fn commander_reward_class(rom: &Rom, name: &str) -> Result<usize, AssetError> {
    let sheet: Commander = read_sheet(
        rom,
        &format!("perform/commander/{name}.bin"),
        COMMANDER_SIZE,
    )?;
    Ok(usize::try_from(sheet.reward_class).unwrap_or(1))
}

/// Le profil de la fiche `perform/commander/<name>.bin` (`cmd002` pour `TF_01`, EXP-058).
pub fn load_ai_profile(rom: &Rom, name: &str) -> Result<Profile, AssetError> {
    let sheet: Commander = read_sheet(
        rom,
        &format!("perform/commander/{name}.bin"),
        COMMANDER_SIZE,
    )?;
    Ok(Profile {
        aim_mode: sheet.launch.aim_mode,
        aim_fix: sheet.launch.aim_fix,
        aim_wait: sheet.launch.wait,
        react_percent: sheet.react.percent,
        can_move: sheet.allowed.moving,
        can_charge: sheet.allowed.charge,
        fusion_rules: sheet.fusion_rules,
        gun: hadron_sim::ai::GunAi {
            allowed: sheet.allowed.gun,
            retry: sheet.gun.retry,
            jump_height: sheet.gun.jump_height,
            curve_distance: sheet.gun.curve_distance,
            curve_chance: sheet.gun.curve_chance,
            chance_hit: sheet.gun.chance_hit,
            chance_miss: sheet.gun.chance_miss,
        },
        bomb: hadron_sim::ai::BombAi {
            allowed: sheet.allowed.bomb,
            retry: sheet.bomb.retry,
            max_distance: sheet.bomb.max_distance,
            chance_seen: sheet.bomb.chance_seen,
            chance_unseen: sheet.bomb.chance_unseen,
            charge_weights: sheet.bomb.charge_weights,
            aim_mode: sheet.bomb.aim_mode,
            aim_lead: sheet.bomb.aim_lead,
            min_charge: sheet.bomb.min_charge,
        },
        pod: hadron_sim::ai::PodAi {
            allowed: sheet.allowed.pod,
            retry: sheet.pod.retry,
            max_distance: sheet.pod.max_distance,
            strafe_length: sheet.pod.strafe_length,
            strafe_angles: sheet.pod.strafe_angles.map(|a| a as i16),
            chance_seen: sheet.pod.chance_seen,
            chance_unseen: sheet.pod.chance_unseen,
            charge_weights: sheet.pod.charge_weights,
        },
        charge_delay: sheet.charge.delay,
        charge_chance: sheet.charge.chance,
        random_jump: hadron_sim::ai::Chance {
            steps: sheet.react.random_jump_steps,
            chance: sheet.react.random_jump_chance,
        },
        air_press: hadron_sim::ai::Chance {
            steps: sheet.react.air_press_steps,
            chance: sheet.react.air_press_chance,
        },
        shot_after_dodge: sheet.react.shot_after_dodge,
        threat_scan_steps: sheet.react.scan_steps,
        waypoint_score: sheet.waypoints.score,
        waypoint_penalty: sheet.waypoints.penalty,
        waypoint_pause: sheet.waypoints.pause,
        charge_reach_factor: sheet.charge.reach_factor,
        scale_percent: [sheet.scale_percent, sheet.scale_percent_transform],
        charge_delay_cap: sheet.charge.delay_cap,
        gun_delay_cap: sheet.gun.delay_cap,
        bomb_delay_cap: sheet.bomb.delay_cap,
        pod_delay_cap: sheet.pod.delay_cap,
        airdash: hadron_sim::ai::AirdashAi {
            mode: sheet.airdash.mode,
            min_distance: sheet.airdash.min_distance,
            max_distance: sheet.airdash.max_distance,
            param: sheet.airdash.param,
            angle: sheet.airdash.angle,
            flag: sheet.airdash.flag,
        },
        escape: hadron_sim::ai::EscapeAi {
            mode: sheet.escape.mode,
            distance: sheet.escape.distance,
            param: sheet.escape.param,
        },
    })
}
