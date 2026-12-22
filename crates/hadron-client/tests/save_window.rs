//! La fenêtre du message de Save contre le jeu, en mémoire (EXP-067, Save, parties d1 et d2) : le
//! film de Save (`traces/menus/save/`, `save.keys`) rejoué par `hadron_client::map_scene` depuis
//! notre table de la ville du parc ; à chacun des 26 états 2D relevés (`map_<N>/`), pour le
//! dernier tour parti au plus tard à l'image N − 3 (la règle de System, EXP-067) :
//! - d1, les fonds : la carte et les tuiles de BG0 (fenêtre, cadre de la liste, plaque), la
//!   palette des fonds du haut, la transparence (`BLDCNT`, `BLDALPHA`) ;
//! - d2, les textes : les cases d'OAM du calque de texte (97 à 126 : les trois attributs des
//!   sprites montrés, l'attribut 0 des cachés), les tuiles des cases (`0x3C1` à `0x3F2`, unités
//!   de 128 octets) et la palette 13 des sprites.
//!
//! Image : le jeu a photographié sa mémoire pendant que la fenêtre se dépliait, que la liste
//! s'ouvrait, puis pendant l'écriture ; on refait les tours et on compare chaque photo.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::path::PathBuf;

use hadron_assets::window_top;
use hadron_client::hud2d::HIDDEN;
use hadron_client::map_scene::MapScene;

use crate::files::{repo_root, rom};

/// Les films (EXP-067) : Save, puis Exit to Title (quatre séances, et « Save and quit. »).
const DIRS: [&str; 3] = [
    "traces/menus/save",
    "traces/menus/exit",
    "traces/menus/exit_save",
];
/// Image de l'émulateur au départ du film.
const START: i64 = 1011;

/// Un tour du carnet : image de départ, touches lues, `FramesSinceLastTick` noté à son début.
struct Tour {
    image: i64,
    keys: u16,
    tick: u16,
}

fn tours(text: &str) -> Vec<Tour> {
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                keys: 0,
                tick: 2,
            }),
            "K" => {
                out.last_mut().expect("tour").keys =
                    u16::from_str_radix(f[1].trim(), 16).expect("touches");
            }
            "F" => out.last_mut().expect("tour").tick = f[8].parse().expect("images"),
            _ => {}
        }
    }
    out
}

/// Le film `dir` rejoué : le dossier, les tours, et `snap` pris après chaque tour ; `None`
/// (annoncé) sans ROM ni relevé.
fn replay<T>(dir: &str, snap: impl Fn(&MapScene) -> T) -> Option<(PathBuf, Vec<Tour>, Vec<T>)> {
    let root = repo_root().join(dir);
    let rom = rom()?;
    let Ok(film) = std::fs::read_to_string(root.join("map_film.log")) else {
        eprintln!("{dir}/map_film.log absent : test ignoré.");
        return None;
    };
    let saved = crate::assets_common::dumped_saved_game(rom)?;
    let tours = tours(&film);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    let mut after = Vec::new();
    for pair in tours.windows(2) {
        scene.tour_with(pair[1].keys, pair[1].tick);
        after.push(snap(&scene));
    }
    Some((root, tours, after))
}

/// Les états 2D relevés pendant que la carte se montre (avant la fin du carnet : Exit to Title
/// part ensuite vers l'écran-titre), dans l'ordre : (n° d'image de l'émulateur, dossier).
fn states(root: &PathBuf, tours: &[Tour]) -> Vec<(i64, PathBuf)> {
    let end = tours.last().map_or(0, |t| t.image);
    let mut out: Vec<(i64, PathBuf)> = std::fs::read_dir(root)
        .expect("dossier du film")
        .filter_map(|e| {
            let path = e.expect("entrée").path();
            let n = path
                .file_name()?
                .to_str()?
                .strip_prefix("map_")?
                .parse()
                .ok()?;
            Some((n, path))
        })
        .filter(|(n, _)| n - START <= end)
        .collect();
    out.sort();
    out
}

/// Le tour que montre l'état relevé à l'image de l'émulateur `n` : le dernier parti au plus
/// tard à N − 3.
fn seen(tours: &[Tour], after_len: usize, n: i64) -> usize {
    let image = n - START;
    (0..after_len)
        .rev()
        .find(|&k| tours[k].image <= image - 3)
        .expect("un tour avant l'état")
}

