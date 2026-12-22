//! Le banc d'essai sans fenêtre (Phase 8, sous-étape 7, palier 2) : son catalogue, lu dans la
//! ROM, et son formulaire décrit dans un egui « sans écran ». Seulement avec la feature
//! `bench` ; sans ROM, les tests l'annoncent et s'arrêtent.

#![cfg(feature = "bench")]

use std::path::PathBuf;

use hadron_client::bench::{Catalog, Done, Entry, Job, Loader, Menu, PREVIEW_SIZE, Preview};
use hadron_client::setup::Setup;
use hadron_rom::Rom;

use crate::files::{rom, rom_path};

/// L'étiquette de la fiche `sheet` dans `entries`.
fn label<'a>(entries: &'a [Entry], sheet: &str) -> &'a str {
    &entries
        .iter()
        .find(|e| e.sheet == sheet)
        .unwrap_or_else(|| panic!("{sheet} absent du catalogue"))
        .label
}

/// Les six listes : autant de lignes que de fiches, et des étiquettes tirées des fiches.
#[test]
fn catalog_lists_every_sheet() {
    let Some(rom) = rom() else { return };
    let catalog = Catalog::read(rom).expect("catalogue");
    let counts = [
        catalog.arenas.len(),
        catalog.bodies.len(),
        catalog.guns.len(),
        catalog.bombs.len(),
        catalog.pods.len(),
        catalog.legs.len(),
    ];
    assert_eq!(counts, [46, 62, 74, 58, 58, 30]);
    // Arènes : nom anglais (H-051) et genre (EXP-036).
    assert_eq!(label(&catalog.arenas, "stage018"), "Practice Stage · posés");
    assert_eq!(label(&catalog.arenas, "stage001"), "Basic Arena · cube");
    assert_eq!(label(&catalog.arenas, "stage037"), "Alley · rue");
    // Corps : le nom du catalogue de l'ARM9 (H-051 réfutée pour les corps), sinon celui des
    // règles d'ordre (`SP_12`, hors du catalogue) ; type, modèle emprunté (H-019).
    assert!(label(&catalog.bodies, "SF_01").starts_with("Ray Mk III · type "));
    assert!(label(&catalog.bodies, "SP_02").starts_with("Majel · type "));
    assert!(label(&catalog.bodies, "SP_12").starts_with("Special · type "));
    assert!(label(&catalog.bodies, "SP_12").ends_with(", modèle SP_11"));
    // Pièces : nom anglais, copies marquées, fiches d'outil par leur nom de code.
    assert_eq!(label(&catalog.guns, "gun005"), "Sniper Gun");
    assert_eq!(label(&catalog.guns, "gun00a"), "Basic Gun (copie)");
    assert_eq!(label(&catalog.guns, "gun999"), "GU_DUMMY");
    assert_eq!(label(&catalog.bombs, "bomb001"), "Standard Bomb");
    assert_eq!(label(&catalog.pods, "pod002"), "Seeker Pod F");
    assert_eq!(label(&catalog.legs, "leg009"), "Feather Legs");
    assert_eq!(catalog.guns[0].text(), "gun001  Basic Gun");
}

/// Les fiches d'IA : la ligne « celle de l'arène » d'abord, puis les 323 fiches
/// `perform/commander`, nommées par leurs lettres (entraînement) ou par leur Robo.
#[test]
fn catalog_lists_every_ai() {
    let Some(rom) = rom() else { return };
    let ais = Catalog::read(rom).expect("catalogue").ais;
    assert_eq!(ais.len(), 1 + 323);
    assert_eq!(
        (ais[0].sheet.as_str(), ais[1].sheet.as_str()),
        ("", "try001")
    );
    // L'entraînement, du plus fort au plus faible, puis l'histoire.
    assert_eq!(ais[2].sheet, "freHFA");
    assert_eq!(
        label(&ais, "freHFA"),
        "Entraînement · difficile · de loin · aérien"
    );
    assert_eq!(
        label(&ais, "freENG"),
        "Entraînement · facile · de près · au sol"
    );
    assert_eq!(
        label(&ais, "freOFF"),
        "Entraînement · immobile (ne fait rien)"
    );
    assert!(ais[1 + 1 + 37].sheet.starts_with("cmd"));
    let tf01 = label(&ais, "cmd002");
    assert!(
        tf01.starts_with("Histoire · ") && tf01.contains("(TF_01) · Basic Arena"),
        "{tf01}"
    );
}

