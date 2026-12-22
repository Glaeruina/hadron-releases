//! Les images du README (`docs/images/`) : la démo de combat du titre, qui se joue seule, en qualité
//! DS et en 16:9, la carte, le Garage et le menu des réglages. Photos brutes dans `out/showcase/`, assemblées ensuite par
//! `tools/showcase/assemble.py`. Sans ROM ni sauvegarde, rien.

use std::sync::Arc;

use hadron_client::adventure_flow::{
    Adventure, ItemsAssets, Step, SystemAssets, TitleAssets, resumed_map,
};
use hadron_client::demo_scene::DemoAssets;
use hadron_client::enhancements::Enhancements;
use hadron_client::garage_hud::GarageHudPainter;
use hadron_client::garage_scene::GarageAssets;
use hadron_client::hud_wide::{HudArt, HudFrame, HudPainter, HudStyle};
use hadron_client::map_hud::MapHudPainter;
use hadron_client::screen::Layout;
use hadron_client::settings_menu::{MenuArt, SettingsMenu};
use hadron_rom::Rom;
use hadron_sim::Buttons;

use crate::files::{repo_root, rom};

const SIZE: (u32, u32) = (1368, 768);

fn wide() -> Enhancements {
    Enhancements {
        widescreen: true,
        resolution: 4,
        antialiasing: true,
        // Sans bande sous l'image : l'écran de la DS, agrandi quatre fois, tombe juste au milieu.
        hud: HudStyle::BandOver,
        ..Default::default()
    }
}

/// Les deux écrans de la DS, l'un sur l'autre, agrandis quatre fois.
const DS_SIZE: (u32, u32) = (1024, 1536);

fn ds(screens: Layout) -> Enhancements {
    Enhancements {
        screens,
        ..Default::default()
    }
}

/// `HADRON_SHOWCASE=<premier>,<dernier>,<pas>` : les tours filmés.
#[test]
#[ignore = "photos : écrit out/showcase/"]
fn the_demo_fight() {
    let rom = Arc::new(rom().expect("ROM").clone());
    let range = std::env::var("HADRON_SHOWCASE").unwrap_or("0,1270,60".into());
    let range: Vec<usize> = range.split(',').map(|n| n.parse().unwrap()).collect();
    let art = HudArt::load(&rom).expect("images du HUD");
    let out = repo_root().join("out/showcase");
    std::fs::create_dir_all(&out).expect("dossier");
    for (name, settings, size) in [("ds", ds(Layout::Stacked), DS_SIZE), ("wide", wide(), SIZE)] {
        let mut booth = crate::Booth::new(size.0, size.1);
        let flow = crate::received::flow(&rom).expect("sauvegarde");
        let mut flow = flow
            .with_title(TitleAssets::load(&rom).expect("titre"))
            .with_demos(DemoAssets::load_all(&rom).expect("démos"));
        flow.enhancements = settings;
        flow.logos = None;
        flow.step = Step::DemoStart;
        for tour in 0..=range[1] {
            flow.tour(0, 2);
            if tour < range[0] || !(tour - range[0]).is_multiple_of(range[2]) {
                continue;
            }
            let frame = (flow.hud()).and_then(|mut v| {
                // L'invitation à toucher l'écran, propre aux démos : elle clignote sur le combat.
                v.to_start = false;
                HudPainter::default().frame(&flow.enhancements, &v, &art, tour as u64)
            });
            save(
                &mut booth,
                &flow,
                frame.as_ref(),
                &format!("{name}_{tour:04}"),
            );
        }
    }
}

