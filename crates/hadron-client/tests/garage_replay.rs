//! Le rejeu des séances du menu du Garage (EXP-067, Garage, G1 partie d), commun aux juges du
//! dessin : la scène rejouée tour par tour depuis les carnets des films
//! (`traces/menus/garage/*/garage.log`), et ce que chaque tour laisse. L'équipement (les rangs
//! des pièces) vient de la puce relevée par EXP-066 (`traces/save/sram.bin`, la mémoire du jeu
//! au départ des films).

use std::path::PathBuf;
use std::sync::Arc;

use hadron_client::garage_scene::{Cursor, DirtLook, draw_oam, top_text_layer, write_column_texts};
use hadron_client::hud2d::Oam;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::repo_root;

/// Les dossiers des films : la sauvegarde du développeur ; toutes les pièces.
pub const FILMS: [&str; 2] = [
    "traces/menus/garage/menu",
    "traces/menus/garage/menu_unlock",
];
/// L'image de l'émulateur au départ des films (`explo-map.State`).
pub const BASE: i64 = 1011;

/// Un tour relevé : son image, sa durée (`FramesSinceLastTick`), la manette, le stylet, l'image
/// de sa fin d'image (`R`).
pub struct LoggedTour {
    pub image: i64,
    pub flushed: Option<i64>,
    pub frames: i32,
    pub held: u16,
    pub touch: [i64; 9],
}

/// Les séances d'un carnet.
pub fn sessions(text: &str) -> Vec<Vec<LoggedTour>> {
    let mut out = Vec::new();
    let mut cur: Option<Vec<LoggedTour>> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => cur = Some(Vec::new()),
            "T" => cur.as_mut().expect("séance").push(LoggedTour {
                image: f[1].parse().expect("image"),
                flushed: None,
                frames: f[f.len() - 1].parse().expect("images"),
                held: 0,
                touch: [0; 9],
            }),
            "G" => {
                let t = cur.as_mut().and_then(|s| s.last_mut()).expect("tour");
                t.held = u16::from_str_radix(f[4], 16).expect("hexa");
            }
            "P" => {
                let t = cur.as_mut().and_then(|s| s.last_mut()).expect("tour");
                for (k, v) in f[1..].iter().enumerate().take(9) {
                    t.touch[k] = v.parse().expect("stylet");
                }
            }
            "R" => {
                if let Some(t) = cur.as_mut().and_then(|s| s.last_mut())
                    && t.flushed.is_none()
                {
                    t.flushed = Some(f[1].parse().expect("image"));
                }
            }
            "E" => out.push(cur.take().expect("séance")),
            _ => {}
        }
    }
    out
}

/// Ce que nous gardons après chaque tour : son film, l'image de sa fin d'image (`GarageOamFlush`
/// suit `FrameEnd` ; une image avant le tour suivant après un tour long), l'OAM des deux moteurs et la mémoire des
/// sprites du moteur B (les tuiles du texte), partagée tant qu'elle ne change pas.
pub struct Shot {
    pub film: usize,
    pub frame_end: i64,
    pub top: Oam,
    pub bottom: Oam,
    pub obj_b: Arc<Vec<u8>>,
}

/// Le diorama porté : la 6ᵉ case de la fiche d'équipement n° 0 (`DIO00_2`).
pub fn diorama(game: &hadron_formats::GameBlock) -> String {
    game.bytes(0xB2C + 8 * 5, 8)
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect()
}

/// Ce que l'équipement relevé donne au menu : les rangs des pièces, ceux des 12 taches de la
/// silhouette, les textes du haut.
pub fn equipment(rom: &Rom) -> ([i32; 5], [i32; 12], hadron_assets::GarageTexts) {
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let game = save.game.as_ref().expect("bloc de partie");
    let diorama = diorama(game);
    (
        hadron_assets::garage_tiers(rom, game, &saved.loadout).expect("rangs"),
        hadron_assets::dirt_spot_tiers(rom, game, &saved.loadout).expect("taches"),
        hadron_assets::load_garage_texts(rom, &saved.loadout, &diorama).expect("textes"),
    )
}

/// Les séances des deux films rejouées : un [`Shot`] par tour.
pub fn replay(rom: &Rom) -> Vec<Shot> {
    let art = hadron_assets::load_garage_obj(rom).expect("sprites du menu");
    let (tiers, spots, texts) = equipment(rom);
    let names = hadron_assets::load_garage_list_texts(rom).expect("noms");
    let dirt = DirtLook {
        art: hadron_assets::load_dirt_robo(rom).expect("silhouette"),
        tiers: spots,
    };
    let mut shots = Vec::new();
    for (film, dir) in FILMS.iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(repo_root().join(dir).join("garage.log")) else {
            continue;
        };
        for tours in sessions(&text) {
            let mut garage = Garage::from_map(-16, tiers);
            let mut pad = Pad::default();
            let mut cursor = Cursor::new(&art.bottom_16.sequences);
            let (mut top, mut bottom) = (Oam::default(), Oam::default());
            let mut obj_b = vec![0u8; 0x20000];
            let mut layer = top_text_layer();
            write_column_texts(
                &mut layer,
                &mut obj_b,
                (&texts, &names, &texts.diorama),
                &garage,
                0,
            );
            let mut shared = Arc::new(obj_b.clone());
            for (k, tour) in tours.iter().enumerate() {
                let before = if k == 0 {
                    tour.frames
                } else {
                    tours[k - 1].frames
                };
                pad.read(tour.held, before as u16);
                let p = tour.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                let out = garage.tour(&mut pad, touch, tour.frames);
                if out.done {
                    break;
                }
                if out.column_shown {
                    let kind = garage.columns[garage.column as usize].kind;
                    write_column_texts(
                        &mut layer,
                        &mut obj_b,
                        (&texts, &names, &texts.diorama),
                        &garage,
                        kind,
                    );
                    shared = Arc::new(obj_b.clone());
                }
                draw_oam(
                    &garage,
                    &art,
                    &dirt,
                    &mut cursor,
                    tour.frames,
                    &mut top,
                    &mut bottom,
                );
                layer.build_oam(&mut top);
                let frame_end = tour.flushed.unwrap_or(i64::MAX);
                shots.push(Shot {
                    film,
                    frame_end,
                    top: top.clone(),
                    bottom: bottom.clone(),
                    obj_b: Arc::clone(&shared),
                });
            }
        }
    }
    shots
}

/// Le dernier dessin du film `film` envoyé au plus tard à l'image `limit`.
pub fn flushed(shots: &[Shot], film: usize, limit: i64) -> Option<&Shot> {
    shots
        .iter()
        .rfind(|s| s.film == film && s.frame_end < limit)
}

/// Les états 2D relevés dans le Garage (images 300 et plus, avant chaque sortie), avec leur
/// film et leur image.
pub fn states() -> Vec<(usize, i64, PathBuf)> {
    let mut out = Vec::new();
    for (film, dir) in FILMS.iter().enumerate() {
        let dir = repo_root().join(dir);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            continue;
        };
        let spans: Vec<(i64, i64)> = sessions(&text)
            .iter()
            .map(|t| (t[0].image, t[t.len() - 1].image))
            .collect();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().into_string().unwrap_or_default();
            let Some(image) = name
                .strip_prefix("garage_")
                .and_then(|n| n.parse::<i64>().ok())
            else {
                continue;
            };
            let image = image - BASE;
            if image >= 300 && spans.iter().any(|&(a, b)| image > a && image < b) {
                out.push((film, image, e.path()));
            }
        }
    }
    out.sort();
    out
}
