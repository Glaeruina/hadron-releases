//! Les scripts de l'aventure (`NSF0`, EXP-071) : quel fichier pour quel jour et quelle carte,
//! comme `AdvScriptLoadDay` (ov003 `0x02142EE0`) `[CRA][code lu]`.
//!
//! Image : une étagère de classeurs, deux par jour (`dayNNN_1` pour les cartes de a à o,
//! `dayNNN_2` de p à z) ; dans chaque classeur, une fiche par carte. Une carte sans fiche ce
//! jour-là prend la fiche commune `default`.

use std::sync::Arc;

use hadron_formats::Script;
use hadron_rom::Rom;
use hadron_sim::adventure::Field;
use hadron_sim::adventure::director::{
    ActorSheet, GLOBAL_MESSAGES, Program, TRIGGER, VARS, target,
};
use hadron_sim::adventure::vm::{Stop, Vm, World};

use crate::{AssetError, plain_file};

/// Le dossier des scripts.
const ROOT: &str = "script2/day";

/// Le chemin du script d'une carte un jour donné : `script2/day/day000/day000_1.aslz/all_map000.slz`.
/// `director` et `debug` sont des fichiers seuls (`script2/day/director.slz`). `None` : un nom
/// qui ne commence ni par a à o, ni par p à z (le jeu ne monte alors aucune archive).
pub fn script_path(day: u32, map: &str) -> Option<String> {
    if map == "director" || map == "debug" {
        return Some(format!("{ROOT}/{map}.slz"));
    }
    // La première lettre, sans tenir compte de la casse, choisit le classeur.
    let half = match map.chars().next()?.to_ascii_lowercase() {
        'a'..='o' => 1,
        'p'..='z' => 2,
        _ => return None,
    };
    Some(format!(
        "{ROOT}/day{day:03}/day{day:03}_{half}.aslz/{map}.slz"
    ))
}

/// Le script d'une carte un jour donné, avec le repli du jeu sur `default.slz` quand il n'y en
/// a pas. Rend aussi le chemin vraiment lu.
pub fn load_script(rom: &Rom, day: u32, map: &str) -> Result<(String, Script), AssetError> {
    let wanted = script_path(day, map).filter(|p| plain_file(rom, p).is_ok());
    let path = wanted.unwrap_or_else(|| format!("{ROOT}/default.slz"));
    let bytes = plain_file(rom, &path)?;
    let script = Script::parse(&bytes).map_err(|source| AssetError::Format {
        path: path.clone(),
        source,
    })?;
    Ok((path, script))
}

/// Tous les scripts de la ROM, dans l'ordre des fichiers : (chemin, script).
pub fn all_scripts(rom: &Rom) -> Result<Vec<(String, Script)>, AssetError> {
    let mut paths = Vec::new();
    for file in rom.files().filter(|f| f.path.starts_with(ROOT)) {
        if file.path.ends_with(".slz") {
            paths.push(file.path.to_owned());
        } else if file.path.ends_with(".aslz") {
            // Ouvrir l'archive pour lister ses fiches (`plain_file` la décompresse).
            let narc =
                hadron_rom::Narc::from_bytes(plain_file(rom, file.path)?).map_err(|source| {
                    AssetError::Narc {
                        path: file.path.to_owned(),
                        source,
                    }
                })?;
            paths.extend(
                narc.files()
                    .map(|inner| format!("{}/{}", file.path, inner.path)),
            );
        }
    }
    paths
        .into_iter()
        .map(|path| {
            let script =
                Script::parse(&plain_file(rom, &path)?).map_err(|source| AssetError::Format {
                    path: path.clone(),
                    source,
                })?;
            Ok((path, script))
        })
        .collect()
}

/// Le jour de l'histoire dans le bloc de partie (`0x020D0828`, bloc `+0x5340`, 16 bits), que
/// `AdvScriptLoadDay` reçoit et que `SetDay` copie dans la variable 6 `[CRA][code lu]`.
pub fn game_day(block: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([block[0x5340], block[0x5341]]))
}

/// Le jour `day` écrit dans la partie (`SetDay`, départ d'une partie neuve).
pub fn set_game_day(block: &mut [u8], day: u16) {
    block[0x5340..0x5342].copy_from_slice(&day.to_le_bytes());
}

