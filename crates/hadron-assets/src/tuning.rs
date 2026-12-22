//! Les réglages de déplacement d'un Robo, à partir de ses fiches (EXP-017, relevé 19).
//!
//! Image : `hadron-sim` sait placer un curseur sur trois crans (`trio_lerp`), mais ne sait
//! pas lire un fichier. Ici, on ouvre les fiches du corps et des jambes, et on donne à
//! chaque réglage son trio et son curseur, dans l'ordre où le jeu le fait (`0x020F9FE4`).

use hadron_formats::{
    BODY_SIZE, BOMB_SIZE, BlastSheet, Body, Bomb, BombShot, COMMON_SIZE, ChargeBlock, Common,
    GUN_SIZE, Gun, HitSheet, LEG_SIZE, Leg, POD_SIZE, Pod, Shot, ShotRange, read_exact,
};
use hadron_fx::{Angle, Fx32};
use hadron_rom::Rom;
use hadron_sim::bomb::{ArcParams, BlastParams, BombParams, ShellParams, ThrowParams};
use hadron_sim::charge::ChargeParams;
use hadron_sim::dirt::{BodyStats, DirtRules, ModeFactors};
use hadron_sim::gun::{GunParams, PhaseParams, ShotParams};
use hadron_sim::hit::{HitParams, effective};
use hadron_sim::pod::PodParams;
use hadron_sim::react::{LavaHit, ReactParams};
use hadron_sim::slide::Bubble;
use hadron_sim::tuning::{BodyTraits, BodyType, CommonTuning, RoboTuning, trio_lerp};
use hadron_sim::walk::SoilAmounts;

use crate::{AssetError, plain_file};

/// La fiche commune de tous les Robos.
pub const COMMON_FILE: &str = "perform/common/cmn001.bin";

/// Le bloc de réglages d'un Robo (`S + 0x39F8..`), comme `0x020F9FE4` le calcule.
/// `[CRA][CONFIRMÉ EXP-017]`
///
/// Les trios en `i16` sont lus par le jeu avec leur signe (`ldrsh`) ; chaque résultat est
/// rangé sur 16 ou 32 bits selon le champ (`strh` garde les 16 bits du bas, d'où `as`).
pub fn robo_tuning(body: &Body, leg: &Leg) -> RoboTuning {
    let c = &leg.cursors;
    // Un trio d'`i16` passé à `trio_lerp`, qui calcule sur 32 bits.
    let wide = |trio: [i16; 3]| trio.map(i32::from);
    let fx = Fx32::from_raw;
    RoboTuning {
        ground_max_speed: fx(trio_lerp(body.ground_max_speed, c.ground_max_speed)),
        ground_accel: fx(trio_lerp(body.ground_accel, c.ground_accel)),
        max_turn: trio_lerp(wide(body.max_turn), c.max_turn) as i16,
        value_3a06: body.value_1f2,
        jump_height: fx(trio_lerp(body.jump_height, c.jump_height)),
        jump_pushes: trio_lerp(body.jump_pushes, c.jump_pushes) as i16,
        air_max_speed: trio_lerp(body.air_max_speed, c.air_max_speed) as u16,
        air_accel: fx(trio_lerp(body.air_accel, c.air_accel)),
        max_landing_lag: trio_lerp(wide(body.landing_lag), c.landing_lag) as i16,
        gravity_factor: trio_lerp(wide(body.gravity_factor), c.gravity_factor) as u16,
        airdash_prep: trio_lerp(wide(body.airdash_prep), c.airdash_prep) as i16,
        airdash_lag_bonus: trio_lerp(wide(body.airdash_lag_bonus), c.airdash_lag_bonus) as i16,
        value_3a1c: fx(trio_lerp(body.trio_1b0, c.trio_1b0)),
        airdash_steps: trio_lerp(wide(body.airdash_steps), c.airdash_steps) as u16,
        airdash_speed: fx(trio_lerp(body.airdash_speed, c.airdash_speed)),
        // Les deux compteurs ne passent pas par un curseur : corps + jambes.
        airdash_count: body.airdash_count.wrapping_add(leg.airdash_bonus),
        extra_count: body.extra_count.wrapping_add(leg.extra_bonus),
    }
}

