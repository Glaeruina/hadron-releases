//! Le rejeu des séances de l'écran Items (EXP-067, partie d), commun aux juges du dessin : la
//! logique et la scène rejouées tour par tour depuis les carnets des films
//! (`traces/menus/items*/items.log`), et ce que chaque tour laisse.

use std::path::PathBuf;

use std::collections::BTreeSet;

use hadron_client::items_scene::{ItemsArt, ItemsScene, bottom_text, top_text};
use hadron_rom::Rom;
use hadron_sim::item_view::ItemSetup;

use crate::files::repo_root;

/// L'image de l'émulateur au départ des films (`explo-map.State`).
pub const BASE: i64 = 1011;

/// Les dossiers des films : la sauvegarde du développeur ; tous les objets ; la caméra libre
/// et les retours du panneau (`items_freecam.keys`).
pub const FILMS: [&str; 3] = [
    "traces/menus/items",
    "traces/menus/items_unlock",
    "traces/menus/items_freecam",
];

/// Un tour relevé : son image (entrée de `PartsViewerFrameEnd`), ses champs `T`, la manette
/// (`G`), sa fin d'image (`R`).
#[derive(Default)]
pub struct LoggedTour {
    pub image: i64,
    pub t: Vec<i64>,
    pub pad: Vec<u16>,
    pub frame_end: i64,
}

/// Une séance : la fin d'image de sa mise en place (dernière ligne `R` avant le premier tour),
/// ses tours, sa sortie.
#[derive(Default)]
pub struct LoggedSession {
    pub setup_end: i64,
    pub tours: Vec<LoggedTour>,
    pub exit: i64,
}

/// Le carnet d'un film : les drapeaux des objets au départ (ligne `D`, avec le déblocage
/// appliqué) et les séances.
pub fn sessions(text: &str) -> (Vec<u8>, Vec<LoggedSession>) {
    let mut flags = Vec::new();
    let mut unlock = false;
    let mut out = Vec::new();
    let mut current = LoggedSession::default();
    let mut in_session = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let num = |i: usize| -> i64 { f[i].parse().expect("nombre") };
        match f[0] {
            "#" if f.get(1) == Some(&"départ") => unlock = f.get(4) == Some(&"1"),
            "D" => {
                flags = f[1..]
                    .iter()
                    .map(|v| {
                        u8::from_str_radix(v, 16).expect("hexa") | if unlock { 0x0F } else { 0 }
                    })
                    .collect();
            }
            "V" => {
                current = LoggedSession::default();
                in_session = true;
            }
            "T" if in_session => current.tours.push(LoggedTour {
                image: num(1),
                t: (2..f.len()).map(num).collect(),
                ..LoggedTour::default()
            }),
            "G" if in_session => {
                current.tours.last_mut().expect("tour").pad = f[1..]
                    .iter()
                    .map(|v| u16::from_str_radix(v, 16).expect("hexa"))
                    .collect();
            }
            "R" if in_session => match current.tours.last_mut() {
                Some(t) => t.frame_end = num(1),
                None => current.setup_end = num(1),
            },
            "E" if in_session => {
                current.exit = num(1);
                out.push(std::mem::take(&mut current));
                in_session = false;
            }
            _ => {}
        }
    }
    (flags, out)
}

/// Ce que nous gardons après chaque tour (et après la mise en place).
pub struct Shot {
    pub film: usize,
    /// L'image de la fin d'image qui envoie ce dessin (`FrameEnd`).
    pub frame_end: i64,
    /// L'image du tour (0 pour la mise en place).
    pub image: i64,
    /// Les tuiles des cases de texte du haut (depuis la tuile `0x205`) et l'OAM du haut.
    pub top_text_tiles: Vec<u8>,
    pub top_oam: [[u16; 4]; 128],
    /// Les tuiles des cellules du haut (jusqu'aux cases de texte) et les palettes étendues des
    /// sprites (8 Kio).
    pub top_cell_tiles: Vec<u8>,
    pub top_obj_ext: Vec<u8>,
    /// Les tuiles des cases de texte du bas (depuis la tuile `0x368`) et l'OAM du bas.
    pub bottom_text_tiles: Vec<u8>,
    pub bottom_oam: [[u16; 4]; 128],
    /// Les sprites du bas avant les cases de texte, ses palettes étendues des sprites, ses
    /// palettes standard, et la place de BG2 et BG3 (y, en pixels).
    pub bottom_cell_tiles: Vec<u8>,
    pub bottom_obj_ext: Vec<u8>,
    pub bottom_palette: Vec<u8>,
    pub bg2_y: i32,
    pub bg3_y: i32,
}

/// Les tuiles des cases de texte du bas.
pub fn bottom_text_tiles(obj: &[u8]) -> Vec<u8> {
    obj[bottom_text::FIRST_TILE * 128..].to_vec()
}

/// Un film : ses lignes et les réglages de leurs objets, ses séances, les images où le stylet
/// est posé (`Touch` dans `screens.log`).
pub struct Film {
    pub rows: Vec<hadron_assets::ItemRow>,
    pub setups: Vec<ItemSetup>,
    pub sessions: Vec<LoggedSession>,
    pub touches: BTreeSet<i64>,
}

