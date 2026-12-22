//! L'écran du bas de Battle Data contre les captures de BizHawk (EXP-067, Battle Data, partie
//! d2d) : les séances des deux films rejouées tour par tour, le bas rendu (la 2D du tour, la 3D
//! d'un tour, `BattleDataPainter`) et comparé pixel par pixel à chaque capture
//! (`traces/menus/battle*/<image>.png`, 256 × 384 : le haut puis le bas), fondus compris.
//!
//! Le minutage : la 2D de la capture N est celle du dernier tour dont la fin d'image est passée
//! au plus tard à N − 2 (comme le haut et Items) ; la 3D est celle du dernier tour dont
//! l'échange des tampons a pris effet au plus tard à N − `LAG_3D` : un échange (`SWAP_BUFFERS`,
//! relevé avec sa ligne de balayage, lignes `W` de `traces/menus/battle_swap*/battle.log`) prend
//! effet au retour de balayage suivant, celui de son image s'il tombe avant la ligne 192, celui
//! de l'image d'après sinon.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::battle_data_scene::{
    BattleDataArt, BattleDataBottom, BattleDataPainter, BattleDataScene,
};
use hadron_rom::Rom;

use crate::battle_data_replay::{FILMS, content};
use crate::files::{repo_root, rom};

/// Les carnets avec les échanges (`W`), du même film que [`FILMS`] (dans le même ordre).
const SWAPS: [&str; 3] = [
    "traces/menus/battle_swap",
    "traces/menus/battle_swap_unlock",
    "traces/menus/battle_icons",
];

/// Le retard de la capture sur la fin d'image du tour dont elle montre la 2D.
const LAG: i64 = 2;
/// Le retard de la capture sur la prise d'effet de l'échange dont elle montre la 3D.
const LAG_3D: i64 = 2;

/// Un tour : sa fin d'image, la prise d'effet de son échange, son bas en 2D (mémoire,
/// luminosité, défilement de BG1), sa 3D.
struct Drawn {
    frame_end: i64,
    latch: i64,
    bottom: BattleDataBottom,
    brightness: i32,
    scroll: i32,
    layer: Option<hadron_client::hd::Painted>,
    table: (u32, i16),
    shown: (usize, usize),
}

/// Les images de départ des séances (lignes `V`).
fn session_starts(text: &str) -> Vec<i64> {
    text.lines()
        .filter(|l| l.starts_with("V;"))
        .map(|l| l.split(';').nth(1).unwrap().parse().unwrap())
        .collect()
}

/// Les prises d'effet des échanges de chaque séance : la mise en place, puis un par tour (le
/// premier échange qui suit l'entrée de `PartsViewerFrameEnd`).
fn latches(text: &str) -> Vec<Vec<i64>> {
    let mut out: Vec<Vec<i64>> = Vec::new();
    let mut last = None;
    let mut waiting = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" => {
                out.push(Vec::new());
                last = None;
                waiting = false;
            }
            "W" => {
                let (image, line): (i64, i64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                let latch = image + i64::from(line >= 192);
                if waiting {
                    out.last_mut().expect("séance").push(latch);
                    waiting = false;
                } else {
                    last = Some(latch);
                }
            }
            "T" => {
                let session = out.last_mut().expect("séance");
                if session.is_empty() {
                    session.push(last.unwrap_or(0));
                }
                waiting = true;
            }
            _ => {}
        }
    }
    out
}

