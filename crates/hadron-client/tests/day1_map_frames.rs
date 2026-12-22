//! 12.4, jour 1, partie d3 (EXP-073) : la carte du jour 1 dessinée contre les empreintes du jeu.
//!
//! Comme le juge de la logique (`hadron-assets`, `day1_map`) : depuis le départ de la partie
//! neuve, chaque tour du carnet de la carte (`map_film.log`) rejoué, cette fois par la scène de
//! la carte du client (`MapScene`), qui dessine les deux écrans ; les combats et les films
//! (un trou dans les images) : la carte rangée puis reprise ; les changements de carte : les 6
//! tours de la manette seule, puis la nouvelle carte posée. Chaque image du jeu est comparée à
//! l'empreinte de nos deux écrans du tour visible.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::map_scene::MapScene;
use hadron_client::part_get::{AnnounceAssets, Announcer, PartsAssets};
use hadron_formats::Save;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;

use crate::assets_common::developer_name;
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::assets_common::map_return::come_back_to;
use crate::files::{rom, trace};
use crate::fingerprint;

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const FILM: &str = "traces/story/day1/releve/map_film.log";
const KEYS: &str = "traces/story/day1.keys";
const DREAM_RULES: &str = hadron_assets::DREAM_RULES;
/// Les photos du bloc de partie des combats du jour 1 (`story_fights.sh`, une toutes les 250
/// images) : l'argent et l'expérience gagnés, les combats n'étant pas rejoués ici.
const FIGHT_BLOCKS: [&str; 6] = [
    "traces/story/day1/fights/w2000/out/blocks.log",
    "traces/story/day1/fights/w24000/out/blocks.log",
    "traces/story/day1/fights/w33000/out/blocks.log",
    "traces/story/day1/fights/w38000/out/blocks.log",
    "traces/story/day1/fights/w42000/out/blocks.log",
    "traces/story/day1/fights/w47000/out/blocks.log",
];

/// (image, argent, expérience) de chaque photo du bloc de partie (`+0x18`, `+0x1C`).
fn stats_photos() -> Vec<(i64, u32, u32)> {
    let word = |hex: &str, at: usize| {
        let b: Vec<u8> = (0..4)
            .map(|k| u8::from_str_radix(&hex[2 * (at + k)..2 * (at + k) + 2], 16).expect("hexa"))
            .collect();
        u32::from_le_bytes(b.try_into().expect("4 octets"))
    };
    let mut out: Vec<(i64, u32, u32)> = FIGHT_BLOCKS
        .iter()
        .filter_map(trace)
        .flat_map(|text| {
            text.lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split(';').collect();
                    (f.len() == 4 && f[0] == "D" && f[2] == "game").then(|| {
                        (
                            f[1].parse().expect("image"),
                            word(f[3], 0x18),
                            word(f[3], 0x1C),
                        )
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect();
    out.sort_unstable();
    out
}

/// Un tour du carnet : image, état, touches lues, générateur, fondus (ligne `F`), images
/// depuis le tour d'avant (`FramesSinceLastTick`), manette (ligne `G`).
#[derive(Default)]
pub(crate) struct Tour {
    pub(crate) image: i64,
    pub(crate) state: i32,
    pub(crate) keys: u16,
    pub(crate) rand: u32,
    pub(crate) fades: Vec<i64>,
    pub(crate) tick: Option<u16>,
    pub(crate) since: u16,
    pub(crate) pad: Vec<u16>,
}

pub(crate) fn tours(text: &str) -> Vec<Tour> {
    let hex = |s: &str| u32::from_str_radix(s.trim(), 16).expect("hexa");
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                state: f[2].parse().expect("état"),
                since: 2,
                ..Tour::default()
            }),
            "K" if !out.is_empty() => out.last_mut().unwrap().keys = hex(f[1]) as u16,
            "R" if !out.is_empty() => out.last_mut().unwrap().rand = hex(f[1]),
            "F" if !out.is_empty() => {
                let t = out.last_mut().unwrap();
                t.fades = f[1..7].iter().map(|v| v.parse().expect("fondu")).collect();
                t.tick = Some(f[8].parse().expect("images"));
            }
            "G" if !out.is_empty() => {
                out.last_mut().unwrap().pad = f[1..].iter().map(|v| hex(v) as u16).collect()
            }
            _ => {}
        }
    }
    for k in 1..out.len() {
        out[k].since = u16::try_from(out[k].image - out[k - 1].image).expect("images");
    }
    out
}

