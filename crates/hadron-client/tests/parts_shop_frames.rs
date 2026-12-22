//! La boutique de pièces, écran du haut (12.4, jour 2, partie d, EXP-073) : nos images contre
//! les captures du jeu (`traces/shop/boutique-pieces/shots/`, une capture par image), tour par
//! tour, la scène menée par le carnet du jeu (`shop_film.lua` : manette et durée de chaque tour).

use hadron_formats::GameBlock;
use hadron_sim::adventure::Pad;
use hadron_sim::shop::parts::PartsShop;

use hadron_client::parts_shop_scene::{PartsShopArtSet, PartsShopScene, ShelfTexts};

use crate::files::{hex_bytes, repo_root, rom, trace};

const DIR: &str = "traces/shop/boutique-pieces/shots";

/// La capture de l'image `frame` (RGBA, 256 × 384 : haut puis bas), décodée une seule fois.
fn capture(frame: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    type Captures = Mutex<HashMap<u32, Option<Arc<Vec<u8>>>>>;
    static CACHE: OnceLock<Captures> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = cache.lock().expect("cache").get(&frame) {
        return hit.clone();
    }
    let path = repo_root().join(format!("{DIR}/{frame:05}.png"));
    let img = image::open(path)
        .ok()
        .map(|i| Arc::new(i.to_rgba8().into_raw()));
    cache.lock().expect("cache").insert(frame, img.clone());
    img
}

/// Le haut de la capture de l'image `frame` (RGBA, 256 × 192).
fn capture_top(frame: u32) -> Option<Vec<u8>> {
    capture(frame).map(|c| c[..256 * 192 * 4].to_vec())
}

/// Le bas de la capture de l'image `frame` (RGBA, 256 × 192).
fn capture_bottom(frame: u32) -> Option<Vec<u8>> {
    capture(frame).map(|c| c[256 * 192 * 4..].to_vec())
}

/// Les tours du carnet : image, durée, manette.
fn tours(log: &str) -> Vec<(u32, u8, Pad)> {
    log.lines()
        .filter(|l| l.starts_with("P;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let raw = hex_bytes(f[15]);
            let half = |at: usize| u16::from_le_bytes([raw[at], raw[at + 1]]);
            let mut pad = Pad {
                pressed: half(2),
                released: half(4),
                held: half(6),
                ..Pad::default()
            };
            for (k, c) in pad.counters.iter_mut().enumerate() {
                *c = half(8 + 2 * k);
            }
            (f[1].parse().expect(l), f[11].parse().expect(l), pad)
        })
        .collect()
}

