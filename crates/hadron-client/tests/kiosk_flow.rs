//! 12.5, le combat libre de la borne (L3d, EXP-073) : les relevés de la borne joués chacun dans
//! une seule boucle du client (`Adventure`) : la carte de la salle d'arcade, la commande
//! `StartRequest11`, le choix de l'arène, l'écran FREE BATTLE, les combats et leur menu de
//! pause, puis le retour sur la carte.
//!
//! Relevés : le relevé lourd `HADRON_FREE=1 HADRON_ONE_HP=none sh
//! tools/bizhawk-lua/teleport_fight.sh <nom> 10 35` (`traces/teleport/<nom>/fight/` : la carte,
//! le carnet des combats `garage.log`, les photos de la partie, une capture par image), le
//! relevé léger des deux écrans (`traces/teleport/<nom>/min/free.log`, un tour par ligne, la
//! manette et le stylet lus) et, là où il est pris, le son (`sh
//! tools/bizhawk-lua/teleport_sound.sh <nom> 10 35`).
//!
//! Image : on rejoue le film en donnant à la boucle, à chaque tour, la manette que le jeu a lue.
//! On vérifie en route que le générateur passe d'un écran au suivant puis au combat, que chaque
//! écran rend ce que le jeu a rendu, que les deux Robos sont à la même place à chaque tour de
//! combat, et que chaque image est celle de la capture.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::{HashMap, VecDeque};

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::kiosk_session::Door;
use hadron_client::map_scene::MapScene;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::assets_common::fight_log::{FightTour, fights, seen_game, seen_ours};
use crate::assets_common::kiosk_log::{
    ArenaVisit, SetupVisit, Tour as ScreenTour, arena_visits, setup_visits,
};
use crate::day1_fight_frames::runs;
use crate::day1_map_frames::{start, tours};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;
use crate::garage_test_fire_flow::{Pair, dates, judge_frames};
use crate::mission_flow::{MAP_STATE, byte_runs, last_game_photo};
use crate::shop_flow::captured;

/// La carte de la salle d'arcade (`sta_ac_room`).
const MAP: u32 = 35;

/// L'image de l'émulateur où la boucle part (ligne `F` de `teleport.log`), dans les carnets de
/// son des relevés téléportés.
const SOUND_SINCE: i64 = 61_002;

/// Un passage du film dans une des trois pièces de la borne.
enum Visit<'a> {
    Arenas(&'a ArenaVisit),
    Setup(&'a SetupVisit),
    Fight(&'a [FightTour<'a>]),
}

/// Ce que la boucle a montré.
#[derive(Debug, Default)]
struct Tally {
    map_tours: usize,
    map_same: usize,
    map_total: usize,
    map_bads: Vec<i64>,
    /// Les deux écrans : leurs tours, leurs images comparées, les différentes.
    screen_tours: usize,
    screen_total: usize,
    screen_bads: Vec<i64>,
    /// Les combats : leurs tours à la logique identique, leurs images comparées, les différentes.
    fights: usize,
    fight_logic: usize,
    fight_total: usize,
    fight_bads: Vec<i64>,
    /// Les octets de notre partie qui diffèrent de celle du jeu, à la fin.
    block_bads: Vec<usize>,
    sounds: Vec<hadron_sim::sound::SoundRequest>,
}

/// Les images d'un passage (image, empreinte) contre les captures : le retard des captures qui en
/// égale le plus (0 à 3 images), puis le nombre comparé et les images différentes.
fn against_captures(dir: &str, run: &[(i64, u64)]) -> (usize, Vec<i64>) {
    let mut cache: HashMap<i64, Option<u64>> = HashMap::new();
    let mut shot = |g: i64| *cache.entry(g).or_insert_with(|| captured(dir, g));
    let mut best = (0, 0);
    for d in 0..4 {
        let same = run.iter().filter(|(g, f)| shot(g + d) == Some(*f)).count();
        if same > best.0 {
            best = (same, d);
        }
    }
    let d = best.1;
    let compared = run.iter().filter(|(g, _)| shot(g + d).is_some()).count();
    let bads = run
        .iter()
        .filter(|(g, f)| shot(g + d).is_some_and(|c| c != *f))
        .map(|(g, _)| *g)
        .collect();
    (compared, bads)
}

