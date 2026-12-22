//! Le rejeu des séances de l'écran Notes (EXP-067, partie d), commun aux juges des deux écrans :
//! la logique et la scène rejouées tour par tour depuis les carnets des films
//! (`traces/menus/notes*/notes.log`), et ce que chaque tour laisse.

use std::path::PathBuf;
use std::rc::Rc;

use hadron_client::hud2d::Oam;
use hadron_client::notes_scene::{NotesArt, NotesScene, entry_blending, fade_brightness, top_text};
use hadron_rom::Rom;
use hadron_sim::notes::NotesScreen;

use crate::assets_common::{NOTES_LOGS, notes_progress, notes_sessions, notes_state};
use crate::files::repo_root;

/// L'image de l'émulateur au départ des films (`explo-map.State`).
pub const BASE: i64 = 1011;

/// Ce que nous gardons après chaque tour.
pub struct Shot {
    /// Le film (n° dans [`NOTES_LOGS`]) et l'image du tour (début de son dessin).
    pub film: usize,
    pub image: i64,
    /// L'image de sa fin d'image (`FrameEnd`).
    pub frame_end: i64,
    /// Les tuiles des cases de texte du haut (depuis la tuile `0x305`) et l'OAM du haut.
    pub top_text_tiles: Vec<u8>,
    pub top_oam: [[u16; 4]; 128],
    /// Les palettes étendues des sprites du haut (8 Kio) et les tuiles des cellules (jusqu'aux
    /// cases de texte).
    pub top_obj_ext: Vec<u8>,
    pub top_cell_tiles: Vec<u8>,
    /// Les fonds du bas (128 Kio) et leurs palettes étendues (32 Kio), partagés d'un tour à
    /// l'autre tant qu'ils ne changent pas.
    pub bottom: Rc<(Vec<u8>, Vec<u8>)>,
    /// Les tuiles des cases de texte du bas (depuis la tuile `0x305`) et l'OAM du bas.
    pub bottom_text_tiles: Vec<u8>,
    pub bottom_oam: [[u16; 4]; 128],
    /// Les palettes étendues des sprites du bas (8 Kio) et les tuiles de `char.NCGR` en bas
    /// (de 0 aux cases de texte : le portrait au début, `char.NCGR` en `0x10000`).
    pub bottom_obj_ext: Vec<u8>,
    pub bottom_cell_tiles: Vec<u8>,
}

/// Les tuiles des cases de texte d'un écran (les deux systèmes de texte ont les mêmes réglages).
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

/// Les textes-arguments de la fiche du héros, depuis la sauvegarde du développeur (nom, titre,
/// MAX Combo, Dungeon Arena : `hero_sheet_args`).
pub fn args(rom: &Rom) -> Vec<String> {
    std::fs::read(repo_root().join("rom/cra-usa.sav"))
        .ok()
        .and_then(|b| hadron_formats::read_save(&b).ok())
        .and_then(|s| hadron_assets::hero_sheet_args(rom, &s).ok())
        .unwrap_or_else(|| vec![String::new(); 4])
}

/// Les séances des films rejouées par la logique et la scène : un [`Shot`] par tour.
pub fn replay(rom: &Rom) -> Vec<Shot> {
    let tables = hadron_assets::load_advice_tables(rom).expect("listes");
    let art = NotesArt::load(rom).expect("images et textes");
    let args = args(rom);
    let mut shots: Vec<Shot> = Vec::new();
    for (film, log) in NOTES_LOGS.iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(repo_root().join(log)) else {
            continue;
        };
        let (sessions, unlock) = notes_sessions(&text);
        for session in &sessions {
            let screen = NotesScreen::new(
                notes_state(&session.start),
                tables.clone(),
                notes_progress(session, unlock),
            );
            let mut scene = NotesScene::new(screen, &art, args.clone());
            // Le premier retour de balayage, pendant le fondu d'entrée bloquant.
            scene.vblank();
            for (k, tour) in session.tours.iter().enumerate() {
                if k > 0 {
                    let frames = tour.t[27] as i32;
                    scene.tour(tour.pad[3], tour.pad[1], tour.t[20] != 0, frames);
                }
                let bottom = match shots.last() {
                    Some(s)
                        if s.bottom.0 == scene.bottom.bg && s.bottom.1 == scene.bottom.bg_ext =>
                    {
                        Rc::clone(&s.bottom)
                    }
                    _ => Rc::new((scene.bottom.bg.clone(), scene.bottom.bg_ext.clone())),
                };
                shots.push(Shot {
                    film,
                    image: tour.image,
                    frame_end: tour.frame_end,
                    top_text_tiles: top_text_tiles(&scene.top.obj),
                    top_oam: scene.top.oam.entries,
                    top_obj_ext: scene.top.obj_ext.clone(),
                    top_cell_tiles: scene.top.obj[..0x18000].to_vec(),
                    bottom,
                    bottom_text_tiles: top_text_tiles(&scene.bottom.obj),
                    bottom_oam: scene.bottom.oam.entries,
                    bottom_obj_ext: scene.bottom.obj_ext.clone(),
                    bottom_cell_tiles: scene.bottom.obj[..0x18000].to_vec(),
                });
            }
        }
    }
    shots
}