/// Chaque tour du film : notre écran du haut, à l'écart `d` d'images qui égale le plus de
/// captures ; le compte des captures différentes par état.
#[test]
#[ignore = "lent (≈ 47 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_parts_shop_top_screen_looks_like_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(log), Some(story)) = (
        trace(format!("{DIR}/shop_film.log")),
        trace(format!("{DIR}/story_film.log")),
    ) else {
        eprintln!("{DIR} absent : test ignoré.");
        return;
    };
    let game = GameBlock::from_bytes(
        &std::fs::read(repo_root().join(DIR).join("game.bin")).expect("game.bin"),
    )
    .expect("bloc");
    let opened = story
        .lines()
        .find(|l| l.starts_with("SC;") && l.split(';').nth(2) == Some("50"))
        .expect("ShopOpen");
    let bytes = hex_bytes(opened.split(';').nth(3).expect("octets"));
    let name: String = bytes[4..12]
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    let sheet = hadron_assets::load_shop_sheet(rom, &name).expect("fiche");
    let tours = tours(&log);
    let shop = PartsShop::new(hadron_assets::parts_shop_shelves(rom, &game, &sheet), {
        let l = log.lines().find(|l| l.starts_with("P;")).expect("P");
        l.split(';')
            .nth(14)
            .expect("argent")
            .parse()
            .expect("argent")
    });
    let set = PartsShopArtSet::load(rom).expect("images");
    if std::env::var("HADRON_SHOP_SEQ").is_ok() {
        for (k, q) in set.art.list.sequences.iter().enumerate().take(4) {
            let frames: Vec<String> = q
                .frames
                .iter()
                .map(|f| format!("{:?}/{}", f.element, f.duration))
                .collect();
            eprintln!(
                "séquence {k} {:?} boucle {} : {}",
                q.play_mode,
                q.loop_start,
                frames.join(" ")
            );
        }
        return;
    }
    if std::env::var("HADRON_SHOP_MSG").is_ok() {
        for k in 0x157..=0x165 {
            eprintln!("msg {k:#x} : {:?}", set.system.get(k));
        }
        return;
    }
    let texts = ShelfTexts::load(rom, &shop).expect("textes");
    let content =
        hadron_client::parts_shop_scene::shop_content(rom, &game, &shop).expect("vitrine");
    let mut painter =
        hadron_client::battle_data_scene::BattleDataPainter::load(rom, &content).expect("3D");
    let mut scene = PartsShopScene::new(&set, shop, texts, content);
    let mut layer: Option<hadron_client::hd::Painted> = None;
    let mut layers = Vec::new();
    let mut opened_at_begin: Vec<bool> = Vec::new();
    let mut bottoms: Vec<Vec<u8>> = Vec::new();
    // L'OAM du moteur B et les couleurs 12 à 15 affichées à l'entrée du pas de chaque tour
    // (lignes `O` du carnet).
    let shown: Vec<(Vec<u8>, Vec<u8>)> = log
        .lines()
        .filter(|l| l.starts_with("O;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (hex_bytes(f[2]), hex_bytes(f[3]))
        })
        .collect();
    let mut oam_same = 0;
    let mut oam_first: Option<String> = None;
    // La date de chaque tour : celle du carnet, une image plus tôt quand le compte du jeu (la
    // durée relue au tour suivant) dit que le tour a commencé avant que le script Lua le note
    // (après un tour lourd, le carnet note une image trop tard puis rattrape) ; seulement dans
    // une liste : à l'ouverture et au retour aux rayons, la vitesse forcée à 1
    // (`PartsShopSetSpeed(1)`) n'est pas une mesure. Le décalage reste 0 ou 1.
    let states: Vec<&str> = log
        .lines()
        .filter(|l| l.starts_with("P;"))
        .map(|l| l.split(';').nth(2).unwrap_or(""))
        .collect();
    let mut starts: Vec<u32> = tours.iter().map(|t| t.0).collect();
    let mut late = 0i64;
    for k in 2..tours.len().saturating_sub(1) {
        let gap = i64::from(tours[k].0) - i64::from(tours[k - 1].0);
        late = if states[k] == "3" {
            (late + gap - i64::from(tours[k + 1].1)).clamp(0, 1)
        } else {
            0
        };
        starts[k] = tours[k].0 - late as u32;
    }
    let mut ours = Vec::new();
    for (k, (frame, frames, pad)) in tours.iter().enumerate() {
        let mut pad = pad.clone();
        let state = scene.shop.state;
        // La durée relue après `FrameStart` : la vitesse du tour suivant.
        let now = tours.get(k + 1).map_or(*frames, |t| t.1);
        scene.begin(*frames);
        ours.push((starts[k], state, scene.top_image()));
        let snapshot = (
            scene.bottom.clone(),
            scene.shop.bright_a,
            scene.list_bg_scroll(),
        );
        bottoms.push(scene.bottom_image(layer.as_ref()).0);
        opened_at_begin.push(scene.shown.is_some());
        if let Some((oam, colors)) = shown.get(k) {
            // Les attributs 0 à 2 de chaque case (grand-boutiste dans le carnet).
            let bytes = scene.top.oam.to_bytes();
            let mut diff = Vec::new();
            for k in 0..0x80 {
                let ours: Vec<u16> = (0..3)
                    .map(|j| u16::from_le_bytes([bytes[8 * k + 2 * j], bytes[8 * k + 2 * j + 1]]))
                    .collect();
                let game: Vec<u16> = (0..3)
                    .map(|j| u16::from_be_bytes([oam[6 * k + 2 * j], oam[6 * k + 2 * j + 1]]))
                    .collect();
                let hidden = |a: &[u16]| a[0] & 0x300 == 0x200 || a[0] & 0xFF == 0xC0;
                if ours != game && !(hidden(&ours) && hidden(&game)) {
                    diff.push(format!("{k:#x} nous {ours:04x?} jeu {game:04x?}"));
                }
            }
            let pal: Vec<u8> = (0..4)
                .flat_map(|c| {
                    scene.top.palette[0x218 + 2 * c..0x21A + 2 * c]
                        .iter()
                        .rev()
                        .copied()
                        .collect::<Vec<u8>>()
                })
                .collect();
            if pal != *colors {
                diff.push(format!("couleurs nous {pal:02x?} jeu {colors:02x?}"));
            }
            if diff.is_empty() {
                oam_same += 1;
            } else if oam_first.is_none() {
                oam_first = Some(format!(
                    "tour {k} (image {frame}, état {state}) : {}",
                    diff.join(" ; ")
                ));
            }
        }
        scene.finish(&set, &mut pad, *frames, now);
        // La 3D peinte à la fin du tour (`HubSceneUpdate`), montrée au tour suivant.
        let old_layer = layer.take();
        layer = scene
            .shown_setup()
            .cloned()
            .and_then(|setup| painter.paint_view(&scene.view, &setup));
        layers.push((snapshot, old_layer));
        // L'état 2D relevé à la fin de l'image 1 201 (ou 701) : notre palette et notre OAM du
        // moteur B, case par case.
        for probe in [701u32, 1201] {
            if *frame + 2 <= probe || *frame > probe {
                continue;
            }
            let dir = repo_root().join(format!(
                "traces/shop/boutique-pieces-probe/shots/map_{probe}"
            ));
            let (Ok(pal), Ok(oam)) = (
                std::fs::read(dir.join("pal.bin")),
                std::fs::read(dir.join("oam.bin")),
            ) else {
                continue;
            };
            let colors: Vec<usize> = (0..0x200)
                .filter(|&c| {
                    scene.top.palette[2 * c..2 * c + 2] != pal[0x400 + 2 * c..0x400 + 2 * c + 2]
                })
                .collect();
            eprintln!(
                "image {probe} (tour {frame}) : couleurs différentes {colors:x?}, défilement {:x?}",
                scene.scroll_registers()
            );
            let ours_oam = scene.top.oam.to_bytes();
            for k in 0..0x80 {
                let (a, g) = (
                    &ours_oam[8 * k..8 * k + 6],
                    &oam[0x400 + 8 * k..0x400 + 8 * k + 6],
                );
                if (a != g || probe == 1201 && k < 0x20) && !(a[0] == 0xC0 && g[0] == 0xC0) {
                    eprintln!("  OAM {k:#x} : nous {a:02x?} jeu {g:02x?}");
                }
            }
        }
    }
    eprintln!(
        "OAM et couleurs identiques au jeu : {oam_same} tours sur {}",
        tours.len()
    );
    // Le dernier tour (la sortie) : le jeu a déjà tout caché.
    assert!(
        oam_same + 1 >= tours.len(),
        "OAM et couleurs : {oam_same} tours sur {}",
        tours.len()
    );
    if let Some(first) = &oam_first {
        eprintln!("premier écart : {first}");
    }
    // Image par image : la capture de l'image F contre notre écran du dernier tour commencé à
    // l'image F − d ou avant.
    let (first, last) = (ours[0].0, ours[ours.len() - 1].0);
    for d in 0..4u32 {
        let (mut same, mut total, mut t) = (0, 0, 0);
        let mut by_state = std::collections::BTreeMap::new();
        for frame in first + d..=last {
            while t + 1 < ours.len() && ours[t + 1].0 + d <= frame {
                t += 1;
            }
            let Some(c) = capture_top(frame) else {
                continue;
            };
            total += 1;
            if c == ours[t].2 {
                same += 1;
            } else {
                if d == 2
                    && ours[t].1 == 3
                    && frame > 1468
                    && !std::path::Path::new(&repo_root().join("out/shop_frame1.png")).exists()
                {
                    let mut pair = Vec::with_capacity(512 * 192 * 4);
                    for y in 0..192 {
                        pair.extend_from_slice(&ours[t].2[y * 1024..(y + 1) * 1024]);
                        pair.extend_from_slice(&c[y * 1024..(y + 1) * 1024]);
                    }
                    image::save_buffer(
                        repo_root().join("out/shop_frame1.png"),
                        &pair,
                        512,
                        192,
                        image::ColorType::Rgba8,
                    )
                    .ok();
                    eprintln!("paire image par image : image {frame} → out/shop_frame1.png");
                }
                by_state.entry(ours[t].1).or_insert((0, frame)).0 += 1;
            }
        }
        eprintln!(
            "image par image, écart {d} : {same} sur {total} ; différentes par état {by_state:?}"
        );
        // Cliquet (2026-12-06) : à l'écart 2, 4 283 images identiques sur 4 292 (les dates des
        // tours corrigées).
        if d == 2 {
            assert!(same >= 4283, "images identiques : {same} (cliquet : 4 283)");
        }
    }
    // Diagnostic : une image de liste en pleine lumière, avec la 3D des tours voisins.
    if let Some(t) = ours.iter().position(|(f, st, _)| *f >= 1100 && *st == 3) {
        let frame = ours[t].0 + 2;
        if let Some(c) = capture_bottom(frame) {
            for dt in -2i32..=2 {
                let k = (t as i32 + dt - 1) as usize;
                let ((b, br, sc), _) = &layers[t];
                let img = b.image(i32::from(*br), *sc, layers[k + 1].1.as_ref()).0;
                let n = img
                    .chunks(4)
                    .zip(c.chunks(4))
                    .filter(|(a, g)| a[..3] != g[..3])
                    .count();
                eprintln!("diagnostic image {frame} : 3D du tour {dt:+} → {n} pixels différents");
                if dt == 0 {
                    let pts: Vec<(usize, usize, [u8; 3], [u8; 3])> = img
                        .chunks(4)
                        .zip(c.chunks(4))
                        .enumerate()
                        .filter(|(_, (a, g))| a[..3] != g[..3])
                        .map(|(i, (a, g))| {
                            (i % 256, i / 256, [a[0], a[1], a[2]], [g[0], g[1], g[2]])
                        })
                        .collect();
                    eprintln!("  {:?}", &pts[..pts.len().min(12)]);
                }
            }
        }
    }
    // L'écran du bas, image par image.
    for d in 0..4u32 {
        let (mut same, mut total, mut t, mut tardy) = (0, 0, 0, 0);
        let mut by_state = std::collections::BTreeMap::new();
        for frame in first + d..=last {
            while t + 1 < ours.len() && ours[t + 1].0 + d <= frame {
                t += 1;
            }
            let Some(c) = capture_bottom(frame) else {
                continue;
            };
            total += 1;
            // La 3D d'un tour paraît une image avant sa 2D (comme Battle Data) : passé la première
            // image du tour, la 2D de son début avec la 3D peinte à sa fin.
            // Un tour plus long a fini son travail à sa dernière image : sa 3D paraît avec sa 2D.
            let ahead = frame > ours[t].0 + d
                && t + 1 < layers.len()
                && opened_at_begin[t]
                && ours[t + 1].0 - ours[t].0 == 2;
            let shown = if ahead {
                let ((b, br, sc), _) = &layers[t];
                b.image(i32::from(*br), *sc, layers[t + 1].1.as_ref()).0
            } else {
                bottoms[t].clone()
            };
            if c == shown {
                same += 1;
            } else if ahead && c == bottoms[t] {
                // Un tour de deux images qui a fini après la première : sa 3D paraît avec sa 2D
                // (retard de la console, non imité).
                tardy += 1;
            } else {
                by_state.entry(ours[t].1).or_insert((0, frame)).0 += 1;
                if d == 2
                    && !std::path::Path::new(
                        &repo_root().join(format!("out/shop_bottom{}.png", ours[t].1)),
                    )
                    .exists()
                    && frame > 1000
                {
                    let mut pair = Vec::with_capacity(512 * 192 * 4);
                    for y in 0..192 {
                        pair.extend_from_slice(&shown[y * 1024..(y + 1) * 1024]);
                        pair.extend_from_slice(&c[y * 1024..(y + 1) * 1024]);
                    }
                    image::save_buffer(
                        repo_root().join(format!("out/shop_bottom{}.png", ours[t].1)),
                        &pair,
                        512,
                        192,
                        image::ColorType::Rgba8,
                    )
                    .ok();
                }
            }
        }
        eprintln!(
            "bas, image par image, écart {d} : {same} sur {total}, {tardy} tardives ; différentes par état {by_state:?}"
        );
        // Cliquet (2026-12-06) : à l'écart 2, 4 222 images identiques, et 53 identiques sans
        // l'avance de la 3D (tours finis après leur première image : lecture de la cartouche
        // après un échange…) ; les 17 autres, un cran du fondu d'ouverture sur les tours longs
        // des ouvertures de rayon et d'arène.
        if d == 2 {
            assert!(
                same >= 4222 && same + tardy >= 4275,
                "bas : {same} images identiques, {tardy} tardives (cliquet : 4 222, 53)"
            );
        }
    }
    let mut best = (0, 0);
    for d in 0..9u32 {
        let same = ours
            .iter()
            .filter(|(f, _, img)| capture_top(f + d).is_some_and(|c| &c == img))
            .count();
        eprintln!("écart {d} : {same} captures identiques sur {}", ours.len());
        if same > best.1 {
            best = (d, same);
        }
    }
    let either = ours
        .iter()
        .filter(|(f, _, img)| {
            (best.0..best.0 + 2).any(|d| capture_top(f + d).is_some_and(|c| &c == img))
        })
        .count();
    eprintln!(
        "identiques à la capture +{} ou +{} : {either} sur {}",
        best.0,
        best.0 + 1,
        ours.len()
    );
    let mut by_state = std::collections::BTreeMap::new();
    for (f, state, img) in &ours {
        if capture_top(f + best.0).is_some_and(|c| &c != img) {
            let e = by_state.entry(*state).or_insert((0, *f));
            e.0 += 1;
        }
    }
    eprintln!(
        "écart {} : différentes par état (nombre, première image) : {by_state:?}",
        best.0
    );
    // Une paire (nous | le jeu) pour la première différence de chaque état, après 20 tours.
    let mut saved = std::collections::BTreeSet::new();
    for (k, (f, state, img)) in ours.iter().enumerate() {
        let from: u32 = std::env::var("HADRON_PAIR_FROM")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if k < 20 || *f < from || saved.contains(state) {
            continue;
        }
        let Some(game) = capture_top(f + best.0) else {
            continue;
        };
        if &game != img {
            saved.insert(*state);
            let mut pair = Vec::with_capacity(512 * 192 * 4);
            for y in 0..192 {
                pair.extend_from_slice(&img[y * 1024..(y + 1) * 1024]);
                pair.extend_from_slice(&game[y * 1024..(y + 1) * 1024]);
            }
            let out = repo_root().join(format!("out/shop_state{state}.png"));
            image::save_buffer(&out, &pair, 512, 192, image::ColorType::Rgba8).ok();
            eprintln!("état {state} : tour {k}, image {f} → {}", out.display());
        }
    }
}
