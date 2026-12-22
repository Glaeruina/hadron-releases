//! Notre rastériseur sur les polygones du jeu, comparé à l'écran du jeu (EXP-038, palier 3 ;
//! relevé `tools/bizhawk-lua/raster_probe.lua`, 5 images du film des jambes Standard).
//!
//! Image : on donne à notre rastériseur exactement ce que la puce du jeu avait à dessiner (les
//! polygones de la table de melonDS, les registres du dessin, la mémoire vidéo des textures) et
//! on compare son image à la capture de l'écran suivant, pixel par pixel, en couleurs de la
//! puce (6 bits par canal). Une différence ne peut alors venir que du remplissage.
//!
//! La capture est l'écran final : la 3D y est mélangée avec la 2D (HUD : « P1 1000 »,
//! « START Back »…), absente d'ici. Ces pixels-là diffèrent forcément ; le test les compte avec
//! les autres et écrit les planches (jeu, nous, écarts) dans `target/tmp`. L'écran entier, 2D
//! comprise, se vérifie dans `screen2d_trace.rs` (EXP-040).
//!
//! Sans relevé, le test l'annonce et s'arrête.

use crate::common;

use common::{PROBE_ROOT, read_raster_probe, render_probe_frame};
use hadron_raster::render::Renderer;

#[test]
fn game_polygons_render_like_the_game_screen() {
    let root = PROBE_ROOT;
    let Some(frames) = read_raster_probe() else {
        eprintln!("traces/probe/raster_probe.log absent : test ignoré.");
        return;
    };
    let out_dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut renderer = Renderer::new();
    let (mut total, mut same_total) = (0usize, 0usize);
    for (&n, seen) in &frames {
        let Some((image, polygons)) = render_probe_frame(&mut renderer, n, seen) else {
            continue;
        };
        let ours = image.to_rgba8();

        // La capture de l'écran suivant (celui de ce relevé), écran du haut.
        let shot = format!("{root}leg_leg001_{}.png", n + 1);
        let game = image::open(&shot).expect("capture").to_rgba8().into_raw();
        let (mut same, mut lit, mut lit_same) = (0, 0, 0);
        // Les écarts sur nos pixels 3D, par ampleur (1, 2, 3 crans, plus) et par ligne.
        let mut by_size = [0usize; 4];
        let mut sheet = vec![0u8; 3 * 256 * 192 * 4];
        for i in 0..256 * 192 {
            let (g, o) = (&game[4 * i..4 * i + 3], &ours[4 * i..4 * i + 3]);
            let delta = (0..3)
                .map(|c| (g[c] >> 2).abs_diff(o[c] >> 2))
                .max()
                .unwrap();
            same += usize::from(delta == 0);
            if ours[4 * i + 3] != 0 {
                lit += 1;
                lit_same += usize::from(delta == 0);
                if delta > 0 {
                    by_size[usize::from(delta.min(4)) - 1] += 1;
                }
            }
            let (x, y) = (i % 256, i / 256);
            for (panel, px) in [
                [g[0], g[1], g[2]],
                [o[0], o[1], o[2]],
                if delta == 0 {
                    let grey = ((u16::from(g[0]) + u16::from(g[1]) + u16::from(g[2])) / 9) as u8;
                    [grey; 3]
                } else if ours[4 * i + 3] != 255 {
                    // Écart sur un pixel que notre 3D ne couvre pas entièrement (fond 2D,
                    // bord anticrénelé mélangé par la 2D) : en bleu.
                    [0, 0, 160]
                } else {
                    [(96 + u16::from(delta.min(16)) * 159 / 16) as u8, 0, 0]
                },
            ]
            .iter()
            .enumerate()
            {
                let j = 4 * (y * 768 + panel * 256 + x);
                sheet[j..j + 3].copy_from_slice(px);
                sheet[j + 3] = 255;
            }
        }
        let path = out_dir.join(format!("raster-{n}.png"));
        image::save_buffer(&path, &sheet, 768, 192, image::ExtendedColorType::Rgba8).unwrap();
        eprintln!(
            "image {n} : {} polygones ; {same} pixels sur 49 152 identiques à l'écran ({:.2} %) ; \
             sur nos {lit} pixels 3D : {lit_same} identiques, écarts de 1, 2, 3, 4+ crans : \
             {by_size:?} → {}",
            polygons,
            100.0 * same as f64 / 49_152.0,
            path.display()
        );
        total += 49_152;
        same_total += same;
    }
    assert!(total > 0, "aucune image relevée");
    eprintln!("{same_total} / {total} pixels identiques");
}

/// Diagnostic (M6-c0) : chaque image d'un relevé (`HADRON_PROBE_DIR`, `HADRON_PROBE_LOG`)
/// dessinée par notre rastériseur, le pixel `HADRON_PROBE_PIXEL=x,y` imprimé (couleur 6 bits,
/// alpha), sans rien exiger.
#[test]
#[ignore = "diagnostic"]
fn a_probe_pixel_diagnostic() {
    let Some(frames) = common::read_raster_probe() else {
        return;
    };
    let (x, y) = std::env::var("HADRON_PROBE_PIXEL")
        .ok()
        .and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((128, 96));
    let mut renderer = Renderer::new();
    for (&n, seen) in &frames {
        if let Some((image, count)) = render_probe_frame(&mut renderer, n, seen) {
            // `HADRON_PROBE_SAVE=dossier/` : l'image écrite (RGBA, 256 × 192).
            if let Ok(dir) = std::env::var("HADRON_PROBE_SAVE") {
                image::save_buffer(
                    format!("{dir}{n}.png"),
                    &image.to_rgba8(),
                    256,
                    192,
                    image::ColorType::Rgba8,
                )
                .expect("écriture");
            }
            let p = image.pixel(x, y);
            println!(
                "image {n} ({count} polygones) : ({x}, {y}) = rgb {:?} alpha {}",
                [p & 0x3F, (p >> 8) & 0x3F, (p >> 16) & 0x3F],
                p >> 24
            );
        }
    }
}
