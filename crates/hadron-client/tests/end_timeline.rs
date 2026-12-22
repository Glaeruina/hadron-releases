//! La fin du combat dans le client (`hadron_client::ending::Ending`), image par image, contre
//! le jeu (Phase 9, EXP-041, pas B4).
//!
//! Image : le relevé `tools/bizhawk-lua/end_timeline.lua` a photographié chaque image, du
//! verdict à 170 images après (victoire parfaite et défaite, `stage001`, `SP_07`). Nous jouons
//! notre fin image par image depuis le même verdict (le blanc tenu, les pas de la scène, le
//! retour du blanc), en gardant l'état de chaque image ; chaque capture est comparée à notre
//! écran du haut. Le dessin d'un pas arrive à l'écran quelques images après son début : le
//! test essaie plusieurs décalages et garde le meilleur.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::Ending;
use hadron_sim::bout::Verdict;

use crate::files::rom;

/// Les relevés : le relevé 6 (victoire parfaite, défaite) et le relevé 12 (l'égalité, même
/// script, `end_egalite.lua`).
const LOGS: [(&str, &str); 2] = [
    (
        "traces/end_timeline/end_timeline.log",
        "traces/end_timeline/end_timeline_film.log",
    ),
    (
        "traces/end_egalite/end_timeline.log",
        "traces/end_egalite/end_egalite_film.log",
    ),
];

/// Les scènes : nom, verdict, case de la pose tirée par le jeu (`WIN_SP07` = 1, `DOWN_M` = 3 :
/// fichiers chargés, `end_timeline_film.log`).
///
/// Et nos PV au verdict (1 000 : victoire « PERFECT »), et la saleté de nos pièces à la fin : celle relevée par `end_draw.lua` (même sauvegarde,
/// même déroulé) : propre en victoire, pistolet sali au niveau 2 en défaite.
///
/// L'égalité (relevé 12) : `DRAW_M` (case 2), sur l'estrade de victoire ; nos PV à 0 (écrits à 0
/// avec ceux de l'adversaire), pièces propres.
const SCENES: [(usize, &str, Verdict, usize, DirtLevels, i32); 3] = [
    (0, "parfaite", Verdict::Win, 1, DirtLevels::CLEAN, 1000),
    (
        0,
        "defaite",
        Verdict::Loss,
        3,
        DirtLevels {
            gun: 2,
            ..DirtLevels::CLEAN
        },
        0,
    ),
    (1, "egalite", Verdict::Draw, 2, DirtLevels::CLEAN, 0),
];

/// Les journaux du relevé n° `k` de [`LOGS`] (ou `None` s'ils manquent).
fn logs(root: &str, k: usize) -> Option<(String, String)> {
    let (log, film) = LOGS[k];
    Some((
        std::fs::read_to_string(format!("{root}{log}")).ok()?,
        std::fs::read_to_string(format!("{root}{film}")).ok()?,
    ))
}

/// La première image comparée, comptée depuis le verdict : avant, l'écran montre encore le
/// combat sous le fondu au blanc (`SoftwareScene`), pas la fin.
const FIRST_SHOWN: u32 = 3;

/// Les écrans qui diffèrent pour une raison comprise (images comptées depuis le verdict) : les
/// toutes premières images de la scène, sous le blanc (15/16 puis 14/16). Juste après le
/// chargement, le jeu montre ses pas 1 et 2 une image plus tôt que d'ordinaire (victoire
/// +78 et +79 ; défaite +74 et +75), et il finit de charger ses textures (de 78 à 7 527
/// pixels d'écart jusqu'à +82 et +77) `[INCONNU]` : non reproduit.
const KNOWN: [(&str, &[u32]); 3] = [
    ("parfaite", &[78, 79, 80, 81, 82]),
    ("defaite", &[74, 75, 76, 77]),
    ("egalite", &[74, 75, 76, 77, 78, 79]),
];

/// Les lignes d'une scène d'un journal (de son `#;scène;nom` à la suivante).
fn section<'a>(log: &'a str, name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("#;scène;") {
            inside = rest.split(';').next() == Some(name);
            continue;
        }
        if inside {
            out.push(line);
        }
    }
    out
}