/// Le dernier tour du film `film` dont la fin d'image est au plus tard à `limit` : ses copies
/// mises en file (`QueueVramCopy`) sont parties.
pub fn flushed(shots: &[Shot], film: usize, limit: i64) -> Option<&Shot> {
    shots
        .iter()
        .rfind(|s| s.film == film && s.frame_end <= limit)
}

/// Les états 2D relevés pendant les séances, avec leur film et leur image.
pub fn states() -> Vec<(usize, i64, PathBuf)> {
    let mut out = Vec::new();
    for (film, log) in NOTES_LOGS.iter().enumerate() {
        let dir = repo_root()
            .join(log)
            .parent()
            .expect("dossier")
            .to_path_buf();
        let Ok(text) = std::fs::read_to_string(dir.join("notes.log")) else {
            continue;
        };
        let (sessions, _) = notes_sessions(&text);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<(usize, i64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let n: i64 = name.strip_prefix("notes_")?.parse().ok()?;
                let image = n - BASE;
                let first = |s: &crate::assets_common::NotesSession| s.tours[0].image;
                let inside = sessions.iter().any(|s| {
                    image >= first(s)
                        && s.exit
                            .is_some_and(|_| image < s.tours.last().map_or(0, |t| t.image))
                });
                inside.then_some((film, image, e.path()))
            })
            .collect();
        found.sort_by_key(|(_, image, _)| *image);
        out.extend(found);
    }
    out
}

/// Le retard de la capture sur la fin d'image du tour qu'elle montre, et sur le registre de
/// luminosité qu'elle montre.
const LAG: i64 = 1;
const BRIGHT_LAG: i64 = 1;

/// `MASTER_BRIGHT` en niveau (−16 à 16).
fn level(v: u16) -> i32 {
    if v & 0x8000 != 0 {
        -i32::from(v & 0x1F)
    } else if v & 0x4000 != 0 {
        i32::from(v & 0x1F)
    } else {
        0
    }
}

/// L'écran jugé contre les captures : le haut (moteur A) ou le bas (moteur B).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Top,
    Bottom,
}

/// Les sprites d'un écran (tuiles et OAM) au sortir d'un tour.
fn sprites_of(scene: &NotesScene, screen: Screen) -> (Vec<u8>, Oam) {
    match screen {
        Screen::Top => (scene.top.obj.clone(), scene.top.oam.clone()),
        Screen::Bottom => (scene.bottom.obj.clone(), scene.bottom.oam.clone()),
    }
}

