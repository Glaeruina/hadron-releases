//! Une carte de l'aventure montée depuis la ROM et la partie (EXP-072, étape 12.3 c1) : la
//! grille des murs, les bornes de la caméra, le script du jour, puis l'entrée elle-même (les
//! personnages posés par le script, le héros à l'approche du passage franchi :
//! [`hadron_sim::adventure::Field::enter`]).

use hadron_formats::{FrameElement, PlayMode, read_animation_bank};
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::director::SYSTEM_SET;
use hadron_sim::adventure::{
    Approach, Camera, Dialog, Door, Field, MapCell, MapWarp, Menu, Pad, SceneState,
};
use hadron_sim::cell_anim::CellSequence;
use hadron_sim::fade::ScreenFade;

use crate::adventure::{
    ChibiSheet, ChibiSprites, CommanderPanelArt, HERO_CHIBIS, MainMenuArt, MapPicture,
    load_chibi_art, load_commander_panel, load_main_menu, load_map_picture,
};
use crate::map_table::{MapEntry, Warp};
use crate::message_window::{MessageWindowArt, load_message_window};
use crate::script::{game_day, game_vars, load_script, map_program};
use crate::{AssetError, load_map_grid};

/// Le drapeau n° 1 de l'animation de mosaïque du directeur (bit 12 des OBJ des chibis), levé
/// sur toutes les cartes relevées `[CRA][CONFIRMÉ EXP-072]` (180 visites sur 180).
pub const CHIBI_MOSAIC: bool = true;

/// Une carte prête à jouer : la marche, les chibis, l'image de la carte, et ce que toutes les
/// cartes partagent (le menu, la fiche du joueur sur l'écran du bas, la fenêtre du message).
pub struct MapStart {
    pub field: Field,
    pub chibis: ChibiSprites,
    pub picture: MapPicture,
    pub menu: MainMenuArt,
    pub panel: CommanderPanelArt,
    /// La fenêtre du message (Save, EXP-067).
    pub window: MessageWindowArt,
    /// Les bandes de cinémascope (EXP-073).
    pub cinesco: crate::CinescoArt,
    /// L'annonce du combat (EXP-073).
    pub dive: crate::DiveArt,
}

impl MapStart {
    /// `field` et ses `chibis` sur l'image `picture` (nom du fichier `smap`), avec les images
    /// communes lues dans la ROM.
    pub fn new(
        rom: &Rom,
        field: Field,
        chibis: ChibiSprites,
        picture: &str,
    ) -> Result<Self, AssetError> {
        Ok(Self {
            field,
            chibis,
            picture: load_map_picture(rom, picture)?,
            menu: load_main_menu(rom)?,
            panel: load_commander_panel(rom)?,
            window: load_message_window(rom)?,
            cinesco: crate::load_cinesco(rom)?,
            dive: crate::load_dive(rom)?,
        })
    }
}

/// La musique de la carte n° `map` (la ville du parc : 0) : le mot `+0x14` de sa case dans la
/// table des cartes de l'overlay 3 (`MapTableGetEntry`, `0x02162AA8`, cases de `0x18` octets),
/// que `AdvMapPlayBgm` passe à `SoundBgmPlay` à chaque entrée sur la carte `[CRA][code lu ;
/// relevé : 17 pour la ville du parc]`.
pub fn map_music(rom: &Rom, map: u32) -> Result<i32, AssetError> {
    let table = crate::map_table(rom)?;
    let missing = || AssetError::MissingFile(format!("table des cartes, case {map}"));
    Ok(table.get(map as usize).ok_or_else(missing)?.music)
}

/// L'état du générateur au départ du client.
// décision : la graine d'un lancement sans écran-titre (`--no-title`, un essai), celle du relevé
// d'EXP-065 ; dans `--game`, la graine vient du titre comme dans le jeu.
const START_RAND: u32 = 0xE5ED_0AEB;

/// La carte où reprend la partie `block` (bloc de partie) du joueur `player` : la carte rangée
/// par *Save* (telle qu'elle était : [`crate::resume_map`]), sinon la
/// ville du parc à l'arrivée d'une partie neuve (`MapTableFindReturnWarp(carte, 0)`, comme le
/// relevé d'EXP-072).
pub fn start_map(rom: &Rom, block: &[u8], player: &str) -> Result<MapStart, AssetError> {
    let table = crate::map_table(rom)?;
    let field = start_field(rom, &table, block, player)?;
    let chibis = map_chibis(rom, &field)?;
    let picture = table[field.map].picture();
    MapStart::new(rom, field, chibis, picture)
}