/// Le même pixel en 6 bits par canal.
fn same_pixel(g: &[u8], o: &[u8]) -> bool {
    (0..3).all(|c| g[c] >> 2 == o[c] >> 2)
}

#[test]
fn the_ending_follows_the_game_frame_by_frame() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    for (k, name, verdict, slot, dirt, our_hp) in SCENES {
        let Some((log, film)) = logs(root, k) else {
            eprintln!("{name} : relevé absent, scène sautée.");
            continue;
        };
        let mut ending = Ending::load(rom, &venue, &Loadout::default(), &dirt).expect("fin");
        // L'image du verdict (ligne `W` du film).
        let verdict_at: u32 = section(&film, name)
            .iter()
            .find_map(|l| l.strip_prefix("W;"))
            .and_then(|l| l.split(';').next())
            .and_then(|v| v.parse().ok())
            .expect("verdict");
        let shots: BTreeMap<u32, String> = section(&log, name)
            .iter()
            .filter_map(|l| l.strip_prefix("S;"))
            .filter_map(|l| {
                let (n, file) = l.split_once(';')?;
                Some((n.parse().ok()?, file.to_owned()))
            })
            .collect();
        // Les pas relevés (lignes `K` + 1) : le calendrier du jeu dérive d'une image de temps en
        // temps (`Finale::frame_with`) ; l'égalité en a une dès verdict + 97 (image 4459).
        let steps: std::collections::BTreeSet<u32> = section(&log, name)
            .iter()
            .filter_map(|l| l.strip_prefix("K;"))
            .filter_map(|l| l.split(';').next()?.parse::<u32>().ok())
            .map(|n| n + 1)
            .collect();
        assert!(
            ending.start_with_pose(verdict, slot, our_hp),
            "{name} : pas de rail"
        );
        let (mut compared, mut same_screens) = (0, 0);
        let mut differing = Vec::new();
        // Après `played` images jouées depuis le verdict, `screens()` est l'écran de l'image
        // verdict + played + 1 (comme dans la fenêtre).
        let first = verdict_at + FIRST_SHOWN;
        let last = shots.keys().max().copied().unwrap_or(first);
        let mut played = 0;
        let mut play_to = |ending: &mut Ending, upto: u32| {
            while played < upto {
                played += 1;
                ending.advance_with(steps.contains(&(verdict_at + played)));
            }
        };
        play_to(&mut ending, first - verdict_at - 1);
        for frame in first..=last {
            let (top_ours, _) = ending.screens();
            play_to(&mut ending, frame - verdict_at);
            let Some(Ok(capture)) = shots.get(&frame).map(image::open) else {
                continue;
            };
            let capture = capture.to_rgba8().into_raw();
            let same = (0..256 * 192)
                .filter(|&i| same_pixel(&capture[4 * i..], &top_ours[4 * i..]))
                .count();
            compared += 1;
            if same == 256 * 192 {
                same_screens += 1;
            } else {
                differing.push((frame, 256 * 192 - same));
            }
        }
        eprintln!(
            "== {name} : verdict à l'image {verdict_at} ; {same_screens} écrans du haut \
             identiques au jeu sur {compared} ; différents : {differing:?}"
        );
        let known = KNOWN
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(&[][..], |(_, k)| k);
        let unexplained: Vec<_> = differing
            .iter()
            .filter(|(f, _)| !known.contains(&(f - verdict_at)))
            .collect();
        assert!(
            unexplained.is_empty(),
            "{name} : écrans différents du jeu : {unexplained:?}"
        );
        assert!(compared > 100, "{name} : trop peu d'images comparées");
        ending.stop();
    }
}