/// Le nombre d'octets qui diffèrent.
fn differ(a: &[u8], b: &[u8]) -> usize {
    (0..a.len()).filter(|&i| a[i] != b[i]).count()
}

/// d1 : la carte et les tuiles de BG0, la palette des fonds, la transparence.
#[derive(PartialEq)]
struct Window {
    map: Vec<u8>,
    tiles: Vec<u8>,
    palette: Vec<u8>,
    blend: (u16, u16),
}

const MAP: std::ops::Range<usize> = window_top::MAP_AT..window_top::MAP_AT + 0x800;
const TILES: std::ops::Range<usize> = window_top::TILES_AT..0x20000;

#[test]
fn the_message_window_memory_matches_the_game() {
    for dir in DIRS {
        window_memory(dir);
    }
}

fn window_memory(dir: &str) {
    let Some((root, tours, after)) = replay(dir, |scene| {
        let bg = scene.bg_vram();
        Window {
            map: bg[MAP].to_vec(),
            tiles: bg[TILES].to_vec(),
            palette: scene.palette()[..0x200].to_vec(),
            blend: scene.blend_registers(),
        }
    }) else {
        return;
    };
    let mut count = 0;
    for (n, path) in states(&root, &tours) {
        let bg = std::fs::read(path.join("bg_b.bin")).expect("bg_b.bin");
        let pal = std::fs::read(path.join("pal.bin")).expect("pal.bin");
        let regs = std::fs::read(path.join("regs_B.bin")).expect("regs_B.bin");
        let half = |at: usize| u16::from_le_bytes([regs[at], regs[at + 1]]);
        let game = Window {
            map: bg[MAP].to_vec(),
            tiles: bg[TILES].to_vec(),
            palette: pal[0x400..0x600].to_vec(),
            blend: (half(0x50), half(0x52)),
        };
        let k = seen(&tours, after.len(), n);
        let ours = &after[k];
        assert!(
            *ours == game,
            "état {n} (tour {}) : carte {} octets, tuiles {}, palette {} différents ; \
             transparence nous {:04X?} jeu {:04X?}",
            tours[k].image,
            differ(&ours.map, &game.map),
            differ(&ours.tiles, &game.tiles),
            differ(&ours.palette, &game.palette),
            ours.blend,
            game.blend
        );
        count += 1;
    }
    eprintln!("{dir} : {count} états 2D : fenêtre du message identique au jeu (règle N − 3)");
    assert!(count >= 6, "{dir} : trop peu d'états");
}

/// d2 : les cases d'OAM du calque de texte, les tuiles des cases, la palette 13 des sprites.
struct Text {
    oam: Vec<[u16; 3]>,
    tiles: Vec<u8>,
    palette: Vec<u8>,
}

const TEXT_OAM: std::ops::Range<usize> = 97..127;
const TEXT_TILES: std::ops::Range<usize> = 0x3C1 * 128..0x3F3 * 128;
const PALETTE_13: std::ops::Range<usize> = 0x200 + 13 * 32..0x200 + 14 * 32;

fn entries(oam: &[u8]) -> Vec<[u16; 3]> {
    TEXT_OAM
        .map(|i| {
            std::array::from_fn(|a| {
                u16::from_le_bytes([oam[8 * i + 2 * a], oam[8 * i + 2 * a + 1]])
            })
        })
        .collect()
}

#[test]
fn the_message_texts_match_the_game() {
    for dir in DIRS {
        texts(dir);
    }
}

