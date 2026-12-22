//! Le dessinateur haute définition (`hadron_client::hd`, 13.5, B1) contre le rastériseur : la
//! même liste de polygones, dessinée par les deux.
//!
//! Image : on rejoue le film des jambes Standard (celui de `software_frames` et d'EXP-075) ; à
//! quelques pas, le rastériseur peint l'image de la DS, et la carte graphique peint la même
//! liste (a) à l'échelle ×1 sans anticrénelage : elle doit être presque la même (pas au pixel
//! près : la carte remplit les triangles à sa façon, ADR-0012) ; (b) à l'échelle ×4 avec
//! l'anticrénelage ×4 : des planches PNG à regarder (`CARGO_TARGET_TMPDIR/hd_*.png`).
//!
//! Sans ROM, sans relevé ou sans carte graphique, le test l'annonce et s'arrête.

use hadron_assets::Venue;
use hadron_client::film::film_training;
use hadron_client::hd::{HdCompositor, HdRenderer};
use hadron_client::setup::{Setup, load_fight};
use hadron_client::software::{DISP3DCNT, SoftwareScene};
use hadron_difftest::Film;

use crate::files::{repo_root, rom};

const FILM: &str = "traces/shots/leg_leg001.log";
/// Les pas photographiés.
const STEPS: [usize; 4] = [20, 60, 110, 170];

/// Les pixels RGBA de l'image `texture` (relue de la carte graphique).
pub fn read(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<u8> {
    let (w, h) = (texture.width(), texture.height());
    // Des lignes complétées jusqu'au multiple que la carte exige (342 pixels au large : non).
    let row = w * 4;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(padded * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("lecture"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("attente");
    let bytes = readback
        .slice(..)
        .get_mapped_range()
        .expect("tampon")
        .to_vec();
    (bytes.chunks(padded as usize))
        .flat_map(|line| line[..row as usize].to_vec())
        .collect()
}

/// L'image posée sur un fond gris (la 3D seule : alpha 0 où rien n'est dessiné), pour la voir.
/// `premultiplied` : les couleurs de la carte graphique le sont déjà.
fn on_gray(pixels: &[u8], premultiplied: bool) -> Vec<u8> {
    pixels
        .chunks(4)
        .flat_map(|p| {
            let a = u32::from(p[3]);
            let mut out = [0u8, 0, 0, 255];
            for i in 0..3 {
                let c = u32::from(p[i]);
                let c = if premultiplied { c } else { c * a / 255 };
                out[i] = (c + 96 * (255 - a) / 255) as u8;
            }
            out
        })
        .collect()
}

#[test]
fn the_hd_painter_draws_the_same_list_as_the_rasterizer() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);

    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());

    let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (mut next, mut step) = (0, 0);
    let (mut close, mut compared, mut coverage) = (0usize, 0usize, 0usize);
    let mut sharpness = [0u64; 2];
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        next += 1;
        step += 1;
        if !STEPS.contains(&step) {
            continue;
        }
        let list = scene.draw_list(&training);
        let ours = scene.render(&list).to_rgba8();
        let vram = std::sync::Arc::new(scene.vram().clone());
        let mut shoot = |scale, samples, smooth| {
            hd.smooth_textures = smooth;
            let mut encoder = device.create_command_encoder(&Default::default());
            let texture = hd
                .render(
                    &device,
                    &queue,
                    &mut encoder,
                    &list,
                    &vram,
                    DISP3DCNT,
                    256,
                    scale,
                    samples,
                )
                .clone();
            queue.submit([encoder.finish()]);
            read(&device, &queue, &texture)
        };
        let one = shoot(1, 1, false);
        let four = shoot(4, 4, false);
        // Les textures lissées : la même image, aussi claire et aussi couverte, moins tranchée.
        // (Jusqu'à 1,8 sur 255 plus claire, mesuré le 2026-12-16 : sans les arrondis vers le bas de
        // la puce, qui feraient des marches dans ses dégradés.)
        let soft = shoot(4, 4, true);
        for (total, pixels) in sharpness.iter_mut().zip([&four, &soft]) {
            let jump = |i: usize| u64::from(pixels[i].abs_diff(pixels[i + 4])).pow(2);
            *total += (0..pixels.len() - 4).map(jump).sum::<u64>();
        }
        for c in 0..4 {
            let mean = |pixels: &[u8]| {
                let sum: u64 = pixels
                    .iter()
                    .skip(c)
                    .step_by(4)
                    .map(|&v| u64::from(v))
                    .sum();
                sum as f64 / (pixels.len() / 4) as f64
            };
            let (a, b) = (mean(&four), mean(&soft));
            assert!(
                (a - b).abs() < 3.0,
                "pas {step}, canal {c} : {a:.2} contre {b:.2}"
            );
        }
        // (a) ×1 contre le rastériseur : sur les pixels opaques du rastériseur, la même
        // couleur à 8 près (sur 255) ; et les pixels que l'un couvre et l'autre non.
        let (mut c, mut n, mut cov) = (0, 0, 0);
        for (r, g) in ours.chunks(4).zip(one.chunks(4)) {
            if (r[3] == 0) != (g[3] == 0) {
                cov += 1;
            }
            if r[3] == 255 {
                n += 1;
                if g[3] == 255 && (0..3).all(|i| r[i].abs_diff(g[i]) <= 8) {
                    c += 1;
                }
            }
        }
        eprintln!(
            "pas {step} : {} polygones ; ×1 proches {c} / {n} ({:.1} %), couverture différente {cov}",
            list.polygons.len(),
            100.0 * c as f64 / n.max(1) as f64
        );
        (close, compared, coverage) = (close + c, compared + n, coverage + cov);
        for (name, pixels, w, h, pm) in [
            ("raster", &ours, 256, 192, false),
            ("x1", &one, 256, 192, true),
            ("x4", &four, 1024, 768, true),
            ("x4_lisse", &soft, 1024, 768, true),
        ] {
            let path = out.join(format!("hd_{step:03}_{name}.png"));
            image::save_buffer(&path, &on_gray(pixels, pm), w, h, image::ColorType::Rgba8)
                .expect("planche");
        }
    }
    eprintln!("planches : {}", out.display());
    let share = close as f64 / compared.max(1) as f64;
    eprintln!(
        "en tout : ×1 proches {:.1} %, couverture différente {coverage} pixels",
        100.0 * share
    );
    assert!(compared > 0, "aucun pas photographié");
    eprintln!("netteté, franche puis lissée : {sharpness:?}");
    assert!(sharpness[1] * 10 < sharpness[0] * 9, "rien de lissé");
    // Mesuré le 2026-12-13 : 77,4 % proches, 629 pixels de couverture différente sur quatre
    // images. Les écarts : la carte lit les texels au centre du pixel, la puce à son coin (les
    // lignes fines du sol glissent d'un pixel), et remplit les bords à sa façon.
    assert!(
        share > 0.70,
        "×1 trop loin du rastériseur : {:.1} %",
        100.0 * share
    );
    assert!(
        coverage < 4 * 256 * 192 / 100,
        "couverture : {coverage} pixels"
    );
}

