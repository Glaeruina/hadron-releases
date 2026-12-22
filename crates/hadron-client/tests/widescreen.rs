//! EXP-077 (13.5, l'écran large) : ce qu'une caméra élargie au format 16:9 montre en combat.
//!
//! Image : on ouvre la fenêtre de la caméra sur les côtés, sans bouger la caméra, et on regarde
//! si le décor, les Robos et les tirs sont bien là aussi hors de l'image du jeu, ou si le jeu ne
//! dessinait que ce qu'il savait visible.
//!
//! Le film des jambes Standard (`leg_leg001`, celui de `software_frames`) rejoué deux fois : la
//! scène au format du jeu (4/3), et la même au format 16/9 (`SoftwareScene::set_aspect`). On
//! compte :
//! 1. au format du jeu, les objets envoyés à la puce dont aucun polygone ne survit à la découpe
//!    (hors de l'image) : si le jeu les envoie quand même, il ne trie pas ce qu'il dessine ;
//! 2. au format 16/9, les polygones en plus, et les objets qui n'apparaissent qu'au large.
//!
//! Et on photographie quelques pas dans les deux formats (`out/experiences/exp077/`, jamais
//! versionné), le large étiré à sa largeur vraie (342 pixels) pour être regardé.
//!
//! `--nocapture` montre le rapport. Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_client::software::DrawList;
use hadron_difftest::{Film, Start};
use hadron_fx::Fx32;

use crate::files::{repo_root, rom};

const FILM: &str = "traces/shots/leg_leg001.log";
/// Les largeurs essayées, en pixels DS sur 192 : 342 (≈ 16:9 ; l'image 4:3 pile au centre, 43
/// pixels de chaque côté) et 380 (la disposition « Bande » du HUD, 13.5 : 380 × 214 = 16:9 avec
/// sa bande de 22 pixels ; 62 pixels de chaque côté).
const WIDTHS: [u32; 2] = [342, 380];
/// Le format d'une largeur, en virgule fixe 20.12.
fn aspect(width: u32) -> Fx32 {
    Fx32::from_raw(4096 * width as i32 / 192)
}
/// Les pas photographiés.
const SHOTS: [usize; 4] = [10, 60, 120, 170];

/// Le nom d'un objet, sans ce qui change d'un pas à l'autre (le premier mot de l'étiquette).
fn who(label: &str) -> String {
    label
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Les objets d'une liste (par leur nom) qui ont au moins un polygone, et ceux qui ont été envoyés
/// à la puce sans qu'aucun de leurs polygones ne survive à la découpe.
fn census(list: &DrawList) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let (mut shown, mut gone) = (BTreeMap::new(), BTreeMap::new());
    for block in &list.blocks {
        let map = if block.range.is_empty() && !block.sent.is_empty() {
            &mut gone
        } else if !block.range.is_empty() {
            &mut shown
        } else {
            continue;
        };
        *map.entry(who(&block.label)).or_insert(0) += 1;
    }
    (shown, gone)
}