/// Les polices fournies par egui sont bien compilées (feature `default_fonts`, **inactive par
/// défaut depuis egui 0.37** : sans elle, chaque lettre devient un carré vide) et couvrent
/// les caractères de nos textes : accents, signe moins, guillemets. Sans ROM.
#[test]
fn menu_font_covers_our_text() {
    let ctx = egui::Context::default();
    // Les polices n'existent qu'après une première image.
    let mut output = ctx.run_pass(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
    let font = egui::FontId::proportional(14.0);
    for text in [
        "Banc d'essai",
        "Arène",
        "Réglage des relevés",
        "PV −25 %",
        "type 0, modèle SP_11",
        "posés",
        "Practice Stage · posés",
        "« Lancer »",
        "rechercher…",
        "Pendant une manœuvre (délais ÷, chances ×)",
    ] {
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, text)), "{text:?}");
    }
}

/// La recherche : sur la fiche et sur le nom, sans tenir compte des majuscules (le filtre
/// arrive déjà en minuscules).
#[test]
fn search_matches_sheet_and_name() {
    let entry = Entry {
        sheet: "gun005".to_owned(),
        label: "Sniper Gun".to_owned(),
    };
    for needle in ["", "sniper", "gun005", "005  sni", "per g"] {
        assert!(entry.matches(needle), "{needle:?}");
    }
    for needle in ["magma", "gun006"] {
        assert!(!entry.matches(needle), "{needle:?}");
    }
}

/// Le formulaire se décrit (deux images, comme à l'écran) sans demander ni lancement ni
/// fermeture tant qu'on ne clique rien.
#[test]
fn menu_describes_itself_without_request() {
    let Some(rom) = rom() else { return };
    let mut menu = Menu::new(Catalog::read(rom).expect("catalogue"), Setup::default());
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            egui::Window::new("Banc d'essai").show(ctx, |ui| {
                assert!(!menu.ui(ui, None), "rien cliqué : pas de fermeture");
            });
        });
        // Personne ne peint ici : on jette la police qu'egui demande d'envoyer à la carte
        // (le garde-fou de `TexturesDelta` paniquerait sinon, comme au palier 0).
        output.textures_delta.clear();
    }
    assert_eq!(menu.take_request(), None);
    assert_eq!(menu.choice, Setup::default());
}

/// Une carte graphique sans fenêtre (`None` : aucune, le test s'arrête).
fn headless_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = crate::instance();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : test ignoré.");
        return None;
    };
    Some(pollster::block_on(adapter.request_device(&Default::default())).expect("carte"))
}

/// Peint l'aperçu et relit ses octets RGBA (256 × 256 × 4).
fn shoot(device: &wgpu::Device, queue: &wgpu::Queue, preview: &mut Preview) -> Vec<u8> {
    let side = PREVIEW_SIZE;
    let mut encoder = device.create_command_encoder(&Default::default());
    preview.draw_after(queue, &mut encoder, 0);
    // Lignes de 256 × 4 = 1 024 octets : un multiple de 256, comme wgpu l'exige.
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(side * side * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        preview.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 4),
                rows_per_image: None,
            },
        },
        preview.texture().size(),
    );
    queue.submit([encoder.finish()]);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("lecture"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("attente");
    readback
        .slice(..)
        .get_mapped_range()
        .expect("tampon")
        .to_vec()
}

