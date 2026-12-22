//! Les visites entières contre les captures du jeu, image par image (EXP-072, étape 12.3 d3) :
//! pour chaque visite de `maps_visit.lua` (carnet `traces/maps/arrive/map_film.log`, captures
//! `traces/maps/visit/m<id>/<image>.png`, les deux écrans), la carte montée à la fin de son
//! chargement (`enter_map`) et posée dans le client (`MapScene::load_map` : image, cellules, mer,
//! chibis), puis chaque tour du carnet rejoué par la boucle du client (`Adventure`, EXP-072 e) :
//! l'entrée, le demi-tour, le passage franchi, le changement de carte (`Adventure::with_maps` :
//! les 6 tours du chargement, la nouvelle carte posée), l'entrée sur l'autre carte.
//! Chaque capture est comparée à nos deux écrans du tour visible (règle de l'image visible de
//! `map_film`, EXP-065).
//!
//! Image : le film de chaque visite, refait par nous de bout en bout, posé sur celui du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use std::sync::Arc;

use hadron_assets::{MapEntry, approach, enter_map, load_explo_map, map_table, return_warp};
use hadron_client::adventure_flow::{Adventure, SystemAssets};
use hadron_client::map_scene::MapScene;
use hadron_rom::Rom;
use hadron_sim::Rand;

use crate::files::{repo_root, rom, shared_rom};

const FILM: &str = "traces/maps/arrive/map_film.log";
const BLOCK: &str = "traces/maps/arrive/save_game.bin";
const SHOTS: &str = "traces/maps/visit";
/// Le compteur de la mer de la photo de départ (EXP-072 d1).
const SEA_START: i32 = 46;

/// Un tour du carnet : son image, l'état du directeur, les touches lues, le générateur, les
/// images où il a demandé un son (lignes `S` rangées avant le tour suivant).
struct Tour {
    image: i64,
    state: i32,
    keys: u16,
    rand: u32,
    sounds: Vec<i64>,
}

/// Nos deux écrans (haut, bas, RGBA) après un tour, avec le rang du tour du carnet qui suit.
type Screens = (usize, Vec<u8>, Vec<u8>);

/// Le carnet de chaque visite (découpé aux lignes `V;id`).
fn visits(text: &str) -> BTreeMap<usize, Vec<Tour>> {
    let mut out: BTreeMap<usize, Vec<Tour>> = BTreeMap::new();
    let mut current = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let last = current
            .and_then(|id| out.get_mut(&id))
            .and_then(|t: &mut Vec<Tour>| t.last_mut());
        match (f[0], last) {
            ("V", _) => {
                current = f[1].parse().ok();
                if let Some(id) = current {
                    out.entry(id).or_default();
                }
            }
            ("T", _) => {
                if let Some(t) = current.and_then(|id| out.get_mut(&id)) {
                    t.push(Tour {
                        image: f[1].parse().expect("image"),
                        state: f[2].parse().expect("état"),
                        keys: 0,
                        rand: 0,
                        sounds: Vec::new(),
                    });
                }
            }
            ("K", Some(t)) => t.keys = u16::from_str_radix(f[1].trim(), 16).expect("touches"),
            ("R", Some(t)) => t.rand = u32::from_str_radix(f[1].trim(), 16).expect("générateur"),
            ("S", Some(t)) => t.sounds.push(f[1].parse().expect("image du son")),
            _ => {}
        }
    }
    out
}

/// Nos deux écrans après chaque tour de la visite `id` (`None` : la visite n'a pas de
/// chargement fini), avec le rang du tour du carnet dont la tête suit.
/// Ce qui ne change pas d'une visite à l'autre.
struct Fixed<'a> {
    rom: &'a Rom,
    shared: Arc<Rom>,
    table: &'a [MapEntry],
    block: &'a [u8],
    saved: &'a hadron_assets::SavedGame,
    system: (hadron_formats::SystemBlock, SystemAssets),
}

fn replay(f: &Fixed, id: usize, ts: &[Tour]) -> Option<Vec<Screens>> {
    let (rom, table, block, saved) = (f.rom, f.table, f.block, f.saved);
    let end = ts.iter().position(|t| t.state == 0x18)? - 1;
    let crossed = return_warp(table, id, 0).map(|(s, k)| approach(&table[s].warps[k]));
    let mut field = enter_map(
        rom,
        table,
        id,
        block,
        "",
        crossed,
        Rand::from_seed(ts[0].rand),
    )
    .expect("carte montée");
    field.sea_clock = (field.sea_clock + SEA_START) % 80;
    let mut scene = MapScene::new(load_explo_map(rom).expect("ville du parc"), saved);
    scene.field = field;
    // Le Robo de la fiche du bas (la sauvegarde du relevé).
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo");
    scene.show_robo(&mut robo);
    scene.load_map(rom).expect("carte posée");
    let mut flow = Adventure::new(scene, f.system.0.clone(), f.system.1.clone())
        .with_game(block.to_vec())
        .with_maps(f.shared.clone())
        .already_started();
    // Les images que compte la manette à la fin d'un tour : la durée du tour d'avant.
    let since = |k: usize| {
        if k == 0 {
            2
        } else {
            (ts[k].image - ts[k - 1].image) as u16
        }
    };
    let mut out = Vec::new();
    let mut k = end;
    while k + 1 < ts.len() {
        flow.tour(ts[k + 1].keys, since(k));
        let (top, bottom) = flow.screens();
        out.push((k + 1, top, bottom));
        k += 1;
    }
    Some(out)
}

