//! Les logos et les films dans le client contre les captures du jeu (EXP-068, partie g5) :
//! `traces/movies/g1/` (`movie_film.lua`, les deux écrans à chaque image). On compare nos deux
//! écrans aux captures choisies là où le jeu montre une image entière, sans fondu ni
//! déchirure (repérées dans le relevé), sur 5 bits par couleur (les captures de BizHawk
//! passent par 6 bits).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::movie_scene::{LogosScene, MovieScene};

use crate::files::{repo_root, rom};

/// Les pixels d'une image différents de la capture (`offset` : 0 le haut, 192 le bas).
fn differing(ours: &[u8], capture: &image::RgbaImage, offset: u32) -> usize {
    (0..192)
        .flat_map(|y| (0..256).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let theirs = capture.get_pixel(x, y + offset).0;
            let i = 4 * (y * 256 + x) as usize;
            (0..3).any(|c| ours[i + c] >> 3 != theirs[c] >> 3)
        })
        .count()
}

/// La capture de l'image `frame` du relevé ; `None` (et un message) si elle manque.
fn capture(frame: u32) -> Option<image::RgbaImage> {
    let path = repo_root().join(format!("traces/movies/g1/{frame:05}.png"));
    let shot = image::open(&path).ok().map(|i| i.to_rgba8());
    if shot.is_none() {
        eprintln!("{} absent : test ignoré.", path.display());
    }
    shot
}

/// Compare nos deux écrans à une capture ; rend un message s'ils diffèrent.
fn compare(name: &str, (top, bottom): (Vec<u8>, Vec<u8>), frame: u32) -> Option<String> {
    let shot = capture(frame)?;
    let (t, b) = (differing(&top, &shot, 0), differing(&bottom, &shot, 192));
    (t + b > 0).then(|| format!("{name}, capture {frame} : {t} pixels en haut, {b} en bas"))
}

#[test]
fn the_films_look_like_the_game() {
    let Some(rom) = rom() else { return };
    let tables = hadron_assets::load_vx_tables(rom).expect("tables");
    let mut wrong = Vec::new();
    // (film, [(image du film, capture qui la montre entière)]).
    let cases: [(u32, &[(u32, u32)]); 2] = [
        (9, &[(7, 503), (12, 528), (18, 558), (27, 598)]),
        (
            3,
            &[
                (21, 11710),
                (81, 11950),
                (109, 12070),
                (172, 12350),
                (209, 12510),
            ],
        ),
    ];
    for (number, shots) in cases {
        let film = hadron_assets::load_film(rom, number).expect("film");
        let mut scene =
            MovieScene::new(&film, &tables, if number == 3 { 2 } else { 0 }).expect("film lisible");
        let mut shown = None; // l'image du film montrée après le dernier tour
        for &(image, frame) in shots {
            while shown != Some(image) {
                if scene.tour(0, None).advance {
                    shown = Some(shown.map_or(0, |k| k + 1));
                }
            }
            wrong.extend(compare(
                &format!("film {number}, image {image}"),
                scene.images(),
                frame,
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn the_logos_look_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_company_logos(rom).expect("logos");
    let mut scene = LogosScene::new(&art);
    // Notre tour 0 est l'image 91 du relevé (le premier cran, `movie_film.rs`).
    let mut wrong = Vec::new();
    let mut tour = 0;
    for (name, frame) in [("Nintendo", 150), ("Noise", 270), ("Actimagine", 370)] {
        while 91 + tour <= frame {
            scene.tour();
            tour += 1;
        }
        wrong.extend(compare(name, scene.images(), frame));
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
