//! 12.4, jour 1, partie c4 (EXP-073) : les combats d'histoire du jour 1 rejoués contre le jeu.
//!
//! Relevé : `story_fights.sh`, une fenêtre par combat (`traces/story/day1/fights/w<s>/out/`) :
//! le carnet du combat (`garage.log` : `M`, `K`, `Q`, `J`) et les photos de la partie
//! (`blocks.log`). L'adversaire était mis à 1 PV par l'aide (`npc_one_hp.lua`) ; le rêve est
//! relevé aussi sans elle (`STORY_ONE_HP=none`, `traces/story/day1/dream/`).
//!
//! Image : comme le combat libre de 11.4 (`npc_fight`), chaque combat est refait avec les mêmes
//! touches, l'adversaire entier de la fiche que le script demande, les règles de sa fiche
//! `subject` (`load_battle_rules`), et notre Robo tel que la partie le porte juste avant le
//! combat (ou celui que les règles imposent) ; les deux Robos sont comparés à chaque tour.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::GameBlock;

use crate::files::{rom, trace};
use crate::npc_fight::{fights, judge_fights, photos};

/// L'aide du relevé (`npc_one_hp.lua`, `HADRON_ONE_HP`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Help {
    /// Aucune (`none`).
    None,
    /// L'adversaire à 1 PV (`foe`) : elle n'écrit que ses PV courants.
    FoeOneHp,
    /// Nos PV remis à leur valeur de départ à chaque fin d'image (`keep`).
    KeepOurs,
    /// Nos PV à 1 (le défaut de `npc_one_hp.lua` : une défaite).
    OursOneHp,
    /// Une mission à combo (`HADRON_COMBO_GOAL`, 12.5) : l'adversaire garde ses PV tant que le
    /// plus gros combo qu'il a subi est sous ce seuil, puis il est mis à 1 PV.
    FoeOneHpAfterCombo(i32),
}

/// Un combat du jour 1 : son dossier de relevé, l'adversaire et les règles (le `BattleStart`
/// du script, rendu par le directeur dans `day1_map`), l'aide du relevé.
pub(crate) struct StoryFight {
    pub(crate) dir: &'static str,
    pub(crate) commander: &'static str,
    pub(crate) rules: &'static str,
    pub(crate) help: Help,
}

const fn fight(dir: &'static str, commander: &'static str, rules: &'static str) -> StoryFight {
    StoryFight {
        dir,
        commander,
        rules,
        help: Help::FoeOneHp,
    }
}

/// Les six combats du relevé du jour 1, dans l'ordre : le rêve, puis les cinq `sys_battle`.
const FIGHTS: [StoryFight; 6] = [
    fight("traces/story/day1/fights/w2000/out/", "eve001", "sys_dream"),
    fight(
        "traces/story/day1/fights/w24000/out/",
        "cmd001",
        "sys_battle",
    ),
    fight(
        "traces/story/day1/fights/w33000/out/",
        "cmd002",
        "sys_battle",
    ),
    fight(
        "traces/story/day1/fights/w38000/out/",
        "cmd004",
        "sys_battle",
    ),
    fight(
        "traces/story/day1/fights/w42000/out/",
        "cmd005",
        "sys_battle",
    ),
    fight(
        "traces/story/day1/fights/w47000/out/",
        "cmd006",
        "sys_battle",
    ),
];

/// Le rêve entier, sans l'aide : notre Robo mis KO au tour 990.
const WHOLE_DREAM: StoryFight = StoryFight {
    dir: "traces/story/day1/dream/w2000/out/",
    commander: "eve001",
    rules: "sys_dream",
    help: Help::None,
};

/// Le rêve tenu jusqu'au bout de ses 30 s (nos PV gardés, `STORY_ONE_HP=keep`) : en mode 6, la
/// pendule à 0 le finit en fondu, sans « TIME UP ».
const TIMED_OUT_DREAM: StoryFight = StoryFight {
    dir: "traces/story/day1/timeup/w2000/out/",
    commander: "eve001",
    rules: "sys_dream",
    help: Help::KeepOurs,
};

/// La fin d'un combat rejoué, vue après son dernier tour : les PV des deux Robos et ce que le
/// jeu retient du combat pour le juger.
#[derive(Clone, Copy, Debug)]
pub(crate) struct End {
    pub(crate) hp: [i32; 2],
    pub(crate) record: hadron_sim::rewards::Fight,
    pub(crate) timed_out: bool,
    /// Notre jauge de Fusion pure à la fin, en 256ᵉ (`StoreCombatInfo` : `gauge << 8 / max`,
    /// `CombatResult + 0x28`).
    pub(crate) soul: i32,
    /// Notre saleté à la sortie du combat (`Fusion::settled_dirt`).
    pub(crate) dirt: Option<hadron_sim::dirt::Dirt>,
}

