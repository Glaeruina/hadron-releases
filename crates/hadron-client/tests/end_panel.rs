//! Le panneau des résultats de la victoire (`hadron_client::ending`, EXP-041, pas C3b-1),
//! contre le relevé 8 (`tools/bizhawk-lua/end_panel.lua`) : l'OAM du bas et les registres du
//! cadre à chaque image, les tuiles des textes (argent, expérience : pas C3b-2) dans la mémoire
//! des sprites, et les écrans du bas entiers.
//!
//! Image : on rejoue la fin en suivant les pas relevés, le panneau partant au pas relevé ; à
//! chaque image, on compare ce que notre panneau pose (sprites, loupe du cadre) à ce que le jeu
//! avait en mémoire, puis l'écran entier.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::{BTreeMap, BTreeSet};

use hadron_assets::DirtLevels;
use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_client::ending::{Ending, panel_oam, panel_opening, write_panel_texts};
use hadron_sim::bout::Verdict;
use hadron_sim::ending::Results;

use crate::files::{rom, trace};

/// Un panneau de victoire relevé : nom de la scène, case de la pose tirée par le jeu, nos PV,
/// pas du départ du panneau (relevé : le cadre s'allume ; il doit partir sur l'horloge), ce que
/// le panneau affiche (la fiche `R` du jeu).
type Scene = (&'static str, usize, i32, u32, Results);

/// Le relevé 10 (`end_checks.lua`) : un combo de 260, un combo de 1 234 sans « PERFECT », la
/// classe 5, des pièces illégales.
const CHECKS: [Scene; 4] = [
    ("combo", 1, 1000, 235, checked(true, false, 260, 725, 21)),
    ("combo2", 1, 999, 204, checked(false, false, 1234, 540, 14)),
    ("classe", 1, 1000, 235, checked(true, false, 0, 2350, 30)),
    ("illegale", 1, 1000, 235, checked(true, true, 0, 650, 0)),
];

/// Les résultats d'une scène du relevé 10 (rangs HP et TIME : S).
const fn checked(perfect: bool, illegal: bool, combo: u16, cash: u32, exp: u32) -> Results {
    Results {
        hp_rank: 0,
        time_rank: 0,
        combo,
        perfect,
        illegal,
        cash,
        exp,
    }
}

/// Les scènes : nom, case de la pose tirée par le jeu, nos PV, pas du départ du panneau
/// (relevé : le cadre s'allume ; il doit partir sur l'horloge), ce que le panneau affiche
/// (relevé).
const SCENES: [Scene; 2] = [
    (
        "parfaite",
        1,
        1000,
        235,
        Results {
            hp_rank: 0,
            time_rank: 0,
            combo: 0,
            perfect: true,
            illegal: false,
            cash: 650,
            exp: 21,
        },
    ),
    (
        "touchee",
        1,
        999,
        204,
        Results {
            hp_rank: 0,
            time_rank: 0,
            combo: 0,
            perfect: false,
            illegal: false,
            cash: 450,
            exp: 11,
        },
    ),
];

/// Les tuiles des textes dans la mémoire des sprites : de la tuile `0x368` à la fin de
/// `0x36E` (unités de 128 octets ; le dernier sprite fait 4 × 2 tuiles de 32 octets).
const TEXT_TILES: std::ops::Range<usize> = 0x368 * 128..0x36E * 128 + 256;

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

/// Le nombre de pixels qui diffèrent en 6 bits par canal.
fn differing(game: &[u8], ours: &[u8]) -> usize {
    (0..256 * 192)
        .filter(|&i| (0..3).any(|c| game[4 * i + c] >> 2 != ours[4 * i + c] >> 2))
        .count()
}

/// Les cases visibles d'une OAM (attributs 0 à 2), et les paramètres du groupe affine 0.
fn visible(oam: &[u8]) -> (Vec<(usize, [u16; 3])>, [u16; 4]) {
    let h = |o: usize| u16::from_le_bytes([oam[o], oam[o + 1]]);
    let entries = (0..128)
        .filter_map(|i| {
            let a = [h(8 * i), h(8 * i + 2), h(8 * i + 4)];
            // Le jeu cache une case en la posant sous l'écran (attribut 0 = `0x00C0`), ou par
            // le bit « caché » (bits 8 et 9 = 0 1).
            (a[0] != 0x00C0 && (a[0] & 0x0300) != 0x0200).then_some((i, a))
        })
        .collect();
    (entries, [h(6), h(14), h(22), h(30)])
}

#[test]
#[ignore = "lent (≈ 15 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_victory_panel_follows_the_game() {
    replay("end_panel", &SCENES);
}

