//! Le film du Garage d'un bout à l'autre dans une seule boucle (EXP-067, Garage, G1 partie e) :
//! l'aiguilleur du client (`Adventure`) joue la carte, le Garage, la carte, le Garage, la carte,
//! avec les touches que le jeu a lues. Les deux carnets du même film (la carte :
//! `traces/menus/garage/map/map_film.log`, `map_film.lua` sur `garage_menu.keys` ; le Garage :
//! `traces/menus/garage/menu/garage.log`) disent, à chaque tour, quelle scène joue, la manette,
//! pour la carte le joueur et le générateur, pour le Garage sa scène (au début de chaque tour).
//!
//! Puis, après chaque tour du Garage, sa seconde image (`Adventure::screens_at(false)`) contre
//! les captures qui montrent ce tour (de sa fin d'image + 2 à celle du suivant + 1), hors des
//! trois premiers tours de chaque séance (le chargement, non imité).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::garage_scene::GarageAssets;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::files::{repo_root, rom, trace};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

const MAP_FILM: &str = "traces/menus/garage/map/map_film.log";
const GAME_BLOCK: &str = "traces/menus/garage/map/save_game.bin";
const GARAGE_LOG: &str = "traces/menus/garage/menu/garage.log";
const CAPTURES: &str = "traces/menus/garage/menu";

/// Un tour du Garage relevé : (image, séance, rang dans la séance, champs `T`, manette `G`,
/// stylet `P`, fin d'image `R`).
pub struct GarageTour {
    pub image: i64,
    pub rank: usize,
    pub t: Vec<i64>,
    pub g: Vec<u16>,
    pub p: Vec<i64>,
    pub r: Option<i64>,
}

pub fn garage_tours(text: &str) -> Vec<GarageTour> {
    let mut out: Vec<GarageTour> = Vec::new();
    let mut rank = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => rank = 0,
            "T" => {
                let mut t = vec![
                    i64::from_str_radix(f[2], 16).unwrap(),
                    i64::from_str_radix(f[3], 16).unwrap(),
                ];
                t.extend(f[4..].iter().map(|v| v.parse::<i64>().unwrap()));
                out.push(GarageTour {
                    image: f[1].parse().unwrap(),
                    rank,
                    t,
                    g: Vec::new(),
                    p: Vec::new(),
                    r: None,
                });
                rank += 1;
            }
            "G" => {
                out.last_mut().unwrap().g = f[1..]
                    .iter()
                    .map(|v| u16::from_str_radix(v, 16).unwrap())
                    .collect();
            }
            "P" => out.last_mut().unwrap().p = f[1..].iter().map(|v| v.parse().unwrap()).collect(),
            "R" => {
                if let Some(t) = out.last_mut().filter(|t| t.r.is_none()) {
                    t.r = Some(f[1].parse().unwrap());
                }
            }
            _ => {}
        }
    }
    out
}

/// La scène du Garage dans l'ordre de la ligne `T` (sans `FramesSinceLastTick`).
pub fn garage_line(flow: &Adventure) -> Vec<i64> {
    let g = &flow.garage.as_ref().expect("Garage ouvert").garage;
    vec![
        i64::from(g.flags),
        i64::from(g.exit_code),
        i64::from(g.ready),
        i64::from(g.busy),
        i64::from(g.state),
        i64::from(g.submenu),
        i64::from(g.column),
        i64::from(g.entry),
        i64::from(g.prev_column),
        g.columns.len() as i64,
    ]
}