/// Les tours d'un écran, joués par la boucle avec la manette et le stylet que le jeu a lus ;
/// rend ses images (la première image de chaque tour refaite depuis les durées, comme les juges
/// `arena_select_frames` et `free_setup_frames`).
fn screen_tours(flow: &mut Adventure, tours: &[ScreenTour]) -> Vec<(i64, u64)> {
    let mut starts: Vec<i64> = tours.iter().map(|t| t.image).collect();
    for k in (0..starts.len().saturating_sub(1)).rev() {
        starts[k] = starts[k + 1] - i64::from(tours[k + 1].frames);
    }
    for k in 1..starts.len().saturating_sub(1) {
        if tours[k].frames == 3 && tours[k + 1].frames == 1 {
            starts[k] -= 1;
        }
    }
    let mut run = Vec::new();
    for (k, t) in tours.iter().enumerate() {
        flow.map.field.pad = t.pad.clone();
        let touch = t.touch();
        flow.touching = touch.down;
        flow.touch_was_down = touch.was_down;
        flow.touch_at = (touch.x, touch.y);
        flow.tour(0, u16::try_from(t.frames).expect("images du tour"));
        crate::sound_judge::hear(&flow.sounds);
        let end = starts.get(k + 1).map_or(starts[k] + 2, |n| *n);
        for g in starts[k]..end {
            let (top, bottom) = flow.screens_at(g == starts[k]);
            run.push((g, fingerprint(&top, &bottom)));
        }
    }
    flow.touching = false;
    run
}

/// 13.6 : la borne au large par la boucle du client : l'écran FREE BATTLE et une liste de pièces
/// ont leur HUD et la souris, le combat a le sien et les PV de la vibration. Témoins : pas de HUD
/// de combat aux étagères ; le réglage éteint rend les deux aux écrans de la DS.
#[test]
fn the_kiosk_has_its_wide_huds() {
    use hadron_client::kiosk_session::KioskSession;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut kiosk = KioskSession::open(shared, &save).expect("borne");
    kiosk.next = Some(Door::Setup);
    kiosk.stage = "stage001".to_owned();
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.as_ref().expect("partie").to_bytes())
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 2;
    flow.kiosk = Some(Box::new(kiosk));
    flow.step = Step::Kiosk;
    let tours = |flow: &mut Adventure, key: u16, n: usize| {
        for k in 0..n {
            flow.tour(if k == 0 { key } else { 0 }, 2);
        }
    };
    // La 3D seule en haut, élargie.
    let wide = |flow: &Adventure| {
        let (_, [top, bottom]) = flow.screens_hd(false);
        top.is_some_and(|r| r.back_wide.is_some()) && bottom.is_none()
    };
    let slot = |flow: &Adventure| flow.garage_hud().and_then(|v| v.list).map(|l| l.slot);
    tours(&mut flow, 0, 60);
    // Les étagères : une image 2D au large, sans 3D.
    let flat = |flow: &Adventure| {
        let ((top, _), recipes) = flow.screens_hd(false);
        top.len() == 342 * 192 * 4 && recipes.iter().all(Option::is_none)
    };
    let setup = |flow: &Adventure| flow.garage_hud().is_some_and(|v| v.setup.is_some());
    assert!(setup(&flow) && flat(&flow) && slot(&flow).is_none());
    flow.enhancements.ds_screens = [WidePart::FreeBattle].into();
    assert!(!setup(&flow) && !flat(&flow), "le réglage éteint");
    flow.enhancements.ds_screens.clear();
    assert!(flow.hud().is_none() && flow.our_hp().is_none());
    tours(&mut flow, 1, 60);
    assert!(slot(&flow) == Some(0) && wide(&flow), "les corps");
    let selected = |flow: &Adventure| flow.garage_hud().and_then(|v| v.list).map(|l| l.selected);
    let before = selected(&flow);
    flow.garage_pick = Some(hadron_sim::garage::Pick::Step(1));
    tours(&mut flow, 0, 10);
    assert_ne!(selected(&flow), before, "la molette");
    flow.enhancements.ds_screens = [WidePart::FreeBattle].into();
    tours(&mut flow, 0, 1);
    assert!(slot(&flow).is_none() && !wide(&flow), "le réglage éteint");
    // B, puis START : le combat.
    tours(&mut flow, 2, 60);
    tours(&mut flow, 8, 120);
    let training = flow.kiosk.as_ref().and_then(|k| k.training());
    let hp = training.expect("le combat").health.hp;
    assert!(hp > 0 && flow.our_hp() == Some(hp));
    assert!(flow.hud().is_some(), "le HUD du combat");
}

