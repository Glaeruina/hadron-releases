//! La ville du parc (`all_map000`) telle qu'elle est au départ du film d'EXP-065 (sauvegarde
//! d'état `explo-map.State`) : le point de départ des juges qui rejouent un film lancé au
//! milieu d'une partie. Le client, lui, monte la carte par le script ([`crate::start_map`]).
//!
//! Image : une photo de la place, prise au début du film : qui est là, où, tourné vers où,
//! dans quelle pose, à quelle page de son animation, et l'état du générateur aléatoire.
//!
//! Ce sont **nos mesures** (relevé `map_dump.lua` et première ligne du carnet de
//! `map_film.lua`), pas des données du jeu. Dans le jeu, ce sont les scripts de la carte qui
//! posent les personnages.
// Réservé aux juges : le script ne dit ni les pages d'animation des chibis ni l'état du
// générateur à l'instant du relevé (choix du développeur, 2026-12-03, EXP-072 e).

use std::collections::HashMap;
use std::sync::Arc;

use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::adventure::{Actor, Camera, Chibi, Dialog, Field, Menu, Pad, SceneState};
use hadron_sim::fade::ScreenFade;

use crate::adventure::{
    ChibiSheet, ChibiSprites, HERO_CHIBIS, load_chibi_art, load_chibi_tracks, load_dialog_anims,
    load_map_grid,
};
use crate::{AssetError, MapStart};

/// Le nom de la carte.
pub const PARK_TOWN: &str = "all_map000";

/// Un personnage au départ : son chibi, présent, place (pixels), orientation, boîte, masque
/// des séquences de son chibi (`+0x1DC`).
struct Resident {
    chibi: &'static str,
    present: bool,
    x: i32,
    y: i32,
    facing: i32,
    rect: usize,
    mask: u32,
}

const fn r(chibi: &'static str, x: i32, y: i32, facing: i32, mask: u32) -> Resident {
    Resident {
        chibi,
        present: true,
        x,
        y,
        facing,
        rect: 0,
        mask,
    }
}

/// Les 21 personnages, dans l'ordre de leurs numéros (relevé du 2026-11-24).
const RESIDENTS: [Resident; 21] = [
    r("hero", 272, 232, 0, 0xFFFF_FFFF),
    Resident {
        chibi: "portable",
        present: false,
        x: 0,
        y: 0,
        facing: 0,
        rect: 2,
        mask: 0xFFFF_FFFF,
    },
    Resident {
        chibi: "saki",
        present: false,
        x: 0,
        y: 0,
        facing: 0,
        rect: 0,
        mask: 0xFFF,
    },
    Resident {
        chibi: "tohru",
        present: false,
        x: 0,
        y: 0,
        facing: 0,
        rect: 0,
        mask: 0xFFF,
    },
    r("m_guide", 424, 232, 1, 0xF),
    r("object", 448, 232, 1, 0x1),
    r("boyc", 240, 64, 2, 0xFFFF_FFFF),
    r("boyb", 304, 64, 1, 0x600F),
    r("boy", 264, 88, 3, 0xF),
    r("manb", 280, 88, 3, 0xF),
    Resident {
        chibi: "portable",
        present: true,
        x: 272,
        y: 64,
        facing: 0,
        rect: 2,
        mask: 0xFFFF_FFFF,
    },
    r("m_poli", 48, 232, 2, 0xF),
    r("robo", 24, 232, 1, 0xF),
    r("girlb", 296, 160, 0, 0xFFFF_FFFF),
    r("man", 304, 256, 0, 0xF),
    r("woman", 240, 320, 0, 0xF),
    r("sboy", 152, 384, 2, 0xF),
    r("sgirl", 360, 352, 0, 0xF),
    r("boy", 408, 448, 1, 0xF),
    r("boyb", 384, 448, 2, 0x600F),
    r("boyc", 112, 96, 0, 0xFFFF_FFFF),
];

/// Le fichier chibi de chaque personnage du relevé, dans l'ordre de leurs numéros.
pub fn explo_map_chibis() -> impl Iterator<Item = &'static str> {
    RESIDENTS.iter().map(|r| r.chibi)
}

/// L'animation de chaque chibi au premier tour : séquence, page, temps, vitesse (`fx32`).
const ANIMS: [(usize, usize, i32, i32); 21] = [
    (0, 0, 473_728, 3701),
    (0, 0, 499_840, 3905),
    (0, 0, 186_752, 1459),
    (0, 1, 0, 4704),
    (1, 0, 157_056, 1227),
    (1, 0, 145_792, 1139),
    (14, 0, 0, 4096),
    (13, 0, 0, 4096),
    (3, 0, 408_192, 3189),
    (3, 0, 209_536, 1637),
    (16, 6, 0, 4096),
    (2, 0, 199_808, 1561),
    (1, 0, 32_768, 4096),
    (0, 0, 598_656, 4677),
    (0, 0, 618_112, 4829),
    (0, 2, 42_960, 4096),
    (2, 0, 465_152, 3634),
    (0, 1, 14_158, 4096),
    (1, 1, 108_544, 4096),
    (2, 0, 621_952, 4859),
    (12, 0, 32_768, 4096),
];

/// L'état du générateur au premier tour.
const RAND_STATE: u32 = 0xE5ED_0AEB;

/// Les 5 dernières cases du héros au départ (x, y en cases de 8 pixels, la plus ancienne
/// d'abord) `[CRA][CONFIRMÉ EXP-067]` (directeur relevé, `+0xB0`).
const HERO_TRAIL: [i32; 10] = [0x22, 0x19, 0x22, 0x1A, 0x22, 0x1B, 0x22, 0x1C, 0x22, 0x1D];

