//! Les sprites de *Polish Robo* contre le jeu (EXP-067, Garage, G5 partie d2) : aux états
//! relevés pendant l'établi, l'OAM des deux moteurs (le haut, cases 0 à 47 ; le bas, toutes),
//! les trois films rejoués tour par tour par la simulation (le rayon : la tache où le film est
//! allé, lignes `U`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_polish::{PolishArt, draw_oam};
use hadron_client::hud2d::Oam;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Garage;
use hadron_sim::garage::polish::{NONE, Picker};

use crate::battle_data_top::hidden;
use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::garage_data_oam::input;
use crate::items_replay::game_oam;

/// Où commencent les tuiles du texte (tuile `0x368`, par 128 octets) dans les deux moteurs.
const TEXT_TILES: usize = 0x368 * 128;

/// Les films, et s'ils ont reçu les chiffons (`HADRON_CLOTHS=1`).
pub const FILMS: [(&str, bool); 3] = [
    ("polish", false),
    ("polish_cloths", true),
    ("polish_list", false),
];

/// Les lignes `U` du carnet, dans l'ordre des tours (vide hors de l'établi) : (mode, tache).
pub fn polish_lines(text: &str) -> Vec<Option<(i64, u16)>> {
    let mut out: Vec<Option<(i64, u16)>> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(None),
            "U" => {
                if let Some(last) = out.last_mut() {
                    *last = Some((f[2].parse().unwrap(), f[3].parse().unwrap()));
                }
            }
            _ => {}
        }
    }
    out
}

/// Le chercheur du film : la tache du gros plan du tour suivant.
pub struct FilmPicker(pub Option<u16>);

impl Picker for FilmPicker {
    fn pick(&mut self, _: &hadron_sim::garage::polish::Polish, _: i32, _: i32) -> Option<u16> {
        self.0
    }
}

/// La tache que le film a visée au tour `k` (le gros plan du tour suivant, depuis la vue
/// d'ensemble).
pub fn film_target(lines: &[Option<(i64, u16)>], k: usize) -> Option<u16> {
    match (
        lines.get(k).copied().flatten(),
        lines.get(k + 1).copied().flatten(),
    ) {
        (Some((1, _)), Some((2, s))) => Some(s),
        _ => Some(NONE),
    }
}