/// B2 : l'écran entier assemblé. Au pas photographié, la scène rend ses deux écrans et leurs
/// recettes (`two_screens_hd`) ; la carte graphique redessine la 3D et l'assemble avec la 2D.
/// À ×1, l'écran assemblé est la photo au pixel près hors de la 3D, et proche en tout ;
/// la 3D doit y être reconnue comme la couche visible sur une bonne part de l'écran. Planches
/// ×4 : `hd_screen_*.png`.
#[test]
fn the_hd_screen_is_the_photo_with_a_finer_3d() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);
    let mut compositor = HdCompositor::new(&device, wgpu::TextureFormat::Rgba8Unorm);

    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (mut next, mut step, mut checked) = (0, 0, 0);
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        next += 1;
        step += 1;
        if !STEPS.contains(&step) {
            continue;
        }
        let list = scene.draw_list(&training);
        let (screens, recipes) = scene.two_screens_hd(&list, &training, &training, None);
        let (photo, recipe) = (&screens[1].0, recipes[1].as_ref().expect("recette du haut"));
        assert_eq!(photo, &recipe.composite, "la photo est celle de la recette");
        // Les images intermédiaires en qualité DS : la 3D de la recette repeinte par le
        // rastériseur et reposée sur la 2D redonne la photo (les pixels 3D translucides, fondus
        // sans lire `BLDCNT`, comptés à part).
        let image = scene.render(&recipe.scene.list);
        let again = hadron_client::hd::compose_ds(recipe, photo, &image);
        let off = (again.chunks(4).zip(photo.chunks(4)))
            .filter(|(a, b)| a != b)
            .count();
        let translucent = (image.pixels.iter().zip(recipe.behind.chunks(4)))
            .filter(|(p, m)| m[3] == 255 && !matches!((**p >> 24) & 0x1F, 0 | 31))
            .count();
        eprintln!(
            "pas {step} : qualité DS recomposée, {off} pixels autres ({translucent} translucides)"
        );
        assert!(
            off <= translucent,
            "qualité DS : l'écran recomposé n'est pas la photo"
        );
        let shown3d = recipe.behind.chunks(4).filter(|p| p[3] == 255).count();
        let mut shoot = |scale, samples| {
            let mut encoder = device.create_command_encoder(&Default::default());
            let s = &recipe.scene;
            let texture = hd
                .render(
                    &device,
                    &queue,
                    &mut encoder,
                    &s.list,
                    &s.vram,
                    s.disp3dcnt,
                    256,
                    scale,
                    samples,
                )
                .clone();
            compositor.compose(&device, &queue, &mut encoder, recipe, photo, &texture);
            queue.submit([encoder.finish()]);
            read(&device, &queue, compositor.output().expect("assemblé"))
        };
        let one = shoot(1, 1);
        let close = photo
            .chunks(4)
            .zip(one.chunks(4))
            .filter(|(a, b)| (0..3).all(|i| a[i].abs_diff(b[i]) <= 8))
            .count();
        let share = close as f64 / (256.0 * 192.0);
        eprintln!(
            "pas {step} : 3D visible sur {:.1} % de l'écran ; ×1 proche de la photo {:.1} %",
            100.0 * shown3d as f64 / (256.0 * 192.0),
            100.0 * share
        );
        assert!(
            shown3d > 256 * 192 / 3,
            "la 3D n'est pas reconnue : {shown3d} pixels"
        );
        // Hors de la 3D (le HUD), l'écran est la photo au pixel près ; en tout, proche (la 3D
        // redessinée à ×1 l'est à 77 % environ, voir le test d'avant).
        let changed_2d = (photo
            .chunks(4)
            .zip(one.chunks(4))
            .zip(recipe.behind.chunks(4)))
        .filter(|((a, b), m)| m[3] == 0 && a[..3] != b[..3])
        .count();
        assert_eq!(changed_2d, 0, "la 2D a changé");
        assert!(
            share > 0.70,
            "×1 trop loin de la photo : {:.1} %",
            100.0 * share
        );
        let four = shoot(4, 4);
        // La mémoire vidéo n'est renvoyée à la carte que quand elle change : la même 3D
        // redessinée ensuite (sans renvoi) redonne exactement la même image.
        assert_eq!(
            shoot(1, 1),
            one,
            "redessinée sans renvoyer la mémoire vidéo"
        );
        for (name, pixels, w, h) in [("photo", photo, 256, 192), ("x4", &four, 1024, 768)] {
            let path = out.join(format!("hd_screen_{step:03}_{name}.png"));
            image::save_buffer(&path, pixels, w, h, image::ColorType::Rgba8).expect("planche");
        }
        checked += 1;
    }
    assert_eq!(checked, STEPS.len());
}

