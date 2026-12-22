//! 13.6 : le temps de peinture des HUD au large des combats et de la carte, tour par tour, comme le
//! fil du jeu les peint (finesse ×4). À lancer en release :
//! `cargo test --release -p hadron-client --test tests hud_timing -- --ignored --nocapture`.
//!
//! Deux mesures par HUD : « au repos » (le peintre garde sa feuille d'un tour à l'autre et ne
//! repeint que les bandes qui changent, comme en jeu) et « tout change » (sa feuille oubliée à chaque
//! tour : le pire cas, celui d'un écran qui s'ouvre).
//!
//! Sans ROM, les tests l'annoncent et s'arrêtent.

use std::time::{Duration, Instant};

use hadron_client::adventure_flow::{Adventure, SystemAssets};
use hadron_client::demo_scene::{DemoAssets, DemoSession};
use hadron_client::enhancements::Enhancements;
use hadron_client::hud_wide::{HudArt, HudPainter, HudStyle};
use hadron_client::map_hud::{MapHud, MapHudPainter};
use hadron_client::map_scene::MapScene;
use hadron_sim::Buttons;

use crate::files::{repo_root, rom};

/// Moyenne, médiane, 95e centile et maximum, en millisecondes.
fn report(name: &str, mut times: Vec<Duration>) {
    assert!(!times.is_empty(), "{name} : rien de mesuré");
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mean = times.iter().map(|&d| ms(d)).sum::<f64>() / times.len() as f64;
    let at = |q: f64| ms(times[((times.len() - 1) as f64 * q) as usize]);
    eprintln!(
        "{name:<28} {:>4} tours : moyenne {mean:5.2} ms, médiane {:5.2}, 95 % {:5.2}, max {:5.2}",
        times.len(),
        at(0.5),
        at(0.95),
        at(1.0),
    );
}

fn settings() -> Enhancements {
    Enhancements {
        widescreen: true,
        resolution: 4,
        ..Default::default()
    }
}

/// Le HUD des combats : « Soulboost » (606 tours d'un vrai combat rejoué), dans chaque disposition.
#[test]
#[ignore = "mesure : en release, --nocapture"]
fn hud_timing_battle() {
    let Some(rom) = rom() else { return };
    let art = HudArt::load(rom).expect("images du HUD");
    let assets = DemoAssets::combo(rom, 22).expect("film");
    for style in HudStyle::ALL.into_iter().skip(1) {
        let mut s = settings();
        s.hud = style;
        for forget in [false, true] {
            let mut session = DemoSession::new(&assets);
            let mut painter = HudPainter::default();
            let mut times = Vec::new();
            for tour in 0.. {
                if session.tour(Buttons::default(), false).is_some() {
                    break;
                }
                let Some(values) = session.hud() else {
                    continue;
                };
                if forget {
                    painter.forget();
                }
                let t = Instant::now();
                let frame = painter.frame(&s, &values, &art, tour);
                times.push(t.elapsed());
                assert!(frame.is_some(), "{style:?} : une feuille");
            }
            let how = if forget { "tout change" } else { "au repos" };
            report(&format!("combat {style:?}, {how}"), times);
        }
    }
}

/// Le HUD de la carte : la ville du parc, la fenêtre ouverte par Y, le héros qui marche ; les deux
/// dispositions (le liseré du haut, le dégradé du bas), avec le Robo de la fiche ; et au repos avec
/// le dernier rang et la jauge de Fusion pleine, animés à chaque tour.
#[test]
#[ignore = "mesure : en release, --nocapture"]
fn hud_timing_map() {
    let Some(rom) = rom() else { return };
    let Ok(bytes) = std::fs::read(repo_root().join("rom/cra-usa.sav")) else {
        eprintln!("sauvegarde absente : test ignoré.");
        return;
    };
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let art = HudArt::load(rom).expect("images du HUD");
    for layout in [MapHud::Top, MapHud::Bottom] {
        // (Le dernier rang, son contour animé, et la jauge de Fusion pleine, qui clignote : forcés
        // dans les valeurs peintes, la partie relevée étant au rang Novice.)
        for (forget, master) in [(false, false), (true, false), (false, true)] {
            let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
            let mut scene = MapScene::new(town, &saved);
            scene.load_map(rom).expect("carte posée");
            scene.assume_running();
            let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE)
                .expect("pose");
            let mut robo = hadron_client::garage_robo::ShownRobo::load(
                rom,
                &saved.loadout,
                &saved.dirt,
                &pose,
            )
            .expect("Robo de la fiche");
            scene.show_robo(&mut robo);
            let mut flow = Adventure::new(
                scene,
                save.system.clone().expect("bloc système"),
                SystemAssets::load(rom).expect("System"),
            )
            .with_game(save.game.clone().expect("partie").to_bytes())
            .already_started();
            let mut s = settings();
            s.map_hud = layout;
            s.map_hud_robo = true;
            flow.enhancements = s.clone();
            let tour = |flow: &mut Adventure, keys: Buttons| {
                let frames = flow.frames_per_tour();
                flow.tour(keys.bits(), frames);
            };
            for _ in 0..60 {
                tour(&mut flow, Buttons::default());
            }
            tour(&mut flow, Buttons::Y);
            let mut painter = MapHudPainter::default();
            let mut times = Vec::new();
            // Une marche en carré : chaque côté 40 tours.
            let sides = [Buttons::RIGHT, Buttons::DOWN, Buttons::LEFT, Buttons::UP];
            for k in 0..320u64 {
                tour(&mut flow, sides[(k / 40 % 4) as usize]);
                let Some(mut values) = flow.map_hud() else {
                    continue;
                };
                if master {
                    (values.class, values.level, values.fusion) = (15, None, Some(1.0));
                }
                if forget {
                    painter.forget();
                }
                let t = Instant::now();
                let frame = painter.frame(&s, &values, &art, k);
                times.push(t.elapsed());
                assert!(frame.is_some(), "{layout:?} : une feuille");
            }
            assert!(
                flow.map_hud()
                    .is_some_and(|v| v.open == 1.0 && v.robo.is_some()),
                "la fenêtre ouverte, le Robo montré"
            );
            let how = match (forget, master) {
                (true, _) => "tout change",
                (_, true) => "rang 15, Fusion",
                _ => "au repos",
            };
            report(&format!("carte {layout:?}, {how}"), times);
        }
    }
}
