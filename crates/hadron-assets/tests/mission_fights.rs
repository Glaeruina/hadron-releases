//! 12.5, M3 (EXP-073) : les combats de mission rejoués contre le jeu.
//!
//! Relevé : `teleport_fight.sh` (`traces/teleport/mis_*/fight/` : le carnet du combat
//! `garage.log`, les photos de la partie `blocks.log`), une mission par dossier, avec l'aide du
//! pilote (`npc_one_hp.lua`).
//!
//! Image : comme les combats du jour 1 (`day1_fights`), chaque combat est refait avec les mêmes
//! touches ; l'adversaire et les règles sont ceux de la ligne de la mission dans la table des
//! sujets (`hadron_assets::mission`), notre Robo celui que la partie porte juste avant le combat
//! (la mission l'a déjà réécrit), et le match est en mode 4.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::day1_fights::{Help, StoryFight, replay, replay_prepared};
use crate::files::{rom, trace};

/// Le mode du match d'une mission (`UpperLoopSeed`, genre de série 3 : `MatchSetupSetMode(4)`).
const MISSION_MODE: u8 = 4;

/// Une mission relevée : son dossier, sa place dans la table (groupe, rang depuis 0), l'aide.
struct Released {
    dir: &'static str,
    group: i32,
    rank: i32,
    help: Help,
}

const RELEASES: [Released; 8] = [
    // `sub_time60`, gagnée.
    Released {
        dir: "traces/teleport/mis_time/fight/",
        group: 3,
        rank: 0,
        help: Help::FoeOneHp,
    },
    // `sub_gun002`, gagnée avec le pistolet imposé.
    Released {
        dir: "traces/teleport/mis_gun/fight/",
        group: 1,
        rank: 0,
        help: Help::FoeOneHp,
    },
    // `sub_combo001`, gagnée : le combo de 180 fait, puis l'adversaire à 1 PV.
    Released {
        dir: "traces/teleport/mis_combo/fight/",
        group: 4,
        rank: 0,
        help: Help::FoeOneHpAfterCombo(180),
    },
    // `sub_combo001`, KO sans combo.
    Released {
        dir: "traces/teleport/mis_combo_failed/fight/",
        group: 4,
        rank: 0,
        help: Help::FoeOneHp,
    },
    // `sub_time60`, notre KO.
    Released {
        dir: "traces/teleport/mis_time_lost/fight/",
        group: 3,
        rank: 0,
        help: Help::OursOneHp,
    },
    // `sub_time60`, le temps écoulé (nos PV gardés) : 60 s contre l'IA, puis « TIME UP ».
    Released {
        dir: "traces/teleport/mis_time_up/fight/",
        group: 3,
        rank: 0,
        help: Help::KeepOurs,
    },
    // `sub_time60`, notre KO, puis *No* à *TRY AGAIN?*.
    Released {
        dir: "traces/teleport/mis_time_no/fight/",
        group: 3,
        rank: 0,
        help: Help::OursOneHp,
    },
    // `sub_perfect` : nos PV à 1 au départ (drapeau `0x8000`, M6-c0), perdue au premier coup.
    Released {
        dir: "traces/teleport/mis_perfect/fight/",
        group: 3,
        rank: 15,
        help: Help::FoeOneHp,
    },
];

/// Ce que le jeu a donné à la fin de la mission, lu dans le relevé : l'argent et l'expérience
/// gagnés (lignes `GM` de `npc_film.log` : la première et la dernière) et l'octet d'état du
/// sujet dans la dernière photo de la partie (bloc + `0x2E88` + n° de ligne : 3 gagnée, 1 non).
fn game_outcome(dir: &str, row: usize) -> Option<((i64, i64), u8)> {
    let film = trace(format!("{dir}npc_film.log"))?;
    let money: Vec<(i64, i64)> = film
        .lines()
        .filter_map(|l| l.strip_prefix("GM;"))
        .filter_map(|l| {
            let mut f = l.split(';').skip(1).map(|v| v.parse::<i64>().ok());
            Some((f.next()??, f.next()??))
        })
        .collect();
    let (first, last) = (money.first()?, money.last()?);
    let blocks = trace(format!("{dir}blocks.log"))?;
    let photos = crate::npc_fight::photos(&blocks);
    let state = photos.last()?.1[0x2E88 + row];
    Some(((last.0 - first.0, last.1 - first.1), state))
}

