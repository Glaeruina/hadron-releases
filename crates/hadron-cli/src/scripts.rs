//! `hadron scripts` : les scripts de l'aventure (`NSF0`, EXP-071, 12.1 b).
//!
//! Sans carte : le comptage des commandes sur les 2 262 scripts (l'ordre dans lequel les écrire
//! en 12.2). Avec `--map` : le désassemblage d'un script, une commande par ligne, nos noms,
//! les sauts et les déclencheurs reliés par des étiquettes `@xxxx` (décalage dans le code).

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::{all_scripts, game_day, game_vars, load_events, load_script, map_table};
use hadron_formats::{Command, Script, command_name};
use hadron_rom::Rom;

/// `hadron scripts <rom> [--day n --map nom | --days | --day n --events]`.
pub fn run(rom: &Rom, day: u32, map: Option<&str>, days: bool, events: bool) -> anyhow::Result<()> {
    match map {
        None if events => print!("{}", event_census(rom, day)?),
        Some(map) => {
            let (path, script) = load_script(rom, day, map)?;
            println!("{path}");
            print!("{}", disassemble(&script));
        }
        None if days => print!("{}", day_census(&all_scripts(rom)?)),
        None => print!("{}", census(&all_scripts(rom)?)),
    }
    Ok(())
}

/// Les numéros que le directeur sait jouer, au moins dans un mode (12.2, 12.3) : le contrôle
/// du lecteur (`vm.rs`) et ceux que `Director::decode` traduit.
const PLAYED: &[u8] = &[
    0x09, 0x0A, 0x0B, 0x10, 0x12, 0x13, 0x14, 0x15, 0x1A, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x23, 0x26,
    0x27, 0x29, 0x2A, 0x2C, 0x2D, 0x2E, 0x31, 0x34, 0x36, 0x37, 0x39, 0x3B, 0x44, 0x45, 0x46, 0x49,
    0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x64,
];

/// Le recensement de l'histoire (12.4 a) : pour chaque jour, le groupe `day/dayNNN` de chaque
/// carte (ses déclencheurs, dont les `JumpOnce`), puis ce que son code atteint : les combats
/// (adversaire en clair), les `SetDay`, les `ChangeMap`, et les numéros que le directeur ne
/// joue pas encore.
fn day_census(scripts: &[(String, Script)]) -> String {
    #[derive(Default)]
    struct Day {
        maps: Vec<String>,
        triggers: usize,
        jump_once: usize,
        commands: usize,
        battles: BTreeSet<String>,
        set_day: BTreeSet<u16>,
        change_map: usize,
        missing: BTreeMap<u8, usize>,
    }
    let mut days: BTreeMap<u32, Day> = BTreeMap::new();
    for (path, script) in scripts {
        // `script2/day/dayNNN/dayNNN_k.aslz/<carte>.slz`
        let Some(n) = path
            .strip_prefix("script2/day/day")
            .and_then(|rest| rest.get(..3))
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let group = format!("day/day{n:03}");
        let starts = group_targets(script, &group);
        if starts.is_empty() {
            continue;
        }
        let map = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".slz");
        let day = days.entry(n).or_default();
        day.maps.push(map.to_owned());
        day.triggers += starts.len();
        day.jump_once += starts.iter().filter(|(code, _)| *code == 2).count();
        let commands: BTreeMap<u32, Command> =
            script.commands().flatten().map(|c| (c.at, c)).collect();
        for at in reachable(&commands, starts.iter().map(|&(_, t)| t)) {
            let c = &commands[&at];
            day.commands += 1;
            match c.code {
                // `BattleStart` : l'adversaire en clair en +0x10 quand +8 vaut −1.
                0x2D if c.word(8) == Some(u32::MAX) => {
                    day.battles.insert(text(c.bytes, 0x10));
                }
                0x2D => {
                    day.battles.insert("(variable)".to_owned());
                }
                0x07 => {
                    day.set_day
                        .insert(u16::from_le_bytes([c.bytes[2], c.bytes[3]]));
                }
                0x08 => day.change_map += 1,
                _ => {}
            }
            if !PLAYED.contains(&c.code) {
                *day.missing.entry(c.code).or_default() += 1;
            }
        }
    }
    let mut out = String::from("jour  cartes  décl.  JumpOnce  commandes  ChangeMap  SetDay\n");
    for (n, d) in &days {
        out += &format!(
            "{n:>4} {:>7} {:>6} {:>9} {:>10} {:>10}  {:?}\n",
            d.maps.len(),
            d.triggers,
            d.jump_once,
            d.commands,
            d.change_map,
            d.set_day
        );
        out += &format!("      cartes : {}\n", d.maps.join(" "));
        let battles: Vec<_> = d.battles.iter().map(String::as_str).collect();
        out += &format!("      combats : {}\n", battles.join(" "));
        let mut missing: Vec<_> = d.missing.iter().collect();
        missing.sort_by_key(|(code, n)| (std::cmp::Reverse(**n), **code));
        let missing: Vec<_> = missing
            .iter()
            .map(|(code, k)| format!("{}×{k}", name(**code)))
            .collect();
        out += &format!("      non joués : {}\n", missing.join(" "));
    }
    out
}