/// L'image `rgba` (256 × 192) étirée à `width` pixels de large, au plus proche.
fn stretch(rgba: &[u8], width: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * 192 * 4);
    for y in 0..192 {
        for x in 0..width {
            let at = 4 * (y * 256 + x * 256 / width);
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    out
}

/// Ce qu'un film montre dans les deux formats.
struct Report {
    steps: usize,
    polys: [usize; 2],
    gone: BTreeMap<String, usize>,
    only_wide: BTreeMap<String, usize>,
    /// Le rejeu élargi : ses polygones, ses objets qui ont autant de polygones qu'avec la vraie
    /// projection large, et les objets.
    widened: [usize; 3],
}

/// Le film `film_path` de l'arène `arena` rejoué dans les deux formats (le jeu et `width` pixels
/// de large ; réglages du rejeu d'`arena_frames`) ; la planche dans
/// `out/experiences/exp077/<arena>_<width>.png`. `None` sans relevé.
fn replay(arena: &str, film_path: &str, width: u32) -> Option<Report> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join(film_path)) else {
        eprintln!("{film_path} absent : {arena} sauté.");
        return None;
    };
    let film = Film::parse(&text).expect("film lisible");
    let setup = Setup {
        arena: arena.to_owned(),
        ..Setup::default()
    };
    let scene = || {
        let mut scene = load_fight(rom, &setup)
            .expect("combat")
            .software
            .expect("scène");
        scene.set_training();
        scene
    };
    let (mut normal, mut wide) = (scene(), scene());
    wide.set_aspect(aspect(width));
    let hadron_client::setup::Fight {
        mut actors,
        arena: stage,
        params,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut training = film_training(&film, &params)
        .with_terrain(stage.terrain.clone())
        .with_arena(stage.motion.clone())
        .with_poser(stage.poser.clone());
    training.camera_params = params.venue.camera_params();
    training.rear_view = !params.venue.street;
    if let Ok(Some(start)) = Start::find(&text) {
        start.apply(&mut training);
    }

    let mut report = Report {
        steps: 0,
        polys: [0, 0],
        gone: BTreeMap::new(),
        only_wide: BTreeMap::new(),
        widened: [0, 0, 0],
    };
    let total = film.steps.len();
    let shots = SHOTS.map(|k| k * total / 187);
    let mut sheet: Vec<Vec<u8>> = Vec::new();
    let mut next = 0;
    while next < total {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        let (a, b) = (normal.draw_list(&training), wide.draw_list(&training));
        // Le carnet de la puce rejoué au large (`DrawList::widened`, le chemin du client) contre
        // la scène dessinée avec la projection large : les mêmes polygones.
        let replayed = a.widened(256.0 / f64::from(width));
        report.widened[0] += replayed.polygons.len();
        // Objet par objet (les deux listes ont les mêmes blocs, dans l'ordre d'envoi) : un polygone
        // de plus ou de moins ne décale pas les suivants.
        report.widened[1] += (replayed.blocks.iter())
            .zip(&b.blocks)
            .filter(|(r, w)| r.range.len() == w.range.len())
            .count();
        report.widened[2] += b.blocks.len();
        report.polys[0] += a.polygons.len();
        report.polys[1] += b.polygons.len();
        let ((shown_a, gone_a), (shown_b, _)) = (census(&a), census(&b));
        for (name, n) in gone_a {
            *report.gone.entry(name).or_default() += n;
        }
        for name in shown_b.keys().filter(|k| !shown_a.contains_key(*k)) {
            *report.only_wide.entry(name.clone()).or_default() += 1;
        }
        if shots.contains(&report.steps) {
            let left = normal.render(&a).to_rgba8();
            let w = width as usize;
            let right = stretch(&wide.render(&b).to_rgba8(), w);
            // Une rangée : le jeu (256), 8 pixels gris, le large.
            let mut row = Vec::with_capacity((256 + 8 + w) * 192 * 4);
            for y in 0..192 {
                row.extend_from_slice(&left[y * 1024..(y + 1) * 1024]);
                row.extend(std::iter::repeat_n([64, 64, 64, 255], 8).flatten());
                row.extend_from_slice(&right[y * w * 4..(y + 1) * w * 4]);
            }
            sheet.push(row);
        }
        report.steps += 1;
        next += 1;
    }
    let dir = root.join("out/experiences/exp077");
    std::fs::create_dir_all(&dir).expect("dossier");
    let rows = sheet.len() as u32;
    image::save_buffer(
        dir.join(format!("{arena}_{width}.png")),
        &sheet.concat(),
        256 + 8 + width,
        192 * rows,
        image::ColorType::Rgba8,
    )
    .expect("planche");
    Some(report)
}

#[test]
fn what_a_wider_view_shows() {
    for (arena, film) in [
        ("stage018", FILM.to_owned()),
        (
            "stage030",
            "traces/shots/leg_leg001_stage030.log".to_owned(),
        ),
        (
            "stage009",
            "traces/shots/leg_leg001_stage009.log".to_owned(),
        ),
        (
            "stage027",
            "traces/shots/leg_leg001_stage027.log".to_owned(),
        ),
        (
            "stage033",
            "traces/shots/leg_leg001_stage033.log".to_owned(),
        ),
    ] {
        for width in WIDTHS {
            let Some(r) = replay(arena, &film, width) else {
                continue;
            };
            let [a, b] = r.polys;
            let more = (b as f64 / a.max(1) as f64 - 1.0) * 100.0;
            eprintln!(
                "{arena} à {width} : {} pas ; polygones {a} → {b} au large (+{more:.1} %)",
                r.steps
            );
            eprintln!(
                "  envoyés hors de l'image du jeu (objet : fois) : {:?}",
                r.gone
            );
            eprintln!(
                "  montrés seulement au large (objet : pas) : {:?}",
                r.only_wide
            );
            let [replayed, same, objects] = r.widened;
            eprintln!(
                "  rejeu élargi : {replayed} polygones ; {same} objets sur {objects} comme au large"
            );
            assert!(b >= a, "{arena} : le large montre moins ?");
            // L'arrondi de x × 256 / 342 bascule quelques faces presque de profil.
            assert!(
                replayed.abs_diff(b) * 1000 <= b,
                "{arena} : {replayed} contre {b} polygones"
            );
            assert!(
                same * 100 >= objects * 99,
                "{arena} : {same} / {objects} objets pareils"
            );
        }
    }
}