/// Les 256 variables de partie du bloc (`GameVarGet` : `+0x2F24`).
pub fn game_vars(block: &[u8]) -> Vec<i32> {
    (0..VARS)
        .map(|n| {
            let at = crate::game_var_at(n);
            i32::from_le_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
        })
        .collect()
}

/// Les commandes d'un script que le directeur ne sait pas encore jouer, hors contexte
/// ([`Program::untranslated`]) : (place, étiquette de son groupe, raison).
pub fn untranslated_commands(script: &Script) -> Vec<(u32, String, String)> {
    let mut program = Program::new(Arc::from(script.code.as_slice()), raw_triggers(script));
    let missing = program.untranslated();
    missing
        .into_iter()
        .map(|(at, why)| (at, program.label_at(at as i32).to_owned(), why))
        .collect()
}

/// Les déclencheurs d'un script, bruts (code, taille 0x20, opérandes, cible).
fn raw_triggers(script: &Script) -> Vec<[u8; TRIGGER]> {
    script
        .triggers
        .iter()
        .map(|t| {
            let mut raw = [0u8; TRIGGER];
            raw[0] = t.code;
            raw[1] = TRIGGER as u8;
            raw[2..0x1C].copy_from_slice(&t.operands);
            raw[0x1C..].copy_from_slice(&t.target.to_le_bytes());
            raw
        })
        .collect()
}

/// Un monde sans personnages, sur une copie des variables : celui des événements du
/// chargement, dont seules les apparitions comptent ici.
struct LoadWorld(Vec<i32>);

impl World for LoadWorld {
    fn var(&mut self, n: i32) -> i32 {
        usize::try_from(n)
            .ok()
            .and_then(|n| self.0.get(n))
            .copied()
            .unwrap_or(0)
    }
    fn set_var(&mut self, n: i32, value: i32) {
        if let Some(v) = usize::try_from(n).ok().and_then(|n| self.0.get_mut(n)) {
            *v = value;
        }
    }
    fn draw(&mut self, _below: i32) -> i32 {
        0
    }
    fn actor_cell(&mut self, _actor: i32) -> Option<(i32, i32)> {
        None
    }
    fn money(&mut self) -> i32 {
        0
    }
}

/// Les commandes jouées par les événements du chargement (`AdvScriptRunAutoEvents` : les
/// `Condition` de priorité 3 à 0, chacune remplie jouant son code jusqu'à la première commande
/// qui ne rend pas 1), dans l'ordre, octets de chaque commande.
// Seuls `End`, `SetVarYield` et `ChangeMap` arrêtent un événement ici ; la carte, elle, joue
// ses événements dans `hadron_sim` (`run_load_events`), où chaque commande rend ce qu'elle
// rend. Ici ne passent que le script `director` (jours 1 à 21) et `spawn_order` (pour les
// juges de la ville du parc seulement, `install_day_script`) : les
// commandes du `director` (`script_cover::every_day_event_is_applied`) rendent toutes 1 au
// chargement d'un jour, l'écran du haut noir (`D + 0x10D4` = 1) : `Bgm` rend ce drapeau,
// `CinescoBars` aussi, `PartDirt` rend 1 pendant les événements automatiques (`D + 0x1C4`),
// `PartGive` y donne sans rien montrer `[CRA][code lu ; hypothèse vérifiée : les relevés des
// jours 16 à 20 arrivent sur la carte du `ChangeMap` qui les suit]`.
pub fn load_events(script: &Script, vars: &[i32]) -> Vec<Vec<u8>> {
    run_load_events(script, &mut vars.to_vec())
}

/// [`load_events`] sur les variables elles-mêmes (le contrôle les écrit) ; `ChangeMap` (8) rend 0
/// et arrête son événement (le script `director` d'une partie neuve, EXP-073).
pub fn run_load_events(script: &Script, vars: &mut Vec<i32>) -> Vec<Vec<u8>> {
    let mut program = Program::new(Arc::from(script.code.as_slice()), raw_triggers(script));
    let mut world = LoadWorld(std::mem::take(vars));
    let mut played = Vec::new();
    for priority in (0..=3u8).rev() {
        for i in 0..program.triggers.len() {
            let t = program.triggers[i];
            if t[0] != 1 || t[2] != priority || program.condition(i, &world.0) != 1 {
                continue;
            }
            let mut vm = Vm::new(program.vm.code_arc(), target(&t));
            while let Stop::Act(at) = vm.run(&mut world) {
                let cmd = vm.command(at);
                played.push(cmd.to_vec());
                if cmd[0] == 0x64 || cmd[0] == 0x08 {
                    break;
                }
                vm.advance();
            }
        }
    }
    *vars = world.0;
    played
}

