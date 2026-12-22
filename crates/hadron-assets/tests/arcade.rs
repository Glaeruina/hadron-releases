//! 12.5, l'arcade (EXP-073) : les parcours relevés rejoués contre le jeu.
//!
//! Relevé : `teleport_fight.sh` avec `HADRON_ARCADE=1` (`traces/teleport/arcade_*/fight/` : le
//! carnet des combats `garage.log`, les photos de la partie `blocks.log`, et le carnet de
//! l'arcade `arcade.log` d'`arcade_probe.lua` : `E` ce que reçoit le calcul du score d'un
//! combat, `P` son détail, `S` la fiche de la séance).
//!
//! Image : chaque combat du parcours est refait avec les mêmes touches contre l'adversaire de la
//! fiche du parcours (`hadron_sim::arcade`) ; sa fin (PV, durée, combo, issue) doit être celle
//! que le jeu passe au calcul du score, puis notre score celui du panneau du jeu ; enfin le
//! classement, les trophées et ce que le parcours écrit dans la partie.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::GameBlock;
use hadron_sim::arcade::{Session, fight_score, open_courses, results, run_result, trophies};

use crate::day1_fights::{Help, StoryFight, replay_nth};
use crate::files::{rom, trace};
use crate::npc_fight::{fights, photos};

/// Le mode du match de l'arcade (`Match + 0xCC`, ligne `MM` du carnet) [CRA][CONFIRMÉ EXP-073].
const ARCADE_MODE: u8 = 3;
/// La fiche des règles de la série (`ArcadeModeRun`, demande 4 d'`UpperLoopB`).
const RULES: &str = "sys_arcade";
/// La variable du script qui reçoit le résultat (`ArcadeRun 0x53`, `sta_ac_room`).
const RESULT_VAR: usize = 0x53;

/// Un parcours relevé : son dossier et l'aide du pilote.
struct Released {
    dir: &'static str,
    help: Help,
}

const RELEASES: [Released; 3] = [
    // Le parcours Lv. 1 gagné, l'adversaire à 1 PV : les trois trophées.
    Released {
        dir: "traces/teleport/arcade_win/fight/",
        help: Help::FoeOneHp,
    },
    // Les vrais combats : le premier gagné (PV entamés, un combo), puis la fin du temps.
    Released {
        dir: "traces/teleport/arcade_real/fight/",
        help: Help::None,
    },
    // Le premier combat perdu (nos PV à 1).
    Released {
        dir: "traces/teleport/arcade_lost/fight/",
        help: Help::OursOneHp,
    },
];

/// Ce que le jeu passe au calcul du score (ligne `E`) : nos PV sur 1 000 (`+0x14`), la durée en
/// pas (`+0x1C`), le combo (`+0x20`), l'issue (`+0x60` : 2 victoire), nos cinq pièces ; puis
/// le détail du score (ligne `P` qui suit).
struct Scored {
    hp: i32,
    duration: i32,
    combo: i32,
    outcome: i32,
    loadout: [String; 5],
    panel: Vec<i32>,
}

fn scored(log: &str) -> Vec<Scored> {
    let mut out: Vec<Scored> = Vec::new();
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "E" => {
                let w: Vec<i32> = f[5]
                    .split(',')
                    .map(|v| u32::from_str_radix(v, 16).expect("hexa") as i32)
                    .collect();
                let names: Vec<String> = f[6].split(',').map(str::to_owned).collect();
                out.push(Scored {
                    hp: w[0x14 / 4],
                    duration: w[0x1C / 4],
                    combo: w[0x20 / 4],
                    outcome: w[0x60 / 4],
                    loadout: names.try_into().expect("cinq pièces"),
                    panel: Vec::new(),
                });
            }
            "P" => {
                out.last_mut().expect("E avant P").panel =
                    f[2..].iter().map(|v| v.parse().expect("nombre")).collect();
            }
            _ => {}
        }
    }
    out
}

/// Les derniers mots de la fiche `S` (lignes `S` : décalage → valeur).
fn session_words(log: &str) -> std::collections::HashMap<usize, u32> {
    let mut out = std::collections::HashMap::new();
    for line in log.lines().filter_map(|l| l.strip_prefix("S;")) {
        for pair in line.split(';').nth(1).unwrap_or("").split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                out.insert(
                    usize::from_str_radix(k, 16).expect("hexa"),
                    u32::from_str_radix(v, 16).expect("hexa"),
                );
            }
        }
    }
    out
}

