//! La boutique de dioramas, écran du haut (12.4, jour 2, partie d3, EXP-073) : nos images contre
//! les captures du jeu (`traces/shop/boutique-dioramas/shots/`, une capture par image), tour par
//! tour, la scène menée par le carnet du jeu (`shop_film.lua` : manette, durée de chaque tour,
//! tirages ; lignes `Q` : l'OAM et la palette des sprites affichées à l'entrée du tour).

use hadron_formats::GameBlock;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::shop::items::ItemShop;

use hadron_client::item_shop_scene::{ItemShopArtSet, ItemShopScene};

use crate::files::{hex_bytes, repo_root, rom, trace};

const DIR: &str = "traces/shop/boutique-dioramas/shots";

/// La capture de l'image `frame` (RGBA, 256 × 384 : haut puis bas).
fn capture(frame: u32) -> Option<Vec<u8>> {
    let path = repo_root().join(format!("{DIR}/{frame:05}.png"));
    image::open(path).ok().map(|i| i.to_rgba8().into_raw())
}

/// Un tour du carnet : image, état, durée, manette.
struct Tour {
    frame: u32,
    state: u8,
    frames: u8,
    pad: Pad,
}

fn tours(log: &str) -> Vec<Tour> {
    log.lines()
        .filter(|l| l.starts_with("I;"))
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
            Tour {
                frame: f[1].parse().expect(l),
                state: f[2].parse().expect(l),
                frames: f[8].parse().expect(l),
                pad,
            }
        })
        .collect()
}