/// L'image où le tour `k` a vraiment commencé : le relevé note parfois un tour une image trop
/// tard (l'écart d'avant vaut son compteur + 1, celui d'après le compteur suivant − 1, alors que
/// le jeu compte deux tours égaux : `FramesSinceLastTick`) `[CRA][hypothèse vérifiée EXP-073]`
/// (image 11 089 : le dessin du tour 11 085 paraît à 11 087 + 2). Des compteurs inégaux (le jeu
/// a vraiment ralenti, image 7 651) gardent l'image notée.
pub(crate) fn start(ts: &[Tour], k: usize) -> i64 {
    let gap = |a: usize, b: usize| ts[b].image - ts[a].image;
    let tick = |k: usize| i64::from(ts[k].tick.unwrap_or(ts[k].since));
    let late = k > 0
        && k + 1 < ts.len()
        && tick(k) == tick(k + 1)
        && gap(k - 1, k) == tick(k) + 1
        && gap(k, k + 1) == tick(k) - 1;
    if late { ts[k].image - 1 } else { ts[k].image }
}

pub(crate) fn pad_of(t: &Tour) -> Pad {
    let g = &t.pad;
    Pad {
        pen: None,
        pressed: g[1],
        released: g[2],
        held: g[3],
        counters: std::array::from_fn(|k| g[4 + k]),
    }
}

/// Un dessin : le rang du tour du carnet dont la tête suit (le tour joué est le précédent) et
/// l'empreinte de nos deux écrans.
struct Drawn {
    next: usize,
    print: u64,
    /// L'empreinte de la première image du tour, si elle diffère (l'annonce : la 3D du tour
    /// sur la 2D du tour d'avant).
    first: Option<u64>,
    /// Cette première image dépend de la durée du tour sur la console : le jeu montre l'une ou
    /// l'autre (un reste nommé, [`Announcer::first_image_depends_on_timing`]).
    either: bool,
}