/// L'écran large (13.5, EXP-077) : la recette du combat porte son fond au large, la liste rejouée
/// au large (`DrawList::widened`) est dessinée sur une toile de 342 pixels DS, puis assemblée. Le
/// centre (les colonnes 43 à 298) est l'écran 4:3 assemblé d'aujourd'hui, à l'arrondi près ; les
/// bandes sont remplies (le fond, le décor). Planches ×2 : `wide_screen_*.png` (dans
/// `CARGO_TARGET_TMPDIR`).
#[test]
fn the_wide_screen_keeps_the_middle_and_fills_the_sides() {
    use hadron_client::hd::{BACK_WIDTH, BAND_WIDTH, WIDE_WIDTH};
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);
    let mut compositor = HdCompositor::new(&device, wgpu::TextureFormat::Rgba8Unorm);
    hadron_client::hd::set_wide(true);

    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (mut next, mut step, mut checked) = (0, 0, 0);
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if !played {
            continue;
        }
        next += 1;
        step += 1;
        if !STEPS.contains(&step) {
            continue;
        }
        let list = scene.draw_list(&training);
        let (screens, recipes) = scene.two_screens_hd(&list, &training, &training, None);
        let (photo, recipe) = (&screens[1].0, recipes[1].as_ref().expect("recette du haut"));
        let back = recipe.back_wide.as_ref().expect("le fond au large");
        assert_eq!(back.len(), BACK_WIDTH as usize * 192 * 4);
        let mut shoot = |list: &hadron_client::software::DrawList, width, scale| {
            let mut encoder = device.create_command_encoder(&Default::default());
            let s = &recipe.scene;
            let texture = hd
                .render(
                    &device,
                    &queue,
                    &mut encoder,
                    list,
                    &s.vram,
                    s.disp3dcnt,
                    width,
                    scale,
                    1,
                )
                .clone();
            compositor.compose(&device, &queue, &mut encoder, recipe, photo, &texture);
            queue.submit([encoder.finish()]);
            read(&device, &queue, compositor.output().expect("assemblé"))
        };
        let narrow = shoot(&recipe.scene.list, 256, 1);
        // 342 de large, et 380 (la bande du HUD) : le même centre, les côtés remplis.
        for width in [WIDE_WIDTH, BAND_WIDTH] {
            let widened = recipe.scene.list.widened(256.0 / f64::from(width));
            let wide = shoot(&widened, width, 1);
            assert_eq!(wide.len(), width as usize * 192 * 4, "une image au large");
            // Le centre : l'écran 4:3 (à l'arrondi des coins rejoués près).
            let band = (width as usize - 256) / 2;
            let row = width as usize * 4;
            let middle: Vec<u8> = (0..192)
                .flat_map(|y| wide[y * row + band * 4..y * row + (band + 256) * 4].to_vec())
                .collect();
            let close = (middle.chunks(4).zip(narrow.chunks(4)))
                .filter(|(a, b)| (0..3).all(|i| a[i].abs_diff(b[i]) <= 8))
                .count();
            let share = close as f64 / (256.0 * 192.0);
            // Les bandes : ni noires ni vides.
            let sides = (0..192)
                .flat_map(|y| {
                    let left = &wide[y * row..y * row + band * 4];
                    let right = &wide[y * row + (band + 256) * 4..(y + 1) * row];
                    left.chunks(4).chain(right.chunks(4)).collect::<Vec<_>>()
                })
                .filter(|p| p[..3] != [0, 0, 0])
                .count();
            let side_pixels = 2 * band * 192;
            eprintln!(
                "pas {step} à {width} : centre proche de l'écran 4:3 à {:.1} % ; bandes remplies à {:.1} %",
                100.0 * share,
                100.0 * sides as f64 / side_pixels as f64
            );
            assert!(
                share > 0.97,
                "le centre n'est plus l'écran 4:3 : {:.1} %",
                100.0 * share
            );
            assert!(
                sides * 10 > side_pixels * 9,
                "bandes vides : {sides} / {side_pixels}"
            );
            let two = shoot(&widened, width, 2);
            let path = out.join(format!("wide_screen_{step:03}_{width}.png"));
            image::save_buffer(&path, &two, 2 * width, 384, image::ColorType::Rgba8)
                .expect("planche");
        }
        checked += 1;
    }
    hadron_client::hd::set_wide(false);
    assert_eq!(checked, STEPS.len());
}

