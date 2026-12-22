//! Les récompenses d'une victoire (`hadron_sim::rewards`, barème lu par
//! `hadron_assets::load_reward_tables`), contre les fiches du jeu du relevé 9
//! (`tools/bizhawk-lua/end_rules.lua`, EXP-041, pas C3c) : pour chaque scène, la fiche `info`
//! (PV sur 1 000, durée, combo, indice des pièces) donne-t-elle la fiche `R` du jeu (mention,
//! combo, rangs, rang global, argent, expérience) ?
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use hadron_assets::load_reward_tables;
use hadron_sim::rewards::{Fight, combo_rank, global_rank, victory};

use crate::files::rom;

fn words(hex: &str) -> Vec<i32> {
    (0..hex.len() / 8)
        .map(|k| {
            let b =
                |i: usize| u8::from_str_radix(&hex[8 * k + 2 * i..8 * k + 2 * i + 2], 16).unwrap();
            i32::from_le_bytes([b(0), b(1), b(2), b(3)])
        })
        .collect()
}

#[test]
fn rewards_match_the_game_records() {
    check("traces/end_rules/end_rules.log", 3);
}

/// Le relevé 10 (`end_checks.lua`) : combo 260, combo 1 234, classe 5, pièces illégales (lignes
/// `X` : ce qui a été écrit avant le jugement).
#[test]
fn rewards_match_the_checked_records() {
    check("traces/end_checks/end_checks.log", 4);
}

/// Compare, pour chaque copie `I` du journal `log`, la fiche `R` du jeu à notre calcul ; la
/// dernière copie de chaque scène (après la création du panneau) fait foi.
fn check(log: &str, scenes: usize) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let (Some(rom), Ok(text)) = (rom(), std::fs::read_to_string(format!("{root}{log}"))) else {
        return;
    };
    let mut last = std::collections::BTreeMap::new();
    let (mut class, mut illegal) = (
        std::collections::BTreeMap::new(),
        std::collections::BTreeSet::new(),
    );
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "I" => {
                last.insert(f[2].to_owned(), (words(f[3]), words(f[4])));
            }
            "X" if f[3] == "classe" => {
                class.insert(f[2].to_owned(), f[5].parse::<usize>().expect("classe"));
            }
            "X" if f[3] == "illégales" => {
                illegal.insert(f[2].to_owned());
            }
            _ => {}
        }
    }
    assert_eq!(last.len(), scenes, "relevé incomplet");
    for (name, (info, r)) in &last {
        let tables =
            load_reward_tables(rom, class.get(name).copied().unwrap_or(1)).expect("barème");
        let fight = Fight {
            hp_1000: info[0x14 / 4],
            duration: info[0x1C / 4],
            best_combo: info[0x20 / 4],
            parts: info[0x34 / 4] as usize,
            illegal: illegal.contains(name),
        };
        let ours = victory(&tables, &fight);
        let global = global_rank(
            &tables,
            [
                ours.hp_rank,
                ours.time_rank,
                combo_rank(&tables, fight.best_combo),
            ],
        );
        let got = (
            ours.perfect,
            i32::from(ours.combo),
            ours.hp_rank,
            ours.time_rank,
            global,
            ours.cash,
            ours.exp,
        );
        let game = (
            r[0] == 1,
            r[1],
            r[2] as u8,
            r[3] as u8,
            r[6] as usize,
            r[7] as u32,
            r[8] as u32,
        );
        eprintln!("{name} : {fight:?} → {got:?} (jeu {game:?})");
        assert_eq!(got, game, "scène {name}");
    }
}