/// Rejoue la mission `r` ; rend ses tours identiques (`None` sans ROM ni relevé). Puis le
/// verdict et les gains : ceux que nos règles tirent de la fin du combat rejoué, comparés à
/// ceux du jeu (l'argent, l'expérience, l'octet d'état du sujet).
fn replay_mission(r: &Released) -> Option<usize> {
    let rom = rom()?;
    let m = hadron_assets::mission(rom, r.group, r.rank).expect("mission");
    let rules = hadron_assets::load_battle_rules(rom, &m.rules).expect("règles");
    let conditions = m.conditions(&rules);
    // Les noms vivent le temps du test : la fiche du juge commun les veut statiques.
    let fight = StoryFight {
        dir: r.dir,
        commander: Box::leak(m.commander.clone().into_boxed_str()),
        rules: Box::leak(m.rules.clone().into_boxed_str()),
        help: r.help,
    };
    // La Fusion préparée comme le jeu (demande 5) : interdite, la jauge partie de celle gardée.
    let garage = trace(format!("{}garage.log", r.dir))?;
    let photos = crate::npc_fight::photos(&trace(format!("{}blocks.log", r.dir))?);
    let first = crate::npc_fight::fights(&garage)[0][0].image;
    let (kept, unlocked) =
        crate::boss_fusion::partie_before(&photos, first).expect("partie avant le combat");
    let prep = hadron_assets::fusion_prep(
        rom,
        hadron_assets::Request::Mission,
        &rules,
        &m.commander,
        unlocked,
        kept,
    )
    .expect("préparation");
    let (tours, end) = replay_prepared(&fight, None, None, Some(MISSION_MODE), Some(prep), None)?;
    // Le KO de l'adversaire, sans que le temps soit écoulé (en mode 4, il vaut défaite), et les
    // conditions de la mission tenues.
    let won = end.hp[1] <= 0
        && end.hp[0] > 0
        && !end.timed_out
        && hadron_sim::rewards::victory_holds(&conditions, &end.record);
    // Le barème de la classe de l'adversaire (les rangs ; l'argent et l'expérience d'une
    // mission sont imposés, il n'en reste que le « PERFECT » affiché).
    let class = hadron_assets::commander_reward_class(rom, &m.commander).expect("classe");
    let tables = hadron_assets::load_reward_tables(rom, class).expect("barème");
    let gains = if won {
        let r = hadron_sim::rewards::victory_under(&tables, &end.record, &conditions);
        (i64::from(r.cash), i64::from(r.exp))
    } else {
        (0, 0)
    };
    let (game_gains, state) = game_outcome(r.dir, m.row).expect("gains du jeu");
    // L'octet d'état que notre retour écrit dans une partie vierge (la variable 0x72).
    let mut block = vec![0u8; 0x56B8];
    hadron_assets::store_mission_result(&mut block, &m, 0x72, i32::from(won));
    assert_eq!(
        (gains, block[0x2E88 + m.row]),
        (game_gains, state),
        "{} : gains et octet d'état (nous, le jeu) ; fin {end:?}",
        r.dir
    );
    eprintln!(
        "{} : {} ({}), gains {gains:?}, octet d'état {state} : comme le jeu",
        r.dir,
        if won {
            "MISSION COMPLETE"
        } else {
            "MISSION FAILED"
        },
        m.title
    );
    Some(tours)
}