/// 13.6 : le choix de l'arène au large par la boucle du client : une vignette désignée à la souris,
/// puis encore : l'écran FREE BATTLE s'ouvre. Témoin : le réglage éteint, les écrans de la DS.
#[test]
fn the_arena_choice_has_its_wide_hud() {
    use hadron_client::kiosk_session::KioskSession;
    use hadron_sim::garage::Pick;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut kiosk = KioskSession::open(shared, &save).expect("borne");
    kiosk.next = Some(Door::Arenas);
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.as_ref().expect("partie").to_bytes())
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 2;
    flow.kiosk = Some(Box::new(kiosk));
    flow.step = Step::Kiosk;
    let tours = |flow: &mut Adventure, n: usize| (0..n).for_each(|_| flow.tour(0, 2));
    let arenas = |flow: &Adventure| flow.garage_hud().and_then(|v| v.arenas);
    let wide = |flow: &Adventure| {
        let (_, [top, bottom]) = flow.screens_hd(false);
        top.is_some_and(|r| r.back_wide.is_some()) && bottom.is_none()
    };
    tours(&mut flow, 60);
    assert!(arenas(&flow).is_some_and(|v| v.line == 0) && wide(&flow));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::FreeBattle].into();
    tours(&mut flow, 1);
    assert!(arenas(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    flow.garage_pick = Some(Pick::Line(1));
    tours(&mut flow, 60);
    let v = arenas(&flow).expect("le choix");
    assert!(v.line == 1 && v.text.is_some_and(|t| !t.is_empty()));
    flow.garage_pick = Some(Pick::Line(1));
    tours(&mut flow, 200);
    assert!(
        flow.garage_hud().is_some_and(|v| v.setup.is_some()),
        "FREE BATTLE"
    );
}

/// La porte que la borne prendra au prochain tour ; `None` : elle a rendu la carte.
fn door(flow: &Adventure) -> Option<Door> {
    flow.kiosk.as_ref().and_then(|s| s.next)
}

/// Les graines posées au retour de chaque combat (`teleport_seed.sh` :
/// `traces/teleport/<nom>/seed/rand_seed.log`, lignes `S;image;graine;appelant`, l'appelant
/// `0x02016E28` : `UpperLoopSeed`).
fn after_fight_seeds(name: &str) -> Vec<u32> {
    trace(format!("traces/teleport/{name}/seed/rand_seed.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == "S" && f.get(3) == Some(&"02016E28"))
                .then(|| u32::from_str_radix(f[2], 16).expect("graine"))
        })
        .collect()
}

/// La borne, de son ouverture à sa sortie : chaque passage du film dans l'ordre.
fn play_kiosk(flow: &mut Adventure, name: &str, dir: &str, tally: &mut Tally) {
    let reseeds = after_fight_seeds(name);
    let light = trace(format!("traces/teleport/{name}/min/free.log")).expect("carnet léger");
    let garage = trace(format!("{dir}/garage.log")).unwrap_or_default();
    let (arenas, setups, fights) = (arena_visits(&light), setup_visits(&light), fights(&garage));
    // Les dates des tours de combat (dans l'ordre des lignes `K`), et le rang du premier tour de
    // chaque combat.
    let (_, dates) = dates(&garage);
    let fight_bases: Vec<usize> = fights
        .iter()
        .scan(0, |sum, f| {
            *sum += f.len();
            Some(*sum - f.len())
        })
        .collect();
    let mut visits: Vec<(i64, Visit)> = Vec::new();
    visits.extend(
        arenas
            .iter()
            .filter(|v| !v.tours.is_empty())
            .map(|v| (v.tours[0].image, Visit::Arenas(v))),
    );
    visits.extend(
        setups
            .iter()
            .filter(|v| !v.tours.is_empty())
            .map(|v| (v.tours[0].image, Visit::Setup(v))),
    );
    visits.extend(
        fights
            .iter()
            .filter(|f| !f.is_empty())
            .map(|f| (f[0].image, Visit::Fight(f))),
    );
    visits.sort_by_key(|v| v.0);
    for (n, (image, visit)) in visits.iter().enumerate() {
        let at = format!("{name}, passage {n} (image {image})");
        let rand = flow.map.field.rand.state();
        match visit {
            Visit::Arenas(v) => {
                if n > 0 {
                    assert_eq!(door(flow), Some(Door::Arenas), "{at} : le choix de l'arène");
                }
                if let Some(seed) = v.seed {
                    assert_eq!(rand, seed, "{at} : le générateur à l'entrée");
                }
                let run = screen_tours(flow, &v.tours);
                match &v.chosen {
                    Some(file) => {
                        assert_eq!(door(flow), Some(Door::Setup), "{at} : une arène choisie");
                        let stage = &flow.kiosk.as_ref().expect("borne").stage;
                        assert_eq!(stage, file, "{at} : l'arène");
                    }
                    None => assert_eq!(flow.step, Step::MapReturn, "{at} : la sortie"),
                }
                tally.screen_tours += v.tours.len();
                let (compared, bads) = against_captures(dir, &run);
                tally.screen_total += compared;
                tally.screen_bads.extend(bads);
            }
            Visit::Setup(v) => {
                assert_eq!(door(flow), Some(Door::Setup), "{at} : l'écran FREE BATTLE");
                if let Some(seed) = v.seed {
                    assert_eq!(rand, seed, "{at} : le générateur à l'entrée");
                }
                let run = screen_tours(flow, &v.tours);
                tally.screen_tours += v.tours.len();
                let (compared, bads) = against_captures(dir, &run);
                tally.screen_total += compared;
                tally.screen_bads.extend(bads);
                // (Un film peut finir dans l'écran : ce passage-là ne rend rien.)
                if v.request.is_empty() {
                    continue;
                }
                let s = flow.kiosk.as_ref().expect("borne");
                let wanted = if v.request[1] == 1 {
                    Door::Fight
                } else {
                    Door::Arenas
                };
                assert_eq!(s.next, Some(wanted), "{at} : START ou EXIT");
                let kept = s.kept.expect("réglages");
                assert_eq!(
                    [
                        i64::from(kept.side),
                        i64::from(kept.cpu_on),
                        i64::from(kept.pow),
                        i64::from(kept.rng),
                        i64::from(kept.opr)
                    ],
                    v.request[4..9],
                    "{at} : la demande rendue"
                );
                let names = |l: hadron_assets::Loadout| [l.body, l.gun, l.bomb, l.pod, l.legs];
                assert_eq!(names(s.our_loadout())[..], v.mine[..5], "{at} : mes pièces");
                assert_eq!(
                    names(s.cpu_loadout())[..],
                    v.cpu[..5],
                    "{at} : pièces du CPU"
                );
            }
            Visit::Fight(tours) => {
                assert_eq!(door(flow), Some(Door::Fight), "{at} : le combat");
                // La graine d'après ce combat (le compteur de temps de la console, pas imitable
                // au cycle près) : celle du relevé des graines.
                let reseed = *reseeds
                    .get(tally.fights)
                    .expect("graine d'après-combat relevée");
                let session = flow.kiosk.as_mut().expect("borne");
                session.reseeds.push_back(reseed);
                // Les images : la datation fine du juge de *Test Fire* (la 2D d'un tour à sa fin
                // d'image, sa 3D à l'effet de son échange de tampons) ; après le tour k, la
                // séance montre le dessin du tour k − 1.
                let base = fight_bases[tally.fights];
                let (first, last) = (base, base + tours.len() - 1);
                let mut frame = tours[0].image;
                let mut shown: VecDeque<(usize, Pair, Pair)> = VecDeque::new();
                let (mut same, mut differ) = (0, Vec::new());
                for (k, t) in tours.iter().enumerate() {
                    assert!(
                        k == 0 || flow.kiosk.as_ref().is_some_and(|s| s.training().is_some()),
                        "{at} : le combat a fini avant son tour {k} (image {})",
                        t.image
                    );
                    flow.tour(t.held.unwrap_or(0), 2);
                    crate::sound_judge::hear(&flow.sounds);
                    if let (Some(session), Some(p)) = (flow.kiosk.as_ref(), k.checked_sub(1))
                        && let (Some(a), Some(b)) = (session.images(true), session.images(false))
                    {
                        shown.push_back((base + p, a, b));
                        if shown.len() > 4 {
                            shown.pop_front();
                        }
                    }
                    // Jusqu'à l'effet de l'échange du tour k (dont le dessin n'est pas encore
                    // montré) ; les deux tours d'ouverture et les deux pas suivants, encore
                    // dans le fondu d'entrée que le chargement décale, ne sont pas jugés.
                    let limit = dates[base + k].three_d.unwrap_or(t.image + 1);
                    judge_frames(
                        &mut frame,
                        limit,
                        &dates,
                        (first, last, first + 4),
                        &shown,
                        &|g| crate::arcade_frames::capture(dir, g),
                        &mut same,
                        &mut differ,
                    );
                    // Les deux Robos après ce tour : ceux du jeu à l'entrée du tour suivant.
                    let (Some(next), Some(training)) = (
                        tours.get(k + 1),
                        flow.kiosk.as_ref().and_then(|s| s.training()),
                    ) else {
                        continue;
                    };
                    let seen: Vec<_> = next.robos.iter().map(|w| seen_game(w)).collect();
                    assert_eq!(
                        seen_ours(training)[..],
                        seen[..],
                        "{at}, après le tour {k} (image {}) : Robos (nous, CPU)",
                        t.image
                    );
                    tally.fight_logic += 1;
                }
                // Le menu de pause a rendu la main au dernier tour relevé.
                assert!(
                    flow.step == Step::MapReturn || door(flow).is_some(),
                    "{at} : le combat n'a pas rendu la main"
                );
                tally.fights += 1;
                tally.fight_total += same + differ.len();
                tally.fight_bads.extend(differ);
            }
        }
    }
}

/// Joue le relevé `name` entier dans la boucle du client ; `None` sans ROM ni relevé.
///
/// `lead` : les tours dont les enseignes animées de la salle ont déjà avancé à la photo de
/// départ (comme le juge `arcade_flow` : la carte est reprise neuve, leur phase est cherchée).
fn play(name: &str, lead: usize) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/teleport/{name}/fight");
    let (Some(save), Some(film)) = (dumped_film_save(&dir), trace(format!("{dir}/map_film.log")))
    else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut map, _) = resume_map(rom, &dir, &saved.player.0)?;
    let block = std::fs::read(repo_root().join(&dir).join("game.bin")).expect("partie en mémoire");
    map.field.scene.money = i32::from_le_bytes(block[0x18..0x1C].try_into().unwrap());
    map.field.scene.dirt = hadron_assets::owned_dirt(&block);
    let mut scene = MapScene::new(map, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_items(hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items"))
    .with_parts(hadron_client::part_get::PartsAssets::load(rom).expect("pièces"))
    .with_garage(garage)
    .with_free_battle(
        shared.clone(),
        saved.loadout.clone(),
        Some(std::sync::Arc::new(save.clone())),
    )
    .with_map_music(hadron_assets::map_music(rom, MAP).expect("musique de la carte"))
    .with_game(block)
    .with_maps(shared)
    .already_started();

    for cell in &mut flow.map.field.cells {
        for _ in 0..lead {
            cell.player.tick(&cell.sequence, 0x1000);
        }
    }
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let mut tally = Tally::default();
    crate::sound_judge::start_hearing();
    // Les dessins de la carte : rang du tour dont la tête suit, empreinte, première image à part.
    let mut drawn: Vec<(usize, u64, Option<u64>)> = Vec::new();
    let (mut loading, mut opened) = (0, 0);
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        let field = &flow.map.field;
        let is_loading = field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some();
        flow.tour(next.keys, next.tick.unwrap_or(now.since));
        crate::sound_judge::hear(&flow.sounds);
        match flow.step {
            Step::Map => {
                // Les six tours de chargement ne dessinent pas ; le septième entre et joue.
                loading = if is_loading { loading + 1 } else { 0 };
                if (1..=6).contains(&loading) {
                    n += 1;
                    continue;
                }
                loading = 0;
                let (top, bottom) = flow.screens_at(false);
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    fingerprint(&t, &b)
                });
                drawn.push((n + 1, fingerprint(&top, &bottom), first));
            }
            // La carte est sortie vers la borne : tout le mode joué par la boucle.
            Step::KioskStart => {
                opened += 1;
                play_kiosk(&mut flow, name, &dir, &mut tally);
                assert_eq!(
                    flow.step,
                    Step::MapReturn,
                    "{name} : la carte après la borne"
                );
                // La carte reprise, son premier tour.
                flow.tour(next.keys, 2);
                crate::sound_judge::hear(&flow.sounds);
            }
            other => panic!(
                "{name} : tour {n} (image {}) : étape inattendue {other:?}",
                now.image
            ),
        }
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "{name} : après le tour {n} (image {}) : l'état et le générateur de la carte",
            now.image
        );
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(opened, 1, "{name} : une borne ouverte");
    // Les images de la carte : le dessin d'un tour se voit dès le départ du suivant + 2 ; sa
    // dernière image peut montrer la première du tour d'après.
    for w in drawn.windows(2) {
        let (from, to) = (start(&ts, w[0].0) + 2, start(&ts, w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(&dir, g) else {
                continue;
            };
            tally.map_total += 1;
            let expected = match w[1].2 {
                Some(first) if g == to - 1 && to - from > 1 => first,
                _ => w[0].1,
            };
            if game == expected {
                tally.map_same += 1;
            } else {
                tally.map_bads.push(g);
            }
        }
    }
    // La partie : la nôtre, à la fin de la boucle, contre la dernière photo de celle du jeu
    // (l'état rangé de la carte à part).
    if let Some(theirs) = last_game_photo(&dir) {
        let mut ours = flow.game.as_ref().expect("partie").0.clone();
        hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
        tally.block_bads = (0..ours.len().min(theirs.len()))
            .filter(|i| !MAP_STATE.contains(i))
            .filter(|&i| ours[i] != theirs[i])
            .collect();
    }
    eprintln!(
        "{name} : {} tours de carte, carte {} images sur {} {:?} ; écrans : {} tours, {} images \
         comparées, {} différentes {:?} ; {} combats, {} tours à la logique identique, {} images \
         comparées, {} différentes {:?} ; partie : {} octets différents {:X?}",
        tally.map_tours,
        tally.map_same,
        tally.map_total,
        runs(&tally.map_bads),
        tally.screen_tours,
        tally.screen_total,
        tally.screen_bads.len(),
        runs(&tally.screen_bads),
        tally.fights,
        tally.fight_logic,
        tally.fight_total,
        tally.fight_bads.len(),
        runs(&tally.fight_bads),
        tally.block_bads.len(),
        byte_runs(&tally.block_bads),
    );
    tally.sounds = crate::sound_judge::heard();
    Some(tally)
}

