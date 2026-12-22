//! La boutique de dioramas rejouée contre le jeu (12.4, jour 2, partie c, EXP-073) : le film du
//! développeur `traces/shop/boutique-dioramas.bk2` (deux séances, deux achats), relevé par
//! `tools/bizhawk-lua/shop_releve.sh` (carnet `shop_film.lua`, état de départ `game.bin`).
//!
//! Image : comme pour la boutique de pièces, la page du cahier du jeu à chaque tour, avec en plus
//! la vitrine (le mode de l'ouverture de la boîte, son minuteur) et le tirage du diorama.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::GameBlock;
use hadron_sim::Rand;
use hadron_sim::adventure::Pad;
use hadron_sim::shop::items::ItemShop;

use crate::files::{hex_bytes, repo_root, rom, trace};

const DIR: &str = "traces/shop/boutique-dioramas/shots";

/// Une ligne `I` du carnet.
struct Tour {
    frame: u32,
    page: (u8, u8, u8, u16, i8, i32, [u8; 8], i32, i32, bool),
    bright_a: i8,
    frames: u8,
    pad: Pad,
}

fn tours(log: &str) -> Vec<Tour> {
    log.lines()
        .filter(|l| l.starts_with("I;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let n = |i: usize| f[i].parse::<i64>().expect(l);
            let boxes: Vec<u8> = f[10].split(',').map(|c| c.parse().expect(l)).collect();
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
                frame: n(1) as u32,
                // état, case, réponse, attente, luminosité B, argent, cases, mode, minuteur, prête
                page: (
                    n(2) as u8,
                    n(3) as u8,
                    n(4) as u8,
                    n(5) as u16,
                    n(6) as i8,
                    n(14) as i32,
                    boxes.try_into().expect("8 cases"),
                    n(11) as i32,
                    n(12) as i32,
                    n(13) != 0,
                ),
                bright_a: n(7) as i8,
                frames: n(8) as u8,
                pad,
            }
        })
        .collect()
}

/// Les deux séances du film : notre boutique, avec la manette, la durée et l'état du générateur
/// que le jeu a lus, écrit la même page que le jeu à chaque tour (état, case, réponse, attente,
/// luminosités, argent, cases, mode et minuteur de l'ouverture, prête) ; les deux dioramas
/// tirés sont ceux que le jeu a ajoutés à la collection.
#[test]
fn the_diorama_shop_film_replays() {
    let Some(rom) = rom() else { return };
    let (Some(log), Some(story)) = (
        trace(format!("{DIR}/shop_film.log")),
        trace(format!("{DIR}/story_film.log")),
    ) else {
        eprintln!("{DIR} absent : test ignoré.");
        return;
    };
    let game = std::fs::read(repo_root().join(DIR).join("game.bin")).expect("game.bin");
    let game = GameBlock::from_bytes(&game).expect("bloc de partie");
    let name_class = game.bytes(0x28, 1)[0];
    let opened = story
        .lines()
        .find(|l| l.starts_with("SC;") && l.split(';').nth(2) == Some("50"))
        .expect("ShopOpen");
    let name_bytes = hex_bytes(opened.split(';').nth(3).expect("octets"));
    let name: String = name_bytes[4..12]
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    let sheet = hadron_assets::load_shop_sheet(rom, &name).expect("fiche");
    let (boxes, prices) = hadron_assets::item_shop_boxes(&sheet);
    let table = hadron_assets::diorama_chances(rom);
    assert_eq!(table.len(), 0x38, "table des dioramas");
    // Les tirages : l'état du générateur juste avant chaque appel, par image.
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
    let tours = tours(&log);
    // Les séances : chaque retour à l'état 0 après une fin rouvre une boutique neuve.
    let mut shop: Option<ItemShop> = None;
    let mut sessions = 0;
    let mut drawn = Vec::new();
    for (k, t) in tours.iter().enumerate() {
        if t.page.0 == 0 && shop.as_ref().is_none_or(|s| s.state == 8) {
            shop = Some(ItemShop::new(
                boxes,
                prices,
                t.page.5 as u32,
                name_class,
                table.clone(),
            ));
            sessions += 1;
        }
        let shop = shop.as_mut().expect("boutique ouverte");
        shop.begin(t.frames);
        let v = &shop.viewer;
        let ours = (
            shop.state,
            shop.cursor,
            shop.answer,
            shop.wait,
            shop.bright_b,
            shop.money as i32,
            shop.boxes,
            v.mode,
            v.timer,
            v.ready,
        );
        assert_eq!(
            ours, t.page,
            "tour {k} (image {}) : état, case, réponse, attente, luminosité B, argent, cases, mode, minuteur, prête",
            t.frame
        );
        assert_eq!(
            shop.bright_a, t.bright_a,
            "tour {k} (image {}) : luminosité A",
            t.frame
        );
        // Le tirage du tour : noté entre l'entrée de ce tour et celle du suivant (un tour peut
        // chevaucher deux images).
        let next = tours.get(k + 1).map_or(u32::MAX, |n| n.frame);
        let mut rand = Rand::from_seed(
            draws
                .iter()
                .find(|d| (t.frame..next).contains(&d.0))
                .map_or(0, |d| d.1),
        );
        let mut pad = t.pad.clone();
        shop.finish(&mut pad, &mut rand);
        if let Some(b) = &shop.bought {
            drawn.push(b.diorama.clone());
        }
    }
    assert_eq!(sessions, 2, "séances");
    assert_eq!(drawn.len(), 2, "achats : {drawn:?}");
    // Les dioramas tirés, donnés à la partie de départ : la table des dioramas et des objets
    // (avant +0xE4) et l'argent identiques à la partie du jeu à la fin du film.
    let Ok(end) = std::fs::read(repo_root().join(DIR).join("game_end.bin")) else {
        eprintln!("{DIR}/game_end.bin absent : fin non jugée.");
        return;
    };
    let mut block = game.to_bytes();
    for name in &drawn {
        assert!(
            hadron_assets::give_part(rom, &mut block, 13, name, 1),
            "{name}"
        );
    }
    block[0x18..0x1C].copy_from_slice(&(shop.expect("boutique").money as i32).to_le_bytes());
    let differ: Vec<usize> = (0x18..0xE4).filter(|&i| block[i] != end[i]).collect();
    assert!(
        differ.is_empty(),
        "dioramas {drawn:?} : octets différents {differ:x?}"
    );
}

/// Les cinq boîtes (`ITM20` à `ITM24`) s'ouvrent en même temps : la première de leurs animations
/// finie (`ItemViewAnyAnimFinished`) l'est à la même image, celle mesurée sur `ITM20` ; le
/// redressement d'avant ne dépend pas de la boîte (`RotTweenStart`, durée fixe).
#[test]
fn every_diorama_box_opens_in_the_same_time() {
    let Some(rom) = rom() else { return };
    for k in 0..5 {
        let file = format!("ITM2{k}");
        let lengths = hadron_assets::load_item(rom, &file)
            .expect("boîte")
            .setup()
            .anim_lengths;
        let first = lengths.into_iter().flatten().min().map(u32::from);
        assert_eq!(
            first,
            Some(hadron_sim::shop::items::BOX_ANIM_STEPS),
            "{file} : {lengths:?}"
        );
    }
}