#[test]
#[ignore = "lent : 180 visites rejouées et 36 509 captures ; --include-ignored à la clôture"]
fn every_visit_matches_the_captures() {
    let root = repo_root();
    let (Some(rom), Ok(film), Ok(block)) = (
        rom(),
        std::fs::read_to_string(root.join(FILM)),
        std::fs::read(root.join(BLOCK)),
    ) else {
        eprintln!("ROM ou relevé absents : test ignoré");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let table = map_table(rom).expect("table des cartes");
    let (Some(shared), Some(save)) = (shared_rom(), crate::assets_common::dumped_save()) else {
        return;
    };
    let fixed = Fixed {
        rom,
        shared,
        table: &table,
        block: &block,
        saved: &saved,
        system: (
            save.system.expect("bloc système"),
            SystemAssets::load(rom).expect("images de System"),
        ),
    };
    let only: Vec<usize> = std::env::var("HADRON_MAPS")
        .map(|v| v.split(',').filter_map(|s| s.parse().ok()).collect())
        .unwrap_or_default();
    // Les visites différentes : carte, captures identiques, différentes, les premières (image,
    // pixels du haut, du bas).
    let mut bad = Vec::new();
    let (mut same_all, mut judged) = (0, 0);
    for (id, ts) in visits(&film) {
        if !only.is_empty() && !only.contains(&id) {
            continue;
        }
        let Some(screens) = replay(&fixed, id, &ts) else {
            continue;
        };
        judged += 1;
        let dir = root.join(SHOTS).join(format!("m{id}"));
        let last = ts.last().map_or(0, |t| t.image);
        // La fin d'un tour : le départ du suivant ; mais un tour de 3 images qui a demandé un son
        // à sa deuxième image a fini son dessin à l'heure (départ + 2) : le son a figé le
        // processeur une image après (un défaut de la console, non imité par le client).
        let end = |k: usize| {
            let (start, next) = (ts[k].image, ts[k + 1].image);
            if next - start == 3 && ts[k].sounds.contains(&(start + 2)) {
                start + 2
            } else {
                next
            }
        };
        let (mut same, mut differ) = (0, Vec::new());
        for i in 1..=last {
            let Ok(shot) = image::open(dir.join(format!("{i:05}.png"))) else {
                continue;
            };
            // Le tour visible : le dernier fini au plus tard à l'image i − 3 (mesuré : décalée
            // d'une image dans un sens ou dans l'autre, 168 et 135 captures identiques sur 203
            // pour la carte 1, contre 202).
            let Some((_, top, bottom)) = screens.iter().rev().find(|s| end(s.0 - 1) < i - 2) else {
                continue;
            };
            let shot = shot.to_rgba8().into_raw();
            let count = |ours: &[u8], from: usize| {
                (0..256 * 192)
                    .filter(|&p| ours[4 * p..4 * p + 3] != shot[from + 4 * p..from + 4 * p + 3])
                    .count()
            };
            let (t, b) = (count(top, 0), count(bottom, 4 * 256 * 192));
            if std::env::var("HADRON_DUMP").is_ok_and(|v| v == format!("{id}_{i}")) {
                let out = std::path::Path::new(&std::env::var("TEMP").expect("TEMP"))
                    .join("hadron/scratchpad");
                let save = |name: &str, px: &[u8]| {
                    image::save_buffer(out.join(name), px, 256, 192, image::ColorType::Rgba8)
                        .expect("png");
                };
                save("ours_top.png", top);
                save("game_top.png", &shot[..4 * 256 * 192]);
            }
            if t == 0 && b == 0 {
                same += 1;
            } else {
                differ.push((i, t, b));
            }
        }
        same_all += same;
        if !differ.is_empty() {
            bad.push((
                id,
                same,
                differ.len(),
                differ[..differ.len().min(6)].to_vec(),
            ));
        }
    }
    eprintln!("{judged} visites ; {same_all} captures identiques");
    for b in &bad {
        eprintln!(
            "  carte {} : {} identiques, {} différentes ; (image, haut, bas) {:?}",
            b.0, b.1, b.2, b.3
        );
    }
    assert!(judged > 0, "aucune visite jugée");
    assert!(bad.is_empty(), "{} visites différentes", bad.len());
}