/// La carte de [`start_map`], sans ses images.
pub fn start_field(
    rom: &Rom,
    table: &[MapEntry],
    block: &[u8],
    player: &str,
) -> Result<Field, AssetError> {
    let stored = crate::stored_map(block).filter(|&id| id < table.len());
    let id = stored.unwrap_or(0);
    let mut field = mount_map(rom, table, id, block, player, Rand::from_seed(START_RAND))?;
    // (Une partie écrite par notre client avant le 2026-12-11 n'a pas les noms des personnages :
    // la carte rangée, montée par son script.)
    if stored.is_some() && crate::map_store::actors_named(block) {
        crate::resume_map(rom, block, &mut field)?;
    } else {
        // Une partie neuve arrive par le retour du passage n° 0.
        let crossed = crate::return_warp(table, id, 0).map(|(s, k)| approach(&table[s].warps[k]));
        field.enter(crossed);
    }
    Ok(field)
}

/// Le départ d'une partie neuve (EXP-073 c1, après l'écran du nom) : `HubSceneRunUntilDone`
/// passe le jour à 1 (aucun état de carte rangé) ; `AdvDirectorInit`, sans état rangé, tire
/// v0xC puis v0xD (`RandNext(100)`) et pose v6 = le jour ; `AdvScriptLoadDay(jour, "director")`
/// joue les événements automatiques du script `director` (au jour 1 : v7 = 0, v8 = 1, v9 = v7…,
/// puis `ChangeMap` : la carte nommée, v9 = v7) ; la carte est montée sans passage franchi
/// (`D + 0x370` = 0). `block` (bloc de partie) reçoit le jour et les variables.
/// `[CRA][code lu ; CONFIRMÉ EXP-073 c1]`
pub fn new_game_map(
    rom: &Rom,
    block: &mut [u8],
    player: &str,
    mut rand: Rand,
) -> Result<MapStart, AssetError> {
    let table = crate::map_table(rom)?;
    let day: u16 = 1;
    crate::script::set_game_day(block, day);
    let mut vars = game_vars(block);
    vars[0xC] = i32::from(rand.draw(100));
    vars[0xD] = i32::from(rand.draw(100));
    vars[6] = i32::from(day);
    let (_, director) = load_script(rom, u32::from(day), "director")?;
    let mut id = 0;
    for cmd in crate::script::run_load_events(&director, &mut vars) {
        if cmd[0] == 0x08 {
            // `AdvScriptCmdChangeMap` : la carte nommée (`+2`, `MapTableFindByName`).
            let name: Vec<u8> = cmd[2..].iter().copied().take_while(|&b| b != 0).collect();
            id = table
                .iter()
                .position(|m| m.name == name || m.file.as_bytes() == name)
                .ok_or_else(|| AssetError::MissingFile(String::from_utf8_lossy(&name).into()))?;
            vars[9] = vars[7];
        }
    }
    for (n, v) in vars.iter().enumerate() {
        let at = crate::game_var_at(n);
        block[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut field = mount_map(rom, &table, id, block, player, rand)?;
    field.enter_at_init();
    let chibis = map_chibis(rom, &field)?;
    MapStart::new(rom, field, chibis, table[id].picture())
}

/// Le passage d'arrivée tel que le lit `AdvMarkerApproachPoints` (case `+8`, `+0xC`,
/// orientation dans les 4 bits bas de `+0x10`, distance `+0x1E`).
pub fn approach(warp: &Warp) -> Approach {
    let word = |at: usize| i32::from_le_bytes(warp.raw[at..at + 4].try_into().expect("4 octets"));
    Approach {
        x: word(8),
        y: word(0xC),
        facing: i32::from(i16::from_le_bytes([warp.raw[0x10], warp.raw[0x11]])) & 0xF,
        reach: i32::from(warp.raw[0x1E] as i8),
    }
}

/// La carte `id` de la table, au jour de la partie `block` (bloc de partie), entrée par le
/// passage `crossed` (`None` : sans passage), le générateur dans l'état `rand` : l'état du
/// directeur à la fin du chargement (le tour qui le finit reste à jouer, [`Field::tour`]).
pub fn enter_map(
    rom: &Rom,
    table: &[MapEntry],
    id: usize,
    block: &[u8],
    player: &str,
    crossed: Option<Approach>,
    rand: Rand,
) -> Result<Field, AssetError> {
    let mut field = mount_map(rom, table, id, block, player, rand)?;
    field.enter(crossed);
    Ok(field)
}

/// La carte `id` posée dans un `Field` neuf (grille, script du jour, passages), sans y entrer.
fn mount_map(
    rom: &Rom,
    table: &[MapEntry],
    id: usize,
    block: &[u8],
    player: &str,
    rand: Rand,
) -> Result<Field, AssetError> {
    let mut field = Field {
        grid: load_map_grid(rom, table[id].picture())?,
        actors: Vec::new(),
        player: 0,
        stored_player: crate::map_store::stored_player(block),
        portrait_shown: None,
        followed: 0,
        camera: Camera {
            bounds: [0; 4],
            x: 0,
            y: 0,
        },
        chibis: Vec::new(),
        rand,
        shown: Vec::new(),
        state: 0,
        menu: Menu {
            scale: 0x1000,
            ..Menu::default()
        },
        pad: Pad::default(),
        wheel: None,
        toggled: false,
        fades: [ScreenFade::lit(0), ScreenFade::lit(1)],
        leaving: None,
        stored_actors: None,
        // Les animations de la fenêtre du message : sans elles, elle ne se déplie jamais.
        dialog: Dialog {
            anims: crate::adventure::load_dialog_anims(rom)?.into(),
            ..Dialog::default()
        },
        sounds: Vec::new(),
        footsteps: 0,
        scene: SceneState {
            vars: game_vars(block),
            money: i32::from_le_bytes([block[0x18], block[0x19], block[0x1A], block[0x1B]]),
            dirt: crate::owned_dirt(block),
            ..SceneState::default()
        },
        crossed: None,
        warps: Vec::new(),
        warps_enabled: true,
        next_map: None,
        named_map: None,
        just_entered: false,
        cells: Vec::new(),
        doors: Vec::new(),
        sea_clock: 0,
        map: 0,
        entry_music: false,
        saved_white: false,
    };
    install(rom, table, id, block, player, &mut field)?;
    Ok(field)
}

/// Le passage franchi, une fois le fondu au noir fini ([`Field::loading`]) : la carte visée
/// posée dans le même `field` (le générateur, les variables, les fondus continuent), puis
/// l'entrée par ce passage. Rend faux s'il n'y a rien à charger.
pub fn pass_to_map(
    rom: &Rom,
    table: &[MapEntry],
    block: &[u8],
    player: &str,
    field: &mut Field,
) -> Result<bool, AssetError> {
    if let Some(day) = field.loading_day() {
        // `SetDay` : les événements automatiques du script `director` du jour, sur les vraies
        // variables (au jour 2 : la chambre, `ChangeMap`), puis la carte visée, ou la même.
        let (_, director) = load_script(rom, u32::from(day), "director")?;
        let mut vars = std::mem::take(&mut field.scene.vars);
        let mut id = field.map;
        let mut crossed = field.crossed;
        let commands = crate::script::run_load_events(&director, &mut vars);
        for cmd in &commands {
            if cmd[0] == 0x08 {
                let name: Vec<u8> = cmd[2..].iter().copied().take_while(|&b| b != 0).collect();
                id = table
                    .iter()
                    .position(|m| m.name == name || m.file.as_bytes() == name)
                    .ok_or_else(|| {
                        AssetError::MissingFile(String::from_utf8_lossy(&name).into())
                    })?;
                vars[9] = vars[7];
                crossed = None;
            }
        }
        field.scene.vars = vars;
        install(rom, table, id, block, player, field)?;
        apply_day_events(&commands, field);
        field.enter(crossed);
        return Ok(true);
    }
    if let Some(name) = field.loading_named() {
        // `ChangeMap` : la carte par son nom (`MapTableFindByName`), entrée sans passage.
        let name = name.as_bytes().to_vec();
        let id = table
            .iter()
            .position(|m| m.name == name || m.file.as_bytes() == name)
            .ok_or_else(|| AssetError::MissingFile(String::from_utf8_lossy(&name).into()))?;
        install(rom, table, id, block, player, field)?;
        field.enter(None);
        return Ok(true);
    }
    let Some((id, arrival)) = field.loading() else {
        return Ok(false);
    };
    install(rom, table, id, block, player, field)?;
    field.enter(Some(arrival));
    Ok(true)
}

/// Ce que les scripts lisent dans la partie `block`, relu dans `scene` : les sujets de combat, les
/// valeurs système, la classe, les comptes des pièces, la jauge de Fusion gardée ; à l'entrée
/// d'une carte, et quand autre chose que la carte a changé la partie (boutique, combat, Garage).
pub fn read_game(
    rom: &Rom,
    block: &[u8],
    scene: &mut hadron_sim::adventure::SceneState,
) -> Result<(), AssetError> {
    scene.subjects = crate::subject_states(rom, block);
    // Ce que `SystemFlagSet` a posé depuis le dernier rangement survit au changement de carte.
    let set: Vec<(u16, i32)> = scene
        .system
        .iter()
        .filter(|(k, _)| *k & SYSTEM_SET != 0)
        .map(|(&k, &v)| (k, v))
        .collect();
    scene.system = crate::system_values(rom, block);
    for (k, v) in set {
        scene.system.insert(k, v);
        scene.system.insert(k & !SYSTEM_SET, v);
    }
    scene.class_vars = crate::saved::class_vars(rom, block);
    let common: hadron_formats::Common =
        crate::tuning::read_sheet(rom, crate::tuning::COMMON_FILE, hadron_formats::COMMON_SIZE)?;
    scene.clean_price = common.clean_price;
    scene.part_counts = crate::part_counts(rom, block);
    scene.gauge = crate::fusion_gauge(block);
    Ok(())
}

/// Ce que les événements automatiques du script `director` donnent au nouveau jour, sans rien
/// montrer (`D + 0x1C4`) : les pièces (`PartGive` : un chiffon de plus chaque jour, les objets de
/// l'histoire), les pièces nettoyées (`PartDirt`), les drapeaux de l'arcade (`SystemFlagSet`) ;
/// les bandes retirées, la musique arrêtée `[CRA][code lu ; CONFIRMÉ : les objets de la partie
/// au passage au jour 2, relevé du jour 1]`. (Le juge `every_day_event_is_applied` : aucune autre
/// commande.)
fn apply_day_events(commands: &[Vec<u8>], field: &mut Field) {
    use hadron_sim::sound::{Music, SoundRequest};
    let scene = &mut field.scene;
    for cmd in commands {
        let word = |at: usize| i32::from_le_bytes(cmd[at..at + 4].try_into().expect("4 octets"));
        match cmd[0] {
            0x31 => {
                let name: Vec<u8> = cmd[4..0x10]
                    .iter()
                    .copied()
                    .take_while(|&b| b != 0)
                    .collect();
                let genre = [5, 8, 9, 10, 11, 12, 13, 14][usize::from(cmd[3] & 7)];
                scene.add_parts(genre, String::from_utf8_lossy(&name).into(), word(0x14));
            }
            0x38 => {
                let n = u16::from_le_bytes([cmd[2], cmd[3]]);
                scene.system.insert(n, 1);
                scene.system.insert(n | SYSTEM_SET, 1);
            }
            0x39 => {
                scene.dirt_sets.push(word(0x10));
                scene.dirt = 0;
            }
            // `CinescoBars` 0, l'écran du haut au noir : aussitôt.
            0x0A => (scene.bars, scene.bars_anim) = (false, None),
            // `Bgm STOP`, mode 0, pendant les événements automatiques (`D + 0x1C4`).
            0x33 => {
                field
                    .sounds
                    .push(SoundRequest::Music(Music::Stop { fade: 0 }));
                scene.music_flag |= 2;
                scene.music_seq = -1;
            }
            _ => {}
        }
    }
}

/// Pose la carte `id` dans `field` : la grille des murs, les bornes de la caméra, le script du
/// jour, les sujets de combat, les passages et leurs cases d'arrivée.
fn install(
    rom: &Rom,
    table: &[MapEntry],
    id: usize,
    block: &[u8],
    player: &str,
    field: &mut Field,
) -> Result<(), AssetError> {
    let entry = &table[id];
    field.map = id;
    field.scene.map_music = entry.music;
    if field.scene.map_musics.is_empty() {
        field.scene.map_musics = table
            .iter()
            .map(|m| (m.name.clone(), m.file.clone(), m.music))
            .collect();
    }
    field.grid = load_map_grid(rom, entry.picture())?;
    field.camera.bounds = field.grid.camera_bounds();
    // Le jour posé par `SetDay`, sinon celui de la partie.
    let day = match field.scene.day {
        0 => game_day(block),
        d => u32::from(d),
    };
    let (_, script) = load_script(rom, day, &entry.file)?;
    // Les noms des variables 0x36 et 0x37 (`D + 0x1120`, `D + 0x1127`) vivent dans le directeur :
    // ils survivent au changement de carte `[CRA][code lu ; CONFIRMÉ : relevé tobe21_yes, la
    // partie écrite]`.
    // Les variables d'origine, elles, vivent dans la partie même (bloc + 0x3324), comme les
    // variables : jamais remises à neuf `[CRA][code lu ; CONFIRMÉ EXP-074 : puces relevées]`.
    let kept = field.scene.program.take().map(|p| (p.names, p.temps));
    let mut program = map_program(rom, &script, &entry.file, player)?;
    match kept {
        Some((names, temps)) => (program.names, program.temps) = (names, temps),
        None => program.temps = crate::map_store::script_temps(block),
    }
    field.scene.program = Some(program);
    read_game(rom, block, &mut field.scene)?;
    field.scene.passages = (0..entry.warps.len())
        .map(|k| {
            crate::return_warp(table, id, k).map(|(s, j)| {
                let a = approach(&table[s].warps[j]);
                (a.x, a.y)
            })
        })
        .collect();
    field.scene.arrivals = (0..entry.warps.len())
        .filter_map(|k| crate::return_warp(table, id, k))
        .map(|(s, j)| {
            let raw = &table[s].warps[j].raw;
            let a = approach(&table[s].warps[j]);
            hadron_sim::adventure::Arrival {
                x: a.x,
                y: a.y,
                orient: i16::from_le_bytes([raw[0x10], raw[0x11]]),
                reach: i32::from(raw[0x1E] as i8),
                cross: i32::from(raw[0x1D] as i8),
            }
        })
        .collect();
    field.warps = entry
        .warps
        .iter()
        .map(|w| {
            let word = |at: usize| i32::from_le_bytes(w.raw[at..at + 4].try_into().expect("4"));
            MapWarp {
                x: word(0x14),
                y: word(0x18),
                w: i32::from(w.raw[0x1C] >> 4),
                h: i32::from(w.raw[0x1C] & 0xF),
                facing: i32::from(i16::from_le_bytes([w.raw[0x10], w.raw[0x11]])) >> 4,
                reach: i32::from(w.raw[0x1D] as i8),
                var14: i32::from(w.raw[0x1F] as i8),
                target: crate::map_by_name(table, &w.target),
                arrival: approach(w),
            }
        })
        .collect();
    field.cells = map_cells(rom, entry.picture())?;
    field.doors = map_doors(rom, &entry.file);
    Ok(())
}

/// Les cellules animées de l'image `name` (`smap/<name>.lz/anim.NANR`, une par séquence) ;
/// aucune si l'archive n'en a pas.
fn map_cells(rom: &Rom, name: &str) -> Result<Vec<MapCell>, AssetError> {
    let path = format!("smap/{name}.lz/anim.NANR");
    let Ok(bytes) = crate::plain_file(rom, &path) else {
        return Ok(Vec::new());
    };
    let bank = read_animation_bank(&bytes).map_err(|source| AssetError::Format { path, source })?;
    // Les attributs des cellules (les sons des pages), dans le NCER de la même archive.
    let attributes = crate::plain_file(rom, &format!("smap/{name}.lz/anim.NCER"))
        .ok()
        .and_then(|b| hadron_formats::read_cell_bank(&b).ok())
        .map(|b| b.user_attributes)
        .unwrap_or_default();
    Ok(bank
        .sequences
        .iter()
        .map(|s| {
            let sequence = CellSequence {
                durations: s.frames.iter().map(|f| f.duration).collect(),
                mode: match s.play_mode {
                    PlayMode::Forward => 1,
                    PlayMode::ForwardLoop => 2,
                    PlayMode::PingPong => 3,
                    PlayMode::PingPongLoop => 4,
                },
                loop_start: usize::from(s.loop_start),
            };
            let offsets = s
                .frames
                .iter()
                .map(|f| match f.element {
                    FrameElement::Translation { x, y, .. } => (i32::from(x), i32::from(y)),
                    FrameElement::Srt { srt, .. } => (i32::from(srt.x), i32::from(srt.y)),
                    FrameElement::Index { .. } => (0, 0),
                })
                .collect();
            let sounds = s
                .frames
                .iter()
                .map(|f| {
                    attributes
                        .get(usize::from(f.element.cell()))
                        .copied()
                        .unwrap_or(0)
                })
                .collect();
            MapCell {
                sounds,
                ..MapCell::new(sequence, offsets)
            }
        })
        .collect())
}

/// Les portes de la fiche `perform/smap/<file>.bin` (`AdvSmapLoadDoors` : 10 entrées de 8
/// octets en `+0x14`, genre + 1 (0 : aucune) puis n° de la cellule) ; aucune sans fiche. Les
/// 185 fiches rangent leurs portes sans trou : le rang dans la liste est le n° du jeu
/// (`DoorForce`).
fn map_doors(rom: &Rom, file: &str) -> Vec<Door> {
    let Ok(sheet) = crate::plain_file(rom, &format!("perform/smap/{file}.bin")) else {
        return Vec::new();
    };
    let word = |at: usize| {
        sheet
            .get(at..at + 4)
            .map_or(0, |w| i32::from_le_bytes([w[0], w[1], w[2], w[3]]))
    };
    (0..10)
        .filter_map(|n| {
            let kind = word(0x14 + 8 * n);
            (kind != 0).then(|| Door::new(kind - 1, word(0x18 + 8 * n).max(0) as usize))
        })
        .collect()
}

/// Les images des chibis d'une carte montée (`AdvActorsLoadChibiSprites`, EXP-072 d2) : dans
/// l'ordre des personnages, le premier sprite d'un fichier chibi le charge (code 0 à 3 pour un
/// héros, sinon le nombre de personnages d'avant qui ne partagent pas + 4
/// (`AdvActorChibiSpriteBind`), ses tuiles compactées selon les séquences gardées par tous ceux
/// qui le portent) ; ses homonymes le partagent. Un `portable` en double ne compte pas comme
/// partagé : `AdvChibiSpriteLoad` efface le drapeau pour le code 3 `[CRA][code lu ; CONFIRMÉ
/// EXP-072]`.
pub fn map_chibis(rom: &Rom, field: &Field) -> Result<ChibiSprites, AssetError> {
    let mut out = ChibiSprites {
        sheets: Vec::new(),
        sprite_sheet: vec![None; 60],
    };
    let Some(program) = field.scene.program.as_ref() else {
        return Ok(out);
    };
    let mut by_file: Vec<(&str, usize)> = Vec::new();
    // Les personnages d'avant qui ne partagent pas leur sprite (`+0x20` nul).
    let mut owners = 0u8;
    for actor in field.actors.iter().filter(|a| a.has_sprite) {
        let Some(sheet) = program.sheets.get(&actor.name) else {
            continue;
        };
        let (file, n) = (sheet.chibi.as_str(), usize::from(actor.index));
        let k = match by_file.iter().find(|(f, _)| *f == file) {
            Some(&(_, k)) => {
                owners += u8::from(file == HERO_CHIBIS[3]);
                k
            }
            None => {
                let art = load_chibi_art(rom, file)?;
                let sheet = match HERO_CHIBIS.iter().position(|h| *h == file) {
                    Some(code) => ChibiSheet::hero(&art, code as u8),
                    None => {
                        let tracks = program.tracks.get(file).map_or(&[][..], |t| &t[..]);
                        ChibiSheet::compacted(&art, tracks, actor.chibi_mask, owners + 4)
                    }
                };
                owners += 1;
                by_file.push((file, out.sheets.len()));
                out.sheets.push(sheet);
                out.sheets.len() - 1
            }
        };
        if let Some(slot) = out.sprite_sheet.get_mut(n) {
            *slot = Some(k);
        }
    }
    Ok(out)
}
