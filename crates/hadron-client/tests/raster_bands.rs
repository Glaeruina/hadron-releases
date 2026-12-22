//! Le rastériseur en bandes parallèles (13.5, optimisation) : la même image qu'un seul fil,
//! octet pour octet, image après image.
//!
//! Image : deux peintres reçoivent les mêmes listes de polygones, l'un seul, l'autre aidé de
//! trois aides qui peignent chacune une bande de l'écran. Ils se gardent d'une image à l'autre
//! (le pochoir des ombres et le tampon de dessous survivent entre les images) : chaque image
//! doit être la même, et le découpage doit avoir eu lieu sur l'essentiel du film.
//!
//! Le film des jambes Standard (celui de `software_frames`) ; la démo de combat n° 1, avec ses
//! ombres et sa caméra qui tourne (lent).

use std::time::{Duration, Instant};

use hadron_assets::VideoMemory;
use hadron_client::adventure_flow::{Adventure, Step, SystemAssets, TitleAssets};
use hadron_client::demo_scene::DemoAssets;
use hadron_client::map_scene::MapScene;
use hadron_client::software::{DrawList, render_list};
use hadron_raster::render::Renderer;

use crate::files::rom;

/// Peint `lists` (chacune avec sa mémoire vidéo) sur un seul fil et en quatre bandes ; rend le
/// nombre d'images et celui des images peintes en bandes, et montre le temps de chacun.
fn same_images<'a>(lists: impl Iterator<Item = (&'a DrawList, &'a VideoMemory)>) -> (usize, usize) {
    let (mut one, mut four) = (Renderer::new(), Renderer::new());
    one.bands = 1;
    let (mut frames, mut split) = (0, 0);
    let (mut t_one, mut t_four) = (Duration::ZERO, Duration::ZERO);
    for (k, (list, vram)) in lists.enumerate() {
        let t = Instant::now();
        let a = render_list(&mut one, vram, list);
        t_one += t.elapsed();
        let t = Instant::now();
        let b = render_list(&mut four, vram, list);
        t_four += t.elapsed();
        assert_eq!(one.last_bands, 1);
        split += usize::from(four.last_bands > 1);
        assert!(
            a == b,
            "image {k} : les bandes ne donnent pas la même image"
        );
        frames += 1;
    }
    let per = |t: Duration| t.as_secs_f64() * 1000.0 / frames.max(1) as f64;
    eprintln!(
        "rastériseur : {:.2} ms par image sur un fil, {:.2} ms en bandes",
        per(t_one),
        per(t_four)
    );
    (frames, split)
}

#[test]
fn bands_paint_the_leg_film_like_one_thread() {
    let Some((scene, lists, ..)) = crate::polygon_list::film_lists() else {
        return;
    };
    let (frames, split) = same_images(lists.iter().map(|l| (l, scene.vram())));
    eprintln!("film des jambes : {frames} images identiques, {split} peintes en bandes");
    assert!(
        split * 10 > frames * 9,
        "le découpage n'a presque pas eu lieu"
    );
}

#[test]
#[ignore = "lent (≈ 30 s) : --include-ignored à la clôture d'une étape"]
fn bands_paint_the_combat_demo_like_one_thread() {
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("images de System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_title(TitleAssets::load(rom).expect("écran-titre"))
    .with_demos(DemoAssets::load_all(rom).expect("démos"));
    flow.enhancements.frame_rate = 60;
    while flow.step != Step::Demo {
        flow.tour(0, flow.frames_per_tour());
    }
    let mut lists = Vec::new();
    while flow.step == Step::Demo && lists.len() < 800 {
        flow.tour(0, flow.frames_per_tour());
        if let Some(r) = &flow.screens_hd(false).1[0] {
            lists.push((r.scene.list.clone(), r.scene.vram.clone()));
        }
    }
    let (frames, split) = same_images(lists.iter().map(|(l, v)| (l, &**v)));
    eprintln!("démo de combat : {frames} images identiques, {split} peintes en bandes");
    assert!(frames >= 800);
    assert!(
        split * 10 > frames * 9,
        "le découpage n'a presque pas eu lieu"
    );
}