/// Un film relevé : son nom, ses combats, et les cliquets de ses images différentes du jeu (les
/// deux écrans : la première image éclairée de chaque passage, le reste connu de leurs juges
/// `arena_select_frames` et `free_setup_frames` ; les combats).
struct Film {
    name: &'static str,
    fights: usize,
    screen_bads: usize,
    fight_bads: usize,
}

const FILMS: [Film; 7] = [
    // Le choix de l'arène, la question de sortie : non, puis oui.
    Film {
        name: "free_quit",
        fights: 0,
        screen_bads: 1,
        fight_bads: 0,
    },
    // *Basic Arena*, START, un combat, *Quit* du menu de pause.
    Film {
        name: "free_fight",
        fights: 1,
        screen_bads: 1,
        fight_bads: 0,
    },
    // Les réglages, les listes, le tirage, deux combats, *Back to Customization*, EXIT, *Back to
    // Stage Selection*, la sortie.
    Film {
        name: "free_custom",
        fights: 2,
        screen_bads: 5,
        fight_bads: 0,
    },
    // Le stylet sur le choix de l'arène (vignettes, *Back*, *Confirm*, flèches).
    Film {
        name: "free_touch",
        fights: 0,
        screen_bads: 2,
        fight_bads: 0,
    },
    // Treize arènes : les flèches, le défilement, l'ascenseur (reste connu : la 3D répétée par
    // la console pendant un chargement de vignettes, 41 images, et deux premières images).
    Film {
        name: "free_many",
        fights: 0,
        screen_bads: 43,
        fight_bads: 0,
    },
    // MY ROBO change de jambes (`leg001` → `leg006`), se bat avec, puis *Quit* : les jambes
    // rangées dans l'équipement porté de la partie.
    Film {
        name: "free_mine",
        fights: 1,
        screen_bads: 1,
        fight_bads: 0,
    },
    // Le stylet sur l'écran FREE BATTLE (les réglages, CPU OFF, R, START), un combat, *Back to
    // Customization*, EXIT au stylet, la sortie.
    Film {
        name: "free_stylus",
        fights: 1,
        screen_bads: 2,
        fight_bads: 0,
    },
];