/// Les réglages communs, lus dans `cmn001.bin`. `[CRA][CONFIRMÉ EXP-017]`
pub fn common_tuning(common: &Common) -> CommonTuning {
    CommonTuning {
        sharp_threshold: common.factors.defense[0],
        gravity_base: common.gravity_base,
        reference_fall: Fx32::from_raw(common.reference_fall),
        shot_descent: Fx32::from_raw(common.shot_descent),
        pod_gesture: common.pod_gesture,
        hadron_pod_gesture: common.hadron_pod_gesture,
        hadron_bomb_pause: common.hadron_bomb_pause,
    }
}

/// Lit les fiches d'un corps et d'une paire de jambes (chemins dans la ROM, par exemple
/// `perform/body/SP_07.bin` et `perform/leg/leg001.bin`) et la fiche commune, puis calcule
/// leurs réglages.
pub fn load_tuning(
    rom: &Rom,
    body_path: &str,
    leg_path: &str,
) -> Result<(RoboTuning, CommonTuning), AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let leg: Leg = read_sheet(rom, leg_path, LEG_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok((robo_tuning(&body, &leg), common_tuning(&common)))
}

/// La bulle de collision d'un Robo, d'après sa fiche de corps (`0x020E5160`) :
/// rayon = `fx32 [body + 0x234]`, hauteur = `(s16 [body + 0x232] × height) >> 8`.
/// `height` = `[objet + 0x20]` du jeu, la hauteur visée du Robo (`S + 0x324`, hauteur de repos de
/// `jnt_base` du modèle sans l'échelle, écrite à la création, `0x020FB1D4`
/// `[CRA][CONFIRMÉ EXP-025]`, docs/re/memory-map.md) ; `SP_07` : 30 473 relevé.
/// `[CRA][CONFIRMÉ EXP-018]`
pub fn load_bubble(rom: &Rom, body_path: &str, height: Fx32) -> Result<Bubble, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(Bubble {
        radius: Fx32::from_raw(body.bubble_radius),
        lift: Fx32::from_raw(i32::from(body.bubble_lift).wrapping_mul(height.raw()) >> 8),
        lift_factor: body.bubble_lift,
    })
}

/// Le rayon de la sphère de touche d'un Robo (`fx32 [body + 0x23C]`, lu par `0x020E5104`)
/// `[CRA][CONFIRMÉ EXP-020]`.
pub fn load_hit_radius(rom: &Rom, body_path: &str) -> Result<Fx32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(Fx32::from_raw(body.hit_radius))
}

/// Le rayon du cercle de poussée entre Robos (`fx32 [body + 0x238]`, lu par `0x020E5028`)
/// `[CRA][CONFIRMÉ EXP-021]`.
pub fn load_push_radius(rom: &Rom, body_path: &str) -> Result<Fx32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(Fx32::from_raw(body.push_radius))
}

/// Ce que la fiche d'un corps change au mouvement hors du bloc de réglages : son type
/// (`body + 0x1AC`), l'inclinaison et la gravité de l'élan de l'airdash (`+0x1C0`, `+0x1BE`)
/// `[CRA]` (code lu, EXP-025).
pub fn load_body_traits(rom: &Rom, body_path: &str) -> Result<BodyTraits, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(BodyTraits {
        body_type: BodyType(body.body_type),
        airdash_tilt: body.airdash_tilt,
        frozen_rush: body.frozen_rush != 0,
        bubble_radius: body.bubble_radius,
    })
}