/// Le HUD « un seul écran » et le compteur d'images, posés par la carte graphique dans la même
/// séance que les écrans (13.5). Sur un écran du haut au large (image 4:3 noire au milieu, ×2) :
/// la feuille du HUD, un carré blanc, se voit là où la zone peinte le dit, et seulement là (le
/// ciseau : le même carré hors de la zone peinte reste invisible) ; le compteur, au coin en haut
/// à droite de l'écran entier (pas de l'image 4:3 du milieu).
#[test]
fn the_hud_and_the_counter_sit_where_they_belong() {
    use hadron_client::hud_wide::HudFrame;
    use hadron_client::screen::{DsScreen, Layout, View};
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut screen = DsScreen::new(&device, format);
    screen.upload(&queue, &[0, 0, 0, 255].repeat(256 * 192));
    // Deux carrés blancs de 20 × 20 dans la feuille (342 × 192) : le premier dans la zone
    // peinte, le second hors d'elle (une feuille fausse : le ciseau ne doit pas le montrer).
    let mut rgba = vec![0u8; 342 * 192 * 4];
    for (x0, y0) in [(300, 10), (20, 150)] {
        for y in y0..y0 + 20 {
            for x in x0..x0 + 20 {
                rgba[4 * (y * 342 + x)..][..4].copy_from_slice(&[255; 4]);
            }
        }
    }
    let frame = HudFrame {
        rgba,
        region: [0, 0, 342, 192],
        painted: Some([300, 10, 20, 20]),
        width: 342,
        height: 192,
        band: false,
        single_screen: true,
        smooth: false,
        wide_touch: false,
        hits: Vec::new(),
        cloth: None,
    };
    screen.upload_hud(&device, &queue, &frame);
    screen.set_counter(&device, &queue, "88");
    let (w, h) = (684u32, 384u32);
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = View {
        layout: Layout::TopOnly,
        wide: true,
        ..View::default()
    };
    // `top_wide` : l'image du haut au large (le combat) ou en 4:3 au milieu (l'écran de fin).
    let draw = |screen: &DsScreen, top_wide: bool| {
        let mut encoder = device.create_command_encoder(&Default::default());
        let target_view = target.create_view(&Default::default());
        screen.present_with(
            &mut encoder,
            &target_view,
            w,
            h,
            view,
            false,
            [None, None],
            top_wide,
            true,
        );
        queue.submit([encoder.finish()]);
        read(&device, &queue, &target)
    };
    // Le chiffon de l'établi (13.6) : une image verte de 40 × 40, moitié hors de l'image, en
    // haut : posée à sa place, coupée au bord.
    let sprite = hadron_client::hud_wide::HudSprite {
        key: 1,
        rgba: [0, 255, 0, 255].repeat(40 * 40),
        size: (40, 40),
        offset: (0.0, 0.0),
        at: (0.0, 0.0),
    };
    screen.set_sprite(&device, &queue, Some((&sprite, (100.5, -20.0))));
    let pixels = draw(&screen, true);
    let green = |x: u32, y: u32| pixels[(4 * (y * w + x)) as usize..][..3] == [0, 255, 0];
    assert!(green(2 * 105, 2) && green(2 * 139, 2 * 18), "le chiffon");
    assert!(
        !green(2 * 98, 2) && !green(2 * 120, 2 * 22),
        "le chiffon à sa place"
    );
    screen.set_sprite(&device, &queue, None);
    let pixels = draw(&screen, true);
    let green = |x: u32, y: u32| pixels[(4 * (y * w + x)) as usize..][..3] == [0, 255, 0];
    assert!(!green(2 * 105, 2), "plus de chiffon");
    let white = |x: u32, y: u32| pixels[(4 * (y * w + x)) as usize..][..3] == [255; 3];
    assert!(white(2 * 310, 2 * 20), "le carré de la zone peinte");
    // La feuille étirée garde ses bords francs : aucun gris autour du carré (lue lissée, deux
    // pixels de chaque côté l'étaient).
    let grays = (2 * 295..2 * 325)
        .map(|x| pixels[(4 * (2 * 25 * w + x)) as usize])
        .filter(|v| !matches!(v, 0 | 255));
    assert_eq!(grays.count(), 0, "un bord flou");
    assert!(
        !white(2 * 30, 2 * 160),
        "le carré hors de la zone peinte (le ciseau)"
    );
    // Le compteur « 88 » : 8 × 6 pixels DS, à 2 du bord droit de l'image et 1 du haut ; au
    // large, le bord de l'écran entier ; en 4:3, celui de l'image du milieu (43 pixels DS plus
    // à gauche).
    for (top_wide, right) in [(true, w), (false, w - 2 * 43)] {
        let pixels = draw(&screen, top_wide);
        let white = |x: u32, y: u32| pixels[(4 * (y * w + x)) as usize..][..3] == [255; 3];
        assert!(!white(2 * 100, 2 * 100), "l'image du haut, noire");
        let (cx0, cx1, cy0, cy1) = (right - 2 * 10, right - 2 * 2, 2, 2 * 7);
        let lit: Vec<(u32, u32)> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .filter(|&(x, y)| white(x, y) && !(2 * 300..2 * 320).contains(&x))
            .collect();
        assert!(!lit.is_empty(), "le compteur est dessiné");
        assert!(
            lit.iter()
                .all(|&(x, y)| (cx0..cx1).contains(&x) && (cy0..cy1).contains(&y)),
            "au large : {top_wide} ; le compteur au coin de l'image : {:?}",
            lit.first()
        );
    }
}