/// Les films de la borne, chacun dans une seule boucle : la carte, les deux écrans et la
/// logique des combats identiques au jeu, la partie à la fin, le son là où il est relevé.
#[test]
#[ignore = "lent : rejoue les relevés de la borne dans la boucle"]
fn the_kiosk_films_play_in_one_loop() {
    let only = std::env::var("HADRON_KIOSK").ok();
    // La phase des enseignes à la photo (la même pour tous les films, téléportés au même
    // instant) : celle qui rend toutes les images de la carte du film le plus court.
    let Some(lead) =
        (0..64).find(|&lead| play(FILMS[0].name, lead).is_none_or(|t| t.map_same == t.map_total))
    else {
        panic!(
            "aucune phase des enseignes ne rend la carte de {}",
            FILMS[0].name
        );
    };
    eprintln!("enseignes de la salle avancées de {lead} tours");
    // Chaque film sur son propre fil (`tests/par.rs`).
    let films: Vec<&Film> = FILMS
        .iter()
        .filter(|f| only.as_ref().is_none_or(|o| f.name.contains(o.as_str())))
        .collect();
    crate::par::films(films.len(), |k| {
        let f = films[k];
        let done = Some((0, Vec::<()>::new(), 0));
        let Some(t) = play(f.name, lead) else {
            return done;
        };
        assert_eq!(t.fights, f.fights, "{} : les combats joués", f.name);
        assert!(
            t.block_bads.is_empty(),
            "{} : la partie à la fin ({} octets différents)",
            f.name,
            t.block_bads.len()
        );
        assert_eq!(
            t.map_same, t.map_total,
            "{} : images de la carte {:?}",
            f.name, t.map_bads
        );
        if let Some((passages, _)) = crate::arcade_flow::check_sound(f.name, &t.sounds, SOUND_SINCE)
        {
            assert!(passages > 10, "{} : trop peu de passages de son", f.name);
        }
        assert!(
            t.screen_bads.len() <= f.screen_bads,
            "{} : {} images d'écran différentes du jeu (cliquet : {})",
            f.name,
            t.screen_bads.len(),
            f.screen_bads
        );
        assert!(
            t.fight_bads.len() <= f.fight_bads,
            "{} : {} images de combat différentes du jeu (cliquet : {})",
            f.name,
            t.fight_bads.len(),
            f.fight_bads
        );
        done
    });
}