/// Les saletés que le pas d'un Robo ajoute lui-même (EXP-062) : celle d'un airdash (fiche des
/// jambes `+0xA0`) et celle de l'attaque chargée en l'air (fiche du corps `+0x42`).
pub fn load_soil_amounts(
    rom: &Rom,
    body_path: &str,
    leg_path: &str,
) -> Result<SoilAmounts, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let leg: Leg = read_sheet(rom, leg_path, LEG_SIZE)?;
    Ok(SoilAmounts {
        airdash: leg.soil,
        air_charge: body.air_charge_soil,
    })
}

/// L'échelle du dessin d'un corps (`fx32 [body + 0x244]`, `Body::model_scale` : 1,0 ; 1,3 ou
/// 1,5), lue par `0x020F4CC0` `[CRA]` (code lu).
pub fn load_model_scale(rom: &Rom, body_path: &str) -> Result<i32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(body.model_scale)
}

/// La « taille » d'un corps (`fx32 [body + 0x24]`, `Body::size` : 12,8 pour `SP_07`) : cadrage
/// de la fin du combat, et argument de l'effet `SB_OFF` (échelle = taille / 10) `[CRA][code lu ;
/// CONFIRMÉ EXP-041, EXP-046]`.
pub fn load_body_size(rom: &Rom, body_path: &str) -> Result<i32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(body.size)
}

/// La saleté d'une pièce propre (niveaux 1 et 2 : multiplicateur 256 = 100 %, EXP-007). Les
/// pièces du développeur sont au niveau 1 dans les relevés (EXP-007, essai 12).
pub const CLEAN: u16 = 256;

/// L'attaque effective au pistolet d'un corps (`s16 [objet + 0x79C]`, passée à `AddHit`) :
/// `power[0]` de la fiche `body` (`+0x198`), la saleté du pistolet, et le facteur du pistolet de
/// `cmn001` en combat normal (colonne 1 : 307) `[CRA][CONFIRMÉ EXP-007]` ; `SP_07` propre : 312
/// `[CRA][CONFIRMÉ EXP-020]` (relevés 1 et 2).
pub fn load_gun_attack(rom: &Rom, body_path: &str, gun_dirt: u16) -> Result<i32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    // `power` est lu signé par le jeu (`ldrsh`) : `as i16`.
    Ok(effective(
        body.power[0] as i16,
        gun_dirt,
        common.factors.power[0][1],
    ))
}

/// Les réglages de l'attaque chargée d'un corps (EXP-031) : la fiche `body + 0x270..0x2A3`
/// (`Body::charge`) telle quelle, et les **dégâts effectifs** (`s16 [objet + 0x7A2]`,
/// `0x02101804`) : `damage` (`+0x274`), la saleté du corps sous la forme `512 − saleté`
/// (`DirtEffects::body`), et le facteur `extra` de `cmn001` en combat normal (colonne 1 : 307).
/// `SP_07` propre : 135 → **161** `[CRA][CONFIRMÉ EXP-031]` (relevé 2, boîte aux lettres).
pub fn charge_params(body: &Body, common: &Common, body_dirt: u16) -> ChargeParams {
    // Rangé sur 16 bits par le jeu (`strh`) : `as i16`.
    let damage = effective(
        body.charge.damage,
        512u16.wrapping_sub(body_dirt),
        common.factors.extra[1],
    ) as i16;
    block_params(&body.charge, damage)
}

/// L'attaque chargée **en l'air** d'un corps à `body + 0x1FA` = 2 (`UG_05`), `None` pour les
/// autres : X en l'air ne fait rien chez eux (`0x020F6394`–`0x020F63B8`). Les réglages sont
/// ceux de `cmn001 + 0xA4` (`Common::air_charge`, fiche `cmn001 + 0x84` rangée dans
/// `[objet + 0x730]`, `0x020F63D8`) ; les dégâts, ceux de la fiche du corps (`objet + 0x7A2`,
/// lus par la touche en `0x020F79D0`, comme au sol) `[CRA][CONFIRMÉ EXP-037]` (code lu ; film
/// `body_UG_05`).
pub fn air_charge_params(body: &Body, common: &Common, body_dirt: u16) -> Option<ChargeParams> {
    (body.value_1fa == 2).then(|| {
        let damage = charge_params(body, common, body_dirt).damage;
        block_params(&common.air_charge, damage)
    })
}