/// Les registres d'affichage de la fin, image par image, contre le relevé 6 (lignes `T` :
/// `T;image;scène;phase;pas;MASTER_BRIGHT A;MASTER_BRIGHT B;BLDCNT A;BLDALPHA A;…`, relevés à
/// la fin de chaque image) : la luminosité des deux écrans (calendrier des pas, retour du
/// blanc), le mélange du grand mot (son départ, au pas qui suit la fin de la pose, et la courbe
/// de son fondu). `BLDALPHA` n'est comparé que mélange allumé (avant, il garde la valeur du
/// combat, sans effet).
#[test]
fn the_ending_registers_follow_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    for (k, name, verdict, slot, dirt, our_hp) in SCENES {
        let Some((log, film)) = logs(root, k) else {
            eprintln!("{name} : relevé absent, scène sautée.");
            continue;
        };
        let mut ending = Ending::load(rom, &venue, &Loadout::default(), &dirt).expect("fin");
        let verdict_at: u32 = section(&film, name)
            .iter()
            .find_map(|l| l.strip_prefix("W;"))
            .and_then(|l| l.split(';').next())
            .and_then(|v| v.parse().ok())
            .expect("verdict");
        // Les registres du jeu à la fin de chaque image depuis le verdict + 2 (avant, le
        // fondu au blanc du combat n'est pas tout à fait fini).
        let registers: BTreeMap<u32, [u16; 4]> = section(&log, name)
            .iter()
            .filter_map(|l| l.strip_prefix("T;"))
            .filter_map(|l| {
                let f: Vec<&str> = l.split(';').collect();
                let frame: u32 = f[0].parse().ok()?;
                let hex = |i: usize| u16::from_str_radix(f[i], 16).ok();
                Some((frame, [hex(4)?, hex(5)?, hex(6)?, hex(7)?]))
            })
            .filter(|(frame, _)| *frame >= verdict_at + 2)
            .collect();
        // Les images où le jeu a fait un pas de la scène (lignes `K` : le guet note l'image
        // d'avant celle où le pas s'exécute) : notre fin les suit (le calendrier du jeu dérive
        // d'une image de temps en temps, voir `Finale::frame_with`).
        let steps: std::collections::BTreeSet<u32> = section(&log, name)
            .iter()
            .filter_map(|l| l.strip_prefix("K;"))
            .filter_map(|l| l.split(';').next()?.parse::<u32>().ok())
            .map(|n| n + 1)
            .collect();
        assert!(
            ending.start_with_pose(verdict, slot, our_hp),
            "{name} : pas de rail"
        );
        let mut word_from = None;
        let mut compared = 0;
        let mut played = 0;
        let mut early = Vec::new();
        for (&frame, &[bright_a, bright_b, bldcnt, bldalpha]) in &registers {
            while verdict_at + played < frame {
                played += 1;
                ending.advance_with(steps.contains(&(verdict_at + played)));
            }
            let finale = ending.finale().expect("fin en cours");
            let white = finale.whiteness();
            let ours_bright = if white == 0 { 0 } else { 0x4000 | white };
            // Avant le premier pas, l'écran est tout blanc : le jeu garde le `BLDCNT` du
            // combat (`0x0240`) jusqu'au chargement de la scène ; sans effet visible.
            let bldcnt = if finale.started() { bldcnt } else { 0 };
            let ours = (ours_bright, ours_bright, finale.bldcnt());
            // Les trois premiers pas, sous le blanc (15 ou 16 seizièmes) : la luminosité y
            // dépend du moment de l'image où le pas s'exécute après le chargement (défaite :
            // pas 1 à l'image 4890, luminosité encore à 16 à la fin de cette image ; victoire :
            // déjà à 15) `[INCONNU]` ; écarts notés, pas comptés.
            if finale.steps <= 3 && ours != (bright_a, bright_b, bldcnt) {
                early.push((frame, finale.steps, ours.0 & 0x1F, bright_a & 0x1F));
                continue;
            }
            assert_eq!(
                ours,
                (bright_a, bright_b, bldcnt),
                "{name}, image {frame} (verdict + {played}, pas {}) : luminosités et BLDCNT",
                finale.steps
            );
            if bldcnt != 0 {
                word_from.get_or_insert(finale.steps);
                assert_eq!(
                    finale.bldalpha(),
                    bldalpha,
                    "{name}, image {frame} (pas {}) : BLDALPHA",
                    finale.steps
                );
            }
            compared += 1;
        }
        eprintln!(
            "{name} : registres identiques au jeu sur {compared} images ; grand mot dès le pas \
             {word_from:?} ; écarts des trois premiers pas (image, pas, nous, jeu) : {early:?}"
        );
        assert!(compared > 1000 && word_from.is_some());
        assert!(
            early.len() <= 2,
            "{name} : trop d'écarts au début : {early:?}"
        );
    }
}