#[test]
fn the_polish_sprites_are_drawn_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = PolishArt::load(rom).expect("sprites de l'établi");
    let (mut judged, mut bad) = (0, 0);
    for (film, cloths) in FILMS {
        let dir = repo_root().join("traces/menus/garage").join(film);
        let Ok(text) = std::fs::read_to_string(dir.join("garage.log")) else {
            eprintln!("{} absent : test ignoré.", dir.display());
            return;
        };
        let (base, unlock, flags, sessions) = read_log(&text);
        let (mut parts, _) = film_parts(rom, &flags, unlock);
        if cloths {
            parts.cloths = [parts.cloths[0], 1, 2];
            parts.wear = 340;
        }
        let lines = polish_lines(&text);
        // (fin d'image, établi montré, OAM du haut, OAM du bas, tuiles du texte des moteurs B
        // et A dès `0x1B400`).
        type Tiles = std::sync::Arc<(Vec<u8>, Vec<u8>)>;
        let mut shots: Vec<(i64, bool, Oam, Oam, Tiles)> = Vec::new();
        let mut at = 0;
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let (mut top, mut bottom) = (Oam::default(), Oam::default());
            let mut sparkles = hadron_client::garage_polish::Sparkles::default();
            let mut texts = hadron_client::garage_polish::PolishTexts::default();
            // Les tuiles des sprites partent de celles du jeu au premier état relevé : une case
            // de texte n'efface que son rectangle, et la fin de sa dernière unité de 128 octets
            // garde un reste plus ancien (des textes du menu), affiché.
            let first = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("garage_"))
                .min_by_key(|e| e.file_name())
                .expect("un état relevé")
                .path();
            let mut obj_a = std::fs::read(first.join("obj_a.bin")).expect("obj_a");
            let mut obj_b = std::fs::read(first.join("obj_b.bin")).expect("obj_b");
            let mut tiles: Tiles = std::sync::Arc::new((Vec::new(), Vec::new()));
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                let p = &tours[k].touch;
                let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
                let mut picker = FilmPicker(film_target(&lines, at + k));
                garage.tour_picking(&mut pad, touch, delta, tours[k].frames, &mut picker);
                let shown = garage.polish.is_some();
                if let Some(polish) = &garage.polish {
                    draw_oam(
                        polish,
                        &art,
                        &mut sparkles,
                        tours[k].frames,
                        &mut top,
                        &mut bottom,
                    );
                    if texts.update(polish, &art, &mut obj_b, &mut obj_a) {
                        tiles = std::sync::Arc::new((
                            obj_b[TEXT_TILES..].to_vec(),
                            obj_a[TEXT_TILES..].to_vec(),
                        ));
                    }
                    texts.build_oam(&mut top, &mut bottom);
                }
                let t = &tours[k];
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                shots.push((end, shown, top.clone(), bottom.clone(), tiles.clone()));
            }
            at += tours.len();
        }
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = entry.file_name().into_string().unwrap();
            let Some(n) = name
                .strip_prefix("garage_")
                .and_then(|v| v.parse::<i64>().ok())
            else {
                continue;
            };
            let frame = n - base;
            let Some((_, shown, top, bottom, tiles)) = shots.iter().rfind(|s| s.0 < frame) else {
                continue;
            };
            if !shown {
                continue;
            }
            judged += 1;
            let raw = std::fs::read(entry.path().join("oam.bin")).expect("oam");
            let differ = |ours: &Oam, game: &[[u16; 4]; 128], range: std::ops::Range<usize>| {
                range
                    .filter(|&i| {
                        let (a, b) = (&ours.entries[i], &game[i]);
                        !((hidden(a) && hidden(b)) || a[..3] == b[..3])
                    })
                    .map(|i| (i, ours.entries[i], game[i]))
                    .collect::<Vec<_>>()
            };
            let d_top = differ(top, &game_oam(&raw, true), 0..128);
            let d_bottom = differ(bottom, &game_oam(&raw, false), 0..128);
            // Les tuiles des cases de texte montrées (celles que nos sprites désignent).
            let mut d_tiles = Vec::new();
            for (oam, ours, engine) in [
                (top, &tiles.0, "obj_b.bin"),
                (bottom, &tiles.1, "obj_a.bin"),
            ] {
                let game = std::fs::read(entry.path().join(engine)).expect("tuiles");
                for e in oam
                    .entries
                    .iter()
                    .filter(|e| !hidden(&e[..]) && e[2] & 0xF000 == 0xE000)
                {
                    // Les tuiles que ce sprite affiche : (largeur / 8) × (hauteur / 8), 32 octets
                    // chacune (16 couleurs).
                    const SIZES: [[(usize, usize); 4]; 3] = [
                        [(8, 8), (16, 16), (32, 32), (64, 64)],
                        [(16, 8), (32, 8), (32, 16), (64, 32)],
                        [(8, 16), (8, 32), (16, 32), (32, 64)],
                    ];
                    let (w, h) = SIZES[usize::from(e[0] >> 14).min(2)][usize::from(e[1] >> 14)];
                    let len = w / 8 * (h / 8) * 32;
                    let at = usize::from(e[2] & 0x3FF) * 128;
                    if at >= TEXT_TILES
                        && ours.get(at - TEXT_TILES..at - TEXT_TILES + len)
                            != game.get(at..at + len)
                    {
                        d_tiles.push((engine, e[2] & 0x3FF));
                    }
                }
            }
            if !d_top.is_empty() || !d_bottom.is_empty() || !d_tiles.is_empty() {
                bad += 1;
                if bad <= 4 {
                    eprintln!(
                        "{film} {frame} : haut {:x?}\n  bas {:x?}\n  tuiles {:x?}",
                        &d_top[..d_top.len().min(4)],
                        &d_bottom[..d_bottom.len().min(4)],
                        &d_tiles[..d_tiles.len().min(6)]
                    );
                }
            }
        }
    }
    eprintln!(
        "{judged} états de l'établi : sprites identiques sur {}",
        judged - bad
    );
    assert!(judged > 20, "assez d'états jugés");
    assert_eq!(bad, 0, "sprites de l'établi différents du jeu");
}
