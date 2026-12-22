//! Le panneau « TRY AGAIN? » de la défaite (`hadron_client::ending`, EXP-041, pas C3d),
//! contre le relevé 8 (`tools/bizhawk-lua/end_panel.lua`, scène `defaite`) : départ du panneau,
//! OAM du bas à chaque image (curseur animé, boutons, texte), tuiles du texte, registres du
//! cadre et écrans du bas, avec les touches du relevé (la croix, puis A).
//!
//! Les touches : le jeu lit la manette à chaque pas ; un appui noté à l'image F (ligne `I`) est
//! vu au pas guetté à cette même image F (ligne `K`), et il n'est « nouveau » que si la touche
//! n'était pas tenue au pas d'avant (relevé : l'appui d'une image en 5497, sans pas, est perdu).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::{Ending, panel_opening, retry_oam, write_retry_text};
use hadron_sim::bout::Verdict;

use crate::files::rom;

/// Une scène : journal, film, nom, verdict, pose tirée par le jeu (case de la fiche), pas où le
/// cadre s'allume dans le relevé (0 : non imposé), saleté du pistolet.
type Scene = (
    &'static str,
    &'static str,
    &'static str,
    Verdict,
    usize,
    u32,
    u8,
);

/// La défaite (relevé 8 : `DOWN_M`, case 3, pistolet sali au niveau 2) et l'égalité (relevé 12,
/// `end_egalite_panel.lua` : `DRAW_M`, case 2, pièces propres).
const SCENES: [Scene; 2] = [
    (
        "traces/end_panel/end_panel.log",
        "traces/end_panel/end_panel_film.log",
        "defaite",
        Verdict::Loss,
        3,
        73,
        2,
    ),
    (
        "traces/end_egalite_panel/end_panel.log",
        "traces/end_egalite_panel/end_egalite_panel_film.log",
        "egalite",
        Verdict::Draw,
        2,
        0,
        0,
    ),
];
/// Les tuiles du texte « TRY AGAIN? » : de `0x368` à la fin de `0x3A1`.
const TEXT_TILES: std::ops::Range<usize> = 0x368 * 128..0x3A1 * 128 + 128;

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

fn differing(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 192)
        .filter(|&i| (0..3).any(|c| game[4 * i + c] >> 2 != ours[4 * i + c] >> 2))
        .count()
}

fn visible(oam: &[u8]) -> Vec<(usize, [u16; 3])> {
    let h = |o: usize| u16::from_le_bytes([oam[o], oam[o + 1]]);
    (0..128)
        .filter_map(|i| {
            let a = [h(8 * i), h(8 * i + 2), h(8 * i + 4)];
            (a[0] != 0x00C0 && (a[0] & 0x0300) != 0x0200).then_some((i, a))
        })
        .collect()
}

#[test]
#[ignore = "lent (≈ 18 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_retry_panel_follows_the_game() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    for scene in SCENES {
        check(rom, &venue, root, scene);
    }
}

