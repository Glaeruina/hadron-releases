//! 12.5, la survie (EXP-073) : les séries relevées rejouées contre le jeu.
//!
//! Relevés : le carnet de la survie `survive.log` de `surv_probe.lua` (`T` le générateur à
//! l'entrée du tirage, `Q` la file tirée, `F` l'adversaire choisi avant chaque combat, `G`
//! l'argent, le record et les variables du script), seul pour un relevé léger
//! (`arcade_screens.sh` avec `HADRON_LIGHT=surv_screens.lua`), ou avec le carnet des combats
//! `garage.log` et les photos de la partie `blocks.log` (`teleport_fight.sh` avec
//! `HADRON_SURVIVE=1`).
//!
//! Image : on refait le tirage de la file avec le générateur du jeu, on rappelle les
//! adversaires un par un, on rejoue chaque combat relevé avec les mêmes touches, puis on
//! compare ce que la série rend (victoires, argent, résultat) et ce qu'elle écrit dans la partie.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{SURVIVE_RECORD, SURVIVE_RULES, SurviveTables, store_survive_result};
use hadron_sim::Rand;
use hadron_sim::survive::Series;

use crate::day1_fights::{Help, StoryFight, replay_nth};
use crate::files::{rom, trace};
use crate::npc_fight::{fights, photos};

/// Le mode du match de la survie (`Match + 0xCC`, ligne `MM` du carnet) [CRA][CONFIRMÉ EXP-073].
const SURVIVE_MODE: u8 = 5;
/// Les variables du script (`SurvivalBattle 59 | 005A 005B`, `police_ent`) : le résultat,
/// l'argent, les victoires.
const VARS: [usize; 3] = [0x59, 0x5A, 0x5B];

/// Une série relevée : son dossier, l'aide du pilote, et si ses combats sont relevés (sinon le
/// carnet de la survie seul).
struct Released {
    dir: &'static str,
    help: Help,
    fights: bool,
}

const RELEASES: [Released; 4] = [
    // L'abandon au premier palier : aucun combat.
    Released {
        dir: "traces/teleport/surv_quit/min/",
        help: Help::FoeOneHp,
        fights: false,
    },
    // Le premier combat perdu (nos PV à 1).
    Released {
        dir: "traces/teleport/surv_lost/fight/",
        help: Help::OursOneHp,
        fights: true,
    },
    // Trois victoires (l'adversaire à 1 PV), puis l'abandon.
    Released {
        dir: "traces/teleport/surv_win/fight/",
        help: Help::FoeOneHp,
        fights: true,
    },
    // Onze victoires, le chef du dixième combat compris, puis l'abandon : la récompense.
    Released {
        dir: "traces/teleport/surv_ten/min/",
        help: Help::FoeOneHp,
        fights: false,
    },
];

/// Une ligne `F` : les victoires, leur reste modulo 100, l'adversaire, et le générateur à
/// l'entrée du choix (absent des premiers carnets : celui d'après, sans effet hors d'un chef).
struct Picked {
    wins: i32,
    wins_mod100: i32,
    name: String,
    rand: u32,
}

/// Le carnet de la survie lu : le générateur du tirage, la file, les choix, l'image de la
/// sortie (ligne `R`) et les lignes `G` (l'image, puis l'argent, le record et les variables
/// `0x59`, `0x5A`, `0x5B`, `0xC8`).
struct Log {
    seed: u32,
    queue: Vec<u8>,
    picked: Vec<Picked>,
    exit: i64,
    game: Vec<(i64, Vec<i32>)>,
}

impl Log {
    /// La dernière ligne `G` : l'état à la fin du relevé.
    fn last(&self) -> &[i32] {
        &self.game.last().expect("une ligne G").1
    }

    /// L'argent de la partie après chaque changement d'avant la sortie : le départ, puis un
    /// palier par combat payé.
    fn money_steps(&self) -> Vec<i32> {
        let mut steps: Vec<i32> = Vec::new();
        for (_, g) in self.game.iter().filter(|(image, _)| *image < self.exit) {
            if steps.last() != Some(&g[0]) {
                steps.push(g[0]);
            }
        }
        steps
    }
}

fn read_log(text: &str) -> Log {
    let hex = |v: &str| u32::from_str_radix(v, 16).expect("hexa");
    let mut log = Log {
        seed: 0,
        queue: Vec::new(),
        picked: Vec::new(),
        exit: i64::MAX,
        game: Vec::new(),
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => log.seed = hex(f[2]),
            "Q" => log.queue = f[2].split(',').map(|v| v.parse().expect("n°")).collect(),
            "F" => log.picked.push(Picked {
                wins: f[3].parse().expect("victoires"),
                wins_mod100: f[4].parse().expect("victoires mod 100"),
                name: f[6].to_owned(),
                rand: hex(f.get(8).unwrap_or(&f[7])),
            }),
            "R" => log.exit = f[1].parse().expect("image"),
            "G" => log.game.push((
                f[1].parse().expect("image"),
                f[2..].iter().map(|v| v.parse().expect("nombre")).collect(),
            )),
            _ => {}
        }
    }
    log
}