/// 13.6 : la boutique au large, sur la carte graphique : la vitrine 3D seulement dans sa fenêtre, le
/// décor partout ailleurs, tel quel, aussi dans les bandes des côtés (l'alpha de `back_wide`).
/// Témoin : la même recette, masque ouvert partout, montre la 3D hors de la fenêtre.
#[test]
fn the_shop_window_holds_the_3d_on_the_gpu() {
    use hadron_client::parts_shop_scene::{PartsShopArtSet, PartsShopSession};
    let Some(rom) = rom() else { return };
    let Ok(save) = std::fs::read(repo_root().join("rom/cra-usa.sav")) else {
        eprintln!("sauvegarde absente : test ignoré.");
        return;
    };
    let save = hadron_formats::read_save(&save).expect("sauvegarde");
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);
    let mut compositor = HdCompositor::new(&device, wgpu::TextureFormat::Rgba8Unorm);
    hadron_client::hd::set_wanted(true);
    let set = PartsShopArtSet::load(rom).expect("images");
    let game = save.game.as_ref().expect("partie");
    let mut shop = PartsShopSession::open(rom, &set, game, "shop002").expect("boutique");
    let mut pad = hadron_sim::adventure::Pad::default();
    for k in 0..180 {
        // Le rayon des guns, ouvert.
        if k == 60 {
            shop.scene.shop.shelf = 1;
        }
        pad.read(u16::from(k == 61), 2);
        assert!(shop.tour(&set, &mut pad, 2).is_none());
    }
    let ((photo, _), [recipe, _]) = shop.wide_shots();
    let recipe = recipe.expect("la vitrine");
    let mut shoot = |recipe: &hadron_client::hd::HdRecipe| {
        let mut encoder = device.create_command_encoder(&Default::default());
        let s = &recipe.scene;
        let list = s.list.widened(256.0 / 342.0);
        let (vram, control) = (&s.vram, s.disp3dcnt);
        let texture = hd
            .render(
                &device,
                &queue,
                &mut encoder,
                &list,
                vram,
                control,
                342,
                1,
                1,
            )
            .clone();
        compositor.compose(&device, &queue, &mut encoder, recipe, &photo, &texture);
        queue.submit([encoder.finish()]);
        read(&device, &queue, compositor.output().expect("assemblé"))
    };
    let shown = shoot(&recipe);
    let back = recipe.back_wide.as_ref().expect("au large");
    // Les pixels qui diffèrent de la 2D, dans la fenêtre et hors d'elle.
    let changed = |shown: &[u8]| {
        let (mut inside, mut outside) = (0, 0);
        for (k, px) in shown.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (k % 342, k / 342);
            let flat = &back[4 * (y * hadron_client::hd::BACK_WIDTH as usize + x + 19)..][..4];
            if px[..3] != flat[..3] {
                *if flat[3] == 255 {
                    &mut inside
                } else {
                    &mut outside
                } += 1;
            }
        }
        (inside, outside)
    };
    let (inside, outside) = changed(&shown);
    assert!(
        inside > 12_000,
        "la 3D dans sa fenêtre : {inside} pixels sur 15 326"
    );
    assert_eq!(outside, 0, "le décor intact");
    let mut open = hadron_client::hd::HdRecipe::clone(&recipe);
    for px in open.back_wide.iter_mut().flatten().skip(3).step_by(4) {
        *px = 255;
    }
    assert!(changed(&shoot(&open)).1 > 1_000, "le témoin");
}

