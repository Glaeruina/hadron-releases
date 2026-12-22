//! M6-b, b3 (EXP-074) : la Fusion pure préparée comme le jeu, rejouée contre trois relevés.
//!
//! Relevés (`teleport_fight.sh`, carnet `garage.log` avec la jauge des deux Robos, lignes `QS`) :
//! - `hadron18` : le jour 18, `cmd117` (à 1 PV), `cmd099` (Hadron en Fusion automatique) et
//!   `cmd118` (les deux Robos automatiques) ;
//! - `hadron_lv4` : `sub119` au sous-sol, notre Fusion touchée ;
//! - `arcade_fusion` : l'arcade, la variable `0x1B` à 2, trois combats.
//!
//! Image : chaque combat est refait avec les mêmes touches, et la Fusion des deux Robos vient de
//! `hadron_assets::fusion_prep` (la demande, les règles, l'adversaire, la variable `0x1B` et la
//! jauge gardée lues dans la partie juste avant le combat). Le juge commun compare la jauge des
//! deux Robos à chaque tour ; ici, on juge aussi la jauge gardée que la partie montre ensuite
//! (la jauge de fin, puis le gain d'une victoire).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{Request, fusion_prep};
use hadron_formats::GameBlock;

use crate::day1_fights::{End, Help, StoryFight, replay_prepared};
use crate::files::{rom, trace};
use crate::npc_fight::{fights, photos};

/// Les règles des combats de boss du jour 18 (`SetVarYield 0x33` du script de `boss_room_B3`).
const BOSS_RULES: &str = "sys_battle1";
/// Celles de Hadron au sous-sol : `sys_battle` (son mot `+0x2C` remet la jauge après une
/// défaite, ce que la partie relevée montre ; `sys_battle1` ne la remet pas).
const BASEMENT_RULES: &str = "sys_battle";

/// La jauge gardée (bloc + `0xB18`) et la variable `0x1B` de la partie, dans la dernière photo
/// prise avant l'image `image` (rien : `None`).
pub(crate) fn partie_before(photos: &[(i64, Vec<u8>)], image: i64) -> Option<(i32, bool)> {
    let (_, block) = photos.iter().rev().find(|(i, _)| *i < image)?;
    let game = GameBlock::from_bytes(block).ok()?;
    let kept = i32::from_le_bytes([block[0xB18], block[0xB19], block[0xB1A], block[0xB1B]]);
    Some((kept, game.game_var(0x1B) == 2))
}

/// Rejoue le combat `nth` du relevé `dir` contre `commander` (aide `help`), sa Fusion préparée
/// pour la demande `request` depuis `kept` (la jauge gardée ; `None` : celle de la partie
/// d'avant le combat). Rend les tours identiques et la fin.
#[allow(clippy::too_many_arguments)]
fn replay(
    dir: &'static str,
    nth: usize,
    commander: &str,
    rules: &'static str,
    help: Help,
    request: Request,
    kept: Option<i32>,
    dirt_table: Option<&[u8]>,
) -> Option<(usize, End, hadron_assets::FusionPrep)> {
    let rom = rom()?;
    let (garage, blocks) = (
        trace(format!("{dir}garage.log"))?,
        trace(format!("{dir}blocks.log"))?,
    );
    let photos = photos(&blocks);
    let first = fights(&garage)[nth][0].image;
    let (in_game, unlocked) = partie_before(&photos, first).expect("partie avant le combat");
    let battle_rules = hadron_assets::load_battle_rules(rom, rules).expect("règles");
    let prep = fusion_prep(
        rom,
        request,
        &battle_rules,
        commander,
        unlocked,
        kept.unwrap_or(in_game),
    )
    .expect("préparation");
    let fight = StoryFight {
        dir,
        commander: Box::leak(commander.to_owned().into_boxed_str()),
        rules,
        help,
    };
    let (tours, end) = replay_prepared(
        &fight,
        Some(nth),
        None,
        Some(request.match_mode()),
        Some(prep),
        dirt_table,
    )?;
    eprintln!("{dir} combat {nth} ({commander}) : {prep:?}, {tours} tours, fin {end:?}");
    Some((tours, end, prep))
}

/// La jauge gardée après le combat (`UpperLoopComputeRewards` : la jauge de fin, puis le gain
/// d'une victoire au panneau de fin).
fn kept_after(commander: &str, rules: &str, end: &End, prep: &hadron_assets::FusionPrep) -> i32 {
    let rom = rom().expect("ROM");
    let won = end.hp[1] <= 0 && end.hp[0] > 0 && !end.timed_out;
    let rules = hadron_assets::load_battle_rules(rom, rules).expect("règles");
    // Une défaite reprise ou quittée remet la jauge mise de côté avant le combat, si les
    // règles le demandent (`+0x2C`, `UpperLoopRestoreLoadoutParts`).
    if !won && rules.restore_dirt {
        return prep.start[0];
    }
    let gain = if won {
        let class = hadron_assets::commander_reward_class(rom, commander).expect("classe");
        let tables = hadron_assets::load_reward_tables(rom, class).expect("barème");
        hadron_sim::rewards::gauge_gain(&tables, prep.rate(&rules, true), &end.record)
    } else {
        0
    };
    (end.soul + gain).clamp(0, 256)
}