/// Rejoue la carte du jour 1 et dessine chaque tour ; `None` sans ROM ni relevé.
fn replay() -> Option<(Vec<Tour>, Vec<Drawn>)> {
    let rom = rom()?;
    let (Some(probe), Some(film), Some(keys)) = (trace(PROBE), trace(FILM), trace(KEYS)) else {
        eprintln!("relevés du jour 1 absents : test ignoré.");
        return None;
    };
    let d: Vec<&str> = probe
        .lines()
        .find(|l| l.starts_with("D;"))
        .expect("ligne D")
        .split(';')
        .collect();
    let seed = u32::from_str_radix(d[2], 16).expect("générateur");
    let save = hadron_assets::complete_save(
        rom,
        Save {
            system: None,
            game: None,
            records: None,
            broken: false,
        },
    )
    .expect("partie neuve");
    let mut saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    saved.player.0 = developer_name(rom)?;
    let mut block = save.game.clone().expect("bloc de partie").to_bytes();
    let field =
        hadron_assets::new_game_map(rom, &mut block, &saved.player.0, Rand::from_seed(seed))
            .expect("départ du jour 1")
            .field;
    let mut scene = MapScene::new(hadron_assets::load_explo_map(rom).expect("ville"), &saved);
    scene.field = field;
    scene.load_map(rom).expect("carte posée");
    // Le Robo de la fiche du bas (l'équipement n° 0), comme le client : montré dès que le
    // panneau est chargé avec la variable 0x1B non nulle.
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let keys = read_keys(&keys);
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let table = hadron_assets::map_table(rom).expect("table des cartes");
    // L'annonce des pièces obtenues, comme dans la boucle du client.
    let items = hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items");
    let parts = PartsAssets::load(rom).expect("pièces");
    let assets = AnnounceAssets {
        items: Some(&items),
        parts: Some(&parts),
        rom: Some(rom),
    };
    let mut announcer = Announcer::default();
    let photos = stats_photos();
    let mut had = (saved.player.1, saved.player.2 as u32);
    let mut drawn = Vec::new();
    let mut n = 0;
    while n + 1 < ts.len() {
        let field = &mut scene.field;
        if field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some()
        {
            for j in n..(n + 6).min(ts.len() - 1) {
                field
                    .pad
                    .read(ts[j + 1].keys, ts[j].tick.unwrap_or(ts[j].since));
            }
            n += 6;
            if n + 1 >= ts.len() {
                break;
            }
            hadron_assets::pass_to_map(rom, &table, &block, &saved.player.0, field)
                .expect("passage");
            field.pad.read(keys_at(&keys, ts[n + 1].image - 1).0, 1);
            scene.load_map(rom).expect("carte posée");
            continue;
        }
        let (now, next) = (&ts[n], &ts[n + 1]);
        // Diagnostic : le rejeu arrêté après l'image `HADRON_UNTIL`.
        if std::env::var("HADRON_UNTIL")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|u| now.image > u)
        {
            break;
        }
        let frames = next.tick.unwrap_or(now.since);
        if now.state == 0x24 && (5..=100).contains(&(next.image - now.image)) {
            scene.field.pad.read(keys_at(&keys, now.image + 2).0, 1);
        }
        let before = announcer.before(&scene);
        let pad = (scene.field.pad.pressed, scene.field.pad.held);
        let stopped = scene.tour_with(next.keys, frames);
        announcer.tour(&mut scene, assets, pad, i32::from(frames), before);
        if next.image - now.image > 100 {
            assert!(
                stopped,
                "tour {n} (image {}) : la carte s'arrête",
                now.image
            );
            let result = match scene
                .field
                .scene
                .script
                .as_ref()
                .and_then(|s| s.battle.as_ref())
            {
                Some(b) if b.rules != DREAM_RULES => 1,
                _ => 0,
            };
            let white = next.fades.get(5).is_some_and(|&l| l > 0);
            scene.field = come_back_to(
                &scene.field,
                (next.rand, next.keys, white, pad_of(next)),
                result,
            )
            .expect("générateur du retour");
            scene.came_back();
            // Les gains de la fiche du bas : ceux de la partie à la reprise (la première photo
            // dans les 250 images).
            if let Some(&(_, cash, exp)) = photos
                .iter()
                .find(|p| (next.image..next.image + 250).contains(&p.0))
            {
                scene.add_gains(cash.saturating_sub(had.0), exp.saturating_sub(had.1));
                had = (cash, exp);
            }
        }
        let (top, bottom) = announcer.screens(&scene, false);
        // Diagnostic : nos écrans du tour visible à l'image `HADRON_DUMP` (départ du suivant + 2).
        if let Ok(at) = std::env::var("HADRON_DUMP")
            && at
                .split(',')
                .any(|a| a.parse::<i64>().ok() == Some(next.image + 2))
        {
            let dir = crate::files::repo_root().join("target/tmp/day1_map");
            std::fs::create_dir_all(&dir).unwrap();
            let mut both = top.clone();
            both.extend_from_slice(&bottom);
            image::save_buffer(
                dir.join(format!("{}.png", next.image + 2)),
                &both,
                256,
                384,
                image::ColorType::Rgba8,
            )
            .unwrap();
            std::fs::write(
                dir.join(format!("{}_oam.bin", next.image + 2)),
                scene.oam_bytes(),
            )
            .unwrap();
            std::fs::write(
                dir.join(format!("{}_bg.bin", next.image + 2)),
                scene.bg_vram(),
            )
            .unwrap();
            std::fs::write(
                dir.join(format!("{}_pal.bin", next.image + 2)),
                scene.palette(),
            )
            .unwrap();
            std::fs::write(
                dir.join(format!("{}_bgext.bin", next.image + 2)),
                scene.bg_ext(),
            )
            .unwrap();
        }
        let first = announcer.has_first_image().then(|| {
            let (top, bottom) = announcer.screens(&scene, true);
            // Diagnostic : la première image se voit une image avant le dessin du tour.
            if std::env::var("HADRON_DUMP").is_ok_and(|v| {
                v.split(',')
                    .any(|a| a.parse::<i64>().ok() == Some(next.image + 1))
            }) {
                let dir = crate::files::repo_root().join("target/tmp/day1_map");
                std::fs::create_dir_all(&dir).unwrap();
                let both = [top.clone(), bottom.clone()].concat();
                let path = dir.join(format!("{}.png", next.image + 1));
                image::save_buffer(path, &both, 256, 384, image::ColorType::Rgba8).unwrap();
            }
            fingerprint::fingerprint(&top, &bottom)
        });
        drawn.push(Drawn {
            next: n + 1,
            print: fingerprint::fingerprint(&top, &bottom),
            first,
            either: announcer.first_image_depends_on_timing(),
        });
        n += 1;
    }
    Some((ts, drawn))
}

