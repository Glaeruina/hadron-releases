//! Les deux écrans d'Items contre les captures de BizHawk (EXP-067, Items, parties d1d et d2d) :
//! les séances des deux films rejouées tour par tour, les deux écrans rendus après chaque tour
//! (le bas avec l'objet en 3D, `ItemPainter`) et comparés pixel par pixel à chaque capture
//! (`traces/menus/items*/<image>.png`, 256 × 384 : le haut puis le bas), fondus d'entrée et de
//! sortie compris.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::item_view::ItemPainter;
use hadron_client::items_scene::{ItemsArt, ItemsBottom, ItemsScene};
use hadron_rom::Rom;

use crate::files::{repo_root, rom};
use crate::items_replay::{FILMS, Film, LoggedSession, film, open, play};

/// Le retard de la capture sur la fin d'image (`FrameEnd`) du tour qu'elle montre : la capture
/// de l'image N montre le dernier tour dont la fin d'image est passée au plus tard à N − LAG
/// (la mémoire relevée, elle, n'a que N − 1) `[CRA][CONFIRMÉ EXP-067]`, pour les deux écrans.
/// L'objet (la couche 3D) suit l'échange des tampons 3D (l'entrée de `PartsViewerFrameEnd`,
/// l'image du tour dans le carnet) : la capture de l'image N montre l'objet du dernier tour dont
/// l'échange est passé au plus tard à N − LAG − 1 (comme le juge de l'objet seul), s'il en
/// dessine un ; sinon, celui du tour de la 2D. Un tour ordinaire finit deux images après son
/// échange : l'objet a alors une image d'avance sur la 2D, visible aux apparitions ; une image
/// vide n'a pas d'avance (les disparitions suivent la 2D) `[CRA][CONFIRMÉ EXP-067]`. Avant le premier dessin, l'écran est noir (registre à
/// −16). Les deux premières images d'une
/// séance montrent encore l'écran d'avant, qui s'éteint : le registre noir (ligne `B` de l'image
/// de départ + 1) ne se voit qu'une image plus tard.
const LAG: i64 = 2;

/// Le dessin d'un tour : sa fin d'image, l'écran du haut, l'écran du bas avec l'objet du même
/// tour, et avec celui du tour suivant.
struct Drawn {
    frame_end: i64,
    /// L'image de l'échange des tampons 3D (entrée de `PartsViewerFrameEnd`, l'image du tour).
    swap: i64,
    top: Vec<u8>,
    bottom: Vec<u8>,
    bottom_next_3d: Vec<u8>,
    /// L'objet est dessiné à ce tour.
    has_object: bool,
}

/// Les dessins d'une séance : la mise en place (index 0), puis un par tour.
fn drawings(rom: &Rom, scene: &mut ItemsScene, film: &Film, session: &LoggedSession) -> Vec<Drawn> {
    let mut painter = ItemPainter::default();
    let mut out: Vec<Drawn> = Vec::new();
    // La mémoire du bas du tour d'avant, pour la peindre avec l'objet de ce tour.
    let mut previous: Option<(ItemsBottom, i32)> = None;
    let mut draw = |scene: &ItemsScene, frame_end, swap, out: &mut Vec<Drawn>| {
        let layer = painter.paint(rom, &scene.item_drawn).expect("objet");
        if let (Some((bottom, brightness)), Some(last)) = (&previous, out.last_mut()) {
            last.bottom_next_3d = bottom.image(*brightness, layer.as_ref()).0;
        }
        let bottom = scene.bottom_image(layer.as_ref()).0;
        out.push(Drawn {
            frame_end,
            swap,
            top: scene.top_image(),
            bottom_next_3d: bottom.clone(),
            bottom,
            has_object: layer.is_some(),
        });
        previous = Some((scene.bottom.clone(), scene.bottom_brightness()));
    };
    draw(scene, session.setup_end, session.setup_end, &mut out);
    let mut touching = false;
    for (k, tour) in session.tours.iter().enumerate() {
        play(scene, film, session, k, &mut touching);
        draw(scene, tour.frame_end, tour.image, &mut out);
    }
    out
}

/// Les images de départ des séances (lignes `V`).
fn session_starts(text: &str) -> Vec<i64> {
    text.lines()
        .filter(|l| l.starts_with("V;"))
        .map(|l| l.split(';').nth(1).unwrap().parse().unwrap())
        .collect()
}