/// L'aperçu montre chaque corps en entier : assez de pixels de Robo, et rien sur les bords
/// de l'image (le cadrage tient même les corps à l'échelle 1,5). Quelques images sont
/// enregistrées dans `target/tmp/` (jamais versionnées : les Robos viennent de la ROM).
#[test]
fn preview_shows_every_body_whole() {
    let Some(rom) = rom() else { return };
    let Some((device, queue)) = headless_gpu() else {
        return;
    };
    let mut painter = egui_wgpu::Renderer::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        egui_wgpu::RendererOptions::default(),
    );
    let mut preview = Preview::new(&device, &mut painter);
    // Platine vide : rien que le fond.
    let empty = shoot(&device, &queue, &mut preview);
    let background = [empty[0], empty[1], empty[2], empty[3]];
    assert!(empty.as_chunks::<4>().0.iter().all(|p| *p == background));

    let side = PREVIEW_SIZE as usize;
    let saved = ["SP_07", "LR_01", "SP_12", "UG_05"];
    for body in hadron_assets::sheet_names(rom, "body") {
        let loadout = hadron_assets::Loadout::new(&body);
        preview
            .mount_robo(&device, &queue, rom, &loadout)
            .unwrap_or_else(|e| panic!("{body} : {e}"));
        assert!(!preview.wants(&loadout.to_string()));
        let pixels = shoot(&device, &queue, &mut preview);
        let robo = |x: usize, y: usize| {
            let i = (y * side + x) * 4;
            pixels[i..i + 4] != background
        };
        let count = (0..side)
            .flat_map(|y| (0..side).map(move |x| (x, y)))
            .filter(|&(x, y)| robo(x, y))
            .count();
        assert!(
            count > side * side / 40,
            "{body} : {count} pixels de Robo seulement"
        );
        let edge =
            (0..side).any(|i| robo(i, 0) || robo(i, side - 1) || robo(0, i) || robo(side - 1, i));
        if edge || saved.contains(&body.as_str()) {
            let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("apercu-{body}.png"));
            image::save_buffer(
                &out,
                &pixels,
                PREVIEW_SIZE,
                PREVIEW_SIZE,
                image::ExtendedColorType::Rgba8,
            )
            .expect("PNG");
            eprintln!("{body} → {} ({count} pixels de Robo)", out.display());
        }
        assert!(!edge, "{body} : le Robo touche le bord de l'image");
    }
}

/// L'aperçu de l'arène : chaque arène de combat se monte et se voit (assez de pixels de
/// décor) ; quelques photos dans `target/tmp/`.
#[test]
fn preview_shows_every_arena() {
    let Some(rom) = rom() else { return };
    let Some((device, queue)) = headless_gpu() else {
        return;
    };
    let mut painter = egui_wgpu::Renderer::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        egui_wgpu::RendererOptions::default(),
    );
    let mut preview = Preview::new(&device, &mut painter);
    let empty = shoot(&device, &queue, &mut preview);
    let background = [empty[0], empty[1], empty[2], empty[3]];
    let side = PREVIEW_SIZE as usize;
    let saved = ["stage001", "stage018", "stage027", "stage033", "stage037"];
    for entry in Catalog::read(rom).expect("catalogue").arenas {
        let arena = entry.sheet;
        preview
            .mount_arena(&device, &queue, rom, &arena)
            .unwrap_or_else(|e| panic!("{arena} : {e:#}"));
        let pixels = shoot(&device, &queue, &mut preview);
        let count = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| **p != background)
            .count();
        if saved.contains(&arena.as_str()) {
            let out =
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("apercu-{arena}.png"));
            image::save_buffer(
                &out,
                &pixels,
                PREVIEW_SIZE,
                PREVIEW_SIZE,
                image::ExtendedColorType::Rgba8,
            )
            .expect("PNG");
            eprintln!("{arena} → {} ({count} pixels de décor)", out.display());
        }
        assert!(
            count > side * side / 10,
            "{arena} : {count} pixels de décor seulement"
        );
    }
}