/// Le recensement des événements d'un jour (l'après-jeu, AJ2) : pour chaque carte, chaque groupe
/// `event/…` de son script (les combats des boss, les combats libres, les missions, les extras) :
/// ses déclencheurs, puis le code qu'ils atteignent, une commande par ligne, le texte des
/// répliques en regard (le fichier `script2/<groupe>/<carte>.mlz`, ou les messages communs).
fn event_census(rom: &Rom, day: u32) -> anyhow::Result<String> {
    let prefix = format!("script2/day/day{day:03}/");
    let part = |genre: u32, name: &str| hadron_assets::part_display_name(rom, genre, name);
    let read = |path: &str| -> Vec<String> {
        hadron_assets::plain_file(rom, path)
            .ok()
            .and_then(|bytes| hadron_formats::read_messages(&bytes).ok())
            .map(|m| {
                m.iter()
                    .map(|m| {
                        let text: String =
                            hadron_assets::expand_script_message(&m.raw, "HÉROS", &part)
                                .into_iter()
                                .collect();
                        text.replace(['\n', '\x08'], " ")
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let common = read("script2/global/global_message/global.mlz");
    let mut out = String::new();
    for (path, script) in &all_scripts(rom)? {
        if !path.starts_with(&prefix) {
            continue;
        }
        let map = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".slz");
        let commands: BTreeMap<u32, Command> =
            script.commands().flatten().map(|c| (c.at, c)).collect();
        let labels: Vec<&str> = script
            .triggers
            .iter()
            .filter_map(|t| t.label())
            .filter(|l| l.starts_with("event/"))
            .collect();
        for label in labels {
            let starts = group_targets(script, label);
            if starts.is_empty() {
                continue;
            }
            let messages = read(&format!("script2/{label}/{map}.mlz"));
            out += &format!("\n== {map} : {label}\n");
            for (code, target) in &starts {
                out += &format!("   {} → @{target:04x}\n", name(*code));
            }
            // Les `Condition` du groupe (le chapitre et les jours où ses déclencheurs valent).
            let mut inside = false;
            for t in &script.triggers {
                if let Some(name) = t.label() {
                    inside = name == label;
                } else if inside && t.code == 1 {
                    out += &format!("   Condition {}\n", hex(&t.operands));
                }
            }
            // Le code du groupe, sans descendre dans les routines communes (`global/…`, placées
            // après les groupes : un `Call` vers elles n'est pas suivi).
            let common_at = script
                .triggers
                .iter()
                .skip_while(|t| !t.label().is_some_and(|l| l.starts_with("global/")))
                .map(|t| t.target)
                .min()
                .unwrap_or(u32::MAX);
            for at in reachable_local(&commands, starts.iter().map(|&(_, t)| t), common_at) {
                let c = &commands[&at];
                if c.code == 0x64 {
                    continue;
                }
                out += &format!("  {:04x}  {:<18} {}", c.at, name(c.code), operands(c));
                // Une réplique (`Talk`, ou `SetVar` d'un message vers une variable) : son texte.
                let id = match c.code {
                    0x1A => c.word(8),
                    0x1E if c.bytes[3] == 0x1A => c.word(8),
                    _ => None,
                };
                if let Some(id) = id {
                    let list = if id >> 16 == 0 { &common } else { &messages };
                    if let Some(text) = list.get((id & 0xFFFF) as usize) {
                        out += &format!("  « {} »", text.trim());
                    }
                }
                out.push('\n');
            }
        }
    }
    Ok(out)
}

/// Comme [`reachable`], sans suivre les `Call` (0x45) vers `common_at` et au-delà (les routines
/// communes ne sont pas parcourues).
fn reachable_local(
    commands: &BTreeMap<u32, Command>,
    starts: impl Iterator<Item = u32>,
    common_at: u32,
) -> BTreeSet<u32> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<u32> = starts.collect();
    while let Some(at) = todo.pop() {
        let Some(c) = commands.get(&at) else { continue };
        if !seen.insert(at) {
            continue;
        }
        todo.extend(c.jump_target().filter(|&t| c.code != 0x45 || t < common_at));
        if !matches!(c.code, 0x44 | 0x46 | 0x64) {
            todo.push(at + c.bytes.len() as u32);
        }
    }
    seen
}

/// Les déclencheurs du groupe `label` (de son `Label` au suivant) : (code, cible).
fn group_targets(script: &Script, label: &str) -> Vec<(u8, u32)> {
    let mut inside = false;
    let mut out = Vec::new();
    for t in &script.triggers {
        if let Some(name) = t.label() {
            inside = name == label;
        } else if inside && t.code != 1 {
            // Les `Condition` ne mènent qu'à un `End` : seules les scènes comptent.
            out.push((t.code, t.target));
        }
    }
    out
}

/// Les commandes atteintes depuis `starts` : la suite, les sauts, les `Call` ; on s'arrête
/// sur `End`, `Goto` et `Return`.
fn reachable(
    commands: &BTreeMap<u32, Command>,
    starts: impl Iterator<Item = u32>,
) -> BTreeSet<u32> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<u32> = starts.collect();
    while let Some(at) = todo.pop() {
        let Some(c) = commands.get(&at) else { continue };
        if !seen.insert(at) {
            continue;
        }
        todo.extend(c.jump_target());
        if !matches!(c.code, 0x44 | 0x46 | 0x64) {
            todo.push(at + c.bytes.len() as u32);
        }
    }
    seen
}

/// Un texte terminé par 0 dans une commande, depuis `from`.
fn text(bytes: &[u8], from: usize) -> String {
    let rest = bytes.get(from..).unwrap_or(&[]);
    let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    String::from_utf8_lossy(&rest[..end]).into_owned()
}

/// Le comptage : pour chaque numéro, son nom, sa longueur, son nombre d'emplois et de scripts
/// qui l'emploient ; du plus employé au moins employé.
fn census(scripts: &[(String, Script)]) -> String {
    // numéro → (longueur, emplois, scripts)
    let mut rows: BTreeMap<u8, (usize, usize, usize)> = BTreeMap::new();
    let mut triggers: BTreeMap<u8, usize> = BTreeMap::new();
    for (_, script) in scripts {
        let mut here = BTreeSet::new();
        for c in script.commands().flatten() {
            let row = rows.entry(c.code).or_default();
            row.0 = c.bytes.len();
            row.1 += 1;
            if here.insert(c.code) {
                row.2 += 1;
            }
        }
        for t in &script.triggers {
            *triggers.entry(t.code).or_default() += 1;
        }
    }
    let mut out = format!("{} scripts\n\ndéclencheurs (table)\n", scripts.len());
    for (code, n) in &triggers {
        out += &format!("  {code:#04x} {:<18} {n:>7}\n", name(*code));
    }
    let mut sorted: Vec<_> = rows.into_iter().collect();
    // Du plus employé au moins employé ; à égalité, par numéro.
    sorted.sort_by_key(|(code, (_, uses, _))| (std::cmp::Reverse(*uses), *code));
    out += &format!(
        "\ncommandes du code ({} numéros)\n  num  nom                long.  emplois  scripts\n",
        sorted.len()
    );
    for (code, (len, uses, files)) in sorted {
        out += &format!(
            "  {code:#04x} {:<18} {len:>5} {uses:>8} {files:>8}\n",
            name(code)
        );
    }
    out
}

/// Le désassemblage d'un script : la table, puis le code.
fn disassemble(script: &Script) -> String {
    let commands: Vec<Command> = script.commands().flatten().collect();
    // Les endroits visés : par un déclencheur ou par un saut.
    let targets: BTreeSet<u32> = script
        .triggers
        .iter()
        .map(|t| t.target)
        .chain(commands.iter().filter_map(Command::jump_target))
        .collect();
    let mut out = format!("\ndéclencheurs ({})\n", script.triggers.len());
    for (k, t) in script.triggers.iter().enumerate() {
        // Un `Label` montre son nom, les autres leurs opérandes en mots.
        let what = match t.label() {
            Some(label) => format!("\"{label}\""),
            None => hex(&t.operands),
        };
        out += &format!(
            "  [{k:3}] {:<12} {what} → @{:04x}\n",
            name(t.code),
            t.target
        );
    }
    out += &format!("\ncode ({} commandes)\n", commands.len());
    for c in &commands {
        if targets.contains(&c.at) {
            out += &format!("@{:04x}:\n", c.at);
        }
        out += &format!("  {:04x}  {:<18} {}\n", c.at, name(c.code), operands(c));
    }
    out
}

/// Les opérandes d'une commande : les comparaisons et les sauts en clair, le reste en
/// hexadécimal (octets 2 et 3, puis les mots de 32 bits).
fn operands(c: &Command) -> String {
    match c.code {
        0x44 | 0x45 => format!("@{:04x}", c.jump_target().unwrap_or(0)),
        0x49..=0x4E => {
            let op = ["==", "!=", ">", "<", ">=", "<="][usize::from(c.code - 0x49)];
            // +2, +3 : le genre de chaque opérande ; +4, +8 : leur valeur (EXP-056).
            let a = operand(c.bytes[2], c.word(4).unwrap_or(0));
            let b = operand(c.bytes[3], c.word(8).unwrap_or(0));
            format!("si {a} {op} {b} → @{:04x}", c.jump_target().unwrap_or(0))
        }
        _ => hex(&c.bytes[2..]),
    }
}

/// Un opérande selon son genre (`AdvScriptResolveOperand`, adventure-script.md) : 0 et 7
/// littéral, 1 variable de partie, 2 et 5 x d'un personnage, 3 et 6 y, 4 l'argent.
fn operand(kind: u8, value: u32) -> String {
    match kind {
        0 | 7 => format!("{}", value as i32),
        1 => format!("v[{value:#x}]"),
        2 | 5 => format!("x({value})"),
        3 | 6 => format!("y({value})"),
        4 => "argent".to_owned(),
        _ => format!("?{kind}:{value:#x}"),
    }
}

/// Octets 0 et 1 en hexadécimal, puis le reste par mots de 32 bits (petit-boutiste).
fn hex(bytes: &[u8]) -> String {
    let (head, words) = bytes.split_at(2.min(bytes.len()));
    let mut out = format!(
        "{:02x} {:02x} |",
        head[0],
        head.get(1).copied().unwrap_or(0)
    );
    for w in words.chunks(4) {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        out += &format!(" {:08x}", u32::from_le_bytes(b));
    }
    out
}

/// `hadron maps <rom> [--save sav]` (EXP-072, 12.3) : la table des cartes (n°, fichier du
/// script, image, passages, musique) ; avec une sauvegarde, au jour de la partie, les commandes
/// que jouent les événements du chargement de chaque carte, puis leur comptage.
pub fn maps(rom: &Rom, save: Option<&std::path::Path>) -> anyhow::Result<()> {
    let table = map_table(rom)?;
    let block = match save {
        Some(path) => {
            let save = hadron_formats::read_save(&std::fs::read(path)?)?;
            let game = save
                .game
                .ok_or_else(|| anyhow::anyhow!("aucune partie dans la sauvegarde"))?;
            Some(game.to_bytes())
        }
        None => None,
    };
    let mut census: BTreeMap<u8, (usize, BTreeSet<usize>)> = BTreeMap::new();
    if let Some(block) = &block {
        println!("jour {}", game_day(block));
    }
    for (id, map) in table.iter().enumerate() {
        println!(
            "{id:>3} {:<20} image {:<20} passages {:>2} musique {}",
            map.file,
            map.picture(),
            map.warps.len(),
            map.music
        );
        // Les passages : la carte visée, la case (en pixels : × 8), la taille, l'orientation.
        for (k, warp) in map.warps.iter().enumerate() {
            let target = table
                .iter()
                .find(|m| m.name == warp.target)
                .map_or("?", |m| m.file.as_str());
            println!(
                "      passage {k:>2} → {target:<20} pixels ({}, {}) {} × {} cases, orientation {}",
                warp.x() * 8,
                warp.y() * 8,
                warp.width(),
                warp.height(),
                warp.facing()
            );
        }
        if let Some(block) = &block {
            let (path, script) = load_script(rom, game_day(block), &map.file)?;
            let played = load_events(&script, &game_vars(block));
            let names: Vec<String> = played.iter().map(|c| name(c[0])).collect();
            println!("      {path} : {}", names.join(" "));
            for c in &played {
                let row = census.entry(c[0]).or_default();
                row.0 += 1;
                row.1.insert(id);
            }
        }
    }
    if block.is_some() {
        println!(
            "
commandes du chargement : num nom emplois cartes"
        );
        let mut sorted: Vec<_> = census.into_iter().collect();
        sorted.sort_by_key(|(code, (uses, _))| (std::cmp::Reverse(*uses), *code));
        for (code, (uses, maps)) in sorted {
            println!(
                "  {code:#04x} {:<18} {uses:>6} {:>4}",
                name(code),
                maps.len()
            );
        }
    }
    Ok(())
}

/// `hadron maps <rom> --grid <carte>` : la grille des murs (`load_map_grid`, l'image de la carte
/// ou de sa variante) de toute la carte (512 × 512), une case de 8 pixels par caractère : `#`
/// mur (tuiles 1 et 2), `+` coin des bornes de la caméra (3), `.` libre ; les pixels de chaque
/// ligne en marge, ceux de chaque colonne en en-tête. `story_play.lua` lit ce format.
pub fn grid(rom: &Rom, name: &str) -> anyhow::Result<()> {
    let table = map_table(rom)?;
    let picture = table
        .iter()
        .find(|m| m.file == name)
        .map_or(name, |m| m.picture());
    let grid = hadron_assets::load_map_grid(rom, picture)?;
    let (y0, y1) = (0, 512);
    let cols: Vec<i32> = (0..512).step_by(8).collect();
    // L'en-tête : la centaine, la dizaine et l'unité du pixel de chaque colonne de 8.
    for div in [100, 10, 1] {
        let line: String = cols
            .iter()
            .map(|x| char::from(b'0' + (x / div % 10) as u8))
            .collect();
        println!("     {line}");
    }
    for y in (y0..y1).step_by(8) {
        let line: String = cols
            .iter()
            .map(|&x| match grid.tile_at(x, y) {
                1 | 2 => '#',
                3 => '+',
                _ => '.',
            })
            .collect();
        println!("{y:>4} {line}");
    }
    Ok(())
}

/// Notre nom, ou le numéro s'il n'en a pas.
fn name(code: u8) -> String {
    command_name(code).map_or_else(|| format!("?{code:#04x}"), str::to_owned)
}