/// Les apparitions (`ActorSpawn`, 0x0F et 0x10) des événements du chargement, dans l'ordre :
/// (n° du script, nom). Le n° de la carte d'un personnage est son rang d'apparition
/// (`D + 0x2D1`) ; un n° déjà apparu garde le sien.
pub fn spawn_order(script: &Script, vars: &[i32]) -> Vec<(u8, String)> {
    let mut spawned: Vec<(u8, String)> = Vec::new();
    for cmd in load_events(script, vars) {
        if matches!(cmd[0], 0x0F | 0x10) && !spawned.iter().any(|(n, _)| *n == cmd[2]) {
            let name = cmd[3..]
                .iter()
                .take_while(|&&b| b != 0)
                .map(|&b| char::from(b))
                .collect();
            spawned.push((cmd[2], name));
        }
    }
    spawned
}

/// Le programme du jour `day` pour la carte `map` : le script (repli `default`), la table des
/// personnages (les apparitions du chargement), les répliques de chaque étiquette développées
/// au nom du joueur, la plaque des orateurs connus.
pub fn load_program(
    rom: &Rom,
    day: u32,
    map: &str,
    vars: &[i32],
    player: &str,
) -> Result<Program, AssetError> {
    let (_, script) = load_script(rom, day, map)?;
    let mut program = map_program(rom, &script, map, player)?;
    for (rank, (n, name)) in spawn_order(&script, vars).into_iter().enumerate() {
        program.actors[usize::from(n)] = rank as u8;
        program.plates.insert(rank, actor_plate(rom, &name)?);
    }
    // Le script tourne déjà : le premier passage du chargement est fait (`D + 0x2ED`).
    program.entered = true;
    Ok(program)
}

/// La fiche `perform/actor` du personnage `name` et les séquences de son chibi, dans `program`.
pub(crate) fn load_actor(rom: &Rom, program: &mut Program, name: &str) -> Result<(), AssetError> {
    if program.sheets.contains_key(name) {
        return Ok(());
    }
    let sheet = actor_sheet(rom, name)?;
    if !program.tracks.contains_key(&sheet.chibi) {
        let tracks = crate::load_chibi_tracks(rom, &sheet.chibi)?;
        program.tracks.insert(sheet.chibi.clone(), tracks.into());
    }
    program.sheets.insert(name.to_owned(), sheet);
    Ok(())
}

/// Le programme d'un script pour la carte `map`, sa table des personnages vide (le chargement
/// la remplit : [`hadron_sim::adventure::Field::enter`]) : les fiches `perform/actor` des noms
/// qu'il fait apparaître (EXP-072), les répliques de chaque étiquette au nom de `player`.
pub fn map_program(
    rom: &Rom,
    script: &Script,
    map: &str,
    player: &str,
) -> Result<Program, AssetError> {
    let mut program = Program::new(Arc::from(script.code.as_slice()), raw_triggers(script));
    for c in script.commands().flatten().filter(|c| c.code == 0x10) {
        let raw = c.bytes.get(3..).unwrap_or(&[]);
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        load_actor(rom, &mut program, &String::from_utf8_lossy(&raw[..end]))?;
    }
    // Les portraits que peuvent demander les orateurs : « base_suffixe » pour chaque suffixe
    // de leur fiche (champs 3 et plus), quand l'archive existe.
    let names: Vec<String> = program
        .sheets
        .values()
        .filter(|sheet| sheet.texts.get(2).is_some_and(|b| !b.is_empty()))
        .flat_map(|sheet| {
            let base = sheet.texts[2].clone();
            sheet.texts[3..]
                .iter()
                .filter(|s| !s.is_empty())
                .map(move |s| format!("{base}_{s}"))
        })
        .collect();
    for name in names {
        if program.portraits.contains_key(&name) {
            continue;
        }
        if let Ok(art) = crate::load_portrait(rom, &name) {
            program
                .portraits
                .insert(name, Arc::new(crate::portrait_data(&art)));
        }
    }
    let part = |genre: u32, name: &str| crate::part_display_name(rom, genre, name);
    // Les étiquettes du script, et les messages communs (`AdvMsgEnsureFileForId`).
    let common = (GLOBAL_MESSAGES, "global");
    let labels = script.triggers.iter().filter_map(|t| t.label());
    for (label, file) in labels.map(|l| (l, map)).chain([common]) {
        let path = format!("script2/{label}/{file}.mlz");
        let Ok(bytes) = plain_file(rom, &path) else {
            continue;
        };
        let messages = hadron_formats::read_messages(&bytes)
            .map_err(|source| AssetError::Format { path, source })?;
        program.messages.insert(
            label.to_owned(),
            messages
                .iter()
                .map(|m| crate::expand_script_message(&m.raw, player, &part))
                .collect(),
        );
    }
    Ok(program)
}