/// Un film au large (13.6, `View::FILM`) dans une fenêtre 1920 × 1080 : les deux moitiés de l'image
/// collées, sur toute la hauteur, lissées ; du noir de chaque côté. Photo : `out/film_large.png`.
#[test]
fn a_film_is_one_picture_between_black_sides() {
    use hadron_client::screen::{DsScreen, View};
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let Some(rom) = crate::files::rom() else {
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let film = hadron_assets::load_film(rom, 5).expect("film");
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let mut scene =
        hadron_client::movie_scene::MovieScene::new(&film, &tables, 1).expect("film lisible");
    for _ in 0..150 {
        scene.tour(0, None);
    }
    let (top, bottom) = scene.joined();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let screen = DsScreen::new(&device, format);
    let (w, h) = (1920u32, 1080u32);
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let present = |top: &[u8], bottom: &[u8]| {
        let film = screen.film_bind(&device, &queue, top, bottom);
        let mut encoder = device.create_command_encoder(&Default::default());
        screen.present_with(
            &mut encoder,
            &target.create_view(&Default::default()),
            w,
            h,
            View::FILM,
            true,
            [Some(&film), None],
            false,
            false,
        );
        queue.submit([encoder.finish()]);
        read(&device, &queue, &target)
    };
    // Un dégradé régulier d'un écran à l'autre : la lumière monte sans palier à la jonction (lissées
    // à part, les deux moitiés y répétaient leur dernière ligne sur presque trois pixels).
    let ramp = |from: usize| -> Vec<u8> {
        (from..from + 192)
            .flat_map(|y| [(y as f32 * 0.6) as u8, 0, 0, 255].repeat(256))
            .collect()
    };
    let pixels = present(&ramp(0), &ramp(192));
    let rise = |y: u32| {
        let at = |y: u32| i32::from(pixels[(4 * (y * w + 960)) as usize]);
        at(y + 6) - at(y)
    };
    let middle: Vec<i32> = (520..554).map(rise).collect();
    assert!(
        middle.iter().all(|r| (1..=2).contains(r)),
        "la jonction : {middle:?}"
    );
    let pixels = present(&top, &bottom);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/film_large.png");
    let _ = image::save_buffer(path, &pixels, w, h, image::ColorType::Rgba8);
    let at = |x: u32, y: u32| &pixels[(4 * (y * w + x)) as usize..][..3];
    for y in 0..h {
        for x in [0, 300, 599, 1320, 1919] {
            assert_eq!(at(x, y), [0; 3], "les côtés noirs ({x}, {y})");
        }
    }
    // Le ciel va jusqu'au bord du haut, le quai jusqu'à celui du bas.
    for y in [0, h - 1] {
        assert!((600..1320).any(|x| at(x, y) != [0; 3]), "la ligne {y}");
    }
    // Chaque moitié à sa place : le milieu d'un pixel DS (à peu près) garde sa couleur.
    for (screen, y0) in [(&top, 0.0), (&bottom, 540.0)] {
        let mut far = 0;
        for y in (4..192).step_by(8) {
            for x in (4..256).step_by(8) {
                let (px, py) = (
                    600.0 + (x as f32 + 0.5) * 2.8125,
                    y0 + (y as f32 + 0.5) * 2.8125,
                );
                let ours = at(px as u32, py as u32);
                let ds = &screen[4 * (y * 256 + x)..][..3];
                far += usize::from(ours.iter().zip(ds).any(|(a, b)| a.abs_diff(*b) > 48));
            }
        }
        assert!(far < 24, "{far} pixels loin de ceux du film, sur 768");
    }
}

/// Les Robos du combat avec leurs modèles du Garage (13.7, réglage `detailed_robos`) : bien plus de
/// faces, à la même place (l'image couverte à peu près pareille) ; éteint, la liste du combat est
/// celle d'une scène qui ne les a jamais chargés. Photos : `out/robo_combat.png`,
/// `out/robo_garage.png`.
#[test]
fn the_garage_robos_stand_where_the_battle_ones_did() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);
    hd.smooth_textures = true;
    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut plain = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film lisible");
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    for next in 0..170 {
        let enemy_before = training.target;
        if film.play_tick(next, &mut training) {
            hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
            plain.draw_list(&training);
        }
    }
    let mut scene = plain.clone();
    let start = std::time::Instant::now();
    scene.load_detail(rom, &venue, &setup.loadout);
    eprintln!("modèles du Garage chargés en {:?}", start.elapsed());
    let shape = |list: &hadron_client::software::DrawList| -> Vec<_> {
        (list.polygons.iter())
            .map(|a| a.vertices.iter().map(|v| v.clip).collect::<Vec<_>>())
            .collect()
    };
    let battle = plain.clone().draw_list(&training);
    assert_eq!(
        shape(&battle),
        shape(&scene.clone().draw_list(&training)),
        "éteint : la liste du combat"
    );
    hadron_client::hd::set_detailed(true);
    let garage = scene.draw_list(&training);
    hadron_client::hd::set_detailed(false);
    assert!(garage.polygons.len() > battle.polygons.len() + 400);
    let vram = std::sync::Arc::new(scene.vram().clone());
    let mut shots = Vec::new();
    for (name, list) in [("combat", &battle), ("garage", &garage)] {
        let mut encoder = device.create_command_encoder(&Default::default());
        let texture = hd
            .render(
                &device,
                &queue,
                &mut encoder,
                list,
                &vram,
                DISP3DCNT,
                256,
                6,
                4,
            )
            .clone();
        queue.submit([encoder.finish()]);
        let pixels = read(&device, &queue, &texture);
        let path = root.join(format!("out/robo_{name}.png"));
        let _ = image::save_buffer(
            path,
            &on_gray(&pixels, true),
            1536,
            1152,
            image::ColorType::Rgba8,
        );
        shots.push(pixels);
    }
    // Les pixels qui changent franchement : les deux Robos, pas l'arène.
    let far = (shots[0].chunks(4).zip(shots[1].chunks(4)))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
        .count();
    let share = far as f64 / (1536.0 * 1152.0);
    eprintln!("{:.2} % de l'image changée", 100.0 * share);
    assert!((0.005..0.05).contains(&share), "{share}");
}

