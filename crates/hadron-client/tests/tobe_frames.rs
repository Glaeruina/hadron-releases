//! L'écran « à suivre » : ses deux écrans, image par image, contre les captures du jeu (12.6, T3,
//! EXP-073 ; relevés `traces/teleport/tobe21_yes/` et `tobe21_no/` : captures `releve/`,
//! carnet des tours `movie/tobe.log`, touches `play/play.keys`).
//!
//! Le carnet donne l'image de chaque tour (pendant l'écriture de la partie, un tour toutes les
//! deux images) ; chaque capture est comparée à notre dessin après les tours dont l'image, plus
//! le retard des captures, est passée.

use hadron_client::tobe_scene::{TobeArtSet, TobeScene};
use hadron_sim::adventure::Pad;

use crate::arcade_frames::{capture, crop, describe};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom};

/// Les images des tours et la luminosité de départ, lues dans le carnet (lignes `E`).
fn tours(film: &str) -> Option<(Vec<i64>, i32)> {
    let log =
        std::fs::read_to_string(repo_root().join(format!("traces/teleport/{film}/movie/tobe.log")))
            .ok()?;
    let lines: Vec<Vec<i64>> = log
        .lines()
        .filter(|l| l.starts_with("E;"))
        .map(|l| {
            l.split(';')
                .skip(1)
                .map(|x| x.parse().expect("nombre"))
                .collect()
        })
        .collect();
    let brightness = (lines.first()?[8] >> 12) as i32;
    Some((lines.iter().map(|v| v[0]).collect(), brightness))
}

/// Rejoue l'écran du film `film`, les captures en retard de `delay` images sur les tours ; rend
/// les images comparées et les différentes (image, pixels).
fn judge(film: &str, delay: i64) -> Option<(usize, Vec<(i64, usize)>)> {
    let rom = rom()?;
    let (tours, brightness) = tours(film)?;
    let dir = format!("traces/teleport/{film}");
    let keys = read_keys(
        &std::fs::read_to_string(repo_root().join(format!("{dir}/play/play.keys"))).ok()?,
    );
    let set = TobeArtSet::load(rom).expect("images");
    let mut scene = TobeScene::new(&set, brightness);
    let (first, last) = (tours[0], *tours.last().expect("tours"));
    let mut next = 0;
    let (mut seen, mut bad, mut shown) = (0, Vec::new(), 0);
    for frame in first..=last + delay {
        while next < tours.len() && tours[next] + delay <= frame {
            // Les touches lues à l'image du tour + 1 (le juge de la logique, `tobe::`).
            let image = tours[next];
            let (held, touch) = keys_at(&keys, image + 1);
            let (before, _) = keys_at(&keys, image);
            let pad = Pad {
                pressed: held & !before,
                ..Pad::default()
            };
            scene.screen.touch_held = touch;
            // Les images écoulées depuis le tour d'avant (deux pendant l'écriture de la partie).
            let frames = if next == 0 {
                1
            } else {
                (image - tours[next - 1]).max(1)
            };
            scene.tour(&set, &pad, frames as i32);
            next += 1;
        }
        let Some(c) = capture(&format!("{dir}/releve"), frame) else {
            continue;
        };
        let (top, bottom) = scene.images();
        let ours = [top, bottom].concat();
        seen += 1;
        let differing = (0..256 * 384)
            .filter(|i| c[4 * i..4 * i + 3] != ours[4 * i..4 * i + 3])
            .count();
        if differing == 0 {
            continue;
        }
        if shown < 3 || std::env::var("HADRON_DUMP").is_ok() {
            shown += 1;
            eprintln!("  {film} image {frame} : {}", describe(&c, &ours));
            crop("jeu", &c);
            crop("nous", &ours);
            let out = repo_root().join("target/tmp/tobe");
            std::fs::create_dir_all(&out).expect("dossier");
            image::save_buffer(
                out.join(format!("{film}_{frame}.png")),
                &ours,
                256,
                384,
                image::ColorType::Rgba8,
            )
            .expect("image");
        }
        bad.push((frame, differing));
    }
    // Reste connu : pendant l'écriture de la partie, la console fige (un tour toutes les deux
    // images) ; « Saving... » y paraît une image plus tard, et l'agrandissement et la rotation du
    // cube suivent son horloge réelle (un peu moins de deux images par tour) : quelques images
    // dans la fenêtre de l'écriture, bornées.
    let lag: Vec<i64> = tours
        .windows(2)
        .filter(|w| w[1] - w[0] == 2)
        .map(|w| w[1])
        .collect();
    let window = lag
        .first()
        .map_or(0..0, |&a| a - 2..lag.last().map_or(a, |&b| b) + 8);
    let (known, bad): (Vec<_>, Vec<_>) = bad
        .into_iter()
        .partition(|(frame, _)| window.contains(frame));
    eprintln!(
        "{film}, captures + {delay} : {} images différentes sur {seen}, {} dans l'écriture (reste connu, au plus {KNOWN}) ; premières {:?}",
        bad.len(),
        known.len(),
        &bad[..bad.len().min(20)]
    );
    assert!(
        known.len() <= KNOWN,
        "{film} : {} images différentes dans l'écriture",
        known.len()
    );
    Some((seen, bad))
}