/// Rejoue `f`, son aide remplacée par `help` et le mode du match par `mode` s'ils sont donnés
/// (les témoins). Rend le nombre de tours identiques (`None` sans ROM ni relevé).
pub(crate) fn replay(f: &StoryFight, help: Option<Help>, mode: Option<u8>) -> Option<usize> {
    replay_to_end(f, help, mode).map(|(n, _)| n)
}

/// Comme [`replay`], avec la fin du combat.
pub(crate) fn replay_to_end(
    f: &StoryFight,
    help: Option<Help>,
    mode: Option<u8>,
) -> Option<(usize, End)> {
    replay_nth(f, None, help, mode)
}

/// Comme [`replay_to_end`], pour le combat n° `nth` d'un relevé qui en compte plusieurs
/// (l'arcade, 12.5) ; `None` : le relevé n'en a qu'un.
pub(crate) fn replay_nth(
    f: &StoryFight,
    nth: Option<usize>,
    help: Option<Help>,
    mode: Option<u8>,
) -> Option<(usize, End)> {
    replay_prepared(f, nth, help, mode, None, None)
}

/// Comme [`replay_nth`], la Fusion pure des deux Robos préparée par `prep` (M6-b :
/// `hadron_assets::fusion_prep`) ; `None` : celle de `load_our_params` (permise et pleine).
pub(crate) fn replay_prepared(
    f: &StoryFight,
    nth: Option<usize>,
    help: Option<Help>,
    mode: Option<u8>,
    prep: Option<hadron_assets::FusionPrep>,
    dirt_table: Option<&[u8]>,
) -> Option<(usize, End)> {
    let end = std::cell::Cell::new(None);
    let rom = rom()?;
    let (Some(text), Some(blocks)) = (
        trace(format!("{}garage.log", f.dir)),
        trace(format!("{}blocks.log", f.dir)),
    ) else {
        return None;
    };
    let mut fights = fights(&text);
    match nth {
        None => assert_eq!(fights.len(), 1, "{} : un seul combat", f.dir),
        Some(n) => fights = vec![fights.swap_remove(n)],
    }
    let photos = photos(&blocks);
    let rules = hadron_assets::load_battle_rules(rom, f.rules).expect("règles");
    // La partie juste avant le combat (la dernière photo d'avant son premier tour ; le rêve
    // commence avant la première photo : la première).
    let start = fights[0][0].image;
    let (_, before) = photos
        .iter()
        .rev()
        .find(|(i, _)| *i < start)
        .unwrap_or(&photos[0]);
    // La table de saleté d'une série (l'arcade : la sienne, hors de la partie), si donnée.
    let game = GameBlock::from_bytes(dirt_table.unwrap_or(before)).expect("partie");
    let loadout = rules.loadout.clone().unwrap_or_else(|| {
        let [body, gun, bomb, pod, legs] = game.loadout_names(0);
        hadron_assets::Loadout {
            body,
            gun,
            bomb,
            pod,
            legs,
        }
    });
    // Les photos sont celles du bloc de partie : pendant le rêve (mode de jeu 6), le jeu tient
    // la saleté dans une autre table (`ModePartRecordsGet` : `0x020C9F1C`), remise à zéro à la
    // demande du match ; la partie, elle, n'est pas salie `[CRA][CONFIRMÉ EXP-073]`.
    // Un relevé à plusieurs combats, l'arcade (mode de jeu 2, demande 4 d'`UpperLoopB`) : la
    // saleté y est tenue hors de la partie aussi `[CRA][CONFIRMÉ EXP-073 : photos inchangées
    // pendant les combats d'arcade_win et arcade_lost]`.
    let photos = if rules.dream || nth.is_some() {
        Vec::new()
    } else {
        photos
    };
    let help = help.unwrap_or(f.help);
    let start_hp = rules.start_hp;
    // Le stylet (M6-b) : le carnet ne le note pas ; les touches du pilote (`play/play.keys`, le
    // film que le relevé rejoue) le donnent, aux mêmes images que le carnet.
    let touched = prep.map_or_else(Default::default, |_| touch_frames(f.dir));
    let (compared, dirt) = judge_fights(
        rom,
        f.dir,
        &fights,
        &photos,
        &game,
        &loadout,
        f.commander,
        (false, false),
        &[None],
        // Les règles, puis l'aide du relevé, qui n'écrit que les PV courants de l'adversaire.
        &|mut t| {
            t.time_limit = rules.time_limit;
            t.game_mode = mode.unwrap_or(rules.game_mode());
            if let Some(p) = prep {
                p.apply(&mut t);
            }
            let t = t.with_start_hp(start_hp);
            match help {
                Help::FoeOneHp => t.with_hp([start_hp[0], 1]),
                Help::OursOneHp => t.with_hp([1, start_hp[1]]),
                _ => t,
            }
        },
        // L'aide qui garde nos PV écrit à chaque fin d'image : après chaque tour, pour nous.
        &|t| {
            end.set(Some(End {
                hp: [t.health.hp, t.foe_hp()],
                record: t.fight_record(),
                timed_out: matches!(t.bout.phase, hadron_sim::bout::Phase::TimeUp { .. })
                    || (t.time_limit != 0 && t.hud_clock() <= 0),
                soul: t
                    .fusion
                    .as_ref()
                    .map_or(0, |f| (f.soul.gauge << 8) / f.soul.max.max(1)),
                dirt: t.fusion.as_ref().and_then(|f| f.settled_dirt()),
            }));
            if help == Help::KeepOurs && t.health.hp < start_hp[0] {
                t.health.hp = start_hp[0];
            }
            // Le combo demandé fait : l'aide écrit 1 dans les PV de l'adversaire.
            if let (Help::FoeOneHpAfterCombo(goal), Some(foe)) = (help, t.foe.as_mut())
                && foe.health.combo.best >= goal
                && foe.health.hp > 1
            {
                foe.health.hp = 1;
            }
        },
        &|image| touched.contains(&image),
    );
    eprintln!(
        "{} ({}, {}, {loadout:?}) : {compared} tours identiques au jeu ; saleté identique à {dirt} photos",
        f.dir, f.commander, f.rules
    );
    Some((compared, end.get().expect("au moins un tour")))
}

