//! La boutique de pièces rejouée contre le jeu (12.4, jour 2, partie c, EXP-073) : le film du
//! développeur `traces/shop/boutique-pieces.bk2`, relevé par `tools/bizhawk-lua/shop_releve.sh`
//! (carnet `shop_film.lua`, état de départ `game.bin`).
//!
//! Image : le jeu a noté à chaque tour la page de son cahier (l'état, le rayon, le curseur,
//! l'argent…) et la manette qu'il allait lire. On rend la même manette à notre boutique, tour par
//! tour, et sa page doit être la même que celle du jeu au tour suivant.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_formats::GameBlock;
use hadron_sim::adventure::Pad;
use hadron_sim::shop::parts::{Deal, PartsShop};

use crate::files::{hex_bytes, repo_root, rom, trace};

const DIR: &str = "traces/shop/boutique-pieces/shots";

/// Une ligne `P` du carnet.
struct Tour {
    frame: u32,
    state: u8,
    shelf: u8,
    cursor: u8,
    top: u8,
    lines: u8,
    answer: u8,
    wait: u16,
    bright_b: i8,
    bright_a: i8,
    frames: u8,
    counts: Vec<usize>,
    money: u32,
    pad: Pad,
}

fn tours(log: &str) -> Vec<Tour> {
    log.lines()
        .filter(|l| l.starts_with("P;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let n = |i: usize| f[i].parse::<i64>().expect(l);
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
                state: n(2) as u8,
                shelf: n(3) as u8,
                cursor: n(4) as u8,
                top: n(5) as u8,
                lines: n(6) as u8,
                answer: n(7) as u8,
                wait: n(8) as u16,
                bright_b: n(9) as i8,
                bright_a: n(10) as i8,
                frames: n(11) as u8,
                counts: f[13].split(',').map(|c| c.parse().expect(l)).collect(),
                money: n(14) as u32,
                pad,
            }
        })
        .collect()
}

/// Le nom de fiche de la commande `ShopOpen` (code 0x32) du carnet de l'histoire.
fn shop_name(story: &str) -> String {
    let line = story
        .lines()
        .find(|l| l.starts_with("SC;") && l.split(';').nth(2) == Some("50"))
        .expect("ShopOpen dans story_film.log");
    let bytes = hex_bytes(line.split(';').nth(3).expect("octets"));
    let name = &bytes[4..12];
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

/// Chaque tour du film : notre boutique, avec la manette et la durée que le jeu a lues, écrit
/// la même page que le jeu (état, rayon, curseur, haut de la liste, lignes, réponse, attente,
/// luminosités, argent) ; les rayons ont le même nombre de lignes.
#[test]
fn the_parts_shop_film_replays() {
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
    let name = shop_name(&story);
    let sheet = hadron_assets::load_shop_sheet(rom, &name).expect("fiche de la boutique");
    let tours = tours(&log);
    assert!(tours.len() > 2000, "{} tours", tours.len());
    let shelves = hadron_assets::parts_shop_shelves(rom, &game, &sheet);
    let counts: Vec<usize> = shelves.iter().map(Vec::len).collect();
    assert_eq!(counts, tours[0].counts, "lignes des rayons de {name}");
    let mut shop = PartsShop::new(shelves, tours[0].money);
    let mut bought = 0;
    let mut deals = Vec::new();
    for (k, t) in tours.iter().enumerate() {
        let ours = (
            shop.state,
            shop.shelf,
            shop.cursor,
            shop.top,
            shop.lines,
            shop.answer,
            shop.wait,
            shop.bright_b,
            shop.money,
        );
        let game = (
            t.state, t.shelf, t.cursor, t.top, t.lines, t.answer, t.wait, t.bright_b, t.money,
        );
        assert_eq!(
            ours, game,
            "tour {k} (image {}) : état, rayon, curseur, haut, lignes, réponse, attente, luminosité B, argent",
            t.frame
        );
        let mut pad = t.pad.clone();
        let exit = shop.tour(&mut pad, t.frames);
        assert_eq!(
            shop.bright_a, t.bright_a,
            "tour {k} (image {}) : luminosité A",
            t.frame
        );
        bought += shop
            .deals
            .iter()
            .filter(|d| matches!(d, Deal::Bought { .. }))
            .count();
        deals.extend(shop.deals.iter().cloned());
        if let Some(exit) = exit {
            assert_eq!(k + 1, tours.len(), "sortie au tour {k} : {exit:?}");
        }
    }
    assert_eq!(bought, 5, "achats");
    // Les achats et les pièces vues, appliqués à la partie de départ : l'argent et la table des
    // pièces possédées (+0xE4 à +0x216) identiques à la partie du jeu à la fin du film.
    let Ok(end) = std::fs::read(repo_root().join(DIR).join("game_end.bin")) else {
        eprintln!("{DIR}/game_end.bin absent : fin non jugée.");
        return;
    };
    let mut block = game.to_bytes();
    for deal in &deals {
        hadron_assets::store_deal(rom, &mut block, deal);
    }
    hadron_assets::store_money(&mut block, shop.money);
    let differ: Vec<usize> = (0x18..0x216)
        .filter(|&i| !(0x1C..0xE4).contains(&i) && block[i] != end[i])
        .collect();
    assert!(differ.is_empty(), "octets différents {differ:x?}");
    assert_eq!(shop.state, 11, "la boutique fermée à la fin du film");
}