/// [`air_charge_params`] depuis la ROM.
pub fn load_air_charge_params(
    rom: &Rom,
    body_path: &str,
    body_dirt: u16,
) -> Result<Option<ChargeParams>, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(air_charge_params(&body, &common, body_dirt))
}

/// Un bloc d'attaque chargée (`body + 0x270` ou `cmn001 + 0xA4`) tel quel, avec les dégâts
/// effectifs `damage`.
fn block_params(c: &ChargeBlock, damage: i16) -> ChargeParams {
    ChargeParams {
        flags: c.flags,
        frozen_phases: c.frozen_phases,
        alt_animation: c.alt_animation,
        damage,
        knock_speed: c.knock_speed,
        knock_angle: c.knock_angle,
        max_turn: c.max_turn,
        phase_speed: c.phase_speed.map(Fx32::from_raw),
        phase_steps: c.phase_steps,
        phase_angle: c.phase_angle.map(Angle::from_raw),
        sphere_radius: Fx32::from_raw(c.sphere_radius),
        sphere_forward: Fx32::from_raw(c.sphere_forward),
        sphere_lift: Fx32::from_raw(c.sphere_lift),
    }
}

/// [`charge_params`] depuis la ROM.
pub fn load_charge_params(
    rom: &Rom,
    body_path: &str,
    body_dirt: u16,
) -> Result<ChargeParams, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(charge_params(&body, &common, body_dirt))
}

/// La défense effective d'un corps (`u16 [objet + 0x7A4]`, lue par le retrait des PV) :
/// `defense` de la fiche `body` (`+0x186`), la saleté du corps, et le facteur de défense de
/// `cmn001` en combat normal (colonne 1 : 256) `[CRA][CONFIRMÉ EXP-007]` ; `SP_05` propre : 256
/// `[CRA][CONFIRMÉ EXP-020]` (relevés 1 et 2). Le jeu la range sur 16 bits (`as u16`).
pub fn load_defense(rom: &Rom, body_path: &str, body_dirt: u16) -> Result<u16, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(effective(body.defense, body_dirt, common.factors.defense[1]) as u16)
}

/// Les réglages de la réaction d'un corps aux coups reçus (EXP-022) : usure, défense effective
/// (comme [`load_defense`]), reculs, durées du sursaut et du DOWN, dégâts à terre, le drapeau
/// `+0x1FA` = 1, et deux réglages communs (`cmn001`) : invulnérabilité après le DOWN, DOWN du
/// genre 6. Les champs lus signés par le jeu (`ldrsh`) le sont ici aussi (`as i16`).
pub fn load_react_params(
    rom: &Rom,
    body_path: &str,
    body_dirt: u16,
) -> Result<ReactParams, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(ReactParams {
        endurance: body.endurance as i16,
        defense: load_defense(rom, body_path, body_dirt)?,
        recoil: body.recoil,
        stun_time: body.stun_time as i16,
        down_time: body.down_time as i16,
        // La 5ᵉ case : `body + 0x198` (`power[0]`), lue signée, pour le genre 6 à terre.
        down_damage: [
            body.down_damage[0],
            body.down_damage[1],
            body.down_damage[2],
            body.down_damage[3],
            body.power[0] as i16,
        ],
        long_down_time: common.long_down_time,
        guard_time: common.guard_time,
        steady: body.value_1fa == 1,
        lava: LavaHit {
            launch: common.lava.launch,
            weight: common.lava.weight,
            damage: common.lava.damage,
        },
    })
}