/// Le pod des Robos détaillés (13.7) là où le Garage le pose : sur le dos du grand corps
/// (`jnt_senaka` de `model_hi`), pas sur celui du petit. Pour sept corps les deux dos diffèrent :
/// `FV_*` a le sien 1,3 unité plus en avant (le pod flottait derrière), `LR_*` et `UG_02` 0,5
/// plus en arrière (il rentrait dans la tête). Mesure : la distance à l'écran du centre du pod à
/// celui du corps, modèles du Garage sur modèles du combat ; `SP_07` (même dos) sert d'étalon.
/// Témoin : sans le décalage, 1,13 pour `FV_01` et 1,26 pour `LR_01`. Photo :
/// `out/pod_FV_01.png` (à gauche le combat, à droite les modèles du Garage).
#[test]
fn the_detailed_pod_sits_on_the_garage_back() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(film_text) = std::fs::read_to_string(root.join(FILM)) else {
        eprintln!("{FILM} absent : test ignoré.");
        return;
    };
    let film = Film::parse(&film_text).expect("film lisible");
    for (body, ratios) in [
        ("SP_07", 1.2..1.32),
        ("FV_01", 0.7..1.0),
        ("LR_01", 1.36..1.6),
    ] {
        let mut setup = Setup::default();
        setup.loadout.body = body.to_owned();
        let fight = load_fight(rom, &setup).expect("combat");
        let venue = Venue::load(rom, &setup.arena).expect("lieu");
        let mut plain = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
        let hadron_client::setup::Fight {
            mut actors,
            arena,
            params,
            ..
        } = fight;
        let mut training = film_training(&film, &params)
            .with_terrain(arena.terrain.clone())
            .with_arena(arena.motion.clone())
            .with_poser(arena.poser.clone());
        // (Au 60e tour, notre Robo montre son flanc gauche à la caméra.)
        for next in 0..60 {
            let enemy_before = training.target;
            if film.play_tick(next, &mut training) {
                hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
                plain.draw_list(&training);
            }
        }
        let mut scene = plain.clone();
        scene.load_detail(rom, &venue, &setup.loadout);
        let battle = plain.clone().draw_list(&training);
        hadron_client::hd::set_detailed(true);
        let garage = scene.draw_list(&training);
        hadron_client::hd::set_detailed(false);
        // Le centre à l'écran des coins des morceaux de « nous » dont le nom commence ainsi.
        let centre = |list: &hadron_client::software::DrawList, names: &[&str]| {
            let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
            for b in &list.blocks {
                let Some(name) = b.label.strip_prefix("nous : ") else {
                    continue;
                };
                if !names.iter().any(|start| name.starts_with(start)) {
                    continue;
                }
                for v in list.polygons[b.range.clone()]
                    .iter()
                    .flat_map(|p| &p.vertices)
                {
                    let w = f64::from(v.clip[3]);
                    x += f64::from(v.clip[0]) / w;
                    y += f64::from(v.clip[1]) / w;
                    n += 1.0;
                }
            }
            (x / n, y / n)
        };
        let gap = |list| {
            let ((px, py), (bx, by)) = (centre(list, &["PO_", "LPO_"]), centre(list, &[body]));
            ((px - bx).powi(2) + (py - by).powi(2)).sqrt()
        };
        let ratio = gap(&garage) / gap(&battle);
        eprintln!("{body} : {ratio:.3}");
        assert!(
            ratios.contains(&ratio),
            "{body} : {ratio:.3} hors de {ratios:?}"
        );
        if body == "FV_01" {
            save_pod_photo(&root, &scene, &battle, &garage, centre(&battle, &[body]));
        }
    }
}

