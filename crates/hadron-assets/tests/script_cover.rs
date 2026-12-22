//! Le juge statique « tous les scripts lus » (reste-a-faire.md, point 1) : chaque commande des
//! 2 262 scripts passée au traducteur du directeur, hors contexte. Il ne dit pas si la
//! traduction est juste (les relevés le disent), seulement si elle existe : la liste de ce qui
//! manque pour jouer toute l'aventure, par commande et par forme, avec le genre du groupe
//! (`day/`, `event/`, `area/`, `global/`).
//!
//! Image : faire relire tout le livre par le correcteur avant de jouer la pièce.
//!
//! Sans ROM, le test l'annonce et s'arrête. Le compte attendu est un cliquet : il ne peut que
//! descendre, jusqu'à 0.

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::{all_scripts, untranslated_commands};
use hadron_formats::command_name;

use crate::files::rom;

#[test]
fn every_script_command_translates() {
    let Some(rom) = rom() else {
        return;
    };
    let scripts = all_scripts(rom).expect("scripts");
    // (commande, forme) → (emplois, scripts, groupes, exemple).
    type Row = (
        usize,
        BTreeSet<String>,
        BTreeMap<String, usize>,
        String,
        BTreeSet<u16>,
    );
    let mut rows: BTreeMap<(u8, String), Row> = BTreeMap::new();
    let mut total = 0;
    for (path, script) in &scripts {
        for (at, label, why) in untranslated_commands(script) {
            total += 1;
            let at = at as usize;
            let cmd = &script.code[at..at + usize::from(script.code[at + 1])];
            // La forme : les octets 2 et 3 (mode, genres) ; une raison d'opérande la précise.
            // `SystemValueGet` et `SystemFlagSet` : l'octet 2 est le n° de la valeur, pas une forme.
            let form = if matches!(cmd[0], 0x37 | 0x38) {
                "(n°)".to_owned()
            } else if why.starts_with("commande") {
                format!("{:02X} {:02X}", cmd[2], cmd[3])
            } else {
                format!("{:02X} {:02X} ({why})", cmd[2], cmd[3])
            };
            let group = label.split('/').next().unwrap_or("?").to_owned();
            let row = rows.entry((cmd[0], form)).or_insert_with(|| {
                (
                    0,
                    BTreeSet::new(),
                    BTreeMap::new(),
                    format!("{path} @{at:04x} {cmd:02X?}"),
                    BTreeSet::new(),
                )
            });
            row.0 += 1;
            row.1.insert(path.clone());
            *row.2.entry(group).or_default() += 1;
            row.4.insert(u16::from_le_bytes([cmd[2], cmd[3]]));
        }
    }
    let mut by_count: Vec<_> = rows.iter().collect();
    by_count.sort_by_key(|(k, r)| (std::cmp::Reverse(r.0), k.0));
    println!("{total} commandes non traduites, {} formes", rows.len());
    for ((code, form), (n, paths, groups, example, values)) in by_count {
        let name = command_name(*code).unwrap_or("?");
        println!(
            "0x{code:02X} {name:<18} {form:<12} {n:>6} emplois {:>5} scripts {groups:?}  ex. {example}",
            paths.len()
        );
        if matches!(code, 0x37 | 0x38) {
            println!("     n° : {values:X?}");
        }
    }
    // Le cliquet est arrivé à zéro le 2026-12-08 (`StartRequest11`, la dernière) : le directeur
    // sait traduire toutes les commandes de tous les scripts.
    assert_eq!(total, 0, "{total} commandes non traduites");
}

/// Chaque balise de chaque message des scripts est de celles que `expand_script_message` écrit :
/// aucun nom, nombre ou code sauté en silence. Une exception : la couleur (`FF 00 00`) d'un
/// message de `eve_mis_rob`, resté en japonais dans la ROM USA, qu'aucune commande ne montre.
#[test]
fn every_line_of_dialogue_expands() {
    const LEFTOVER: (&str, usize) = ("script2/event/eve_mis_rob/sc_A_hall.mlz", 5);
    let Some(rom) = rom() else {
        return;
    };
    let mut messages = 0;
    for file in rom.files().filter(|f| f.path.ends_with(".mlz")) {
        let bytes = hadron_assets::plain_file(rom, file.path).expect("messages");
        for (n, m) in hadron_formats::read_messages(&bytes)
            .expect("messages")
            .iter()
            .enumerate()
        {
            messages += 1;
            let mut k = 0;
            while k < m.raw.len() && m.raw[k] != 0 {
                if m.raw[k] != 0x1A {
                    k += 1;
                    continue;
                }
                let tag = &m.raw[k + 2..k + 5];
                let known = matches!(tag, [1, 0, 0..=0xC | 0x11..=0x14 | 0x16]);
                assert!(
                    known || (file.path, n) == LEFTOVER,
                    "{} n° {n} : balise {tag:02X?}",
                    file.path
                );
                k += usize::from(m.raw[k + 1]).max(2);
            }
        }
    }
    assert!(messages > 9_000, "{messages} messages");
    // Le message japonais : son n° complet n'est dans aucune commande des scripts.
    let bytes = hadron_assets::plain_file(rom, LEFTOVER.0).expect("messages");
    let file_id = u16::from_le_bytes([bytes[0x2C], bytes[0x2D]]);
    let id = (u32::from(file_id) << 16 | LEFTOVER.1 as u32).to_le_bytes();
    for (path, script) in all_scripts(rom).expect("scripts") {
        if !path.ends_with("sc_A_hall.slz") {
            continue;
        }
        let label = script
            .triggers
            .iter()
            .position(|t| t.label() == Some("event/eve_mis_rob"));
        let Some(label) = label else { continue };
        let from = script.triggers[label].target as usize;
        let to = script.triggers[label + 1..]
            .iter()
            .find(|t| t.label().is_some())
            .map_or(script.code.len(), |t| t.target as usize);
        assert!(
            !script.code[from..to].windows(4).any(|w| w == id),
            "{path} : le message japonais est montré"
        );
    }
}