#[test]
#[ignore = "lent (≈ 56 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_garage_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let (Some(map_text), Some(garage_text)) = (trace(MAP_FILM), trace(GARAGE_LOG)) else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let Ok(game) = std::fs::read(repo_root().join(GAME_BLOCK)) else {
        eprintln!("{GAME_BLOCK} absent : test ignoré.");
        return;
    };
    let tours = garage_tours(&garage_text);
    // Les tours des deux scènes, rangés par image.
    let mut events: Vec<(Event, Option<usize>)> = map_events(&map_text)
        .into_iter()
        .map(|e| (e, None))
        .collect();
    for (k, t) in tours.iter().enumerate() {
        events.push((
            Event {
                image: t.image,
                system: true,
                keys: t.g[3],
                frames: u16::try_from(t.t[10]).expect("images"),
                pad: pad_of(&t.g),
                line: t.t[..10].to_vec(),
            },
            Some(k),
        ));
    }
    events.sort_by_key(|(e, _)| e.image);

    let block = save.system.clone().expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let shared = crate::files::shared_rom().expect("ROM");
    let garage = GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_garage(garage)
        .with_game(game)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let images: Vec<i64> = events.iter().map(|(e, _)| e.image).collect();
    let mut sound = SoundJudge::default();

    let shot = |frame: i64| -> Option<Vec<u8>> {
        Some(
            image::open(repo_root().join(CAPTURES).join(format!("{frame:05}.png")))
                .ok()?
                .to_rgba8()
                .into_raw(),
        )
    };
    let (mut same, mut differ) = (0, Vec::new());
    let (mut checked, mut passages) = (0, Vec::new());
    for (k, (e, garage_tour)) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            sound.add_before(&images, k, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if flow.step == Step::GarageStart {
            passages.push((flow.step, e.image));
        }
        let at = format!(
            "tour de l'image {} ({})",
            e.image,
            if e.system { "Garage" } else { "carte" }
        );
        assert_eq!(
            matches!(flow.step, Step::GarageStart | Step::Garage),
            e.system,
            "{at} : la scène qui joue"
        );
        let pad = &flow.map.field.pad;
        if e.system {
            let keys = |p: &Pad| (p.pressed, p.released, p.held);
            assert_eq!(keys(pad), keys(&e.pad), "{at} : touches");
            if flow.garage.is_some() {
                assert_eq!(garage_line(&flow), e.line, "{at} : scène du Garage");
            }
        } else {
            assert_eq!(*pad, e.pad, "{at} : manette");
            assert_eq!(our_line(&flow), e.line, "{at} : état");
        }
        if let Some(i) = *garage_tour {
            // Le stylet que ce tour lit (ligne `P` : courant posé, x, y).
            let p = &tours[i].p;
            flow.touching = p[6] == 1;
            flow.touch_at = (p[4] as i32, p[5] as i32);
        }
        let next = events.get(k + 1);
        let opening = flow.step == Step::GarageStart;
        flow.tour(next.map_or(0, |(n, _)| n.keys), e.frames);
        if opening {
            sound.add_around(&images, k, &mut flow);
        } else {
            sound.add_at(&images, k, false, &mut flow);
        }
        if let Some(i) = *garage_tour {
            let t = &tours[i];
            let next_garage = tours.get(i + 1).filter(|n| n.rank > 0);
            if let (Some(session), Some(n)) = (flow.garage.as_ref(), next_garage)
                && t.rank >= 3
            {
                let (top, bottom) = session.images(false);
                let end_after = tours
                    .get(i + 2)
                    .filter(|m| m.rank > 0)
                    .map_or(n.image + 2, |m| m.image);
                for frame in n.image + 2..end_after + 2 {
                    let Some(shot) = shot(frame) else { continue };
                    if top[..] == shot[..256 * 192 * 4] && bottom[..] == shot[256 * 192 * 4..] {
                        same += 1;
                    } else {
                        differ.push(frame);
                    }
                }
            }
        }
        checked += 1;
    }
    eprintln!("{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?}");
    if let Some(n) = sound.check("garage_menu", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    assert_eq!(passages.len(), 4, "deux allers et deux retours");
    eprintln!(
        "captures du Garage : {same} identiques, {} différentes {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(same > 2500, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures du Garage différentes");
}
