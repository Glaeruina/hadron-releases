//! L'écran du haut de Battle Data contre les captures de BizHawk (EXP-067, Battle Data, partie
//! d1d) : les séances des deux films rejouées tour par tour, le haut rendu après chaque tour et
//! comparé pixel par pixel à chaque capture (`traces/menus/battle*/<image>.png`, 256 × 384 : le
//! haut puis le bas ; seul le haut est jugé), fondus d'entrée et de sortie compris.
//!
//! Même minutage qu'Items (`items_top_frames`) : la capture de l'image N montre le dernier tour
//! dont la fin d'image est passée au plus tard à N − LAG `[CRA][CONFIRMÉ EXP-067]` ; avant le
//! premier dessin, noir ; les deux premières images d'une séance montrent encore l'écran d'avant.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::battle_data_scene::{BattleDataArt, BattleDataScene};
use hadron_rom::Rom;

use crate::battle_data_replay::{FILMS, content};
use crate::files::{repo_root, rom};

/// Le retard de la capture sur la fin d'image du tour qu'elle montre.
const LAG: i64 = 2;

/// Les images de départ des séances (lignes `V`).
fn session_starts(text: &str) -> Vec<i64> {
    text.lines()
        .filter(|l| l.starts_with("V;"))
        .map(|l| l.split(';').nth(1).unwrap().parse().unwrap())
        .collect()
}

/// Les écarts : (film, image, pixels différents).
type Misses = Vec<(&'static str, i64, usize)>;

/// Les captures jugées avec chaque retard de `lags`, en un seul passage (le film rejoué et
/// chaque capture lue une seule fois) : (comparées, écarts du haut) pour chaque retard, dans
/// l'ordre de `lags`.
fn judge(rom: &Rom, lags: &[i64]) -> Vec<(usize, Misses)> {
    let art = BattleDataArt::load(rom).expect("images");
    let black = [0u8, 0, 0, 255].repeat(256 * 192);
    let mut results: Vec<(usize, Misses)> = vec![(0, Vec::new()); lags.len()];
    for dir in FILMS {
        let Some((content, sessions)) = content(rom, dir) else {
            eprintln!("{dir} absent : film ignoré.");
            continue;
        };
        let text = std::fs::read_to_string(repo_root().join(dir).join("battle.log")).unwrap();
        for (session, start) in sessions.iter().zip(session_starts(&text)) {
            let mut scene = BattleDataScene::new(content.clone(), &art, false);
            // La mise en place (fin d'image), puis un dessin par tour.
            let mut drawn = vec![(session.setup_end, scene.top_image())];
            for tour in &session.tours {
                scene.tour(tour.pad[3], tour.pad[1], tour.t[9] as i32);
                drawn.push((tour.frame_end, scene.top_image()));
            }
            for frame in start..=session.exit {
                let path = repo_root().join(dir).join(format!("{frame:05}.png"));
                let Ok(capture) = image::open(path) else {
                    continue;
                };
                let capture = capture.to_rgba8().into_raw();
                let top = &capture[..256 * 192 * 4];
                if frame < start + 2 {
                    // L'écran d'avant, qui s'éteint : ni noir, ni le nôtre.
                    assert_ne!(top, &black[..], "{dir} : image {frame}");
                    continue;
                }
                // Les tours déjà jugés sur cette capture et leur écart : un autre retard qui
                // tombe sur le même tour montre la même image.
                let mut seen: Vec<(Option<usize>, Option<usize>)> = Vec::new();
                for (&lag, (compared, bad)) in lags.iter().zip(results.iter_mut()) {
                    let k = drawn.iter().rposition(|d| d.0 <= frame - lag);
                    *compared += 1;
                    let miss = match seen.iter().find(|s| s.0 == k) {
                        Some(&(_, miss)) => miss,
                        None => {
                            let ours = k.map_or(&black, |k| &drawn[k].1);
                            let miss = (ours[..] != *top).then(|| {
                                ours.chunks(4)
                                    .zip(top.chunks(4))
                                    .filter(|(a, b)| a != b)
                                    .count()
                            });
                            seen.push((k, miss));
                            miss
                        }
                    };
                    if let Some(n) = miss {
                        bad.push((dir, frame, n));
                    }
                }
            }
        }
    }
    results
}

/// Le juge, et ses témoins dans le même passage : un retard d'une image de trop ou de moins
/// fait échouer des centaines de captures (le juge sait voir un décalage).
#[test]
#[ignore = "lent (≈ 65 s dans la batterie complète, le juge et ses témoins) : --include-ignored à la clôture d'une étape"]
fn the_top_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let shifted = [LAG - 1, LAG + 1];
    let results = judge(rom, &[LAG, shifted[0], shifted[1]]);
    let (compared, bad) = &results[0];
    if *compared == 0 {
        eprintln!("traces/menus/battle absent : test ignoré.");
        return;
    }
    for (lag, (compared, bad)) in shifted.iter().zip(&results[1..]) {
        eprintln!(
            "témoin, retard {lag} : {} captures sur {compared} différentes",
            bad.len()
        );
        assert!(bad.len() > 100, "le retard {lag} aurait dû échouer");
    }
    eprintln!(
        "{compared} captures ; écran du haut différent : {} {:?}",
        bad.len(),
        &bad[..bad.len().min(20)]
    );
    assert!(bad.is_empty(), "écrans du haut différents des captures");
}
