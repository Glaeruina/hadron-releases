//! Les films de combos de Notes (M6-c0, lot d, EXP-074) : chaque combat rejoué, tour par tour et
//! image par image, contre le relevé `notes_movies` (`teleport_fight.sh` : le carnet du combat
//! `garage.log`, une capture par image) ; `cmb001` regardé jusqu'au bout, `cmb002` coupé par B,
//! `cmb020` jusqu'au bout.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::demo_scene::{DemoAssets, DemoSession};
use hadron_sim::Buttons;

use crate::files::{repo_root, rom, trace};
use crate::garage_test_fire_flow::{dates, judge_frames, trial_tours};

/// Les relevés, et les films de chacun, dans l'ordre. « Soulboost » (22) : une démo de l'écran-titre,
/// coupée par B.
const RELEVES: [(&str, &[usize]); 2] = [("notes_movies", &[1, 2, 20]), ("notes_soulboost", &[22])];

#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_combo_films_look_like_the_game() {
    for (name, films) in RELEVES {
        judge(name, films);
    }
}

fn judge(name: &str, films: &[usize]) {
    let dir = format!("traces/teleport/{name}/fight");
    let Some(rom) = rom() else { return };
    let (Some(text), Some(keys)) = (
        trace(format!("{dir}/garage.log")),
        trace(format!("traces/teleport/{name}/play/play.keys")),
    ) else {
        return;
    };
    let keys = crate::assets_common::items_view::read_keys(&keys);
    let trials = trial_tours(&text);
    let (_, dated) = dates(&text);
    let shot = |n: i64| -> Option<Vec<u8>> {
        let path = repo_root().join(format!("{dir}/{n:05}.png"));
        Some(image::open(path).ok()?.to_rgba8().into_raw())
    };
    let mut failed = Vec::new();
    for (fight, &film) in films.iter().enumerate() {
        let assets = DemoAssets::combo(rom, film).expect("film");
        let mut session = DemoSession::new(&assets);
        let first = trials.iter().position(|t| t.0 == fight).expect("combat");
        let last = trials.iter().rposition(|t| t.0 == fight).expect("combat");
        let mut shown = std::collections::VecDeque::new();
        let (mut frame, mut same, mut differ) = (trials[first].1, 0, Vec::new());
        let mut end = None;
        for j in first..=last {
            let image = trials[j].1;
            // Les vraies touches (le film coupé par B), lues à la fin du tour.
            let live = crate::assets_common::items_view::keys_at(&keys, image + 2).0;
            assert!(end.is_none(), "cmb{film:03} : fini trop tôt, image {image}");
            end = session.tour(Buttons::from_bits(live), false);
            if let Some(p) = j.checked_sub(1).filter(|&p| p >= first) {
                shown.push_back((p, session.images(true), session.images(false)));
                if shown.len() > 4 {
                    shown.pop_front();
                }
            }
            judge_frames(
                &mut frame,
                dated[j].three_d.unwrap_or(image + 1),
                &dated,
                (first, last, first + 4),
                &shown,
                &shot,
                &mut same,
                &mut differ,
            );
        }
        eprintln!(
            "cmb{film:03} : {} tours, fin {end:?}, {same} images identiques, {} différentes {:?}",
            last + 1 - first,
            differ.len(),
            &differ[..differ.len().min(20)]
        );
        // (« Soulboost » : à la fin d'un élan de l'adversaire, `SV_01`, la console le dessine à moitié
        // transparent au pas de fin aussi, images 1 432 et 1 433 : `Mover::rush_flag`.)
        if end.is_none() || !differ.is_empty() || same < 100 {
            failed.push(film);
        }
    }
    assert!(failed.is_empty(), "films différents : {failed:?}");
}

/// Aucun film de combo ne joue dans le vide : les deux Robos restent dans leur arène jusqu'au bout
/// (« Soulboost » y tombait quand on lui donnait la fiche `cmb022`).
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn no_combo_film_falls_out_of_its_arena() {
    let Some(rom) = rom() else { return };
    for n in 1..=hadron_assets::COMBO_FILMS {
        let assets = DemoAssets::combo(rom, n).expect("film");
        let mut session = DemoSession::new(&assets);
        let mut tours = 0;
        while session.tour(Buttons::default(), false).is_none() {
            tours += 1;
            let t = &session.training;
            let foe = (t.foe.as_ref()).map_or(t.target, |f| f.mover.walker.position);
            for place in [t.mover.walker.position, foe] {
                let y = place.raw()[1];
                assert!(y > -0x8000, "film {n}, tour {tours} : hauteur {y:#x}");
            }
            assert!(tours < 4000, "film {n} : sans fin");
        }
        eprintln!("film {n} : {} , {tours} tours", assets.venue.name);
    }
}