/// Les réglages d'un pistolet porté par un corps (EXP-019) : les deux blocs de tir de la fiche
/// `gun` (rafale, dispersion, phases du vol), l'attente après la dernière salve, et le
/// multiplicateur de vulnérabilité du corps.
pub fn gun_params(gun: &Gun, body: &Body) -> GunParams {
    // Deux petites fonctions locales : la même traduction pour chaque phase, et pour le bloc
    // « sol » comme pour le bloc « air ».
    let phase = |r: &ShotRange| PhaseParams {
        nose: Fx32::from_raw(r.nose),
        stop_time: r.stop_time,
        track_self: r.track_self != 0,
        quench: r.field_0a != 0,
        duration: r.duration,
        yaw_rate: r.yaw_rate,
        pitch_rate: r.pitch_rate,
        speed: Fx32::from_raw(r.speed),
        // La fiche du coup (`+0x18..+0x2F`), telle qu'`AddHit` la lit : les dégâts sont lus
        // signés (`ldrsh`), d'où `as i16`.
        hit: HitParams {
            damage: r.damage as i16,
            hit_1a: r.hit_1a,
            hit_1c: r.hit_1c,
            hit_20: r.hit_20,
            hitstun: r.hitstun,
            hit_24: r.hit_24,
            hit_28: r.hit_28,
            hit_2c: r.hit_2c,
            hit_2e: r.hit_2e,
        },
    };
    let shot = |s: &Shot| ShotParams {
        yaw_offset: Angle::from_raw(s.yaw_offset),
        soil: s.soil,
        pitch_offset: Angle::from_raw(s.pitch_offset),
        startup: s.startup,
        volleys: s.volleys,
        per_volley: s.per_volley,
        fan_around_up: s.fan_around_up != 0,
        interval: s.interval,
        recovery: s.recovery,
        spread_range: s.spread_range,
        keep_height: s.keep_height != 0,
        spread: s.spread,
        fan_base: s.fan_base,
        fan_step: s.fan_step,
        // `map` applique la traduction à chacune des 3 tranches et rend un tableau de 3.
        phases: s.ranges.each_ref().map(phase),
    };
    GunParams {
        ground: shot(&gun.ground),
        air: shot(&gun.air),
        last_volley_wait: gun.last_volley_wait,
        homing_front_only: gun.homing_front_only != 0,
        // Le jeu lit ce champ avec `ldrsh` (signé) : on garde ses 16 bits tels quels.
        stun_time: body.stun_time as i16,
        sound_phase: gun.sound_phase,
    }
}

/// Lit une fiche `gun` et une fiche `body` (chemins dans la ROM, par exemple
/// `perform/gun/gun001.bin` et `perform/body/SP_07.bin`), puis calcule les réglages du
/// pistolet.
pub fn load_gun_params(
    rom: &Rom,
    gun_path: &str,
    body_path: &str,
) -> Result<GunParams, AssetError> {
    let gun: Gun = read_sheet(rom, gun_path, GUN_SIZE)?;
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    Ok(gun_params(&gun, &body))
}

/// L'explosion d'un bloc de bombe ou d'une fiche de pod (même forme, même code, EXP-030).
fn blast_params(b: &BlastSheet) -> BlastParams {
    BlastParams {
        balls: b.balls,
        interval: b.interval,
        grow: b.grow,
        hold: b.hold,
        grown_radius: Fx32::from_raw(b.grown_radius),
        final_radius: Fx32::from_raw(b.final_radius),
        height: b.height,
        from_owner: b.from_owner != 0,
    }
}

/// La fiche du coup d'une bombe ou d'un pod. Comme pour le pistolet, les dégâts sont lus
/// signés par `AddHit` (`ldrsh`).
fn hit_params(h: &HitSheet) -> HitParams {
    HitParams {
        damage: h.damage as i16,
        hit_1a: h.hit_1a,
        hit_1c: h.hit_1c,
        hit_20: h.hit_20,
        hitstun: h.hitstun,
        hit_24: h.hit_24,
        hit_28: h.hit_28,
        hit_2c: h.hit_2c,
        hit_2e: h.hit_2e,
    }
}

