//! Les écrans de l'arcade : les images posées comme le jeu (états 2D relevés,
//! `traces/teleport/arcade_score/states/arcade_<image>/` : `HADRON_SUB=states HADRON_EVERY=0
//! HADRON_PROBE=… HADRON_WATCH=… sh tools/bizhawk-lua/arcade_screens.sh arcade_score`).

use hadron_assets::{ArcadeArt, ArcadeGenre, arcade_vram as v};

use crate::files::{repo_root, rom};

/// La mémoire d'un moteur relevée : fonds, sprites, palette standard, palette étendue des sprites.
struct Engine {
    bg: Vec<u8>,
    obj: Vec<u8>,
    palette: Vec<u8>,
    obj_ext: Vec<u8>,
}

/// L'état 2D de l'image `frame` du film (61 002 : l'image de l'émulateur au départ du film).
fn state(frame: usize) -> Option<[Engine; 2]> {
    let dir = repo_root().join(format!(
        "traces/teleport/arcade_score/states/arcade_{}",
        61002 + frame
    ));
    let read = |f: &str| std::fs::read(dir.join(f)).ok();
    let pal = read("pal.bin")?;
    Some([
        Engine {
            bg: read("bg_a.bin")?,
            obj: read("obj_a.bin")?,
            palette: pal[..0x400].to_vec(),
            obj_ext: read("extpal_G.bin")?,
        },
        Engine {
            bg: read("bg_b.bin")?,
            obj: read("obj_b.bin")?,
            palette: pal[0x400..].to_vec(),
            obj_ext: read("extpal_I.bin")?,
        },
    ])
}

/// Compare ce que `ArcadeArt::place` pose pour `genre` à la mémoire `game` : les zones posées,
/// octet pour octet. `skip_maps` : les cartes de BG2 et BG3 changées depuis (la question).
fn check(art: &ArcadeArt, name: &str, genre: ArcadeGenre, game: &Engine, question: bool) {
    let (mut bg, mut obj, mut palette, mut obj_ext) = (
        vec![0u8; 0x20000],
        vec![0u8; 0x20000],
        vec![0u8; 0x400],
        vec![0u8; 0x2000],
    );
    art.place(genre, &mut bg, &mut obj, &mut palette, &mut obj_ext);
    if question {
        art.place_question(true, &mut bg);
    }
    let mut zones = vec![
        ("tuiles du mur", v::BACK_TILES, art.back_tiles.len()),
        ("carte du mur", v::BACK_MAP, art.back_map.len()),
        ("tuiles des cadres", v::WINDOW_TILES, art.window_tiles.len()),
        ("carte de BG2", v::MAPS[1], 0x800),
        ("carte de BG3", v::MAPS[2], 0x800),
    ];
    if genre != ArcadeGenre::Get {
        zones.push(("carte de BG1", v::MAPS[0], 0x800));
    }
    for (what, at, n) in zones {
        let n = n.min(bg.len() - at);
        let differ = (at..at + n).filter(|&i| bg[i] != game.bg[i]).count();
        assert_eq!(differ, 0, "{name} : {what} ({n} octets en {at:#X})");
    }
    // Les tuiles des sprites, hors de celles du texte (depuis `0x1D000`).
    let n = art.sprites(genre).tiles.len().min(0x1D000);
    let differ = (0..n).filter(|&i| obj[i] != game.obj[i]).count();
    assert_eq!(differ, 0, "{name} : tuiles des sprites ({n} octets)");
    let differ: Vec<usize> = (0..0x200)
        .filter(|&i| palette[i] != game.palette[i])
        .map(|i| i / 2)
        .collect();
    assert!(differ.is_empty(), "{name} : couleurs des fonds {differ:?}");
    // La palette étendue des sprites, hors des couleurs 0x48 à 0x4B du moteur B : la couleur qui
    // pulse (`PalColorPulseTick(V + 0x7C, 0x90, 0x20, …)`), réécrite par la scène.
    let differ: Vec<usize> = (0..0x2000)
        .filter(|&i| !(0x90..0x98).contains(&i) && obj_ext[i] != game.obj_ext[i])
        .map(|i| i / 2)
        .collect();
    assert!(
        differ.is_empty(),
        "{name} : couleurs étendues des sprites {differ:?}"
    );
}

#[test]
fn the_screens_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_arcade_art(rom).expect("images");
    use ArcadeGenre::{Clearance, Get, Score, Select, Sheet};
    // (image du film, genre du moteur A, genre du moteur B, la question posée)
    let cases = [
        (360, Some(Sheet), Select, false),
        (390, Some(Sheet), Select, true),
        (2300, None, Clearance, false),
        (2900, Some(Sheet), Score, false),
        (12262, Some(Get), Score, false),
    ];
    let mut seen = 0;
    for (frame, a, b, question) in cases {
        let Some([game_a, game_b]) = state(frame) else {
            continue;
        };
        seen += 1;
        if let Some(a) = a {
            check(&art, &format!("image {frame}, moteur A"), a, &game_a, false);
        }
        check(
            &art,
            &format!("image {frame}, moteur B"),
            b,
            &game_b,
            question,
        );
    }
    if seen == 0 {
        eprintln!("relevé traces/teleport/arcade_score/states absent : test ignoré.");
    }
}