/// Le recul de la caméra en combat (13.5, amélioration PC) : les mêmes films rejoués avec la
/// caméra à 100, 125 et 150 % de sa distance, photographiés côte à côte
/// (`out/experiences/camera_pull/<arène>.png`) pour voir ce que le recul montre (les murs, le
/// décor, la limite de distance du dessin) ; les polygones dessinés comptés. `--nocapture` montre
/// le rapport. Sans ROM ou sans relevé, le test l'annonce et s'arrête.
#[test]
fn what_a_pulled_camera_shows() {
    const PULLS: [u16; 3] = [100, 125, 150];
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    for (arena, film_path) in [
        ("stage018", FILM.to_owned()),
        (
            "stage030",
            "traces/shots/leg_leg001_stage030.log".to_owned(),
        ),
        (
            "stage009",
            "traces/shots/leg_leg001_stage009.log".to_owned(),
        ),
        (
            "stage027",
            "traces/shots/leg_leg001_stage027.log".to_owned(),
        ),
        (
            "stage033",
            "traces/shots/leg_leg001_stage033.log".to_owned(),
        ),
    ] {
        let Ok(text) = std::fs::read_to_string(root.join(&film_path)) else {
            eprintln!("{film_path} absent : {arena} sauté.");
            continue;
        };
        let film = Film::parse(&text).expect("film lisible");
        let setup = Setup {
            arena: arena.to_owned(),
            ..Setup::default()
        };
        let mut scene = load_fight(rom, &setup)
            .expect("combat")
            .software
            .expect("scène");
        scene.set_training();
        let hadron_client::setup::Fight {
            mut actors,
            arena: stage,
            params,
            ..
        } = load_fight(rom, &setup).expect("combat");
        let mut training = film_training(&film, &params)
            .with_terrain(stage.terrain.clone())
            .with_arena(stage.motion.clone())
            .with_poser(stage.poser.clone());
        training.camera_params = params.venue.camera_params();
        training.rear_view = !params.venue.street;
        if let Ok(Some(start)) = Start::find(&text) {
            start.apply(&mut training);
        }
        let total = film.steps.len();
        let shots = SHOTS.map(|k| k * total / 187);
        let mut polys = [0usize; 3];
        let mut sheet: Vec<Vec<u8>> = Vec::new();
        let (mut next, mut step) = (0, 0);
        while next < total {
            let enemy_before = training.target;
            let played = film.play_tick(next, &mut training);
            hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
            if !played {
                continue;
            }
            let mut row: Vec<Vec<u8>> = Vec::new();
            for (k, pull) in PULLS.into_iter().enumerate() {
                hadron_client::software::set_camera_pull(pull);
                let list = scene.draw_list(&training);
                polys[k] += list.polygons.len();
                if shots.contains(&step) {
                    row.push(scene.render(&list).to_rgba8());
                }
            }
            hadron_client::software::set_camera_pull(100);
            if !row.is_empty() {
                // Une rangée : les trois reculs, 8 pixels gris entre eux.
                let mut line = Vec::new();
                for y in 0..192 {
                    for (k, image) in row.iter().enumerate() {
                        if k > 0 {
                            line.extend(std::iter::repeat_n([64u8, 64, 64, 255], 8).flatten());
                        }
                        line.extend_from_slice(&image[y * 1024..(y + 1) * 1024]);
                    }
                }
                sheet.push(line);
            }
            step += 1;
            next += 1;
        }
        let dir = root.join("out/experiences/camera_pull");
        std::fs::create_dir_all(&dir).expect("dossier");
        let rows = sheet.len() as u32;
        image::save_buffer(
            dir.join(format!("{arena}.png")),
            &sheet.concat(),
            3 * 256 + 2 * 8,
            192 * rows,
            image::ColorType::Rgba8,
        )
        .expect("planche");
        eprintln!("{arena} : {step} pas ; polygones à 100 / 125 / 150 % : {polys:?}");
        // Reculée, la caméra voit plus d'arène (témoin : l'œil reculé par rapport au point visé
        // du jeu, à une unité devant lui, ne changeait presque rien).
        assert!(
            polys[0] < polys[1] && polys[1] < polys[2],
            "{arena} : {polys:?}"
        );
    }
}