/// Charge la ville du parc dans l'état du départ du film.
pub fn load_explo_map(rom: &Rom) -> Result<MapStart, AssetError> {
    let grid = load_map_grid(rom, PARK_TOWN)?;
    let bounds = grid.camera_bounds();

    // Les feuilles : une par fichier chibi, chargée par le premier sprite qui le porte.
    let mut masks: HashMap<&str, u32> = HashMap::new();
    for resident in &RESIDENTS {
        *masks.entry(resident.chibi).or_default() |= resident.mask;
    }
    let mut chibis = ChibiSprites {
        sheets: Vec::new(),
        sprite_sheet: vec![None; 60],
    };
    let mut by_file: HashMap<&str, usize> = HashMap::new();
    let mut tracks_by_file: HashMap<&str, Arc<[hadron_sim::adventure::Track]>> = HashMap::new();
    let mut anims = Vec::new();
    for (n, resident) in RESIDENTS.iter().enumerate() {
        let file = resident.chibi;
        let tracks = match tracks_by_file.get(file) {
            Some(t) => t.clone(),
            None => {
                let t: Arc<[_]> = load_chibi_tracks(rom, file)?.into();
                tracks_by_file.insert(file, t.clone());
                t
            }
        };
        // Le premier sprite d'un fichier le charge et garde son nom ; un homonyme partage ses
        // ressources, sans nom (donc sans la vitesse fixe de deka, james, robo, boss).
        let own = !by_file.contains_key(file);
        let sheet = match by_file.get(file) {
            Some(&k) => k,
            None => {
                let art = load_chibi_art(rom, file)?;
                let sheet = match HERO_CHIBIS.iter().position(|h| *h == file) {
                    Some(code) => ChibiSheet::hero(&art, code as u8),
                    None => ChibiSheet::compacted(&art, &tracks, masks[file], n as u8 + 4),
                };
                by_file.insert(file, chibis.sheets.len());
                chibis.sheets.push(sheet);
                chibis.sheets.len() - 1
            }
        };
        chibis.sprite_sheet[n] = Some(sheet);
        let (sequence, page, time, speed) = ANIMS[n];
        anims.push(Some(Chibi {
            tracks,
            fixed_speed: own && hadron_sim::adventure::FIXED_SPEED_FILES.contains(&file),
            fixed_file: hadron_sim::adventure::FIXED_SPEED_FILES.contains(&file),
            sequence,
            page,
            time,
            speed,
            active: true,
            once: false,
        }));
    }
    anims.resize(60, None);

    let actors: Vec<Actor> = RESIDENTS
        .iter()
        .enumerate()
        .map(|(n, resident)| {
            let hero = n == 0;
            let (x, y) = (resident.x << 12, resident.y << 12);
            // La traîne : les personnages posés par le script y ont 5 fois leur place
            // (`AdvActorWarp`) ; le héros, les 5 cases de sa dernière marche (relevé, EXP-067).
            let trail = if hero {
                HERO_TRAIL.map(|c| c << 15)
            } else {
                std::array::from_fn(|k| if k % 2 == 0 { x } else { y })
            };
            Actor {
                index: n as u8,
                present: resident.present,
                has_sprite: true,
                free: 1,
                solid: true,
                x: resident.x << 12,
                y: resident.y << 12,
                walk_speed: 0x1000,
                facing: resident.facing,
                // Le héros vient de marcher vers le haut ; les autres n'ont jamais bougé.
                prev_facing: if hero { 3 } else { 0 },
                move_bits: if hero { 0x10 } else { 0 },
                facing_plus1: if hero { 0 } else { resident.facing as i8 + 1 },
                rect: resident.rect,
                push_ready: true,
                leader: 0xFF,
                follower: 0xFF,
                trail,
                // `+0x99` relevé : 2 (se tourne vers celui qui parle, puis reprend son
                // orientation), sauf les deux gamins du cube et le n° 9 (0).
                talk_turn: if matches!(n, 6 | 7 | 9) { 0 } else { 2 },
                chibi_mask: resident.mask,
                ..Actor::default()
            }
        })
        .collect();
    let mut camera = Camera { bounds, x: 0, y: 0 };
    camera.follow(actors[0].x, actors[0].y);
    let field = Field {
        grid,
        actors,
        player: 0,
        stored_player: 0,
        portrait_shown: None,
        followed: 0,
        camera,
        chibis: anims,
        rand: Rand::from_seed(RAND_STATE),
        shown: Vec::new(),
        state: 0,
        // Le menu au repos (échelle 1,0), la manette vide.
        menu: Menu {
            scale: 0x1000,
            ..Menu::default()
        },
        pad: Pad::default(),
        wheel: None,
        toggled: false,
        // La carte allumée (le client la montre dès le départ).
        fades: [ScreenFade::lit(0), ScreenFade::lit(1)],
        leaving: None,
        stored_actors: None,
        dialog: Dialog {
            anims: load_dialog_anims(rom)?.into(),
            ..Dialog::default()
        },
        sounds: Vec::new(),
        footsteps: 0,
        // La musique retenue par l'entrée (`AdvMapPlayBgm`, `D + 0x300`) : celle de la carte, que
        // *Save* range `[CRA][CONFIRMÉ EXP-067 : puce du relevé traces/menus/save]`.
        scene: SceneState {
            music_seq: crate::map_music(rom, 0)?,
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
    MapStart::new(rom, field, chibis, PARK_TOWN)
}