/// L'écran `screen` rendu par notre moteur 2D contre les captures de BizHawk
/// (`traces/menus/notes*/<image>.png`, moitié haute ou basse), pixel par pixel, sur toutes les
/// images des séances ; et la luminosité des fondus bloquants contre le registre relevé (lignes
/// `B`).
pub fn judge_captures(which: Screen) {
    let Some(rom) = crate::files::rom() else {
        return;
    };
    let tables = hadron_assets::load_advice_tables(rom).expect("listes");
    let art = NotesArt::load(rom).expect("images et textes");
    let args = crate::notes_replay::args(rom);
    let (mut compared, mut same, mut bad, mut bright_checked) = (0, 0, Vec::new(), 0);
    // Les films tournés image par image (le film rapide n'a pas de captures).
    for log in &NOTES_LOGS[..2] {
        let path = repo_root().join(log);
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("{log} absent : film ignoré.");
            continue;
        };
        let dir = path.parent().expect("dossier");
        // Le registre de luminosité relevé à la fin de chaque image (lignes `B`).
        let registers: std::collections::HashMap<i64, i32> = text
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                if f[0] != "B" {
                    return None;
                }
                Some((f[1].parse().ok()?, level(f[2].parse().ok()?)))
            })
            .collect();
        let (sessions, unlock) = notes_sessions(&text);
        for session in &sessions {
            let first = session.tours[0].image;
            let exit = session.exit_image;
            for (f, r) in &registers {
                if *f >= first && *f <= exit {
                    assert_eq!(
                        fade_brightness(f - first, exit - f),
                        *r,
                        "{log} : luminosité de l'image {f}"
                    );
                    bright_checked += 1;
                }
            }
            let screen = NotesScreen::new(
                notes_state(&session.start),
                tables.clone(),
                notes_progress(session, unlock),
            );
            let mut scene = NotesScene::new(screen, &art, args.clone());
            // Le premier retour de balayage, pendant le fondu d'entrée bloquant.
            scene.vblank();
            let mut k = 0;
            // Les sprites (tuiles et OAM) de chaque tour, pour un tour en retard.
            let mut sprites = vec![sprites_of(&scene, which)];
            for frame in first + 1..=exit {
                // La mémoire : le dernier tour dont la fin d'image est passée au plus tard à N − LAG
                // (ses copies mises en file sont parties pendant l'attente de `FrameEnd`).
                while k + 1 < session.tours.len() && session.tours[k + 1].frame_end + LAG <= frame {
                    k += 1;
                    let tour = &session.tours[k];
                    scene.tour(tour.pad[3], tour.pad[1], tour.t[20] != 0, tour.t[27] as i32);
                    sprites.push(sprites_of(&scene, which));
                    if sprites.len() > 3 {
                        sprites[k - 3] = (Vec::new(), sprites[k - 3].1.clone());
                    }
                }
                // Les sprites, envoyés après `FrameEnd` (`TextUpperFlushOam`, `AdviceOamToHw` :
                // les cases de texte et l'OAM) : ceux d'un tour qui a débordé (refaire la liste ou
                // les lignes est long) ne se montrent qu'une image plus tard ; la couleur qui
                // pulse, mise en file, est à l'heure (retard dû à la charge, non imité par le
                // client).
                let k_oam = (0..=k)
                    .rev()
                    .find(|&j| {
                        let t = &session.tours[j];
                        // A débordé : son dessin commence plus tard que la fin d'image du tour
                        // d'avant (le calcul a mordu sur l'image suivante).
                        let late = j > 0 && t.image > session.tours[j - 1].frame_end;
                        j == 0 || t.frame_end + LAG + i64::from(late) <= frame
                    })
                    .unwrap_or(0);
                // Après le dernier tour, sa couleur en file part au retour de balayage suivant.
                let last = session.tours.len() - 1;
                if k == last && frame > session.tours[last].frame_end + LAG {
                    scene.vblank();
                }
                let Ok(capture) = image::open(dir.join(format!("{frame:05}.png"))) else {
                    continue;
                };
                let capture = capture.to_rgba8().into_raw();
                let half = match which {
                    Screen::Top => &capture[..256 * 192 * 4],
                    Screen::Bottom => &capture[256 * 192 * 4..],
                };
                let b = frame - BRIGHT_LAG;
                let brightness = fade_brightness(b - first, exit - b);
                let blending = entry_blending(b - first);
                let image = |s: &NotesScene| match which {
                    Screen::Top => s.top_image(brightness, blending),
                    Screen::Bottom => s.bottom_image(brightness, blending),
                };
                let ours = if k_oam < k {
                    let mut late = scene.clone();
                    let (obj, oam) = sprites[k_oam].clone();
                    match which {
                        Screen::Top => (late.top.obj, late.top.oam) = (obj, oam),
                        Screen::Bottom => (late.bottom.obj, late.bottom.oam) = (obj, oam),
                    }
                    image(&late)
                } else {
                    image(&scene)
                };
                compared += 1;
                if ours == half {
                    same += 1;
                } else {
                    let differ = ours
                        .chunks(4)
                        .zip(half.chunks(4))
                        .filter(|(a, b)| a != b)
                        .count();
                    // Dans la fenêtre d'un tour lent (son calcul a débordé sur l'image suivante, ou il
                    // a duré deux images ou plus) : de la fin d'image du tour d'avant à deux images
                    // après la sienne.
                    let slow = session.tours.windows(2).any(|w| {
                        let (before, t) = (&w[0], &w[1]);
                        let is_slow = t.image > before.frame_end || t.frame_end - t.image >= 2;
                        is_slow && frame > before.frame_end && frame <= t.frame_end + 2
                    });
                    bad.push((log.to_owned(), frame, differ, slow));
                }
            }
        }
    }
    eprintln!("luminosité : {bright_checked} images conformes au modèle");
    let lone: Vec<_> = bad.iter().filter(|b| !b.3).collect();
    eprintln!(
        "{compared} captures de l'écran {which:?} ; identiques : {same} ; différentes dans la \
         fenêtre d'un tour lent : {} ; ailleurs : {} {:?}",
        bad.len() - lone.len(),
        lone.len(),
        &lone[..lone.len().min(20)]
    );
    assert!(compared > 0, "aucune capture comparée");
    // Un tour lent (refaire la liste, redessiner les lignes, charger un portrait) laisse le
    // jeu montrer un mélange de l'ancien et du nouvel état, selon l'instant où chaque copie
    // part : retard dû à la charge, non imité par le client (comme le chargement qui fige
    // l'ARM9). Partout ailleurs, l'écran doit être celui du jeu.
    assert!(
        lone.is_empty(),
        "écrans {which:?} différents des captures hors des tours lents"
    );
}