/// Rejoue la série `r` ; rend ses combats et ses tours de combat identiques (`None` sans ROM ni
/// relevé). `defeat_forgotten` (le témoin) : un combat perdu ne marque pas la série.
fn replay_series(r: &Released, defeat_forgotten: bool) -> Option<(usize, usize)> {
    let rom = rom()?;
    let log = read_log(&trace(format!("{}survive.log", r.dir))?);
    let tables = SurviveTables::load(rom).expect("tables de la survie");
    // Le tirage de la file.
    let mut rand = Rand::from_seed(log.seed);
    let mut series = Series::new(&mut rand);
    assert_eq!(
        series.queue.to_vec(),
        log.queue,
        "{} : la file tirée",
        r.dir
    );
    // Les combats : relevés (rejoués), ou déduits du compte des victoires du carnet.
    let relevé = if r.fights {
        Some((
            trace(format!("{}garage.log", r.dir))?,
            trace(format!("{}blocks.log", r.dir))?,
        ))
    } else {
        None
    };
    if let Some((garage, _)) = &relevé {
        assert_eq!(
            fights(garage).len(),
            log.picked.len(),
            "{} : un choix d'adversaire par combat",
            r.dir
        );
    }
    let steps = log.money_steps();
    let mut tours = 0;
    let mut paid = 0;
    for (n, p) in log.picked.iter().enumerate() {
        assert_eq!(
            (series.wins, series.wins_mod100),
            (p.wins, p.wins_mod100),
            "{} combat {n} : les victoires",
            r.dir
        );
        let foe = series.next_foe(&mut Rand::from_seed(p.rand));
        assert_eq!(
            tables.name(foe),
            p.name,
            "{} combat {n} : l'adversaire",
            r.dir
        );
        let won = if relevé.is_some() {
            let fight = StoryFight {
                dir: r.dir,
                commander: Box::leak(p.name.clone().into_boxed_str()),
                rules: SURVIVE_RULES,
                help: r.help,
            };
            let (t, end) = replay_nth(&fight, Some(n), None, Some(SURVIVE_MODE))?;
            tours += t;
            let won = end.hp[1] <= 0 && end.hp[0] > 0 && !end.timed_out;
            // Une victoire paie comme un combat libre (`UpperLoopComputeRewards`) : le palier
            // suivant de l'argent de la partie.
            if won {
                let class = hadron_assets::commander_reward_class(rom, &p.name).expect("fiche");
                let table = hadron_assets::load_reward_tables(rom, class).expect("barème");
                let cash = hadron_sim::rewards::victory(&table, &end.record).cash as i32;
                assert_eq!(
                    steps.get(paid + 1).map(|m| m - steps[paid]),
                    Some(cash),
                    "{} combat {n} ({}) : l'argent du combat (le jeu, nous)",
                    r.dir,
                    p.name
                );
                paid += 1;
            }
            eprintln!("{} combat {n} ({}) : {t} tours comme le jeu", r.dir, p.name);
            won
        } else {
            // Le combat suivant du carnet, ou la sortie, compte une victoire de plus.
            log.picked
                .get(n + 1)
                .map_or(log.last()[4], |next| next.wins)
                > p.wins
        };
        if won || !defeat_forgotten {
            series.fight_done(won);
        }
    }
    // Ce que la série rend, puis ce qu'elle écrit dans la partie.
    let out = series.outcome(&tables.rewards);
    let last = log.last();
    assert_eq!(
        (out.result, out.money, out.wins),
        (last[2], last[3], last[4]),
        "{} : le résultat, l'argent gagné, les victoires",
        r.dir
    );
    assert_eq!(
        (
            steps.last().expect("argent") + out.money,
            out.wins.max(log.game[0].1[1])
        ),
        (last[0], last[1]),
        "{} : l'argent et le record de la partie",
        r.dir
    );
    if let Some((_, blocks)) = &relevé {
        // La dernière photo d'avant la sortie, puis la dernière du relevé.
        let photos = photos(blocks);
        let before = &photos
            .iter()
            .rev()
            .find(|(image, _)| *image < log.exit)
            .expect("une photo d'avant la sortie")
            .1;
        let after = &photos.last().expect("photos").1;
        let mut block = before.clone();
        // (Une photo toutes les 250 images : le dernier combat peut avoir payé depuis.)
        block[0x18..0x1C].copy_from_slice(&steps.last().expect("argent").to_le_bytes());
        store_survive_result(&mut block, &out, VARS);
        for (what, range) in [
            ("l'argent", 0x18..0x1C),
            ("le record", SURVIVE_RECORD..SURVIVE_RECORD + 4),
            (
                "les variables du script",
                hadron_assets::game_var_at(VARS[0])..hadron_assets::game_var_at(VARS[2]) + 4,
            ),
        ] {
            assert_eq!(block[range.clone()], after[range], "{} : {what}", r.dir);
        }
    }
    eprintln!(
        "{} : {} combats, {} victoires, {} centimes, résultat {} : comme le jeu",
        r.dir,
        log.picked.len(),
        out.wins,
        out.money,
        out.result
    );
    Some((log.picked.len(), tours))
}

#[test]
fn the_survival_series_follow_the_game() {
    let filter = std::env::var("HADRON_SURVIVE").ok();
    let (fights, tours) = RELEASES
        .iter()
        .filter(|r| filter.as_ref().is_none_or(|f| r.dir.contains(f.as_str())))
        .filter_map(|r| replay_series(r, false))
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    eprintln!("survie : {fights} combats, {tours} tours de combat identiques au jeu");
}

/// Témoin : un combat perdu qui ne marque pas la série (un abandon) : le résultat s'écarte du
/// jeu, qui rend 2.
#[test]
#[should_panic(expected = "le résultat")]
fn a_forgotten_defeat_is_not_the_game() {
    if replay_series(&RELEASES[1], true).is_none() {
        panic!("le résultat (ROM ou relevé absents : témoin sans objet)");
    }
}