/// La partie de la sauvegarde sur sa carte, prête à ouvrir le Garage ; le joueur s'appelle « Player »
/// (la fiche de la carte montre son nom).
fn town(rom: &Arc<Rom>, settings: Enhancements) -> Adventure {
    hadron_client::hd::set_wanted(true);
    hadron_client::hd::set_wide(true);
    let bytes = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let mut saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    saved.player.0 = "Player".into();
    let block = save.game.clone().expect("partie").to_bytes();
    let mut flow = Adventure::new(
        resumed_map(rom, &block, &saved).expect("carte"),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(block)
    .with_items(ItemsAssets::load(rom).expect("Items"))
    .with_garage(GarageAssets::load(rom, &save).expect("Garage"))
    .with_maps(rom.clone())
    .already_started();
    flow.enhancements = settings;
    flow
}

/// La feuille entière de l'écran montré, ses mouvements finis.
fn sheet(flow: &Adventure, art: &HudArt) -> Option<HudFrame> {
    let settings = &flow.enhancements;
    if let Some(v) = flow.garage_hud() {
        let mut painter = GarageHudPainter::default();
        for _ in 0..12 {
            painter.frame(settings, &v, art, 0);
        }
        // Une autre taille puis la bonne : une feuille n'envoie que ce qui change.
        let other = Enhancements {
            resolution: 2,
            ..settings.clone()
        };
        painter.frame(&other, &v, art, 0);
        return painter.frame(settings, &v, art, 0);
    }
    MapHudPainter::default().frame(settings, &flow.map_hud()?, art, 300)
}

/// Les images par seconde des films, sur les 60 de la DS.
const EVERY: u32 = 4;

/// Les mêmes écrans, aux mêmes tours, sur la DS et au large : la carte où le héros marche, le Garage
/// où l'on passe d'une pièce à l'autre.
#[test]
#[ignore = "photos : écrit out/showcase/"]
fn the_same_screens_on_the_ds_and_wide() {
    let rom = Arc::new(rom().expect("ROM").clone());
    let art = HudArt::load(&rom).expect("images du HUD");
    std::fs::create_dir_all(repo_root().join("out/showcase")).expect("dossier");
    for (name, settings, size) in [("ds", ds(Layout::Stacked), DS_SIZE), ("wide", wide(), SIZE)] {
        let mut booth = crate::Booth::new(size.0, size.1);
        let mut flow = town(&rom, settings);
        // Joue `script` (touches tenues, durée en images de la DS) ; filme si `film` a un nom.
        let mut play = |flow: &mut Adventure, script: &[(Buttons, u32)], film: Option<&str>| {
            let (mut clock, mut shot) = (0, 0);
            for &(keys, length) in script {
                let end = clock + length;
                while clock < end {
                    let frames = flow.frames_per_tour();
                    flow.tour(keys.bits(), frames);
                    clock += u32::from(frames);
                    if let Some(film) = film
                        && clock >= shot * EVERY
                    {
                        let frame = sheet(flow, &art);
                        let name = format!("{film}_{name}_{shot:04}");
                        save(&mut booth, flow, frame.as_ref(), &name);
                        shot += 1;
                    }
                }
            }
        };
        let none = Buttons::NONE;
        // (Y : au large, les informations de l'écran du bas.)
        play(&mut flow, &[(none, 240), (Buttons::Y, 2), (none, 80)], None);
        let walk = [
            (none, 24),
            (Buttons::RIGHT, 84),
            (Buttons::LEFT, 150),
            (Buttons::RIGHT, 78),
            (none, 24),
        ];
        play(&mut flow, &walk, Some("map"));
        flow.step = Step::GarageStart;
        play(&mut flow, &[(none, 240)], None);
        let mut parts = vec![(none, 40)];
        for _ in 0..5 {
            parts.extend([(Buttons::DOWN, 2), (none, 62)]);
        }
        play(&mut flow, &parts, Some("garage"));
    }
}

/// Le menu des réglages, onglet par onglet.
#[test]
#[ignore = "photos : écrit out/showcase/"]
fn the_settings_menu() {
    let art = MenuArt::load(rom().expect("ROM")).expect("images du menu");
    std::fs::create_dir_all(repo_root().join("out/showcase")).expect("dossier");
    let (mut menu, mut settings) = (SettingsMenu::default(), wide());
    menu.toggle();
    for tab in 0..7 {
        for _ in 0..30 {
            menu.tour(Buttons::NONE, &mut settings);
        }
        let (image, _) = menu.canvas(&art, &settings).expect("ouvert");
        let height = (image.len() / 4 / 512) as u32;
        let path = repo_root().join(format!("out/showcase/menu_{tab}.png"));
        image::save_buffer(path, &image, 512, height, image::ColorType::Rgba8).expect("photo");
        menu.tour(Buttons::R, &mut settings);
    }
}

fn save(booth: &mut crate::Booth, flow: &Adventure, frame: Option<&HudFrame>, name: &str) {
    let image = booth.shoot(flow, frame);
    let (width, height) = (booth.target.width(), booth.target.height());
    let path = repo_root().join(format!("out/showcase/{name}.png"));
    image::save_buffer(path, &image, width, height, image::ColorType::Rgba8).expect("photo");
}
