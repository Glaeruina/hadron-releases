//! Un objet reçu sur la carte en 16:9 (13.6, maquette O1) : la fiche sur la carte assombrie, à la
//! place des deux écrans de la DS. Sans ROM ni sauvegarde, tests ignorés.

use std::sync::Arc;

use hadron_client::adventure_flow::{Adventure, ItemsAssets, SystemAssets};
use hadron_client::enhancements::{Enhancements, WidePart};
use hadron_client::garage_hud::{GarageHudPainter, ReceivedKind};
use hadron_client::hud_wide::{HudArt, HudFrame};
use hadron_client::map_scene::MapScene;
use hadron_client::part_get::PartsAssets;
use hadron_rom::Rom;

use crate::files::{repo_root, rom};

/// La carte de la sauvegarde, au large, avec ce que lisent les annonces ; 60 tours.
pub fn flow(rom: &Arc<Rom>) -> Option<Adventure> {
    let Ok(bytes) = std::fs::read(repo_root().join("rom/cra-usa.sav")) else {
        eprintln!("sauvegarde absente : test ignoré.");
        return None;
    };
    // (La recette de la 3D n'est faite que si la fenêtre la demande.)
    hadron_client::hd::set_wanted(true);
    hadron_client::hd::set_wide(true);
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_items(ItemsAssets::load(rom).expect("Items"))
    .with_parts(PartsAssets::load(rom).expect("pièces"))
    .with_maps(rom.clone())
    .already_started();
    flow.enhancements = Enhancements {
        widescreen: true,
        resolution: 4,
        ..Default::default()
    };
    tours(&mut flow, 60);
    Some(flow)
}

fn tours(flow: &mut Adventure, n: usize) {
    for _ in 0..n {
        let frames = flow.frames_per_tour();
        flow.tour(0, frames);
    }
}

/// Montre la pièce de genre `genre` au fichier `file`, comme `AdvDirectorPartGetState` une fois
/// l'écran du bas éteint.
fn give(flow: &mut Adventure, genre: u32, file: &str) {
    let part_get = &mut flow.map.field.scene.part_get;
    (part_get.shown, part_get.step) = (Some((genre, file.to_owned())), 2);
    part_get.window = Some(((48, 208), true));
}

fn frame(flow: &Adventure, art: &HudArt) -> HudFrame {
    let values = flow.garage_hud().expect("le HUD de la fiche");
    let mut painter = GarageHudPainter::default();
    (painter.frame(&flow.enhancements, &values, art, 0)).expect("une feuille")
}