/// Le juge des dessins de la carte du jour 1 : chaque image du jeu identique à notre dessin du
/// tour visible (40 302 images, EXP-073 d3) ; la liste des premiers écarts est écrite avant
/// l'échec.
#[test]
#[ignore = "juge complet de d3 (≈ 1 min)"]
fn day1_map_diagnostic() {
    let Some((ts, drawn)) = replay() else { return };
    let Some(game) = fingerprint::game_fingerprints(fingerprint::DAY1_FRAMES) else {
        return;
    };
    for delay in 2..=2 {
        let mut bads = Vec::new();
        let (mut same, mut total, mut first) = (0, 0, None);
        for w in drawn.windows(2) {
            // Le dessin du tour joué se voit dès le départ du tour suivant + `delay` ; sa
            // dernière image montre déjà la 3D du tour d'après (la première image de celui-ci,
            // calculée à part).
            let from = start(&ts, w[0].next) + delay;
            let to = start(&ts, w[1].next) + delay;
            if to - from > 100 || to as usize >= game.len() {
                continue;
            }
            for g in from..to {
                total += 1;
                // La première image du tour d'après occupe la dernière image d'un dessin ; un
                // dessin qui ne reste qu'une image (le tour d'après arrivé une image plus tôt, le
                // jeu rattrapant un retard) montre le sien en entier `[CRA][hypothèse vérifiée
                // EXP-073]` (images 42 193, 45 587, 45 687 : fins d'annonce de pièces).
                let expected = match w[1].first {
                    Some(first) if g == to - 1 && to - from > 1 => first,
                    _ => w[0].print,
                };
                let lagging = w[1].either && g == to - 1 && game[g as usize] == w[0].print;
                if game[g as usize] == expected || lagging {
                    same += 1;
                } else {
                    if first.is_none() {
                        first = Some(g);
                    }
                    if bads
                        .last()
                        .is_none_or(|&(_, t)| t != ts[w[0].next - 1].image)
                    {
                        bads.push((g, ts[w[0].next - 1].image));
                    }
                }
            }
        }
        eprintln!("délai {delay} : {same} / {total} ; premier écart {first:?}");
        eprintln!(
            "{} tours différents ; les premiers (image, tour) : {:?}",
            bads.len(),
            &bads[..bads.len().min(30)]
        );
        assert!(total > 40_000, "trop peu d'images comparées : {total}");
        assert_eq!(same, total, "la carte du jour 1 diffère du jeu");
    }
}

#[test]
#[ignore = "diagnostic de d3"]
fn which_tour_diagnostic() {
    // Seulement sur demande : sans plage, rien (il rejouait sinon toute la journée, ≈ 100 s de
    // la batterie complète, pour un affichage).
    if std::env::var("HADRON_RANGE").is_err() {
        return;
    }
    let Some((ts, drawn)) = replay() else { return };
    let game = fingerprint::game_fingerprints(fingerprint::DAY1_FRAMES).unwrap();
    let (a, b): (i64, i64) = std::env::var("HADRON_RANGE")
        .ok()
        .and_then(|v| {
            v.split_once(',')
                .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
        })
        .unwrap_or((3190, 3262));
    for g in a..=b {
        let hit: Vec<i64> = drawn
            .iter()
            .filter(|d| d.print == game[g as usize])
            .map(|d| ts[d.next - 1].image)
            .collect();
        eprintln!(
            "image {g} {:016X} : nos tours {:?}",
            game[g as usize],
            &hit[..hit.len().min(6)]
        );
    }
}

#[test]
#[ignore = "diagnostic de d3"]
fn cell_pages_diagnostic() {
    let Some(rom) = rom() else { return };
    let table = hadron_assets::map_table(rom).unwrap();
    let name = std::env::var("HADRON_MAP_NAME").unwrap_or("player_room".into());
    let id = table
        .iter()
        .position(|e| e.picture().contains(name.as_str()))
        .unwrap_or(0);
    eprintln!("carte {id} {}", table[id].picture());
    let top = hadron_assets::load_map_top(rom, table[id].picture(), 0).unwrap();
    let cells = top.cells.expect("cellules");
    let state =
        std::env::var("HADRON_STATE").unwrap_or("traces/story/day1/map2d_b/c1/out/map_3858".into());
    let game = std::fs::read(crate::files::repo_root().join(format!("{state}/bg_b.bin"))).unwrap();
    let at = hadron_assets::map_top::TILES_AT;
    for (s, seq) in cells.pages.iter().enumerate() {
        eprintln!("séquence {s} : {} pages", seq.len());
        for p in 0..seq.len() {
            let mut buf = game[at..].to_vec();
            let mut pages = vec![0usize; cells.pages.len()];
            pages[s] = p;
            cells.upload(&mut buf, &pages);
            let same = buf == game[at..];
            eprintln!(
                "séquence {s} page {p} : {}",
                if same { "identique" } else { "différente" }
            );
        }
    }
}