/// Les réglages d'un pod (EXP-030) : la fiche `pod` traduite champ par champ.
pub fn pod_params(pod: &Pod) -> PodParams {
    let fx = Fx32::from_raw;
    PodParams {
        max_in_flight: pod.max_in_flight,
        soil: pod.soil,
        per_launch: pod.per_launch,
        fan: pod.fan,
        life: pod.life,
        fuse_radius: fx(pod.fuse_radius),
        fuse_half_height: fx(pod.fuse_half_height),
        first_angle: pod.first_angle,
        last_angle: pod.last_angle,
        middle_turn: pod.middle_turn,
        fast_allowed: pod.fast_allowed != 0,
        turn: pod.turn,
        speed: pod.speed.map(fx),
        hover: pod.hover.map(fx),
        fast_angle: pod.fast_angle,
        fast_pause: pod.fast_pause,
        fast_distance: fx(pod.fast_distance),
        tilt: pod.tilt,
        lead_steps: pod.lead_steps,
        lead_speed: pod.lead_speed.map(fx),
        bounce: pod.bounce != 0,
        bubble: fx(pod.bubble),
        charge: pod.charge != 0,
        charge_steps: pod.charge_steps,
        charged_damage: pod.charged_damage,
        charged_size: pod.charged_size,
        class: pod.class,
        blast: blast_params(&pod.blast),
        hit: hit_params(&pod.hit),
    }
}

/// Lit une fiche `pod` (par exemple `perform/pod/pod001.bin`) et la traduit en réglages.
pub fn load_pod_params(rom: &Rom, pod_path: &str) -> Result<PodParams, AssetError> {
    Ok(pod_params(&read_sheet(rom, pod_path, POD_SIZE)?))
}

/// Les réglages d'une bombe (EXP-028) : les deux blocs de lancer de la fiche `bomb`, le rayon de
/// la fusée de proximité, le type des coups, et le délai de visée de la fiche commune.
pub fn bomb_params(bomb: &Bomb, common: &Common) -> BombParams {
    let fx = Fx32::from_raw;
    let throw = |b: &BombShot| ThrowParams {
        shells_per_volley: b.shells_per_volley,
        charge: b.charge != 0,
        charge_steps: b.charge_steps,
        charged_damage: b.charged_damage,
        charged_size: b.charged_size,
        lead: b.lead,
        cooldown: b.cooldown,
        fuse: b.fuse,
        lock_on: b.lock_on != 0,
        after_arc: b.after_arc != 0,
        interval: b.interval,
        speed: fx(b.speed),
        blast: blast_params(&b.blast),
        hit: hit_params(&b.hit),
        shells: b.shells.map(|e| ShellParams {
            offset_side: fx(e.offset_side),
            target_lift: fx(e.target_lift),
            offset_along: fx(e.offset_along),
            arc: ArcParams {
                lift: fx(e.arc_lift),
                sway: fx(e.arc_sway),
            },
        }),
    };
    BombParams {
        fuse_radius: fx(bomb.fuse_radius),
        soil: bomb.soil,
        class: bomb.class,
        aim_delay: common.bomb_aim_delay,
        ai_reach: fx(common.ai_bomb_reach),
        ground: throw(&bomb.ground),
        air: throw(&bomb.air),
    }
}

/// Lit une fiche `bomb` (par exemple `perform/bomb/bomb001.bin`) et la fiche commune, et les
/// traduit en réglages.
pub fn load_bomb_params(rom: &Rom, bomb_path: &str) -> Result<BombParams, AssetError> {
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(bomb_params(
        &read_sheet(rom, bomb_path, BOMB_SIZE)?,
        &common,
    ))
}

/// L'attaque effective d'un corps à la bombe (`s16 [objet + 0x79E]`) : `power[1]` de la fiche
/// `body` (`+0x19A`), la saleté de la bombe, et le facteur de `cmn001` (EXP-007) ; 312 pour
/// `SP_07` propre, comme au pistolet `[CRA][CONFIRMÉ EXP-028]` (relevé 2 : `AddHit` le reçoit).
pub fn load_bomb_attack(rom: &Rom, body_path: &str, bomb_dirt: u16) -> Result<i32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(effective(
        body.power[1] as i16,
        bomb_dirt,
        common.factors.power[1][1],
    ))
}