/// Fabrique la sauvegarde d'essai de la borne, `out/essai-borne.sav` (jamais versionnée) : une
/// copie de la sauvegarde du développeur (`rom/cra-usa.sav`, intouchée) dont le bloc de partie
/// est celui de la photo de départ des relevés de la borne (jour 10), la carte rangée dans la
/// salle d'arcade `sta_ac_room` : `--game --no-title` y reprend ; la borne du combat libre est
/// celle de gauche (on l'examine : A, tourné vers elle).
#[test]
#[ignore = "fabrique out/essai-borne.sav pour l'essai du développeur"]
fn make_the_kiosk_trial_save() {
    let Some(rom) = rom() else {
        return;
    };
    let dir = "traces/teleport/free_many/fight";
    let Some(save) = dumped_film_save(dir) else {
        eprintln!("{dir} absent : rien de fabriqué.");
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (map, _) = resume_map(rom, dir, &saved.player.0).expect("carte de la photo");
    let mut block = std::fs::read(repo_root().join(dir).join("game.bin")).expect("partie");
    // Comme *Save* sur la carte : l'état du directeur à 0 (on reprend à pied, menu fermé).
    hadron_assets::store_map_state(&mut block, &map.field, 0);
    // L'état de la partie (`+0x14`) : 1, une partie en cours (la photo, prise en mémoire sans
    // enregistrement, le porte encore à 0 : *Story* mènerait à la saisie du nom).
    block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
    let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    let out = repo_root().join("out/essai-borne.sav");
    std::fs::create_dir_all(out.parent().expect("dossier")).expect("dossier out");
    std::fs::write(&out, &chip).expect("écriture");
    // Relue : la partie est valide, et la carte rangée est bien la salle d'arcade.
    let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
    let game = read.game.expect("bloc de partie relu").to_bytes();
    assert_eq!(
        hadron_assets::stored_map(&game),
        Some(MAP as usize),
        "la carte rangée"
    );
    eprintln!("{} : fabriquée, carte rangée {MAP}", out.display());
}