/// La photo du juge du pod : les deux listes recadrées ×4 sur le corps (centre `(x, y)`),
/// côte à côte. Sans carte graphique, pas de photo.
fn save_pod_photo(
    root: &std::path::Path,
    scene: &SoftwareScene,
    battle: &hadron_client::software::DrawList,
    garage: &hadron_client::software::DrawList,
    (x, y): (f64, f64),
) {
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut hd = HdRenderer::new(&device);
    let shift = (-x * 4.0 * 128.0, y * 4.0 * 96.0);
    let vram = std::sync::Arc::new(scene.vram().clone());
    let mut both = vec![0u8; 2 * 900 * 900 * 4];
    for (k, list) in [battle, garage].into_iter().enumerate() {
        let list = list.reframed(4.0, shift);
        let mut encoder = device.create_command_encoder(&Default::default());
        let texture = (hd.render(
            &device,
            &queue,
            &mut encoder,
            &list,
            &vram,
            DISP3DCNT,
            256,
            6,
            4,
        ))
        .clone();
        queue.submit([encoder.finish()]);
        let pixels = on_gray(&read(&device, &queue, &texture), true);
        for row in 0..900 {
            let from = ((126 + row) * 1536 + 318) * 4;
            let to = (row * 1800 + k * 900) * 4;
            both[to..to + 900 * 4].copy_from_slice(&pixels[from..from + 900 * 4]);
        }
    }
    let path = root.join("out/pod_FV_01.png");
    let _ = image::save_buffer(path, &both, 1800, 900, image::ColorType::Rgba8);
}