/// L'attaque effective d'un corps au pod (`s16 [objet + 0x7A0]`) : `power[2]` de la fiche
/// `body` (`+0x19C`), la saleté du pod, et le facteur de `cmn001` ; 312 pour `SP_07` propre
/// `[CRA][CONFIRMÉ EXP-030]` (relevé 2, ligne `C`). Le choix de `power[2]` (et non `[1]`, la
/// bombe) est vérifié : le jeu calcule `+0x7A0` depuis `body + 0x19C` (code lu, `0x02101804`,
/// docs/re/systems/damage.md ; bombes et pods rejoués identiques au jeu, EXP-028 et EXP-030).
pub fn load_pod_attack(rom: &Rom, body_path: &str, pod_dirt: u16) -> Result<i32, AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok(effective(
        body.power[2] as i16,
        pod_dirt,
        common.factors.power[2][1],
    ))
}

/// Les règles de la saleté, tirées de `cmn001` (paliers `+0x66C`, effets `+0x690`) pour
/// `hadron_sim::dirt` `[CRA][CONFIRMÉ EXP-007]` (paliers, pistolet, corps) et
/// `[CRA][CONFIRMÉ EXP-032]` (toutes les pièces, jambes).
pub fn dirt_rules(common: &Common) -> DirtRules {
    let e = &common.dirt_effects;
    DirtRules {
        thresholds: common.dirt_thresholds,
        body: e.body,
        gun: e.gun,
        bomb: e.bomb,
        pod: e.pod,
        legs: e.legs,
        contact_step: common.contact_step,
    }
}

/// Les valeurs de la fiche `body` reprises par les multiplicateurs. `power` est lu signé par
/// le jeu (`ldrsh`) : `as i16`.
pub fn body_stats(body: &Body) -> BodyStats {
    BodyStats {
        defense: body.defense,
        power: body.power.map(|p| p as i16),
        damage: body.charge.damage,
    }
}

/// Les facteurs des multiplicateurs de `cmn001` (`+0x08..0x2F`).
pub fn mode_factors(common: &Common) -> ModeFactors {
    let f = &common.factors;
    ModeFactors {
        defense: f.defense,
        power: f.power,
        extra: f.extra,
    }
}

/// De quoi faire la Fusion pure d'un corps (EXP-032) : règles de la saleté, valeurs de la
/// fiche reprises par les multiplicateurs, facteurs des modes, et le maximum de la jauge
/// (`cmn001 + 0x80`, 450) ; et si le corps est « stable » (`body + 0x1FA` = 1 : la scène le
/// dessine 8,0 plus bas).
pub fn load_fusion_rules(
    rom: &Rom,
    body_path: &str,
) -> Result<(DirtRules, BodyStats, ModeFactors, i32, bool), AssetError> {
    let body: Body = read_sheet(rom, body_path, BODY_SIZE)?;
    let common: Common = read_sheet(rom, COMMON_FILE, COMMON_SIZE)?;
    Ok((
        dirt_rules(&common),
        body_stats(&body),
        mode_factors(&common),
        common.fusion_threshold as i32,
        body.value_1fa == 1,
    ))
}

/// Une fiche `perform`, en clair, décodée : `read_sheet::<Gun>(rom, "perform/gun/gun001.bin",
/// GUN_SIZE)` (le type et la taille viennent de `hadron-formats`).
pub fn read_sheet<T>(rom: &Rom, path: &str, size: usize) -> Result<T, AssetError>
where
    T: binrw::BinRead,
    for<'a> T::Args<'a>: Default,
{
    read_exact(&plain_file(rom, path)?, size).map_err(|source| AssetError::Format {
        path: path.to_owned(),
        source,
    })
}
