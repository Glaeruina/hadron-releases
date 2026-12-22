//! Les images intermédiaires (13.5) sur la démo de combat n° 1 : ni l'ombre ni les Robos ne
//! disparaissent entre deux tours.
//!
//! Image : on rejoue la démo (la caméra y tourne, les Robos font des demi-tours) ; entre chaque
//! paire de tours, on peint la 3D glissée à ¼, ½ et ¾, et on mesure la surface peinte par les
//! ombres, puis par les Robos (la 3D avec, moins la 3D sans). Elle ne doit jamais tomber sous la
//! moitié de la plus petite des deux pages du jeu (800 tours : les paires fautives d’avant la
//! correction, 258, 492, 676, 677 et 768, y sont). Deux défauts trouvés ainsi (signalés par le
//! développeur, au-dessus de 30 images par seconde) : les coins glissés après la caméra
//! décollaient l'ombre du sol, et un demi-tour réduisait l'ombre (et un Robo) à un point.
//!
//! Sans ROM ni sauvegarde relevée, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets, TitleAssets};
use hadron_client::demo_scene::DemoAssets;
use hadron_client::map_scene::MapScene;
use hadron_client::software::{DrawList, render_list};
use hadron_raster::render::Renderer;

use crate::files::rom;

fn flow() -> Option<Adventure> {
    let rom = rom()?;
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return None;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    Some(
        Adventure::new(
            MapScene::new(town, &saved),
            save.system.clone().expect("bloc système"),
            SystemAssets::load(rom).expect("images de System"),
        )
        .with_game(save.game.clone().expect("partie").to_bytes())
        .with_title(TitleAssets::load(rom).expect("écran-titre"))
        .with_demos(DemoAssets::load_all(rom).expect("démos")),
    )
}

#[test]
#[ignore = "lent (≈ 110 s) : --include-ignored à la clôture d'une étape"]
fn shadows_and_robos_stay_between_two_tours() {
    let Some(mut f) = flow() else { return };
    f.enhancements.frame_rate = 60;
    while f.step != Step::Demo {
        f.tour(0, f.frames_per_tour());
    }
    let mut lists = Vec::new();
    while f.step == Step::Demo && lists.len() < 800 {
        f.tour(0, f.frames_per_tour());
        if let Some(r) = &f.screens_hd(false).1[0] {
            lists.push((r.scene.list.clone(), r.scene.vram.clone()));
        }
    }
    assert!(
        lists.len() >= 800,
        "démo trop courte : {} tours",
        lists.len()
    );
    let mut renderer = Renderer::new();
    // La surface peinte par les polygones que `drop` désigne (ombres, ou Robos).
    let mut area = |l: &DrawList, vram, robos: bool| {
        let mut keep = vec![true; l.polygons.len()];
        for b in &l.blocks {
            let shadow = b.label.contains("SHADOW");
            let robo = !b.label.starts_with("arène") && !shadow;
            if (robos && robo) || (!robos && shadow) {
                b.range.clone().for_each(|i| keep[i] = false);
            }
        }
        let mut bare = l.clone();
        let mut k = keep.iter();
        bare.polygons
            .retain(|_| *k.next().expect("un drapeau par polygone"));
        let with = render_list(&mut renderer, vram, l);
        let without = render_list(&mut renderer, vram, &bare);
        let pixels = with.pixels.iter().zip(&without.pixels);
        pixels.filter(|(a, b)| a != b).count()
    };
    let mut lost = Vec::new();
    for (i, w) in lists.windows(2).enumerate() {
        let ((a, vram), (b, _)) = (&w[0], &w[1]);
        for robos in [false, true] {
            let low = area(a, vram, robos).min(area(b, vram, robos));
            for t in [0.25f32, 0.5, 0.75] {
                let m = area(&a.between(b, t), vram, robos);
                if m * 2 < low {
                    lost.push((i, t, robos, m, low));
                }
            }
        }
    }
    eprintln!(
        "{} tours ; pages qui perdent une ombre ou un Robo : {lost:?}",
        lists.len()
    );
    assert!(lost.is_empty(), "ombre ou Robo perdu entre deux tours");
}