/// Ce que le script `director` joue au début de chaque jour (1 à 21) : seulement des commandes
/// que l'entrée du nouveau jour applique (`ChangeMap`, `PartGive`, `SystemFlagSet` de l'arcade,
/// `PartDirt`, `CinescoBars`, `Bgm`), sous la forme qu'elle lit. Au jour 1, la carte seule.
#[test]
fn every_day_event_is_applied() {
    let Some(rom) = rom() else {
        return;
    };
    let (mut gifts, mut flags) = (0, BTreeSet::new());
    for day in 1..=21 {
        let (_, director) = hadron_assets::load_script(rom, day, "director").expect("director");
        let mut vars = vec![0; 0x100];
        vars[6] = day as i32;
        for cmd in hadron_assets::load_events(&director, &vars) {
            let known = match cmd[0] {
                0x08 | 0x64 => true,
                0x0A => cmd[2] == 0,
                0x33 => cmd[2] == 0 && cmd[8..12] == *b"STOP",
                // Mode 0, nom en clair, nombre en clair.
                0x31 => {
                    gifts += 1;
                    cmd[2] == 0 && cmd[3] < 8 && cmd[0x10..0x14] == [0xFF; 4] && cmd[0xD] == 0
                }
                0x38 => {
                    flags.insert(cmd[2]);
                    cmd[2] >= 0xFB && cmd[3] == 0
                }
                0x39 => cmd[2] == 1 && cmd[4..8] == *b"ALL\0" && cmd[0xF] == 0,
                _ => false,
            };
            assert!(known, "jour {day} : {cmd:02X?}");
            assert!(
                day > 1 || matches!(cmd[0], 0x08 | 0x64),
                "jour 1 : {cmd:02X?}"
            );
        }
    }
    assert!(gifts > 100, "{gifts} pièces");
    assert_eq!(
        flags,
        BTreeSet::from([0xFB, 0xFC, 0xFD, 0xFE, 0xFF]),
        "l'arcade"
    );
}

/// Ce que les scripts retirent du Robo (`PartGive` mode 1, genres 5 à 12) : *SP_07* seul, au jour 7,
/// juste après le don de *SF_01*. Avec une partie neuve qui possède une pièce de chaque onglet, la
/// ligne « NO DATA » de *Battle Data* n'arrive donc jamais. Et aucun don ne nomme un tirage (`RND…`).
#[test]
fn no_tab_of_battle_data_can_be_empty() {
    let Some(rom) = rom() else {
        return;
    };
    let blank = hadron_formats::Save {
        system: None,
        game: None,
        records: None,
        broken: false,
    };
    let save = hadron_assets::complete_save(rom, blank).expect("partie neuve");
    let game = save.game.expect("bloc de partie");
    for genre in [5, 8, 9, 10, 11, 12] {
        let flags = hadron_assets::part_flags(&game, genre);
        assert!(
            flags.iter().any(|f| f & 2 != 0),
            "genre {genre} : rien au départ"
        );
    }
    let mut taken = Vec::new();
    for (path, script) in &all_scripts(rom).expect("scripts") {
        let mut at = 0;
        while at + 2 <= script.code.len() {
            let size = usize::from(script.code[at + 1]);
            let cmd = &script.code[at..at + size];
            if cmd[0] == 0x31 {
                let name = String::from_utf8_lossy(&cmd[4..12]);
                let name = name.trim_end_matches('\0');
                assert!(!name.starts_with("RND"), "{path} @{at:04x} : {name}");
                if cmd[2] == 1 && cmd[3] <= 5 {
                    taken.push(format!("{} {name}", path.rsplit('/').next().unwrap_or("")));
                }
            }
            at += size;
        }
    }
    assert_eq!(taken, ["neo_labo_A.slz SP_07"]);
    let mut block = game.to_bytes();
    hadron_assets::give_part(rom, &mut block, 5, "SF_01", 1);
    hadron_assets::give_part(rom, &mut block, 5, "SP_07", -1);
    let after = hadron_formats::GameBlock::from_bytes(&block).expect("bloc");
    let flags = hadron_assets::part_flags(&after, 5);
    let of = |name: &str| flags[hadron_assets::catalog_line(rom, 5, name).expect("corps")];
    assert_eq!(["SP_07", "SP_08", "SP_09"].map(|n| of(n) & 3), [0; 3]);
    assert_eq!(of("SF_01") & 3, 3);
    assert_eq!(["SF_02", "SF_03"].map(|n| of(n) & 1), [1; 2]);
}