/// Les images où le pilote tient le stylet (`Touch@x@y`) dans les touches du film du relevé
/// `dir` (`traces/teleport/<nom>/fight/` → `traces/teleport/<nom>/play/play.keys` : une ligne
/// `image;touches` à chaque changement).
fn touch_frames(dir: &str) -> std::collections::HashSet<i64> {
    let keys = trace(format!("{dir}../play/play.keys")).unwrap_or_default();
    let changes: Vec<(i64, bool)> = keys
        .lines()
        .filter_map(|l| {
            let (image, held) = l.split_once(';')?;
            Some((image.parse().ok()?, held.contains("Touch")))
        })
        .collect();
    let mut out = std::collections::HashSet::new();
    for w in changes.windows(2) {
        if w[0].1 {
            out.extend(w[0].0..w[1].0);
        }
    }
    out
}

#[test]
fn the_day_one_story_fights_follow_the_game() {
    let total: usize = FIGHTS.iter().filter_map(|f| replay(f, None, None)).sum();
    eprintln!("jour 1 : {total} tours de combat identiques au jeu");
}

/// Le rêve entier, sans l'aide (il finit par notre KO, avant les 30 s).
#[test]
fn the_whole_opening_dream_follows_the_game() {
    replay(&WHOLE_DREAM, None, None);
}

/// Le rêve tenu 30 s : il finit tout seul, en fondu (phase 0xE), au même tour que le jeu.
#[test]
fn the_timed_out_dream_follows_the_game() {
    replay(&TIMED_OUT_DREAM, None, None);
}

/// Témoin : l'adversaire laissé à ses PV pleins, le combat s'écarte du jeu au premier coup
/// porté (le juge voit bien les PV).
#[test]
#[should_panic(expected = "aucun écart permis")]
fn a_full_health_foe_breaks_the_story_fight() {
    if replay(&FIGHTS[3], Some(Help::None), None).is_none() {
        panic!("aucun écart permis (ROM ou relevé absents : témoin sans objet)");
    }
}

/// Témoin : le rêve tenu 30 s, mais hors du mode 6 : la pendule à 0 ne le finit pas, la phase
/// s'écarte du jeu (le juge voit bien la fin du temps).
#[test]
#[should_panic(expected = "phase du combat")]
fn the_dream_out_of_mode_6_does_not_end() {
    if replay(&TIMED_OUT_DREAM, None, Some(0)).is_none() {
        panic!("phase du combat (ROM ou relevé absents : témoin sans objet)");
    }
}
