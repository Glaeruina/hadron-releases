//! Le film de *Test Fire* d'un bout à l'autre dans une seule boucle du client (EXP-067, Garage,
//! G3 parties d et e) : l'aiguilleur (`Adventure`) joue la carte, le Garage, quatre
//! entraînements (chacun suivi du Garage rouvert : sur le menu, puis dans la liste), puis la
//! carte, avec les touches que le jeu a lues. Les carnets du même film
//! (`garage_test_fire.keys`, sauvegarde du développeur) : la carte
//! (`traces/menus/garage/tf_map/map_film.log`), le Garage et les combats
//! (`traces/menus/garage/test_fire_pad/garage.log` : lignes `T`, `G`, `P`, `R`, `W` ; `K`,
//! `J`, `Z`, `Y`).
//!
//! Puis chaque capture (`traces/menus/garage/test_fire/<image>.png`, même film) contre l'image
//! du client qu'elle montre, datée comme en G2 e (`judge_frames`) : au Garage comme au combat,
//! la 2D du dernier tour fini, la 3D du dernier tour dont l'échange a pris effet.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::garage_scene::GarageAssets;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::files::{repo_root, rom, trace};
use crate::garage_flow::{garage_line, garage_tours};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

const MAP_FILM: &str = "traces/menus/garage/tf_map/map_film.log";
const GAME_BLOCK: &str = "traces/menus/garage/tf_map/save_game.bin";
const LOG: &str = "traces/menus/garage/test_fire_pad/garage.log";
const CAPTURES: &str = "traces/menus/garage/test_fire";

/// Ce qui joue à un tour relevé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scene {
    Map,
    /// Le tour n° k du Garage (dans l'ordre du carnet).
    Garage(usize),
    /// Le tour n° k de l'entraînement n° n, et son image de départ.
    Trial(usize, usize),
}

/// Les tours des entraînements : (combat, image de départ `K`, touches tenues `J`).
pub(crate) fn trial_tours(text: &str) -> Vec<(usize, i64, u16)> {
    let mut out: Vec<(usize, i64, u16)> = Vec::new();
    let mut fight = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "M" => fight += 1,
            "K" => out.push((fight - 1, f[1].parse().expect("image"), 0)),
            // Une lecture avant le premier tour du combat (après `MatchStart`) : ignorée.
            "J" => {
                if let Some(t) = out.last_mut().filter(|t| t.0 + 1 == fight) {
                    t.2 = u16::from_str_radix(f[2], 16).expect("hexa");
                }
            }
            _ => {}
        }
    }
    out
}

/// Les deux écrans d'une image (haut, bas), en RGBA.
pub(crate) type Pair = (Vec<u8>, Vec<u8>);

/// Quand le dessin d'un tour arrive à l'écran : sa 2D à sa fin d'image (`R` au Garage, `Z` au
/// combat), sa 3D à l'effet de son échange de tampons (`W`, `Y` : l'image, + 1 si l'écriture
/// tombe dans le retour de balayage, ligne 192 ou plus).
#[derive(Clone, Copy, Default)]
pub(crate) struct Dated {
    pub(crate) two_d: Option<i64>,
    pub(crate) three_d: Option<i64>,
}

/// Les dates des tours du Garage et des tours de combat, dans l'ordre des lignes `T` et `K`.
pub(crate) fn dates(text: &str) -> (Vec<Dated>, Vec<Dated>) {
    let (mut garage, mut fight) = (Vec::new(), Vec::new());
    let (mut last_t, mut last_k): (Option<usize>, Option<usize>) = (None, None);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let image = || f[1].parse::<i64>().expect("image");
        let effect = || image() + i64::from(f[2].parse::<i64>().expect("ligne") >= 192);
        match f[0] {
            "V" | "E" => last_t = None,
            "M" => last_k = None,
            "T" => {
                garage.push(Dated::default());
                last_t = Some(garage.len() - 1);
            }
            "K" => {
                fight.push(Dated::default());
                last_k = Some(fight.len() - 1);
            }
            "R" => {
                if let Some(t) = last_t {
                    garage[t].two_d.get_or_insert(image());
                }
            }
            "W" => {
                if let Some(t) = last_t {
                    garage[t].three_d.get_or_insert(effect());
                }
            }
            "Z" => {
                if let Some(k) = last_k {
                    fight[k].two_d.get_or_insert(image());
                }
            }
            "Y" => {
                if let Some(k) = last_k {
                    fight[k].three_d.get_or_insert(effect());
                }
            }
            _ => {}
        }
    }
    (garage, fight)
}