/// Rejoue la scène `scene` et compare tout à chaque image.
fn check(rom: &hadron_rom::Rom, venue: &Venue, root: &str, scene: Scene) {
    let (log_path, film_path, name, verdict, slot, retry_step, gun_dirt) = scene;
    let (Ok(log), Ok(film)) = (
        std::fs::read_to_string(format!("{root}{log_path}")),
        std::fs::read_to_string(format!("{root}{film_path}")),
    ) else {
        eprintln!("{name} : relevé absent, scène sautée.");
        return;
    };
    let dirt = DirtLevels {
        gun: gun_dirt,
        ..DirtLevels::CLEAN
    };
    let mut ending = Ending::load(rom, venue, &Loadout::default(), &dirt).expect("fin");
    let lower = ending.lower().expect("écran du bas").clone();
    assert_eq!(lower.retry_text, "TRY AGAIN?");
    let lines = section(&log, name);
    let verdict_at: u32 = section(&film, name)
        .iter()
        .find_map(|l| l.strip_prefix("W;"))
        .and_then(|l| l.split(';').next())
        .and_then(|v| v.parse().ok())
        .expect("verdict");
    let raw_steps: BTreeSet<u32> = lines
        .iter()
        .filter_map(|l| l.strip_prefix("K;"))
        .filter_map(|l| l.split(';').next()?.parse().ok())
        .collect();
    let (mut oams, mut regs, mut objs, mut shots) = (
        BTreeMap::new(),
        BTreeMap::<u32, Vec<u8>>::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    let mut keys: BTreeMap<u32, String> = BTreeMap::new();
    for l in &lines {
        let f: Vec<&str> = l.split(';').collect();
        let n = || f[1].parse::<u32>().expect("image");
        match f[0] {
            "M" if f[3] == "oam" => {
                oams.insert(n(), std::fs::read(f[4]).expect("OAM"));
            }
            "M" if f[3] == "obj" => {
                let b = std::fs::read(f[4]).expect("sprites");
                objs.insert(n(), b[TEXT_TILES].to_vec());
            }
            "R" => {
                let hex = f[3];
                let b = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hexa"))
                    .collect();
                regs.insert(n(), b);
            }
            "S" => {
                shots.insert(n(), f[2].to_owned());
            }
            "I" => {
                keys.insert(n(), f.get(3).copied().unwrap_or("").to_owned());
            }
            _ => {}
        }
    }
    let held = |frame: u32| -> String {
        keys.range(..=frame)
            .next_back()
            .map(|(_, k)| k.clone())
            .unwrap_or_default()
    };
    // La fin de la comparaison : l'image du premier A (le jeu sort ensuite par un fondu).
    let first_a = keys
        .iter()
        .find(|(_, k)| k.split('+').any(|k| k == "A"))
        .map(|(&n, _)| n)
        .expect("A");

    assert!(ending.start_with_pose(verdict, slot, 0));
    let (mut oam_same, mut oam_seen, mut reg_same, mut reg_seen) = (0, 0, 0, 0);
    let (mut text_same, mut text_seen, mut screen_same, mut screen_seen) = (0, 0, 0, 0);
    let mut problems = Vec::new();
    let mut previous = String::new();
    for frame in verdict_at + 1..first_a {
        if let Some(file) = shots.get(&frame)
            && ending.finale().is_some_and(|f| f.retry.is_some())
            && let Ok(capture) = image::open(file)
        {
            let capture = capture.to_rgba8().into_raw();
            let (_, bottom) = ending.screens();
            let d = differing(&capture[256 * 192 * 4..], &bottom);
            screen_seen += 1;
            if d == 0 {
                screen_same += 1;
            } else {
                problems.push(format!("écran {frame} : {d} pixels"));
            }
        }
        // Le pas de cette image lit les touches notées à l'image d'avant (guet `K`).
        let step = raw_steps.contains(&(frame - 1));
        if step {
            let now = held(frame - 1);
            let fresh =
                |k: &str| now.split('+').any(|x| x == k) && !previous.split('+').any(|x| x == k);
            ending.press(fresh("Left") || fresh("Right"), fresh("A"));
            previous = now;
        }
        ending.advance_with(step);
        let Some(finale) = ending.finale() else {
            continue;
        };
        let Some(retry) = finale.retry else {
            continue;
        };
        if retry.tours == 0 {
            eprintln!("{name} : « TRY AGAIN? » part au pas {}", finale.steps);
            if retry_step != 0 && finale.steps != retry_step {
                problems.push(format!(
                    "départ au pas {} au lieu de {retry_step}",
                    finale.steps
                ));
            }
        }
        if let Some((_, game)) = oams.range(..=frame).next_back() {
            oam_seen += 1;
            let ours = retry_oam(&lower, &retry).to_bytes();
            if visible(game) == visible(&ours) {
                oam_same += 1;
            } else {
                problems.push(format!(
                    "OAM {frame} (tour {}, oui {}, curseur {}) : jeu {:?} / nous {:?}",
                    retry.tours,
                    retry.yes,
                    retry.cursor,
                    visible(game).first(),
                    visible(&ours).first()
                ));
            }
        }
        if retry.shown()
            && let Some((_, game)) = objs.range(..=frame).next_back()
        {
            text_seen += 1;
            let mut vram = vec![0u8; 0x20000];
            write_retry_text(&mut vram, &lower.font, &lower.retry_text);
            if vram[TEXT_TILES] == game[..] {
                text_same += 1;
            } else {
                problems.push(format!("texte {frame}"));
            }
        }
        if let Some((_, game)) = regs.range(..=frame).next_back() {
            reg_seen += 1;
            let a = panel_opening(retry.opening());
            let h = |o: usize| u16::from_le_bytes([game[o], game[o + 1]]);
            if [h(0x20), h(0x26)] == [a.pa as u16, a.pd as u16] && h(0) & 0x0400 != 0 {
                reg_same += 1;
            } else {
                problems.push(format!("registres {frame} (tour {})", retry.tours));
            }
        }
    }
    eprintln!(
        "{name} : OAM {oam_same} / {oam_seen}, registres {reg_same} / {reg_seen}, texte \
         {text_same} / {text_seen}, écrans {screen_same} / {screen_seen}"
    );
    for p in problems.iter().take(12) {
        eprintln!("  {p}");
    }
    assert!(
        problems.is_empty(),
        "{name} : {} écarts avec le jeu",
        problems.len()
    );
    assert!(
        oam_seen > 100 && screen_seen > 50,
        "{name} : trop peu comparé"
    );
}