/// La lumière moyenne d'un écran.
fn light(image: &[u8]) -> f64 {
    let sum: u64 = (image.as_chunks::<4>().0.iter())
        .map(|p| p[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
        .sum();
    sum as f64 / image.len() as f64
}

/// Reçu, l'objet se montre sur la carte assombrie, un seul écran ; fermé, la carte se rallume et son
/// HUD revient, sans un tour sur les écrans de la DS. Témoin : la carte gardée comme sur la DS n'y
/// change rien.
#[test]
fn a_received_item_stays_in_the_wide_image() {
    let Some(rom) = rom() else { return };
    let rom = Arc::new(rom.clone());
    let Some(mut flow) = flow(&rom) else { return };
    let art = HudArt::load(&rom).expect("images du HUD");
    let one_screen = |flow: &Adventure| flow.map_hud().is_some() || flow.garage_hud().is_some();
    let before = light(&flow.screens().0);
    give(&mut flow, 0xE, "ITM17");
    for k in 0..90 {
        tours(&mut flow, 1);
        assert!(one_screen(&flow), "les écrans de la DS au tour {k}");
    }
    let shown = frame(&flow, &art);
    assert!(shown.single_screen && shown.painted.is_some());
    let values = flow.garage_hud().and_then(|v| v.received).expect("fiche");
    let received = values.received.expect("l'objet");
    assert_eq!((received.kind, values.veil), (ReceivedKind::Item, 1.0));
    assert!(!received.got.is_empty() && !received.got.contains(&received.card.name));
    assert!(values.typed >= received.card.description.chars().count());
    let (shots, recipes) = flow.screens_hd(false);
    assert!(recipes[0].is_some(), "l'objet en 3D");
    assert!(
        recipes[1].is_none(),
        "une seule toile : le bas la repeindrait"
    );
    assert!(light(&shots.0) < 0.8 * before, "la carte assombrie");

    // A : la petite fenêtre du jeu repart, puis la vue du Robo revient.
    flow.map.field.scene.part_get.step = 1;
    // (Plus tard que notre fiche ne met à partir.)
    for k in 0..20 {
        if k == 11 {
            let part_get = &mut flow.map.field.scene.part_get;
            (part_get.shown, part_get.step, part_get.window) = (None, 0, None);
        }
        tours(&mut flow, 1);
        assert!(one_screen(&flow), "les écrans de la DS, {k} tours après A");
    }
    assert!(flow.map_hud().is_some() && flow.garage_hud().is_none());
    assert!((light(&flow.screens().0) - before).abs() < 0.05 * before);

    flow.enhancements.ds_screens.insert(WidePart::Map);
    tours(&mut flow, 2);
    give(&mut flow, 0xE, "ITM17");
    tours(&mut flow, 30);
    assert!(!one_screen(&flow), "le témoin");
}

/// Des photos à regarder, avec la carte graphique : `out/objet_recu/` (`HADRON_LANG=fr` : la langue).
#[test]
#[ignore = "photos : écrit out/objet_recu/"]
fn photos() {
    let mut usa = rom().expect("ROM").clone();
    let lang = std::env::var("HADRON_LANG").unwrap_or_default();
    let language = match lang.as_str() {
        "fr" => hadron_client::enhancements::Language::French,
        "de" => hadron_client::enhancements::Language::German,
        "es" => hadron_client::enhancements::Language::Spanish,
        "it" => hadron_client::enhancements::Language::Italian,
        _ => hadron_client::enhancements::Language::English,
    };
    if let Some(code) = language.suffix() {
        let europe = std::fs::read(repo_root().join("rom/cra-europe.nds")).expect("ROM Europe");
        let europe = Rom::from_bytes(europe).expect("ROM Europe");
        hadron_assets::use_europe_language(&mut usa, &europe, code).expect("langue");
    }
    let rom = Arc::new(usa);
    let mut flow = flow(&rom).expect("sauvegarde");
    (flow.enhancements.language, flow.enhancements.europe) = (language, Some("x".into()));
    let art = HudArt::load(&rom).expect("images du HUD");
    let parts = PartsAssets::load(&rom).expect("pièces");
    let out = repo_root().join("out/objet_recu");
    std::fs::create_dir_all(&out).expect("dossier");
    let part = |tab: usize, k: usize| parts.parts.rows[tab][k].file.clone();
    let dioramas = hadron_assets::diorama_files(&rom);
    let shows: Vec<(&str, u32, String)> = vec![
        ("objet", 0xE, "ITM17".into()),
        ("plaque", 0xE, "ITM04".into()),
        ("carte", 0xE, "ITM19".into()),
        ("lettre", 0xE, "ITM29".into()),
        ("corps", 5, part(0, 0)),
        ("corps_gros", 5, part(0, 30)),
        ("gun", 8, part(1, 4)),
        ("bombe", 9, part(2, 6)),
        ("pod", 10, part(3, 2)),
        ("jambes", 11, part(4, 3)),
        ("arene", 12, part(5, 0)),
        ("diorama", 0xD, dioramas[3].clone()),
    ];
    let mut booth = crate::Booth::new(1368, 768);
    let mut shoot = |flow: &Adventure, name: &str| {
        let image = booth.shoot(flow, Some(&frame(flow, &art)));
        let path = out.join(format!("{name}{lang}.png"));
        image::save_buffer(path, &image, 1368, 768, image::ColorType::Rgba8).expect("photo");
    };
    for (name, genre, file) in shows {
        give(&mut flow, genre, &file);
        if name == "objet" {
            for k in 0..10 {
                tours(&mut flow, 1);
                if k % 3 == 1 {
                    shoot(&flow, &format!("arrivee{k}_"));
                }
            }
        }
        tours(&mut flow, 90);
        shoot(&flow, &format!("{name}_"));
    }
}