/// Les étiquettes P1/P2 réduites (13.5, réglage `label_size`) : le film des jambes rejoué par deux
/// scènes, l'une avec les étiquettes du jeu (100 %), l'autre réduites (70 % : ôtées de l'écran du
/// haut, dessinées seules pour la feuille du HUD). À chaque pas : hors des étiquettes, les deux
/// écrans du haut sont les mêmes ; dans les rectangles des étiquettes, l'écran à 70 % ne les a
/// plus ; et les pixels des étiquettes découpées sont ceux de l'écran du jeu à leur place (sauf
/// sous un grand texte, collé devant elles). Sans ROM ou sans relevé, le test l'annonce et s'arrête.
#[test]
fn the_shrunk_labels_are_the_game_labels() {
    use hadron_client::software::set_label_size;
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let film = Film::parse(&text).expect("film lisible");
    let setup = Setup::default();
    let scene = || {
        let mut scene = load_fight(rom, &setup)
            .expect("combat")
            .software
            .expect("scène");
        scene.set_training();
        scene
    };
    let (mut game, mut shrunk) = (scene(), scene());
    let hadron_client::setup::Fight {
        mut actors,
        arena: stage,
        params,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut training = film_training(&film, &params)
        .with_terrain(stage.terrain.clone())
        .with_arena(stage.motion.clone())
        .with_poser(stage.poser.clone());
    training.camera_params = params.venue.camera_params();
    training.rear_view = !params.venue.street;
    if let Ok(Some(start)) = Start::find(&text) {
        start.apply(&mut training);
    }
    let (mut steps, mut labels, mut same, mut checked) = (0, 0, 0usize, 0usize);
    let mut left_over = 0usize;
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        next += 1;
        set_label_size(100);
        let top_game = game.frame(&training);
        set_label_size(70);
        let top_shrunk = shrunk.frame(&training);
        set_label_size(100);
        let images = shrunk.hud().map(|v| v.labels).unwrap_or_default();
        // Les rectangles des étiquettes.
        let inside = |x: usize, y: usize| {
            images.iter().any(|l| {
                (l.left..l.left + l.w as i32).contains(&(x as i32))
                    && (l.top..l.top + l.h as i32).contains(&(y as i32))
            })
        };
        let pixel = |image: &[u8], x: usize, y: usize| image[4 * (y * 256 + x)..][..3].to_vec();
        for y in 0..192 {
            for x in 0..256 {
                if !inside(x, y) {
                    assert_eq!(
                        pixel(&top_game, x, y),
                        pixel(&top_shrunk, x, y),
                        "pas {steps} : ({x}, {y}) hors des étiquettes"
                    );
                }
            }
        }
        for l in &images {
            assert!(l.bright == 0, "pas {steps} : un fondu (le film n'en a pas)");
            for (i, c) in l.px.iter().enumerate() {
                let Some(c) = c else { continue };
                let (x, y) = (
                    (l.left + (i % l.w) as i32) as usize,
                    (l.top + (i / l.w) as i32) as usize,
                );
                checked += 1;
                if pixel(&top_game, x, y) == c.to_vec() {
                    same += 1;
                }
                // L'étiquette n'est plus dans l'écran réduit (sauf la couleur de dessous, rare).
                if pixel(&top_shrunk, x, y) == c.to_vec() {
                    left_over += 1;
                }
            }
        }
        // Une photo (pas 110) : l'écran à 70 % agrandi ×4 au milieu de l'image large, la feuille
        // du HUD (colonne, étiquettes à 70 %) posée dessus : `out/hud_wide/labels70.png`.
        if steps == 110 {
            let art = hadron_client::hud_wide::HudArt::load(rom).expect("images du HUD");
            let settings = hadron_client::enhancements::Enhancements {
                resolution: 4,
                widescreen: true,
                hud: hadron_client::hud_wide::HudStyle::Column,
                label_size: 70,
                ..Default::default()
            };
            let v = shrunk.hud().expect("chiffres du HUD");
            let frame = hadron_client::hud_wide::HudPainter::default()
                .frame(&settings, &v, &art, 0)
                .expect("feuille");
            let (w, h) = (frame.width as usize, frame.height as usize);
            let [rx, ry, rw, _] = frame.region.map(|n| n as usize);
            let mut photo = vec![0u8; 4 * w * h];
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x / 4, y / 4);
                    let under = if (43..299).contains(&dx) {
                        pixel(&top_shrunk, dx - 43, dy)
                    } else {
                        vec![0, 0, 0]
                    };
                    let inside =
                        (rx..rx + rw).contains(&x) && y >= ry && y - ry < frame.region[3] as usize;
                    let over = inside.then(|| &frame.rgba[4 * ((y - ry) * rw + (x - rx))..][..4]);
                    let out = match over {
                        Some(o) => {
                            let a = u32::from(o[3]);
                            [0, 1, 2].map(|i| {
                                ((u32::from(o[i]) * a + u32::from(under[i]) * (255 - a)) / 255)
                                    as u8
                            })
                        }
                        None => [under[0], under[1], under[2]],
                    };
                    photo[4 * (y * w + x)..][..4].copy_from_slice(&[out[0], out[1], out[2], 255]);
                }
            }
            let dir = root.join("out/hud_wide");
            std::fs::create_dir_all(&dir).expect("dossier");
            image::save_buffer(
                dir.join("labels70.png"),
                &photo,
                w as u32,
                h as u32,
                image::ColorType::Rgba8,
            )
            .expect("photo");
        }
        labels += images.len();
        steps += 1;
    }
    eprintln!(
        "{steps} pas, {labels} étiquettes ; pixels des étiquettes découpées pareils à l'écran du jeu : {same} / {checked} ; de la même couleur dans l'écran à 70 % : {left_over}"
    );
    assert!(
        left_over * 100 <= checked,
        "étiquettes restées : {left_over} / {checked}"
    );
    assert!(labels >= steps, "des étiquettes à chaque pas");
    assert!(same * 100 >= checked * 98, "{same} / {checked}");
}