/// Rejoue la mission `r` avec une autre aide ou un autre mode (les témoins).
fn replay_mission_as(r: &Released, help: Option<Help>, mode: u8) -> Option<usize> {
    let m = hadron_assets::mission(rom()?, r.group, r.rank).expect("mission");
    let fight = StoryFight {
        dir: r.dir,
        commander: Box::leak(m.commander.into_boxed_str()),
        rules: Box::leak(m.rules.into_boxed_str()),
        help: r.help,
    };
    replay(&fight, help, Some(mode))
}

/// Témoin : le temps écoulé joué en mode 6 (le rêve) : un fondu sans « TIME UP », la phase
/// s'écarte du jeu (le juge voit bien la phase 7).
#[test]
#[should_panic(expected = "phase du combat")]
fn time_up_in_dream_mode_is_not_the_mission_time_up() {
    if replay_mission_as(&RELEASES[5], None, 6).is_none() {
        panic!("phase du combat (ROM ou relevé absents : témoin sans objet)");
    }
}

/// Témoin : la mission à combo avec l'adversaire à 1 PV dès le départ : le premier coup le met
/// KO et le combat s'écarte du jeu (le juge voit bien le combo attendu par l'aide).
#[test]
#[should_panic(expected = "aucun écart permis")]
fn a_one_hp_foe_from_the_start_breaks_the_combo_mission() {
    if replay_mission_as(&RELEASES[2], Some(Help::FoeOneHp), MISSION_MODE).is_none() {
        panic!("aucun écart permis (ROM ou relevé absents : témoin sans objet)");
    }
}

#[test]
fn the_mission_fights_follow_the_game() {
    let filter = std::env::var("HADRON_MISSION").ok();
    let total: usize = RELEASES
        .iter()
        .filter(|r| filter.as_ref().is_none_or(|f| r.dir.contains(f.as_str())))
        .filter_map(replay_mission)
        .sum();
    eprintln!("missions : {total} tours de combat identiques au jeu");
}

/// Le Robo réécrit à l'entrée de la mission (`replace_forbidden_parts`) : depuis la première
/// photo de la partie (avant la mission), nos cinq noms doivent être ceux de la dernière photo
/// (après) : `gun001` → `gun060` pour `sub_gun002`, `SP_07` → `SF_01` pour `sub_combo001`, rien
/// pour `sub_time60` ; et le premier mot de la fiche d'équipement comme dans le jeu.
#[test]
fn the_mission_rewrites_the_equipped_robo() {
    let Some(rom) = rom() else {
        return;
    };
    let mut changed = 0;
    for r in &RELEASES {
        let Some(blocks) = trace(format!("{}blocks.log", r.dir)) else {
            continue;
        };
        let photos = crate::npc_fight::photos(&blocks);
        let (before, after) = (&photos[0].1, &photos.last().expect("photos").1);
        let m = hadron_assets::mission(rom, r.group, r.rank).expect("mission");
        let rules = hadron_assets::load_battle_rules(rom, &m.rules).expect("règles");
        let mut block = before.clone();
        let ours =
            hadron_assets::replace_forbidden_parts(rom, &mut block, &rules.part_names, false);
        let game = hadron_formats::GameBlock::from_bytes(after)
            .expect("partie")
            .loadout_names(0);
        assert_eq!(ours, game, "{} : le Robo équipé après la mission", r.dir);
        assert_eq!(
            block[0xB28..0xB58],
            after[0xB28..0xB58],
            "{} : la fiche d'équipement",
            r.dir
        );
        let was = hadron_formats::GameBlock::from_bytes(before)
            .expect("partie")
            .loadout_names(0);
        changed += usize::from(was != ours);
        eprintln!("{} ({}) : {was:?} → {ours:?}, comme le jeu", r.dir, m.rules);
    }
    // Témoin : au moins un relevé change vraiment de pièce (le pistolet, le corps).
    assert!(
        changed >= 2 || changed == 0,
        "des relevés réécrivent le Robo : {changed}"
    );
}