/// La fiche `perform/actor/<NOM>.bin` d'un personnage (`AdvActorSetup`) : le fichier chibi
/// (`+0`), la plaque (`+9`), la boîte (`+0x4B`, signée) `[CRA][code lu ; EXP-072]`.
fn actor_sheet(rom: &Rom, name: &str) -> Result<ActorSheet, AssetError> {
    let sheet = plain_file(
        rom,
        &format!("perform/actor/{}.bin", name.to_ascii_uppercase()),
    )?;
    let text = |from: usize, to: usize| {
        let field = sheet.get(from..to).unwrap_or(&[]);
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        String::from_utf8_lossy(&field[..end]).into_owned()
    };
    // `AdvScriptActorTextField` : la place de chaque champ dans le personnage (`+0x14` = la
    // fiche), 9 octets pour les champs 0 à 2, 3 pour les suffixes ; le champ 0x12 n'existe pas.
    const FIELDS: [usize; 20] = [
        0x14, 0x1D, 0x26, 0x5C, 0x53, 0x2F, 0x4D, 0x32, 0x35, 0x38, 0x3B, 0x3E, 0x50, 0x41, 0x44,
        0x4A, 0x47, 0x56, 0, 0x59,
    ];
    let texts = FIELDS
        .iter()
        .enumerate()
        .map(|(n, &at)| match (n, at) {
            (_, 0) => String::new(),
            (0..=2, _) => text(at - 0x14, at - 0x14 + 9),
            _ => text(at - 0x14, at - 0x14 + 3),
        })
        .collect();
    Ok(ActorSheet {
        chibi: text(0, 9),
        plate: text(9, 0x12),
        rect: sheet.get(0x4B).map_or(0, |&b| (b as i8).max(0) as usize),
        texts,
    })
}

/// La plaque du nom d'un personnage (`AdvScriptActorTextField(n, 1)` : `+0x1D`, l'octet 9 de
/// sa fiche `perform/actor/<nom>.bin`, que `AdvActorSetup` recopie en `+0x14`) ; le nom du
/// script est parfois en minuscules (`manb`), les fichiers sont en majuscules
/// `[CRA][code lu ; CONFIRMÉ EXP-071]`.
fn actor_plate(rom: &Rom, name: &str) -> Result<String, AssetError> {
    let sheet = plain_file(
        rom,
        &format!("perform/actor/{}.bin", name.to_ascii_uppercase()),
    )?;
    let field = sheet.get(9..0x12).unwrap_or(&[]);
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    Ok(String::from_utf8_lossy(&field[..end]).into_owned())
}

/// Le script du jour de la partie `block` posé sur la ville du parc : le programme, les
/// variables de partie, l'argent (`+0x18`), la saleté des pièces possédées ; les répliques au nom de `player`.
pub fn install_day_script(
    rom: &Rom,
    field: &mut Field,
    block: &[u8],
    player: &str,
) -> Result<(), AssetError> {
    let vars = game_vars(block);
    let program = load_program(rom, game_day(block), crate::PARK_TOWN, &vars, player)?;
    field.scene.program = Some(program);
    field.scene.vars = vars;
    field.scene.money = i32::from_le_bytes([block[0x18], block[0x19], block[0x1A], block[0x1B]]);
    field.scene.dirt = crate::owned_dirt(block);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_half_by_the_first_letter() {
        let path = |map| script_path(0, map).unwrap();
        assert_eq!(
            path("all_map000"),
            "script2/day/day000/day000_1.aslz/all_map000.slz"
        );
        assert_eq!(
            path("Office"),
            "script2/day/day000/day000_1.aslz/Office.slz"
        );
        assert_eq!(path("park"), "script2/day/day000/day000_2.aslz/park.slz");
        assert_eq!(path("director"), "script2/day/director.slz");
        assert_eq!(script_path(0, "_x"), None);
    }
}