/// Les écarts d'un écran : (film, image, pixels différents).
type Misses = Vec<(&'static str, i64, usize)>;

/// Une manière de juger : le retard des captures sur la 2D, et si l'objet a une image d'avance
/// sur la 2D (sinon, il se montre avec la 2D de son tour : le témoin).
type Variant = (i64, bool);

/// Sur une capture : les images déjà jugées (le tour, l'avance appliquée) et leurs écarts
/// (pixels différents en haut, en bas).
type Seen = Vec<((Option<usize>, bool), (Option<usize>, Option<usize>))>;

/// Les captures jugées de chaque manière de `variants`, en un seul passage (le film rejoué et
/// chaque capture lue une seule fois) : (comparées, écarts du haut, écarts du bas) pour chaque
/// manière, dans l'ordre de `variants`.
fn judge(rom: &Rom, variants: &[Variant]) -> Vec<(usize, Misses, Misses)> {
    let art = ItemsArt::load(rom).expect("images");
    let black = [0u8, 0, 0, 255].repeat(256 * 192);
    let mut results: Vec<(usize, Misses, Misses)> =
        vec![(0, Vec::new(), Vec::new()); variants.len()];
    let misses = |ours: &[u8], game: &[u8]| {
        ours.chunks(4)
            .zip(game.chunks(4))
            .filter(|(a, b)| a != b)
            .count()
    };
    for dir in FILMS {
        let Ok(text) = std::fs::read_to_string(repo_root().join(dir).join("items.log")) else {
            eprintln!("{dir} absent : film ignoré.");
            continue;
        };
        let film = film(rom, dir).expect("film");
        for (session, start) in film.sessions.iter().zip(session_starts(&text)) {
            let mut scene = open(&film, &art);
            let drawn = drawings(rom, &mut scene, &film, session);
            for frame in start..=session.exit {
                let path = repo_root().join(dir).join(format!("{frame:05}.png"));
                let Ok(capture) = image::open(path) else {
                    continue;
                };
                let capture = capture.to_rgba8().into_raw();
                let (top, bottom) = capture.split_at(256 * 192 * 4);
                if frame < start + 2 {
                    // L'écran d'avant, qui s'éteint : ni noir, ni le nôtre.
                    assert_ne!(top, black, "{dir} : image {frame}");
                    continue;
                }
                // Les images déjà jugées sur cette capture (le tour, l'avance appliquée) et
                // leurs écarts : une autre manière qui tombe sur les mêmes montre la même chose.
                let mut seen: Seen = Vec::new();
                for (&(lag, ahead_3d), (compared, top_bad, bottom_bad)) in
                    variants.iter().zip(results.iter_mut())
                {
                    let k = drawn.iter().rposition(|d| d.frame_end <= frame - lag);
                    // L'objet : le dernier tour dont l'échange des tampons est passé au plus
                    // tard à N − LAG − 1.
                    let k3 = drawn.iter().rposition(|d| d.swap < frame - lag);
                    // L'objet du tour suivant, s'il en dessine un (une image vide n'a pas
                    // d'avance).
                    let ahead = k.is_some_and(|k| {
                        ahead_3d && k3.is_some_and(|k3| k3 > k && drawn[k3].has_object)
                    });
                    *compared += 1;
                    let (top_miss, bottom_miss) = match seen.iter().find(|s| s.0 == (k, ahead)) {
                        Some(&(_, found)) => found,
                        None => {
                            let (ours_top, ours_bottom) = k.map_or((&black, &black), |k| {
                                let d = &drawn[k];
                                (&d.top, if ahead { &d.bottom_next_3d } else { &d.bottom })
                            });
                            let found = (
                                (ours_top[..] != *top).then(|| misses(ours_top, top)),
                                (ours_bottom[..] != *bottom).then(|| misses(ours_bottom, bottom)),
                            );
                            seen.push(((k, ahead), found));
                            found
                        }
                    };
                    if let Some(n) = top_miss {
                        top_bad.push((dir, frame, n));
                    }
                    if let Some(n) = bottom_miss {
                        bottom_bad.push((dir, frame, n));
                    }
                }
            }
        }
    }
    results
}

/// Le juge, et ses témoins dans le même passage :
/// - sans l'avance de l'objet, les captures des apparitions et des disparitions diffèrent ;
/// - un retard d'une image de trop ou de moins fait échouer des centaines de captures, sur
///   chaque écran (le juge sait voir un décalage).
#[test]
#[ignore = "lent (≈ 49 s dans la batterie complète, le juge et ses témoins) : --include-ignored à la clôture d'une étape"]
fn both_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    let shifted = [LAG - 1, LAG + 1];
    let results = judge(
        rom,
        &[
            (LAG, true),
            (LAG, false),
            (shifted[0], true),
            (shifted[1], true),
        ],
    );
    let (compared, top_bad, bottom_bad) = &results[0];
    if *compared == 0 {
        eprintln!("traces/menus/items absent : test ignoré.");
        return;
    }
    let (_, _, no_ahead_bottom) = &results[1];
    eprintln!(
        "témoin, objet sans avance : {} captures du bas différentes",
        no_ahead_bottom.len()
    );
    assert!(
        !no_ahead_bottom.is_empty(),
        "l'avance de l'objet ne se voit pas"
    );
    for (lag, (compared, top_bad, bottom_bad)) in shifted.iter().zip(&results[2..]) {
        eprintln!(
            "témoin, retard {lag} : {} captures du haut et {} du bas sur {compared} différentes",
            top_bad.len(),
            bottom_bad.len()
        );
        assert!(
            top_bad.len() > 200,
            "le retard {lag} aurait dû échouer (haut)"
        );
        assert!(
            bottom_bad.len() > 200,
            "le retard {lag} aurait dû échouer (bas)"
        );
    }
    eprintln!(
        "{compared} captures ; écran du haut différent : {} {top_bad:?} ; écran du bas \
         différent : {} {:?}",
        top_bad.len(),
        bottom_bad.len(),
        &bottom_bad[..bottom_bad.len().min(20)]
    );
    assert!(top_bad.is_empty(), "écrans du haut différents des captures");
    assert!(
        bottom_bad.is_empty(),
        "écrans du bas différents des captures"
    );
}
