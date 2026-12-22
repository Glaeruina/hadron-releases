//! La fiche *Story* et la table des pièces après un combat libre (EXP-070, retours du
//! développeur, point 1) : la partie photographiée par `block_dump.lua` au début et à la fin
//! des films de la victoire (un combat gagné, deux fois : la fiche telle quelle, puis modifiée
//! par `npc_favorite.lua` pour changer les favoris) et de la défaite (deux combats perdus) ; la
//! première photo, passée par `add_battle_record` pour chaque combat, doit donner la fiche et la
//! table de la dernière.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::GameBlock;

use crate::files::{rom, trace};

/// La première et la dernière photo du bloc de partie d'un carnet de `block_dump.lua`.
fn first_and_last(text: &str) -> Option<(Vec<u8>, Vec<u8>)> {
    let games: Vec<Vec<u8>> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f.len() == 4 && f[0] == "D" && f[2] == "game").then(|| {
                (0..f[3].len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&f[3][i..i + 2], 16).expect("hexa"))
                    .collect()
            })
        })
        .collect();
    Some((games.first()?.clone(), games.last()?.clone()))
}

#[test]
fn the_story_record_follows_the_game() {
    let Some(rom) = rom() else { return };
    for (log, fights) in [
        ("traces/npc/blocks_win/blocks.log", [true].as_slice()),
        ("traces/npc/blocks_lose/blocks.log", &[false, false]),
        // La victoire, la fiche modifiée avant le combat (`npc_favorite.lua`) : une égalité de
        // classes de corps, un gun favori plus joué que celui porté, une bombe jamais utilisée.
        ("traces/npc/blocks_favorite/blocks.log", &[true]),
    ] {
        let Some(text) = trace(log) else { return };
        let (mut ours, game) = first_and_last(&text).expect("photos");
        let n = GameBlock::from_bytes(&ours)
            .expect("partie")
            .loadout_names(0);
        let loadout = hadron_assets::Loadout {
            body: n[0].clone(),
            gun: n[1].clone(),
            bomb: n[2].clone(),
            pod: n[3].clone(),
            legs: n[4].clone(),
        };
        for &won in fights {
            let verdict = if won {
                hadron_sim::bout::Verdict::Win
            } else {
                hadron_sim::bout::Verdict::Loss
            };
            hadron_assets::add_battle_record(rom, &mut ours, &loadout, "stage001", verdict);
        }
        // La fiche Story (0x27C octets) et la table des pièces (`+0xE4`).
        for (what, at, len) in [
            ("fiche Story", 0x5438, 0x27C),
            ("table des pièces", 0xE4, 0x13C),
        ] {
            let differ: Vec<usize> = (at..at + len).filter(|&i| ours[i] != game[i]).collect();
            assert!(
                differ.is_empty(),
                "{log} : {what}, octets différents {:X?}",
                differ
                    .iter()
                    .map(|i| (i, ours[*i], game[*i]))
                    .collect::<Vec<_>>()
            );
        }
        eprintln!(
            "{log} : fiche Story et table des pièces identiques au jeu ({} combats)",
            fights.len()
        );
    }
}