/// Les images différentes permises pendant l'écriture de la partie.
const KNOWN: usize = 8;

fn delay() -> i64 {
    std::env::var("HADRON_DELAY")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(2)
}

/// *No* : la question, la droite, A ; le fondu de sortie.
#[test]
#[ignore = "juge de l'écran « à suivre » (captures)"]
fn the_no_answer_looks_like_the_game() {
    if let Some((_, bad)) = judge("tobe21_no", delay()) {
        assert!(
            bad.is_empty(),
            "tobe21_no : {} images différentes",
            bad.len()
        );
    }
}

/// *Yes* : la question, A ; « Saving... » et le cube ; le fondu de sortie.
#[test]
#[ignore = "juge de l'écran « à suivre » (captures)"]
fn the_yes_answer_looks_like_the_game() {
    if let Some((_, bad)) = judge("tobe21_yes", delay()) {
        assert!(
            bad.is_empty(),
            "tobe21_yes : {} images différentes",
            bad.len()
        );
    }
}

/// L'écran joué dans la boucle du client comme le script le demande (`PlayMovie 7` : état du jeu
/// `0x14`, `start_tobe`), avec les touches des relevés : chaque tour dessiné comme l'écran seul ;
/// *Yes* écrit la partie (état 2) ; fini, la boucle passe au film d'ouverture.
#[test]
#[ignore = "juge de 12.6 T3 (quelques secondes)"]
fn the_screen_plays_in_the_loop() {
    use hadron_client::adventure_flow::Step;
    let Some(rom) = rom() else { return };
    for (film, saves) in [("tobe21_no", false), ("tobe21_yes", true)] {
        let Some(mut flow) = crate::day1_flow::new_game_flow() else {
            return;
        };
        let Some((tours, brightness)) = tours(film) else {
            eprintln!("{film} absent : ignoré.");
            continue;
        };
        let keys = read_keys(
            &std::fs::read_to_string(
                repo_root().join(format!("traces/teleport/{film}/play/play.keys")),
            )
            .expect("touches"),
        );
        let set = TobeArtSet::load(rom).expect("images");
        let mut alone = TobeScene::new(&set, brightness);
        flow = flow
            .with_tobe(TobeArtSet::load(rom).expect("images"))
            .with_title(hadron_client::adventure_flow::TitleAssets::load(rom).expect("titre"));
        flow.step = flow.start_tobe();
        assert_eq!(flow.step, Step::Tobe);
        let mut saved = false;
        for (k, &image) in tours.iter().enumerate() {
            // La boucle lit la manette après le tour : les touches données à ce tour servent au
            // suivant (lues à l'image du tour + 1).
            let next = tours.get(k + 1).copied().unwrap_or(image + 1);
            let (held, _) = keys_at(&keys, next + 1);
            let pad = flow.map.field.pad.clone();
            alone.tour(&set, &pad, 1);
            flow.tour(held, 1);
            saved |= flow.game_saved;
            assert!(
                flow.screens() == alone.images(),
                "{film}, tour {k} (image {image})"
            );
        }
        assert_eq!(
            flow.step,
            Step::Movie,
            "{film} : le film d'ouverture après l'écran"
        );
        assert_eq!(saved, saves, "{film} : la partie écrite");
        if saves {
            let block = &flow.game.as_ref().expect("partie").0;
            assert_eq!(block[0x14], 2, "{film} : l'état de la partie");
        }
        eprintln!("{film} : {} tours identiques dans la boucle", tours.len());
    }
}