fn texts(dir: &str) {
    let Some((root, tours, after)) = replay(dir, |scene| Text {
        oam: entries(&scene.oam_bytes()),
        tiles: scene.obj_vram()[TEXT_TILES].to_vec(),
        palette: scene.palette()[PALETTE_13].to_vec(),
    }) else {
        return;
    };
    let mut count = 0;
    for (n, path) in states(&root, &tours) {
        let oam = std::fs::read(path.join("oam.bin")).expect("oam.bin");
        let obj = std::fs::read(path.join("obj_b.bin")).expect("obj_b.bin");
        let pal = std::fs::read(path.join("pal.bin")).expect("pal.bin");
        let game = Text {
            oam: entries(&oam[0x400..]),
            tiles: obj[TEXT_TILES].to_vec(),
            palette: pal[0x600 + 13 * 32..0x600 + 14 * 32].to_vec(),
        };
        let k = seen(&tours, after.len(), n);
        let ours = &after[k];
        // Une case cachée ne se compare que par son attribut 0.
        let oam_differs: Vec<String> = TEXT_OAM
            .zip(ours.oam.iter().zip(&game.oam))
            .filter(|(_, (o, g))| {
                if g[0] == HIDDEN {
                    o[0] != HIDDEN
                } else {
                    o != g
                }
            })
            .take(6)
            .map(|(i, (o, g))| format!("{i}:{o:04X?}/{g:04X?}"))
            .collect();
        assert!(
            oam_differs.is_empty() && ours.tiles == game.tiles && ours.palette == game.palette,
            "état {n} (tour {}) : OAM {oam_differs:?} ; tuiles {} octets, palette {} différents",
            tours[k].image,
            differ(&ours.tiles, &game.tiles),
            differ(&ours.palette, &game.palette)
        );
        count += 1;
    }
    eprintln!("{dir} : {count} états 2D : textes de la fenêtre identiques au jeu (règle N − 3)");
    assert!(count >= 6, "{dir} : trop peu d'états");
}

/// d3 : le curseur du texte (case d'OAM 127, ses tuiles depuis `0x1F980`), les palettes des
/// sprites 0 à 6 (les icônes du menu, leur fondu) et 12 (le curseur).
struct Sprites {
    cursor: [u16; 3],
    tiles: Vec<u8>,
    icons: Vec<u8>,
    cursor_palette: Vec<u8>,
}

const CURSOR_TILES: std::ops::Range<usize> = window_top::CURSOR_TILES_AT..0x20000;

fn cursor_entry(oam: &[u8]) -> [u16; 3] {
    let i = window_top::CURSOR_OAM;
    std::array::from_fn(|a| u16::from_le_bytes([oam[8 * i + 2 * a], oam[8 * i + 2 * a + 1]]))
}

#[test]
fn the_cursor_and_the_icons_match_the_game() {
    for dir in DIRS {
        sprites(dir);
    }
}

fn sprites(dir: &str) {
    let Some((root, tours, after)) = replay(dir, |scene| Sprites {
        cursor: cursor_entry(&scene.oam_bytes()),
        tiles: scene.obj_vram()[CURSOR_TILES].to_vec(),
        icons: scene.palette()[0x200..0x200 + 7 * 32].to_vec(),
        cursor_palette: scene.palette()[0x200 + 12 * 32..0x200 + 13 * 32].to_vec(),
    }) else {
        return;
    };
    let (mut count, mut shown) = (0, 0);
    for (n, path) in states(&root, &tours) {
        let oam = std::fs::read(path.join("oam.bin")).expect("oam.bin");
        let obj = std::fs::read(path.join("obj_b.bin")).expect("obj_b.bin");
        let pal = std::fs::read(path.join("pal.bin")).expect("pal.bin");
        let game = Sprites {
            cursor: cursor_entry(&oam[0x400..]),
            tiles: obj[CURSOR_TILES].to_vec(),
            icons: pal[0x600..0x600 + 7 * 32].to_vec(),
            cursor_palette: pal[0x600 + 12 * 32..0x600 + 13 * 32].to_vec(),
        };
        let k = seen(&tours, after.len(), n);
        let ours = &after[k];
        let cursor_same = if game.cursor[0] == HIDDEN {
            ours.cursor[0] == HIDDEN
        } else {
            shown += 1;
            ours.cursor == game.cursor
        };
        assert!(
            cursor_same
                && ours.tiles == game.tiles
                && ours.icons == game.icons
                && ours.cursor_palette == game.cursor_palette,
            "état {n} (tour {}) : curseur nous {:04X?} jeu {:04X?} ; tuiles {}, icônes {}, \
             palette du curseur {} octets différents",
            tours[k].image,
            ours.cursor,
            game.cursor,
            differ(&ours.tiles, &game.tiles),
            differ(&ours.icons, &game.icons),
            differ(&ours.cursor_palette, &game.cursor_palette)
        );
        count += 1;
    }
    eprintln!(
        "{dir} : {count} états 2D : curseur ({shown} montré), icônes et palettes identiques au jeu (règle N − 3)"
    );
    assert!(count >= 6, "{dir} : trop peu d'états");
}