/// Le jour 18 : les trois combats identiques au jeu, jauges comprises (Fusion automatique de
/// Hadron, puis des deux Robos) ; la jauge gardée après `cmd117` (gagné) est celle que le jeu
/// range (la jauge de fin et le gain selon le rang).
#[test]
#[ignore = "lent : trois combats rejoués"]
fn the_day_eighteen_bosses_follow_the_game() {
    const DIR: &str = "traces/teleport/hadron18/fight/";
    // Les règles (variable 0x33 du script) : `sys_battle` pour `cmd118`, où le jeu pose
    // « TRY AGAIN? » (mot `+0x2C` non nul, EXP-074 b4).
    let fights_of = [
        ("cmd117", Help::FoeOneHp, BOSS_RULES),
        ("cmd099", Help::None, BOSS_RULES),
        ("cmd118", Help::None, BASEMENT_RULES),
    ];
    let mut ends = Vec::new();
    for (n, (commander, help, rules)) in fights_of.iter().enumerate() {
        let Some(r) = replay(DIR, n, commander, rules, *help, Request::Story, None, None) else {
            return;
        };
        ends.push(r);
    }
    let preps: Vec<_> = ends.iter().map(|(_, _, p)| p.preparation).collect();
    assert_eq!(
        preps,
        [[1, 1], [1, 2], [2, 2]],
        "préparations (nous, l'adversaire)"
    );
    // La jauge gardée au départ de `cmd099`, lue dans la partie : celle qu'a laissée `cmd117`.
    let (_, end, prep) = &ends[0];
    let blocks = trace(format!("{DIR}blocks.log")).expect("photos");
    let garage = trace(format!("{DIR}garage.log")).expect("carnet");
    let next = fights(&garage)[1][0].image;
    let (game, _) = partie_before(&photos(&blocks), next).expect("partie");
    assert_eq!(
        kept_after("cmd117", BOSS_RULES, end, prep),
        game,
        "jauge gardée après cmd117"
    );
}

/// Hadron au sous-sol : notre Fusion touchée, Hadron permis et plein ; la jauge gardée à la fin.
#[test]
#[ignore = "lent : un combat rejoué"]
fn the_basement_hadron_follows_the_game() {
    const DIR: &str = "traces/teleport/hadron_lv4/fight/";
    let Some((_, end, prep)) = replay(
        DIR,
        0,
        "sub119",
        BASEMENT_RULES,
        Help::None,
        Request::Story,
        None,
        None,
    ) else {
        return;
    };
    assert_eq!(prep.preparation, [1, 1]);
    let blocks = trace(format!("{DIR}blocks.log")).expect("photos");
    let last = photos(&blocks).last().expect("photo").1.clone();
    let game = i32::from_le_bytes([last[0xB18], last[0xB19], last[0xB1A], last[0xB1B]]);
    assert_eq!(
        kept_after("sub119", BASEMENT_RULES, &end, &prep),
        game,
        "jauge gardée à la fin"
    );
}

/// M6-c0, lot c : au jour 8, un corps qui vole (`LT_01`) touche l'écran pendant l'élan de son vol
/// (`FusionActivateDAt`) ; l'adversaire (`cmd046`) lance aussi sa Fusion, jusqu'à sa fin.
#[test]
#[ignore = "lent : un combat rejoué"]
fn a_touch_in_flight_fuses_like_the_game() {
    const DIR: &str = "traces/teleport/air_fusion/fight/";
    let Some((_, _, prep)) = replay(
        DIR,
        0,
        "cmd046",
        BASEMENT_RULES,
        Help::None,
        Request::Story,
        None,
        None,
    ) else {
        return;
    };
    assert_eq!(prep.preparation, [1, 1]);
}

/// L'arcade après le jour 8 : les deux Robos permis ; la jauge de la série part pleine
/// (`ModeRatingSet(0x100)`, mode de jeu 2) et passe d'un combat au suivant (gain 0 de
/// `sys_arcade`).
#[test]
#[ignore = "lent : trois combats rejoués"]
fn the_unlocked_arcade_follows_the_game() {
    const DIR: &str = "traces/teleport/arcade_fusion/fight/";
    let Some(rom) = rom() else { return };
    let Some(garage) = trace(format!("{DIR}garage.log")) else {
        return;
    };
    let sheet = hadron_assets::load_arcade_course(rom, 0).expect("parcours");
    // La table de saleté de la série : pièces propres à l'ouverture (`PartRecordsResetDirt(0)`),
    // puis celle que chaque combat laisse au suivant, comme le client.
    let blocks = trace(format!("{DIR}blocks.log")).expect("photos");
    let mut table = photos(&blocks).first().expect("photo").1.clone();
    hadron_assets::reset_dirt(rom, &mut table).expect("table propre");
    let [body, gun, bomb, pod, legs] = GameBlock::from_bytes(&table)
        .expect("partie")
        .loadout_names(0);
    let loadout = hadron_assets::Loadout {
        body,
        gun,
        bomb,
        pod,
        legs,
    };
    let mut kept = 256;
    // Les trois combats (notre Fusion au premier, puis la jauge et la saleté reprises) ; au
    // troisième, l'airdash sans croix de `TF_02`, nous cachés, garde son regard (tour 1 930).
    assert_eq!(fights(&garage).len(), 3, "trois combats relevés");
    for n in 0..3 {
        let commander = sheet.commander_names()[n].clone();
        let (_, end, prep) = replay(
            DIR,
            n,
            &commander,
            "sys_arcade",
            Help::None,
            Request::Arcade,
            Some(kept),
            Some(&table),
        )
        .expect("combat");
        assert_eq!(prep.preparation, [1, 1], "combat {n}");
        kept = kept_after(&commander, "sys_arcade", &end, &prep);
        if let Some(dirt) = end.dirt {
            hadron_assets::store_dirt(rom, &mut table, &loadout, &dirt);
        }
    }
}