/// Les captures d'une scène jugées jusqu'à `limit` (incluse), à partir de `frame` : l'image N
/// montre la 2D du dernier tour de la séance (`first..=last`) dont la fin d'image est au plus
/// tard à N − 2, et la 3D du dernier dont l'échange a pris effet au plus tard à N − 2 ; le même
/// tour : sa seconde image ; la 3D d'un tour de plus : la première image de ce tour (sa 3D, la
/// 2D d'avant). Toute autre combinaison vient d'un tour en retard de la console (non imité) :
/// non jugée, comme les images qui montrent un tour d'avant `loaded` (le chargement fige la
/// console : calques et luminosité y arrivent en retard, EXP-068).
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_frames(
    frame: &mut i64,
    limit: i64,
    dated: &[Dated],
    (first, last, loaded): (usize, usize, usize),
    shown: &std::collections::VecDeque<(usize, Pair, Pair)>,
    shot: &dyn Fn(i64) -> Option<Vec<u8>>,
    same: &mut usize,
    differ: &mut Vec<i64>,
) {
    while *frame <= limit {
        let n = *frame;
        *frame += 1;
        let latest = |at: &dyn Fn(&Dated) -> Option<i64>| {
            (first..=last)
                .rev()
                .find(|&k| at(&dated[k]).is_some_and(|v| v <= n - 2))
        };
        let pick = match (latest(&|d| d.two_d), latest(&|d| d.three_d)) {
            (Some(a), Some(b)) if a == b => Some((b, false)),
            (Some(a), Some(b)) if a + 1 == b => Some((b, true)),
            _ => None,
        };
        // Les deux tours montrés (la 2D d'avant pour une première image) doivent être chargés.
        let Some((k, is_first)) = pick.filter(|&(k, f)| k - usize::from(f) >= loaded) else {
            continue;
        };
        let Some(images) = shown
            .iter()
            .find(|s| s.0 == k)
            .map(|s| if is_first { &s.1 } else { &s.2 })
        else {
            continue;
        };
        let Some(shot) = shot(n) else { continue };
        if images.0[..] == shot[..256 * 192 * 4] && images.1[..] == shot[256 * 192 * 4..] {
            *same += 1;
        } else {
            // `G3_DUMP=<dossier>;<image>,…` : notre image de ces captures, pour les comparer.
            if let Ok(v) = std::env::var("G3_DUMP")
                && let Some((dir, list)) = v.split_once(';')
                && list.split(',').any(|x| x == n.to_string())
            {
                let mut px = images.0.clone();
                px.extend_from_slice(&images.1);
                image::RgbaImage::from_raw(256, 384, px)
                    .expect("image")
                    .save(format!("{dir}/nous_{n}.png"))
                    .expect("écriture");
            }
            differ.push(n);
        }
    }
}