#[test]
#[ignore = "lent (≈ 31 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_checked_panels_follow_the_game() {
    replay("end_checks", &CHECKS);
}

/// Rejoue les scènes `scenes` du relevé rangé dans `traces/<dir>/` (journal `end_panel.log`,
/// film `<dir>_film.log`) et compare tout à chaque image.
fn replay(dir: &str, scenes: &[Scene]) {
    let (Some(rom), Some(log), Some(film)) = (
        rom(),
        trace(format!("traces/{dir}/end_panel.log")),
        trace(format!("traces/{dir}/{dir}_film.log")),
    ) else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    let mut failures = 0;
    for &(name, slot, our_hp, panel_step, results) in scenes {
        let mut ending =
            Ending::load(rom, &venue, &Loadout::default(), &DirtLevels::CLEAN).expect("fin");
        let lines = section(&log, name);
        let verdict_at: u32 = section(&film, name)
            .iter()
            .find_map(|l| l.strip_prefix("W;"))
            .and_then(|l| l.split(';').next())
            .and_then(|v| v.parse().ok())
            .expect("verdict");
        // Les images des pas (le guet note l'image d'avant celle du pas).
        let steps: BTreeSet<u32> = lines
            .iter()
            .filter_map(|l| l.strip_prefix("K;"))
            .filter_map(|l| l.split(';').next()?.parse::<u32>().ok())
            .map(|n| n + 1)
            .collect();
        // Copies de l'OAM (à la fin de l'image, quand elle change) et registres B.
        let mut oams: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut objs: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut regs: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut shots: BTreeMap<u32, String> = BTreeMap::new();
        for l in &lines {
            let f: Vec<&str> = l.split(';').collect();
            match f[0] {
                "M" if f[3] == "oam" => {
                    let n = f[1].parse().expect("image");
                    oams.insert(n, std::fs::read(f[4]).expect("copie de l'OAM"));
                }
                "M" if f[3] == "obj" => {
                    let n = f[1].parse().expect("image");
                    let bytes = std::fs::read(f[4]).expect("copie des sprites");
                    objs.insert(n, bytes[TEXT_TILES].to_vec());
                }
                "R" => {
                    let n = f[1].parse().expect("image");
                    let hex = f[3];
                    let b = (0..hex.len() / 2)
                        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hexa"))
                        .collect();
                    regs.insert(n, b);
                }
                "S" => {
                    shots.insert(f[1].parse().expect("image"), f[2].to_owned());
                }
                _ => {}
            }
        }
        let last_a = lines
            .iter()
            .filter_map(|l| l.strip_prefix("I;"))
            .find(|l| l.ends_with(";A"))
            .and_then(|l| l.split(';').next()?.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        let lower = ending.lower().expect("écran du bas").clone();
        let cells = lower.cells.clone();

        assert!(ending.start_with_pose(Verdict::Win, slot, our_hp));
        ending.open_panel(results);
        let (mut oam_same, mut oam_seen, mut reg_same, mut reg_seen) = (0, 0, 0, 0);
        let (mut text_same, mut text_seen) = (0, 0);
        let (mut screen_same, mut screen_seen) = (0, 0);
        let mut problems = Vec::new();
        for frame in verdict_at + 1..last_a {
            // L'écran de cette image (état de la fin de l'image d'avant).
            if let Some(file) = shots.get(&frame)
                && let Some(finale) = ending.finale()
                && finale.panel.is_some()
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
            ending.advance_with(steps.contains(&frame));
            let Some(finale) = ending.finale() else {
                continue;
            };
            let Some(panel) = finale.panel else {
                continue;
            };
            if panel.tours == 0 && finale.steps != panel_step {
                problems.push(format!(
                    "départ du panneau au pas {} au lieu de {panel_step}",
                    finale.steps
                ));
            }
            // La mémoire du jeu à la fin de cette image.
            if let Some((_, game)) = oams.range(..=frame).next_back() {
                oam_seen += 1;
                let ours = panel_oam(&cells, &panel).to_bytes();
                let (g, ga) = visible(game);
                let (o, oa) = visible(&ours);
                let affine_used = g.iter().any(|(_, a)| a[0] & 0x0100 != 0);
                if g == o && (!affine_used || ga == oa) {
                    oam_same += 1;
                } else {
                    problems.push(format!(
                        "OAM {frame} (tour {}) : jeu {:?} {ga:?} / nous {:?} {oa:?}",
                        panel.tours,
                        g.iter().take(4).collect::<Vec<_>>(),
                        o.iter().take(4).collect::<Vec<_>>()
                    ));
                }
            }
            if panel.rows() > 0
                && let Some((_, game)) = objs.range(..=frame).next_back()
            {
                text_seen += 1;
                let mut vram = vec![0u8; 0x20000];
                write_panel_texts(&mut vram, &lower.font, &panel);
                if vram[TEXT_TILES] == game[..] {
                    text_same += 1;
                } else {
                    problems.push(format!(
                        "textes {frame} (tour {}, gain {:?})",
                        panel.tours,
                        panel.shown_gain()
                    ));
                }
            }
            if let Some((_, game)) = regs.range(..=frame).next_back() {
                reg_seen += 1;
                let a = panel_opening(panel.opening());
                let h = |o: usize| u16::from_le_bytes([game[o], game[o + 1]]);
                let w = |o: usize| u32::from(h(o)) | (u32::from(h(o + 2)) << 16);
                let ours = [a.pa as u16, a.pb as u16, a.pc as u16, a.pd as u16];
                let theirs = [h(0x20), h(0x22), h(0x24), h(0x26)];
                let xy = ((w(0x28) << 4) as i32 >> 4, (w(0x2C) << 4) as i32 >> 4);
                if ours == theirs && (a.x, a.y) == xy && h(0x00) & 0x0400 != 0 {
                    reg_same += 1;
                } else {
                    problems.push(format!(
                        "registres {frame} (tour {}) : jeu {theirs:?} {xy:?} / nous {ours:?} {:?}",
                        panel.tours,
                        (a.x, a.y)
                    ));
                }
            }
        }
        eprintln!(
            "{name} : OAM {oam_same} / {oam_seen}, registres {reg_same} / {reg_seen}, \
             textes {text_same} / {text_seen}, écrans {screen_same} / {screen_seen}"
        );
        for p in problems.iter().take(12) {
            eprintln!("  {p}");
        }
        failures += problems.len();
    }
    assert_eq!(failures, 0, "écarts avec le jeu");
}

/// Les sons de la fin d'une victoire (EXP-057, pas 2d5b) : `parfaite` et `touchee`, rejouées
/// en suivant les pas du relevé 8 (`end_panel.log`), contre le relevé avec micro du pas 2d2
/// (`end_film/end_film_son.log`, mêmes scènes, même verdict). Image par image, jusqu'au premier
/// A (il ne tombe pas à la même image dans les deux relevés) : la musique d'avant le combat qui
/// revient, coupée, puis celle du résultat ; les sons du panneau (rangées, mention, comptage).
/// La défaite (pose 3) : ses seules musiques, son panneau « TRY AGAIN? » n'attendant que des
/// touches.
#[test]
fn the_end_sounds_like_the_game() {
    use hadron_sim::sound::{CommonSound, EndMusic, Music, SoundRequest};
    let (Some(rom), Some(log), Some(heard)) = (
        rom(),
        trace("traces/end_panel/end_panel.log"),
        trace("traces/end_film/end_film_son.log"),
    ) else {
        return;
    };
    let venue = Venue::load(rom, "stage001").expect("lieu");
    let scenes = SCENES
        .iter()
        .map(|&(name, slot, hp, _, results)| (name, Verdict::Win, slot, hp, Some(results)))
        .chain([("defaite", Verdict::Loss, 3, 0, None)]);
    for (name, verdict, slot, our_hp, results) in scenes {
        let mut ending =
            Ending::load(rom, &venue, &Loadout::default(), &DirtLevels::CLEAN).expect("fin");
        let steps: BTreeSet<u32> = section(&log, name)
            .iter()
            .filter_map(|l| l.strip_prefix("K;"))
            .filter_map(|l| l.split(';').next()?.parse::<u32>().ok())
            .map(|n| n + 1)
            .collect();
        // Le film avec micro : le verdict, le premier A, puis les sons de la fin.
        let lines: Vec<Vec<&str>> = section(&heard, name)
            .iter()
            .map(|l| l.split(';').collect())
            .collect();
        let at = |tag: &str| {
            lines
                .iter()
                .find(|f| f[0] == tag)
                .map(|f| f[1].parse::<u32>().expect("image"))
        };
        let verdict_at = at("W").expect("verdict");
        let first_a = at("A").expect("A");
        let mut game: Vec<(u32, SoundRequest)> = Vec::new();
        for f in &lines {
            let Ok(frame) = f[1].parse::<u32>() else {
                continue;
            };
            if frame <= verdict_at || frame >= first_a {
                continue;
            }
            let request = match (f[0], f.get(2).copied(), f.last().copied()) {
                ("sC", Some(n), _) => SoundRequest::Common(match n {
                    "7" => CommonSound::DecideB,
                    "15" => CommonSound::Input,
                    "20" => CommonSound::Count,
                    "22" => CommonSound::LevelUp,
                    "69" => CommonSound::Useless,
                    other => panic!("{name} : son commun inattendu {other}"),
                }),
                // Le dépilement d'après le KO.
                ("sB", _, Some("02037560")) => SoundRequest::Music(Music::ResumeAfterKo),
                ("sN", Some(fade), Some("0200C890")) => SoundRequest::Music(Music::Stop {
                    fade: fade.parse().expect("fondu"),
                }),
                ("sM", Some(title), _) => SoundRequest::Music(Music::Result(match title {
                    "seq_battleperfect" => EndMusic::Perfect,
                    "seq_battlewin" => EndMusic::Win,
                    "seq_battlelose" => EndMusic::Lose,
                    other => panic!("{name} : musique inattendue {other}"),
                })),
                _ => continue,
            };
            game.push((frame, request));
        }
        assert!(ending.start_with_pose(verdict, slot, our_hp));
        if let Some(results) = results {
            ending.open_panel(results);
        }
        let mut ours: Vec<(u32, SoundRequest)> = Vec::new();
        for frame in verdict_at + 1..first_a {
            ending.advance_with(steps.contains(&frame));
            if let Some(finale) = ending.finale() {
                ours.extend(finale.sounds.iter().map(|r| (frame, r)));
            }
        }
        assert_eq!(ours, game, "{name} : sons de la fin, image par image");
        eprintln!(
            "{name} : {} sons de la fin aux mêmes images que le jeu",
            game.len()
        );
    }
}

/// Le panneau de la victoire dans chaque langue (13.4) : la ROM Europe pour les quatre langues
/// traduites (ses fichiers, l'argent en cents, les boîtes de son code), l'écran du bas une fois
/// l'argent compté, rangé dans `out/end_panel/<langue>.png` pour être regardé. Sans ROM USA ou
/// Europe, le test l'annonce et s'arrête.
#[test]
fn the_victory_panel_in_each_language() {
    use hadron_client::enhancements::Language;
    let root = crate::files::repo_root();
    let (Some(rom), Ok(europe)) = (rom(), std::fs::read(root.join("rom/cra-europe.nds"))) else {
        eprintln!("ROM USA ou Europe absente : test ignoré.");
        return;
    };
    let europe = hadron_rom::Rom::from_bytes(europe).expect("ROM Europe");
    let out = root.join("out/end_panel");
    std::fs::create_dir_all(&out).expect("dossier");
    for lang in Language::ALL {
        let mut rom = rom.clone();
        if let Some(code) = lang.suffix() {
            hadron_assets::use_europe_language(&mut rom, &europe, code).expect("langue");
        }
        hadron_sim::adventure::scene::set_money_language(lang.console_code());
        let venue = Venue::load(&rom, "stage001").expect("lieu");
        let mut ending =
            Ending::load(&rom, &venue, &Loadout::default(), &DirtLevels::CLEAN).expect("fin");
        assert!(ending.start_with_pose(Verdict::Win, 1, 1000));
        ending.open_panel(checked(true, false, 260, 12_345, 18));
        for _ in 0..900 {
            ending.advance_with(true);
        }
        let (_, bottom) = ending.screens();
        hadron_sim::adventure::scene::set_money_language(0);
        image::save_buffer(
            out.join(format!("{lang:?}.png")),
            &bottom,
            256,
            192,
            image::ColorType::Rgba8,
        )
        .expect("photo");
    }
}