/// Rejoue le parcours `r` ; rend ses tours de combat identiques (`None` sans ROM ni relevé).
/// `money_once` (le témoin) : l'argent des trophées compté une seule fois.
fn replay_course(r: &Released, money_once: bool) -> Option<usize> {
    let rom = rom()?;
    let (Some(log), Some(garage), Some(blocks)) = (
        trace(format!("{}arcade.log", r.dir)),
        trace(format!("{}garage.log", r.dir)),
        trace(format!("{}blocks.log", r.dir)),
    ) else {
        return None;
    };
    let photos = photos(&blocks);
    let (before, after) = (&photos[0].1, &photos.last().expect("photos").1);
    // Le parcours : un seul proposé dans nos relevés (les drapeaux de l'arcade valent 1).
    assert_eq!(
        open_courses(hadron_assets::arcade_flags(before)),
        1,
        "{} : un parcours",
        r.dir
    );
    let course = 0;
    let sheet = hadron_assets::load_arcade_course(rom, course).expect("parcours");
    let loadout = GameBlock::from_bytes(before)
        .expect("partie")
        .loadout_names(0);
    let game = scored(&log);
    let count = fights(&garage).len();
    assert_eq!(
        game.len(),
        count,
        "{} : un calcul du score par combat",
        r.dir
    );
    let mut session = Session::new(course);
    let mut tours = 0;
    let mut all_won = true;
    for (n, g) in game.iter().enumerate() {
        let commander = sheet.commander_names()[n].clone();
        let fight = StoryFight {
            dir: r.dir,
            commander: Box::leak(commander.into_boxed_str()),
            rules: RULES,
            help: r.help,
        };
        let (t, end) = replay_nth(&fight, Some(n), None, Some(ARCADE_MODE))?;
        tours += t;
        let won = end.hp[1] <= 0 && end.hp[0] > 0 && !end.timed_out;
        let rec = end.record;
        assert_eq!(
            (won, rec.hp_1000, rec.duration, rec.best_combo),
            (g.outcome == 2, g.hp, g.duration, g.combo),
            "{} combat {n} : issue, PV, durée, combo (nous, le jeu)",
            r.dir
        );
        assert_eq!(loadout, g.loadout, "{} combat {n} : nos pièces", r.dir);
        let illegal = hadron_assets::illegal_part_count(rom, &loadout);
        let s = fight_score(won, &rec, sheet.time_limit, illegal);
        let ours = vec![
            s.hp,
            s.hp_points,
            s.tenths,
            s.time_points,
            s.combo,
            s.combo_points,
            s.illegal,
            s.rate,
            if won { 100 } else { 0 },
            0,
        ];
        assert_eq!(ours, g.panel, "{} combat {n} : le panneau de score", r.dir);
        session.record_fight(won, s.score, &loadout);
        all_won &= won;
        eprintln!(
            "{} combat {n} ({}) : {t} tours, score {} : comme le jeu",
            r.dir, fight.commander, s.score
        );
    }
    // Le classement (cinq victoires) et ce que le parcours écrit dans la partie.
    let mut block = before.clone();
    let won = all_won && session.fought == 5;
    if won {
        let res = results(&session);
        let words = session_words(&log);
        let word = |k: usize| words.get(&k).copied().unwrap_or(0) as i32;
        assert_eq!(
            (res.sum, res.total, res.parts as i32, res.multiplier),
            (word(0x24), word(0x28), word(0x2C), word(0x1B8)),
            "{} : somme, total, pièces, multiplicateur",
            r.dir
        );
        let mut flags = block[hadron_assets::ARCADE_COURSE_FLAGS + course];
        let got = trophies(res.total, &sheet.thresholds, &sheet.awards, &mut flags);
        hadron_assets::store_arcade_course(&mut block, &session, res.total, &got);
        if money_once {
            let once: i32 = got.iter().map(|t| t.award).sum();
            let m = u32::from_le_bytes(block[0x18..0x1C].try_into().expect("argent"));
            block[0x18..0x1C].copy_from_slice(&m.wrapping_sub(once as u32).to_le_bytes());
        }
        eprintln!("{} : total {}, trophées {got:?}", r.dir, res.total);
    }
    let at = hadron_assets::game_var_at(RESULT_VAR);
    block[at..at + 4].copy_from_slice(&run_result(course, won).to_le_bytes());
    for (what, range) in [
        ("l'argent", 0x18..0x1C),
        ("l'arcade (drapeaux, records, trophées)", 0x2EEC..0x2F24),
        ("la variable du résultat", at..at + 4),
    ] {
        assert_eq!(block[range.clone()], after[range], "{} : {what}", r.dir);
    }
    Some(tours)
}

#[test]
fn the_arcade_courses_follow_the_game() {
    let filter = std::env::var("HADRON_ARCADE").ok();
    let total: usize = RELEASES
        .iter()
        .filter(|r| filter.as_ref().is_none_or(|f| r.dir.contains(f.as_str())))
        .filter_map(|r| replay_course(r, false))
        .sum();
    eprintln!("arcade : {total} tours de combat identiques au jeu");
}

/// Témoin : l'argent des trophées compté une seule fois (ce que l'écran affiche) : la partie
/// s'écarte du jeu, qui l'ajoute deux fois.
#[test]
#[should_panic(expected = "l'argent")]
fn trophy_money_counted_once_is_not_the_game() {
    if replay_course(&RELEASES[0], true).is_none() {
        panic!("l'argent (ROM ou relevé absents : témoin sans objet)");
    }
}