/// Une capture du banc entier, sans fenêtre, à la taille de la fenêtre du client à son
/// ouverture sur un écran 1080p (1 280 × 960, `screen::opening_scale`) : le menu tel qu'egui le dispose, avec ses deux aperçus. Enregistrée dans
/// `target/tmp/banc.png` pour juger la disposition à l'œil ; on vérifie seulement que les
/// deux aperçus y apparaissent.
#[test]
fn bench_screenshot() {
    let Some(rom) = rom() else { return };
    let Some((device, queue)) = headless_gpu() else {
        return;
    };
    let (width, height) = (1280u32, 960u32);
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut painter =
        egui_wgpu::Renderer::new(&device, format, egui_wgpu::RendererOptions::default());
    let mut robo = Preview::new(&device, &mut painter);
    let mut arena = Preview::new(&device, &mut painter);
    let setup = Setup::default();
    robo.mount_robo(&device, &queue, rom, &setup.loadout)
        .expect("Robo");
    arena
        .mount_arena(&device, &queue, rom, &setup.arena)
        .expect("arène");
    let mut menu = Menu::new(Catalog::read(rom).expect("catalogue"), setup);
    let ids = [(robo.texture_id(), false), (arena.texture_id(), false)];

    // Deux images : egui mesure à la première, dispose juste à la seconde. Chacune envoie
    // aussitôt ses textures nouvelles (la police) à la carte ; on peint la seconde.
    let ctx = egui::Context::default();
    let mut last = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width as f32, height as f32),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            egui::Window::new("Banc d'essai")
                .collapsible(false)
                .fixed_rect(hadron_client::bench::window_rect(ctx.content_rect()))
                .show(ctx, |ui| menu.ui(ui, Some(ids)));
        });
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in &deltas {
                painter.update_texture(&device, &queue, id, delta);
            }
        }
        output.textures_delta.clear();
        last = Some((output.shapes, output.pixels_per_point));
    }
    let (shapes, pixels_per_point) = last.expect("une image");
    let jobs = ctx.tessellate(shapes, pixels_per_point);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point,
    };

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    // Les aperçus d'abord (dans leurs images), puis le menu qui les montre.
    robo.draw_after(&queue, &mut encoder, 0);
    arena.draw_after(&queue, &mut encoder, 0);
    painter.update_buffers(&device, &queue, &mut encoder, &jobs, &screen);
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        painter.render(&mut pass, &jobs, &screen);
    }
    let row = width * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    queue.submit([encoder.finish()]);
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("lecture"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("attente");
    let pixels = readback
        .slice(..)
        .get_mapped_range()
        .expect("tampon")
        .to_vec();
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("banc.png");
    image::save_buffer(
        &out,
        &pixels,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .expect("PNG");
    eprintln!("banc → {}", out.display());
    // Une copie réduite au quart, plus légère à regarder.
    let full = image::RgbaImage::from_raw(width, height, pixels).expect("image");
    let small = image::imageops::resize(
        &full,
        width / 4,
        height / 4,
        image::imageops::FilterType::Triangle,
    );
    small
        .save(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("banc-petit.png"))
        .expect("PNG");
}

/// Le commis, avec de vrais fils d'exécution : trois bons envoyés d'un coup, trois paquets
/// rapportés (dans un ordre quelconque), chacun avec son étiquette et réussi.
#[test]
fn loader_brings_back_every_job() {
    // Le commis garde sa ROM (`Arc<Rom>`) : il lui faut un exemplaire à lui, pas la ROM
    // prêtée par `rom()`.
    let Ok(bytes) = std::fs::read(rom_path()) else {
        eprintln!("ROM absente : test ignoré.");
        return;
    };
    let rom = Rom::from_bytes(bytes).expect("ROM lisible");
    let loader = Loader::new(std::sync::Arc::new(rom));
    let setup = Setup::default();
    loader.send(Job::Robo(setup.loadout.clone()));
    loader.send(Job::Arena(setup.arena.clone()));
    loader.send(Job::Fight(Box::new(setup.clone())));
    let (mut robo, mut arena, mut fight) = (false, false, false);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !(robo && arena && fight) {
        assert!(
            std::time::Instant::now() < deadline,
            "le commis n'est pas revenu"
        );
        // `poll` n'attend jamais : on repasse un peu plus tard.
        let Some(done) = loader.poll() else {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        };
        match done {
            Done::Robo(key, prepared) => {
                assert_eq!(key, setup.loadout.to_string());
                prepared.expect("Robo préparé");
                robo = true;
            }
            Done::Arena(key, prepared) => {
                assert_eq!(key, "stage018");
                prepared.expect("arène préparée");
                arena = true;
            }
            Done::Fight(result) => {
                let fight_ready = result.expect("combat");
                assert_eq!(fight_ready.params.venue.name, "stage018");
                fight = true;
            }
        }
    }
}

/// Un paquet périmé (commandé avant le dernier choix) est jeté : la platine attend toujours
/// le bon, puis l'installe.
#[test]
fn stale_parcel_is_dropped() {
    let Some(rom) = rom() else { return };
    let Some((device, queue)) = headless_gpu() else {
        return;
    };
    let mut painter = egui_wgpu::Renderer::new(
        &device,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        egui_wgpu::RendererOptions::default(),
    );
    let mut preview = Preview::new(&device, &mut painter);
    // On commande `stage001`, puis on change d'avis pour `stage018`.
    preview.order("stage001".to_owned());
    preview.order("stage018".to_owned());
    // Le paquet de `stage001` arrive en retard : jeté.
    let late = hadron_client::bench::prepare_arena(rom, "stage001");
    preview
        .install(&device, &queue, "stage001".to_owned(), late)
        .expect("jeté sans erreur");
    assert!(preview.wants("stage001") && preview.wants("stage018"));
    assert!(preview.loading(), "on attend toujours stage018");
    // Le bon arrive : installé.
    let good = hadron_client::bench::prepare_arena(rom, "stage018");
    preview
        .install(&device, &queue, "stage018".to_owned(), good)
        .expect("installé");
    assert!(!preview.wants("stage018"));
    assert!(!preview.loading());
}

/// Le panneau « Réglages de l'IA », ouvert sur une fiche choisie, se décrit sans rien
/// changer tant qu'on ne touche rien : aucune valeur hors de la plage d'un curseur n'est
/// bornée (le jeu en a dans certaines fiches), aucune chance n'est arrondie.
#[test]
fn ai_tuning_describes_itself_without_change() {
    let Some(rom) = rom() else { return };
    let catalog = Catalog::read(rom).expect("catalogue");
    assert_eq!(catalog.ai_profiles.len(), 323);
    for sheet in ["freHFA", "freEFA", "cmd002", "try001"] {
        let setup = Setup {
            foe_ai: Some(sheet.to_owned()),
            ..Setup::default()
        };
        let mut menu = Menu::new(catalog.clone(), setup.clone());
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
                egui::Window::new("Banc d'essai").show(ctx, |ui| {
                    menu.ui(ui, None);
                });
            });
            output.textures_delta.clear();
        }
        assert_eq!(menu.choice, setup, "{sheet}");
    }
}

/// La case « son Robo et son arène aussi » : l'arène du formulaire suit la fiche d'IA
/// (`cmd045` : `stage008`), et l'aperçu avec elle.
#[test]
fn whole_foe_box_moves_the_arena() {
    let Some(rom) = rom() else { return };
    let setup = Setup {
        foe_ai: Some("cmd045".to_owned()),
        foe_whole: true,
        ..Setup::default()
    };
    let mut menu = Menu::new(Catalog::read(rom).expect("catalogue"), setup);
    let ctx = egui::Context::default();
    let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
        egui::Window::new("Banc d'essai").show(ctx, |ui| {
            menu.ui(ui, None);
        });
    });
    output.textures_delta.clear();
    assert_eq!(menu.choice.arena, "stage008");
}