/// Le film du dossier `dir`, s'il a été relevé.
pub fn film(rom: &Rom, dir: &str) -> Option<Film> {
    let text = std::fs::read_to_string(repo_root().join(dir).join("items.log")).ok()?;
    let (flags, sessions) = sessions(&text);
    let rows = hadron_assets::item_rows(rom, &flags).expect("liste");
    let setups = ItemsScene::setups(rom, &rows).expect("objets");
    // Les changements de touches du film : le stylet posé de son image à la suivante.
    let keys = std::fs::read_to_string(repo_root().join(dir).join("screens.log")).ok()?;
    let mut touches = BTreeSet::new();
    let mut since: Option<i64> = None;
    for line in keys.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "K" {
            continue;
        }
        let at: i64 = f[1].parse().expect("image");
        if let Some(start) = since.take() {
            touches.extend(start..at);
        }
        if f.get(2).is_some_and(|k| k.split(',').any(|k| k == "Touch")) {
            since = Some(at);
        }
    }
    Some(Film {
        rows,
        setups,
        sessions,
        touches,
    })
}

/// La scène d'une séance du film, ouverte.
pub fn open(film: &Film, art: &ItemsArt) -> ItemsScene {
    ItemsScene::new(film.rows.clone(), film.setups.clone(), art, false)
}

/// Le stylet que lit le tour `k` de la séance : celui de l'image qui suit la fin d'image du tour
/// d'avant (la lecture de la manette du jeu voit l'image d'avant, comme les touches) ; `touching`
/// gardé d'un tour à l'autre pour savoir s'il vient de toucher.
pub fn play(
    scene: &mut ItemsScene,
    film: &Film,
    session: &LoggedSession,
    k: usize,
    touching: &mut bool,
) {
    let tour = &session.tours[k];
    let before = if k == 0 {
        session.setup_end
    } else {
        session.tours[k - 1].frame_end
    };
    let touch = film.touches.contains(&(before + 1));
    scene.tour(
        tour.pad[3],
        tour.pad[1],
        touch && !*touching,
        touch,
        tour.t[9] as i32,
    );
    *touching = touch;
    // Le présentoir passe en caméra libre au même tour que le jeu (état 10 de la scène).
    assert_eq!(
        scene.item.free_cam,
        tour.t[8] == 10,
        "caméra libre au tour de l'image {}",
        tour.image
    );
}

/// Les tuiles des cases de texte du haut.
pub fn top_text_tiles(obj: &[u8]) -> Vec<u8> {
    obj[top_text::FIRST_TILE * 128..].to_vec()
}

/// L'OAM d'un moteur lue dans `oam.bin` (A : `0x000`, B : `0x400`).
pub fn game_oam(oam: &[u8], engine_b: bool) -> [[u16; 4]; 128] {
    let base = if engine_b { 0x400 } else { 0 };
    std::array::from_fn(|i| {
        std::array::from_fn(|w| {
            let at = base + 8 * i + 2 * w;
            u16::from_le_bytes([oam[at], oam[at + 1]])
        })
    })
}

/// Les séances des deux films rejouées par la scène : un [`Shot`] par tour.
pub fn replay(rom: &Rom) -> Vec<Shot> {
    let art = ItemsArt::load(rom).expect("images");
    let mut shots = Vec::new();
    for (n, dir) in FILMS.iter().enumerate() {
        let Some(film) = film(rom, dir) else {
            continue;
        };
        for session in &film.sessions {
            let mut scene = open(&film, &art);
            let snapshot = |scene: &ItemsScene, image, frame_end| Shot {
                film: n,
                frame_end,
                image,
                top_text_tiles: top_text_tiles(&scene.top.memory.obj),
                top_oam: scene.top.memory.oam.entries,
                top_cell_tiles: scene.top.memory.obj[..top_text::FIRST_TILE * 128].to_vec(),
                top_obj_ext: scene.top.memory.obj_ext.clone(),
                bottom_text_tiles: bottom_text_tiles(&scene.bottom.obj),
                bottom_oam: scene.bottom.oam.entries,
                bottom_cell_tiles: scene.bottom.obj[..bottom_text::FIRST_TILE * 128].to_vec(),
                bottom_obj_ext: scene.bottom.obj_ext.clone(),
                bottom_palette: scene.bottom.palette.clone(),
                bg2_y: scene.bottom.bg2_y,
                bg3_y: scene.bottom.bg3_y,
            };
            shots.push(snapshot(&scene, 0, session.setup_end));
            let mut touching = false;
            for (k, tour) in session.tours.iter().enumerate() {
                play(&mut scene, &film, session, k, &mut touching);
                shots.push(snapshot(&scene, tour.image, tour.frame_end));
            }
        }
    }
    shots
}

/// Le dernier dessin du film `film` envoyé au plus tard à l'image `limit`.
pub fn flushed(shots: &[Shot], film: usize, limit: i64) -> Option<&Shot> {
    shots
        .iter()
        .rfind(|s| s.film == film && s.frame_end <= limit)
}

/// Les états 2D relevés pendant les séances (après la mise en place, avant la sortie), avec
/// leur film et leur image.
pub fn states() -> Vec<(usize, i64, PathBuf)> {
    let mut out = Vec::new();
    for (film, dir) in FILMS.iter().enumerate() {
        let dir = repo_root().join(dir);
        let Ok(text) = std::fs::read_to_string(dir.join("items.log")) else {
            continue;
        };
        let (_, sessions) = sessions(&text);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<(usize, i64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let image = name.strip_prefix("items_")?.parse::<i64>().ok()? - BASE;
                sessions
                    .iter()
                    .any(|s| image >= s.setup_end && image < s.exit)
                    .then_some((film, image, e.path()))
            })
            .collect();
        found.sort_by_key(|(_, image, _)| *image);
        out.extend(found);
    }
    out
}