#[test]
#[ignore = "lent (≈ 92 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_test_fire_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let (Some(map_text), Some(text)) = (trace(MAP_FILM), trace(LOG)) else {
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
    let tours = garage_tours(&text);
    let trials = trial_tours(&text);
    let mut events: Vec<(Event, Scene)> = map_events(&map_text)
        .into_iter()
        .map(|e| (e, Scene::Map))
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
            Scene::Garage(k),
        ));
    }
    // Un tour d'entraînement lit les touches que le tour d'avant a lues (`J`) ; le premier, rien.
    for (k, &(fight, image, _)) in trials.iter().enumerate() {
        let keys = match k.checked_sub(1).map(|p| trials[p]) {
            Some((f, _, held)) if f == fight => held,
            _ => 0,
        };
        events.push((
            Event {
                image,
                system: false,
                keys,
                frames: 2,
                pad: Pad::default(),
                line: Vec::new(),
            },
            Scene::Trial(fight, k),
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
    let (garage_dates, fight_dates) = dates(&text);
    assert_eq!(
        garage_dates.len(),
        tours.len(),
        "une date par tour du Garage"
    );
    assert_eq!(
        fight_dates.len(),
        trials.len(),
        "une date par tour de combat"
    );
    let (mut garage_frame, mut trial_frame) = (0, 0);
    let mut garage_shown: std::collections::VecDeque<(usize, Pair, Pair)> = Default::default();
    let mut trial_shown: std::collections::VecDeque<(usize, Pair, Pair)> = Default::default();
    let (mut garage_same, mut garage_differ) = (0, Vec::new());
    let (mut trial_same, mut trial_differ) = (0, Vec::new());
    let (mut checked, mut passages) = (0, Vec::new());
    for (k, (e, scene)) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            sound.add_before(&images, k, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if matches!(flow.step, Step::GarageStart | Step::TrialStart) {
            passages.push((flow.step, e.image));
        }
        let at = format!("tour de l'image {} ({scene:?})", e.image);
        let playing = match flow.step {
            Step::GarageStart | Step::Garage => "Garage",
            Step::TrialStart | Step::Trial => "entraînement",
            _ => "carte",
        };
        let expected = match scene {
            Scene::Map => "carte",
            Scene::Garage(_) => "Garage",
            Scene::Trial(..) => "entraînement",
        };
        assert_eq!(playing, expected, "{at} : la scène qui joue");
        let pad = &flow.map.field.pad;
        match scene {
            Scene::Garage(i) => {
                let keys = |p: &Pad| (p.pressed, p.released, p.held);
                assert_eq!(keys(pad), keys(&e.pad), "{at} : touches");
                if flow.garage.is_some() {
                    assert_eq!(garage_line(&flow), e.line, "{at} : scène du Garage");
                }
                let p = &tours[*i].p;
                flow.touching = p[6] == 1;
                flow.touch_at = (p[4] as i32, p[5] as i32);
            }
            Scene::Map => {
                assert_eq!(*pad, e.pad, "{at} : manette");
                assert_eq!(our_line(&flow), e.line, "{at} : état");
            }
            Scene::Trial(..) => {}
        }
        let next = events.get(k + 1);
        let opening = matches!(flow.step, Step::GarageStart | Step::TrialStart);
        flow.tour(next.map_or(0, |(n, _)| n.keys), e.frames);
        if opening {
            sound.add_around(&images, k, &mut flow);
        } else {
            sound.add_at(&images, k, false, &mut flow);
        }
        // Les images que la fenêtre envoie à la carte graphique : jamais vides.
        for first in [true, false] {
            let (t, b) = flow.screens_at(first);
            assert!(
                t.len() == 196608 && b.len() == 196608,
                "{at} : images vides ({}, {}) à l'étape {:?}",
                t.len(),
                b.len(),
                flow.step
            );
        }
        match *scene {
            Scene::Garage(i) => {
                // La séance de ce tour : du tour de rang 0 au dernier avant le suivant de rang 0.
                let first = i - tours[i].rank;
                let last = (i + 1..tours.len())
                    .find(|&m| tours[m].rank == 0)
                    .map_or(tours.len() - 1, |m| m - 1);
                if i == first {
                    garage_frame = garage_frame.max(tours[i].image);
                }
                if let Some(session) = flow.garage.as_ref() {
                    garage_shown.push_back((i, session.images(true), session.images(false)));
                    if garage_shown.len() > 4 {
                        garage_shown.pop_front();
                    }
                }
                // Les images faites : jusqu'à l'effet de l'échange du tour suivant (exclu) ; la
                // séance finie, jusqu'à son dernier tour.
                let limit = if i < last {
                    garage_dates[i + 1]
                        .three_d
                        .unwrap_or(tours[i + 1].image + 1)
                } else {
                    tours[i].image + 1
                };
                judge_frames(
                    &mut garage_frame,
                    limit,
                    &garage_dates,
                    (first, last, first + 3),
                    &garage_shown,
                    &shot,
                    &mut garage_same,
                    &mut garage_differ,
                );
            }
            Scene::Trial(_, j) => {
                // Après le tour j, la séance montre le dessin du tour j − 1 (un tour de retard) :
                // son témoin (sa 3D, la 2D d'avant), puis le tour entier.
                let fight = trials[j].0;
                let first = (0..=j).find(|&m| trials[m].0 == fight).expect("combat");
                let last = (j..trials.len())
                    .take_while(|&m| trials[m].0 == fight)
                    .last()
                    .expect("combat");
                if j == first {
                    trial_frame = trial_frame.max(trials[j].1);
                }
                if let (Some(session), Some(p)) = (flow.trial.as_ref(), j.checked_sub(1))
                    && p >= first
                {
                    trial_shown.push_back((p, session.images(true), session.images(false)));
                    if trial_shown.len() > 4 {
                        trial_shown.pop_front();
                    }
                }
                // Jusqu'à l'effet de l'échange du tour j (dont le dessin n'est pas encore montré).
                let limit = fight_dates[j].three_d.unwrap_or(trials[j].1 + 1);
                judge_frames(
                    &mut trial_frame,
                    limit,
                    &fight_dates,
                    // Deux tours d'ouverture, puis deux pas encore dans le fondu d'entrée que
                    // le chargement décale (EXP-068, démos : non imité).
                    (first, last, first + 4),
                    &trial_shown,
                    &shot,
                    &mut trial_same,
                    &mut trial_differ,
                );
            }
            Scene::Map => {}
        }
        checked += 1;
    }
    eprintln!("{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?}");
    if let Some(n) = sound.check("garage_test_fire", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    eprintln!(
        "captures du Garage : {garage_same} identiques, {} différentes {:?}",
        garage_differ.len(),
        &garage_differ[..garage_differ.len().min(20)]
    );
    eprintln!(
        "captures de l'entraînement : {trial_same} identiques, {} différentes {:?}",
        trial_differ.len(),
        &trial_differ[..trial_differ.len().min(20)]
    );
    assert_eq!(passages.len(), 10, "5 Garages, 4 entraînements, la carte");
    // décision : cliquet (2026-11-28) : 4 captures du Garage encore fausses, les deux
    // premières images jugées de chaque reprise dans la liste (5506-5507, 6706-6707) : le jeu y
    // dessine les jambes et le pod en noir, leurs textures encore dans la file des grosses
    // copies vers la VRAM (le Robo rechargé d'un coup, ses pièces déjà prêtes) ; cette file
    // n'est pas imitée. Le nombre ne doit que baisser.
    let known = [5506, 5507, 6706, 6707];
    assert!(
        garage_differ.iter().all(|n| known.contains(n)),
        "captures du Garage fausses hors des quatre connues : {garage_differ:?}"
    );
    assert!(
        trial_differ.is_empty(),
        "captures de l'entraînement différentes"
    );
}

/// M6-c0, lot c (EXP-074) : *Test Fire* avec la Fusion débloquée (variable `0x1B` à 2, jauge
/// gardée à moitié ; `teleport_fight.sh test_fire_gauge`) et des pièces très sales (jambes et
/// pistolet au niveau 7) : la jauge est montrée, éteinte, à son niveau, et le Robo ralenti ;
/// chaque image de l'entraînement comparée à la capture.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn test_fire_shows_the_unlocked_gauge() {
    const DIR: &str = "traces/teleport/test_fire_gauge/fight";
    let Some(rom) = rom() else { return };
    let (Some(text), Some(save)) = (
        trace(format!("{DIR}/garage.log")),
        crate::assets_common::director::dumped_film_save(DIR),
    ) else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    assert_eq!(game.game_var(0x1B), 2, "la Fusion débloquée");
    let ours = hadron_assets::read_saved_game(rom, &save)
        .expect("partie")
        .loadout;
    let system = save.system.as_ref().expect("bloc système");
    let mut session =
        hadron_client::test_fire_scene::TrialSession::new(rom, &ours, game, system, None)
            .expect("essai");
    let trials = trial_tours(&text);
    let (_, dated) = dates(&text);
    let last = trials.len() - 1;
    let shot = |n: i64| -> Option<Vec<u8>> {
        let path = repo_root().join(format!("{DIR}/{n:05}.png"));
        Some(image::open(path).ok()?.to_rgba8().into_raw())
    };
    let mut shown = std::collections::VecDeque::new();
    let (mut frame, mut same, mut differ) = (trials[0].1, 0, Vec::new());
    for (j, &(_, image, held)) in trials.iter().enumerate() {
        session.tour(hadron_sim::Buttons::from_bits(held));
        if let Some(p) = j.checked_sub(1) {
            shown.push_back((p, session.images(true), session.images(false)));
            if shown.len() > 4 {
                shown.pop_front();
            }
        }
        let limit = dated[j].three_d.unwrap_or(image + 1);
        judge_frames(
            &mut frame,
            limit,
            &dated,
            (0, last, 4),
            &shown,
            &shot,
            &mut same,
            &mut differ,
        );
    }
    eprintln!("Test Fire à jauge : {same} images identiques, différentes {differ:?}");
    assert!(same > 500, "trop peu d'images comparées : {same}");
    // Start (le tour qui quitte, une pause) : identique depuis l'ordre de la pause (les Robos
    // puis l'arène, M6-c0) ; ses 168 pixels faux, autour de l'étiquette adverse, n'étaient pas
    // la console.
    assert!(differ.is_empty(), "images différentes : {differ:?}");
}