/// Les écarts : (film, image, pixels différents, dans la fenêtre d'un tour lent).
type Misses = Vec<(&'static str, i64, usize, bool)>;

/// Sur une capture : les tours (2D, 3D) déjà jugés et leur écart (pixels différents).
type Seen = Vec<((Option<usize>, Option<usize>), Option<usize>)>;

/// Les captures jugées avec chaque paire de retards `(lag, lag_3d)` (2D, 3D) de `lags`, en un
/// seul passage (le film rejoué et chaque capture lue une seule fois) : (comparées, écarts du
/// bas) pour chaque paire, dans l'ordre de `lags`.
fn judge(rom: &Rom, lags: &[(i64, i64)]) -> Vec<(usize, Misses)> {
    let art = BattleDataArt::load(rom).expect("images");
    let black = [0u8, 0, 0, 255].repeat(256 * 192);
    let mut results: Vec<(usize, Misses)> = vec![(0, Vec::new()); lags.len()];
    for (dir, swaps) in FILMS.iter().zip(SWAPS) {
        let Some((content, sessions)) = content(rom, dir) else {
            eprintln!("{dir} absent : film ignoré.");
            continue;
        };
        let Ok(swap_text) = std::fs::read_to_string(repo_root().join(swaps).join("battle.log"))
        else {
            eprintln!("{swaps} absent : film ignoré.");
            continue;
        };
        let text = std::fs::read_to_string(repo_root().join(dir).join("battle.log")).unwrap();
        let latches = latches(&swap_text);
        let mut painter = BattleDataPainter::load(rom, &content).expect("modèles");
        for ((session, start), latch) in sessions.iter().zip(session_starts(&text)).zip(&latches) {
            assert_eq!(latch.len(), session.tours.len() + 1, "{dir} : échanges");
            let mut scene = BattleDataScene::new(content.clone(), &art, false);
            let mut drawn = Vec::new();
            let mut push =
                |scene: &BattleDataScene, frame_end, latch, painter: &mut BattleDataPainter| {
                    drawn.push(Drawn {
                        frame_end,
                        latch,
                        bottom: scene.bottom.clone(),
                        brightness: scene.bottom_brightness(),
                        scroll: scene.view.table.bg_scroll(),
                        layer: painter.paint(scene),
                        table: (scene.view_drawn.table.flags, scene.view_drawn.table.angle),
                        shown: scene.shown_drawn,
                    });
                };
            push(&scene, session.setup_end, latch[0], &mut painter);
            for (k, tour) in session.tours.iter().enumerate() {
                scene.tour(tour.pad[3], tour.pad[1], tour.t[9] as i32);
                push(&scene, tour.frame_end, latch[k + 1], &mut painter);
            }
            for frame in start..=session.exit {
                let path = repo_root().join(dir).join(format!("{frame:05}.png"));
                let Ok(capture) = image::open(path) else {
                    continue;
                };
                let capture = capture.to_rgba8().into_raw();
                let bottom = &capture[256 * 192 * 4..];
                if frame < start + 2 {
                    // L'écran d'avant, qui s'éteint : ni noir, ni le nôtre.
                    assert_ne!(bottom, &black[..], "{dir} : image {frame}");
                    continue;
                }
                // La fenêtre d'un tour lent (plus de 2 images : un déchargement, une
                // décompression) : de la fin d'image du tour d'avant à la sienne + 2. Le jeu y
                // montre des états intermédiaires que nous n'imitons pas : le fond d'une arène
                // copié avant que son défilement soit remis à 0 ; l'arène quittée, dont les
                // polygones déjà envoyés sont peints avec les textures du Robo qui les
                // remplacent en mémoire vidéo.
                let slow = drawn.windows(2).any(|w| {
                    w[1].frame_end - w[0].frame_end > 2
                        && frame > w[0].frame_end
                        && frame <= w[1].frame_end + 2
                });
                // Les tours (2D, 3D) déjà jugés sur cette capture et leur écart : une autre
                // paire de retards qui tombe sur les mêmes tours montre la même image.
                let mut seen: Seen = Vec::new();
                for (i, (&(lag, lag_3d), (compared, bad))) in
                    lags.iter().zip(results.iter_mut()).enumerate()
                {
                    let k2 = drawn.iter().rposition(|d| d.frame_end <= frame - lag);
                    let k3 = drawn.iter().rposition(|d| d.latch <= frame - lag_3d);
                    *compared += 1;
                    if let Some(&(_, miss)) = seen.iter().find(|(k, _)| *k == (k2, k3)) {
                        if let Some(n) = miss {
                            bad.push((*dir, frame, n, slow));
                        }
                        continue;
                    }
                    let ours = match k2 {
                        None => black.clone(),
                        Some(k2) => {
                            let d = &drawn[k2];
                            let layer = k3.and_then(|k3| drawn[k3].layer.as_ref());
                            d.bottom.image(d.brightness, d.scroll, layer).0
                        }
                    };
                    // Les images écrites pour la première paire seulement (celle du juge).
                    if i == 0
                        && let Ok(dump) = std::env::var("HADRON_DUMP")
                        && dump.split(',').any(|d| d == format!("{dir}:{frame}"))
                    {
                        let out = std::env::temp_dir()
                            .join(format!("bd_{}_{frame}.png", dir.replace('/', "_")));
                        eprintln!(
                            "{dir}:{frame} : 2D du tour {k2:?} (fin {:?}), 3D du tour {k3:?} (effet {:?}, plateau {:?}, état {:?})",
                            k2.map(|k| drawn[k].frame_end),
                            k3.map(|k| drawn[k].latch),
                            k3.map(|k| drawn[k].table),
                            k3.map(|k| drawn[k].shown),
                        );
                        let mut both = ours.clone();
                        both.extend_from_slice(bottom);
                        image::RgbaImage::from_raw(256, 384, both)
                            .expect("image")
                            .save(out)
                            .expect("png");
                    }
                    let miss = (ours[..] != *bottom).then(|| {
                        ours.chunks(4)
                            .zip(bottom.chunks(4))
                            .filter(|(a, b)| a != b)
                            .count()
                    });
                    seen.push(((k2, k3), miss));
                    if let Some(n) = miss {
                        bad.push((*dir, frame, n, slow));
                    }
                }
            }
        }
    }
    results
}

/// Le juge, et son témoin dans le même passage : un retard de la 3D décalé d'une image doit
/// échouer (le juge voit le minutage).
#[test]
#[ignore = "lent (≈ 188 s dans la batterie complète, le juge et son témoin) : --include-ignored à la clôture d'une étape"]
fn the_bottom_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let shifted = [LAG_3D - 1, LAG_3D + 1];
    let mut lags = vec![(LAG, LAG_3D)];
    lags.extend(shifted.map(|lag_3d| (LAG, lag_3d)));
    let results = judge(rom, &lags);
    let (compared, bad) = &results[0];
    let compared = *compared;
    if compared == 0 {
        return;
    }
    for (lag_3d, (compared, bad)) in shifted.iter().zip(&results[1..]) {
        eprintln!(
            "témoin, retard de la 3D {lag_3d} : {} captures sur {compared} différentes",
            bad.len()
        );
        assert!(bad.len() > 100, "le retard {lag_3d} aurait dû échouer");
    }
    for dir in FILMS {
        let n = bad.iter().filter(|(d, ..)| *d == dir).count();
        eprintln!("{dir} : {n} écarts du bas");
    }
    let elsewhere: Vec<_> = bad.iter().filter(|b| !b.3).collect();
    eprintln!(
        "{compared} captures ; écran du bas différent : {} dans la fenêtre d'un tour lent (non          imité), {} ailleurs {:?}",
        bad.len() - elsewhere.len(),
        elsewhere.len(),
        &elsewhere[..elsewhere.len().min(40)]
    );
    assert!(
        elsewhere.is_empty(),
        "écrans du bas différents des captures"
    );
    assert!(
        bad.len() < 40,
        "trop d'écarts dans les tours lents : {}",
        bad.len()
    );
}