/// Le HUD masqué (13.5, réglage `hud_hidden`) : le film des jambes rejoué par deux scènes ;
/// celle du jeu a des sprites dans l'OAM du haut à chaque pas (les étiquettes, « START Back »),
/// la masquée n'en a aucun ; et elle rend tout de même des chiffres du HUD (une feuille vide : la
/// fenêtre montre le haut seul). Sans ROM ou sans relevé, le test l'annonce et s'arrête.
#[test]
fn the_hidden_hud_shows_no_sprite() {
    use hadron_client::software::set_hud_hidden;
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let film = Film::parse(&text).expect("film lisible");
    let setup = Setup::default();
    let scene = || {
        let mut scene = load_fight(rom, &setup)
            .expect("combat")
            .software
            .expect("scène");
        scene.set_training();
        scene
    };
    let (mut game, mut hidden) = (scene(), scene());
    let hadron_client::setup::Fight {
        mut actors,
        arena: stage,
        params,
        ..
    } = load_fight(rom, &setup).expect("combat");
    let mut training = film_training(&film, &params)
        .with_terrain(stage.terrain.clone())
        .with_arena(stage.motion.clone())
        .with_poser(stage.poser.clone());
    training.camera_params = params.venue.camera_params();
    training.rear_view = !params.venue.street;
    if let Ok(Some(start)) = Start::find(&text) {
        start.apply(&mut training);
    }
    // Les sprites posés dans une OAM (une case libre vaut `HIDDEN` : y = 192, sous l'écran).
    let visible = |oam: &hadron_client::hud2d::Oam| {
        (oam.entries.iter())
            .filter(|e| e[0] != hadron_client::hud2d::HIDDEN)
            .count()
    };
    let (mut steps, mut next) = (0, 0);
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        next += 1;
        set_hud_hidden(false);
        game.frame(&training);
        set_hud_hidden(true);
        hidden.frame(&training);
        let values = hidden.hud();
        set_hud_hidden(false);
        assert!(
            visible(game.top_oam().expect("OAM")) > 0,
            "pas {steps} : le jeu"
        );
        assert_eq!(
            visible(hidden.top_oam().expect("OAM")),
            0,
            "pas {steps} : masqué"
        );
        assert!(
            values.is_some_and(|v| v.labels.is_empty()),
            "pas {steps} : des chiffres, sans étiquettes"
        );
        steps += 1;
    }
    eprintln!("{steps} pas sans un sprite du HUD");
    assert!(steps > 100);
}