/// Les deux séances du film : à l'entrée de chaque tour, notre OAM du moteur B et notre palette
/// des sprites contre celles du jeu ; puis chaque capture contre notre écran du dernier tour
/// commencé deux images plus tôt.
#[test]
#[ignore = "lent (≈ 62 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_diorama_shop_top_screen_looks_like_the_game() {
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
    let name_class = game.bytes(0x28, 1)[0];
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
    let (boxes, prices) = hadron_assets::item_shop_boxes(&sheet);
    let table = hadron_assets::diorama_chances(rom);
    let draws: Vec<(u32, u32)> = log
        .lines()
        .filter(|l| l.starts_with("R;"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[2] == "60").then(|| {
                (
                    f[1].parse().expect(l),
                    u32::from_str_radix(f[3], 16).expect(l),
                )
            })
        })
        .collect();
    let money: Vec<u32> = log
        .lines()
        .filter(|l| l.starts_with("I;"))
        .map(|l| l.split(';').nth(14).expect("argent").parse().expect(l))
        .collect();
    // L'OAM du moteur B et sa palette des sprites à l'entrée de chaque tour (lignes `Q`).
    let shown: Vec<(Vec<u8>, Vec<u8>)> = log
        .lines()
        .filter(|l| l.starts_with("Q;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (hex_bytes(f[2]), hex_bytes(f[3]))
        })
        .collect();
    let shown_a: Vec<Vec<u8>> = log
        .lines()
        .filter(|l| l.starts_with("Q;"))
        .map(|l| hex_bytes(l.split(';').nth(4).expect("OAM du moteur A")))
        .collect();
    let mut painter = hadron_client::item_view::ItemPainter::for_shop();
    let mut floor: Option<hadron_client::garage_robo::FloorLook> = None;
    let mut floor_renderer = hadron_raster::render::Renderer::new();
    // La 3D peinte à la fin de chaque tour, et le bas du début de chaque tour (sans 3D, avec
    // la 3D du tour d'avant, avec celle de ce tour).
    let mut layer: Option<hadron_client::hd::Painted> = None;
    let mut bottoms: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    let (mut oam_a_same, mut oam_a_first) = (0, None::<String>);
    let tours = tours(&log);
    let set = ItemShopArtSet::load(rom).expect("images");
    let mut scene: Option<ItemShopScene> = None;
    let (mut oam_same, mut oam_first) = (0, None::<String>);
    // Notre écran du haut au début de chaque tour : (image, état, RGBA).
    let mut ours: Vec<(u32, u8, Vec<u8>)> = Vec::new();
    for (k, t) in tours.iter().enumerate() {
        if t.state == 0 && scene.as_ref().is_none_or(|s| s.shop.state == 8) {
            let shop = ItemShop::new(boxes, prices, money[k], name_class, table.clone());
            scene = Some(ItemShopScene::new(&set, shop));
        }
        let scene = scene.as_mut().expect("boutique ouverte");
        scene.begin(t.frames);
        ours.push((t.frame, scene.shop.state, scene.top_image()));
        let bright_shown = scene.bottom_brightness();
        let lower_begin = scene.lower.clone();
        if let Some(oam) = shown_a.get(k) {
            let bytes = scene.lower.oam.to_bytes();
            let mut diff = Vec::new();
            for c in 0..0x80 {
                let a: Vec<u16> = (0..3)
                    .map(|j| u16::from_le_bytes([bytes[8 * c + 2 * j], bytes[8 * c + 2 * j + 1]]))
                    .collect();
                let g: Vec<u16> = (0..3)
                    .map(|j| u16::from_be_bytes([oam[6 * c + 2 * j], oam[6 * c + 2 * j + 1]]))
                    .collect();
                let hidden = |a: &[u16]| a[0] & 0x300 == 0x200 || a[0] & 0xFF == 0xC0;
                if a != g && !(hidden(&a) && hidden(&g)) {
                    diff.push(format!("{c:#x} nous {a:04x?} jeu {g:04x?}"));
                }
            }
            if diff.is_empty() {
                oam_a_same += 1;
            } else if oam_a_first.is_none() {
                oam_a_first = Some(format!(
                    "tour {k} (image {}, état {}) : {}",
                    t.frame,
                    t.state,
                    diff.join(" ; ")
                ));
            }
        }
        if let Some((oam, pal)) = shown.get(k) {
            let bytes = scene.top.oam.to_bytes();
            let mut diff = Vec::new();
            for c in 0..0x80 {
                let a: Vec<u16> = (0..3)
                    .map(|j| u16::from_le_bytes([bytes[8 * c + 2 * j], bytes[8 * c + 2 * j + 1]]))
                    .collect();
                let g: Vec<u16> = (0..3)
                    .map(|j| u16::from_be_bytes([oam[6 * c + 2 * j], oam[6 * c + 2 * j + 1]]))
                    .collect();
                let hidden = |a: &[u16]| a[0] & 0x300 == 0x200 || a[0] & 0xFF == 0xC0;
                if a != g && !(hidden(&a) && hidden(&g)) {
                    diff.push(format!("{c:#x} nous {a:04x?} jeu {g:04x?}"));
                }
            }
            let colors: Vec<usize> = (0..0x100)
                .filter(|&c| {
                    let at = 0x200 + 2 * c;
                    let ours =
                        u16::from_le_bytes([scene.top.palette[at], scene.top.palette[at + 1]]);
                    let game = u16::from_be_bytes([pal[2 * c], pal[2 * c + 1]]);
                    ours != game
                })
                .collect();
            if !colors.is_empty() {
                diff.push(format!("couleurs {colors:x?}"));
            }
            if diff.is_empty() {
                oam_same += 1;
            } else if oam_first.is_none() {
                oam_first = Some(format!(
                    "tour {k} (image {}, état {}) : {}",
                    t.frame,
                    t.state,
                    diff.join(" ; ")
                ));
            }
        }
        let next = tours.get(k + 1).map_or(u32::MAX, |n| n.frame);
        let mut rand = Rand::from_seed(
            draws
                .iter()
                .find(|d| (t.frame..next).contains(&d.0))
                .map_or(0, |d| d.1),
        );
        let now = tours.get(k + 1).map_or(t.frames, |n| n.frames);
        let mut pad = t.pad.clone();
        scene.finish(&set, &mut pad, &mut rand, now);
        let old = layer.take();
        layer = match (scene.shown_diorama(&set), scene.shown_object()) {
            (Some((name, pose)), _) => {
                if floor.as_ref().is_none_or(|f| f.name != name) {
                    floor = Some(
                        hadron_client::garage_robo::FloorLook::load(rom, &name).expect("diorama"),
                    );
                }
                let f = floor.as_ref().expect("chargé");
                Some(f.render_with(&mut floor_renderer, &scene.camera(), pose))
            }
            (None, Some(object)) => painter.paint(rom, object).expect("objet"),
            _ => None,
        };
        let with = |l: &Option<hadron_client::hd::Painted>| {
            let mut m = scene.lower.clone();
            m.oam = lower_begin.oam.clone();
            m.bg = lower_begin.bg.clone();
            m.obj = lower_begin.obj.clone();
            m.image(i32::from(bright_shown), l.as_ref()).0
        };
        bottoms.push((with(&old), with(&layer)));
    }
    eprintln!(
        "OAM du bas identique au jeu : {oam_a_same} tours sur {}",
        tours.len()
    );
    if let Some(first) = &oam_a_first {
        eprintln!("premier écart du bas : {first}");
    }
    // Cliquet (2026-12-06, partie d3b1) : identique jusqu'à la première ouverture de boîte.
    assert!(oam_a_same >= 682, "OAM du bas : {oam_a_same} tours");
    // Le bas, image par image : la 2D du début du dernier tour commencé deux images plus tôt ;
    // passé sa première image (tour de deux images), la 3D peinte à sa fin.
    {
        let d = 2;
        let (mut same, mut total, mut t) = (0, 0, 0);
        let mut by_state = std::collections::BTreeMap::new();
        let mut saved = false;
        for frame in ours[0].0 + d..=ours[ours.len() - 1].0 {
            while t + 1 < ours.len() && ours[t + 1].0 + d <= frame {
                t += 1;
            }
            if ours[t].1 == 8 || frame >= ours[t].0 + 6 + d {
                continue;
            }
            let Some(c) = capture(frame) else { continue };
            total += 1;
            let ahead =
                frame > ours[t].0 + d && t + 1 < ours.len() && ours[t + 1].0 - ours[t].0 == 2;
            let shown = if ahead { &bottoms[t].1 } else { &bottoms[t].0 };
            if c[256 * 192 * 4..] == shown[..] {
                same += 1;
            } else {
                by_state.entry(ours[t].1).or_insert((0, frame)).0 += 1;
                let from: u32 = std::env::var("HADRON_PAIR_FROM")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                if !saved && frame >= from {
                    saved = true;
                    let mut pair = Vec::with_capacity(512 * 192 * 4);
                    for y in 0..192 {
                        pair.extend_from_slice(&shown[y * 1024..(y + 1) * 1024]);
                        let at = 256 * 192 * 4 + y * 1024;
                        pair.extend_from_slice(&c[at..at + 1024]);
                    }
                    image::save_buffer(
                        repo_root().join("out/item_shop_bottom.png"),
                        &pair,
                        512,
                        192,
                        image::ColorType::Rgba8,
                    )
                    .ok();
                    let low = &c[256 * 192 * 4..];
                    let px: Vec<usize> = (0..256 * 192)
                        .filter(|&i| shown[4 * i..4 * i + 3] != low[4 * i..4 * i + 3])
                        .collect();
                    let bx = px.iter().fold((999, 999, 0, 0), |b, &i| {
                        let (x, y) = (i % 256, i / 256);
                        (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
                    });
                    eprintln!(
                        "paire du bas : image {frame} (tour {t}) → out/item_shop_bottom.png ; {} pixels, zone {bx:?}",
                        px.len()
                    );
                    for &i in px.iter().step_by((px.len() / 12).max(1)).take(12) {
                        eprintln!(
                            "  ({}, {}) nous {:?} jeu {:?}",
                            i % 256,
                            i / 256,
                            &shown[4 * i..4 * i + 3],
                            &low[4 * i..4 * i + 3]
                        );
                    }
                }
            }
        }
        eprintln!(
            "bas, image par image, écart {d} : {same} sur {total} ; différentes par état {by_state:?}"
        );
        // Cliquet (2026-12-06) : toutes les images, les deux ouvertures entières comprises
        // (redressement, animations, caméra en orbite, effet, éclair, diorama, retour) ; témoin :
        // le défilement du fond de la maquette posé tout de suite (sans le retour de balayage
        // suivant) : 75 images de la seconde révélation différentes.
        assert_eq!(same, total, "bas : {same} sur {total}");
    }
    eprintln!(
        "OAM et palette identiques au jeu : {oam_same} tours sur {}",
        tours.len()
    );
    if let Some(first) = &oam_first {
        eprintln!("premier écart : {first}");
    }
    // Les deux tours de sortie (état 8, un par séance) : le jeu a déjà tout caché.
    assert!(
        oam_same + 2 >= tours.len(),
        "OAM et palette : {oam_same} tours sur {}",
        tours.len()
    );
    // Image par image : la capture de l'image F contre notre écran du dernier tour commencé à
    // l'image F − d ou avant, dans les séances (un tour à l'état 8 clôt une séance).
    for d in 1..4u32 {
        let (mut same, mut total, mut t) = (0, 0, 0);
        let mut by_state = std::collections::BTreeMap::new();
        let mut saved = false;
        for frame in ours[0].0 + d..=ours[ours.len() - 1].0 {
            while t + 1 < ours.len() && ours[t + 1].0 + d <= frame {
                t += 1;
            }
            if ours[t].1 == 8 || frame >= ours[t].0 + 6 + d {
                continue;
            }
            let Some(c) = capture(frame) else { continue };
            total += 1;
            if c[..256 * 192 * 4] == ours[t].2[..] {
                same += 1;
            } else {
                by_state.entry(ours[t].1).or_insert((0, frame)).0 += 1;
                if d == 2 && !saved {
                    saved = true;
                    let mut pair = Vec::with_capacity(512 * 192 * 4);
                    for y in 0..192 {
                        pair.extend_from_slice(&ours[t].2[y * 1024..(y + 1) * 1024]);
                        pair.extend_from_slice(&c[y * 1024..(y + 1) * 1024]);
                    }
                    image::save_buffer(
                        repo_root().join("out/item_shop_top.png"),
                        &pair,
                        512,
                        192,
                        image::ColorType::Rgba8,
                    )
                    .ok();
                    eprintln!("paire : image {frame} (tour {t}) → out/item_shop_top.png");
                }
            }
        }
        eprintln!(
            "haut, image par image, écart {d} : {same} sur {total} ; différentes par état {by_state:?}"
        );
        // Cliquet (2026-12-06) : à l'écart 2, toutes les captures des séances identiques (témoin :
        // une boîte décalée d'un pixel, 1 615 sur 2 573).
        if d == 2 {
            assert!(same == total && total > 2500, "haut : {same} sur {total}");
        }
    }
}
