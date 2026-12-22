//! `Rand` contre les relevés réels d'EXP-015 (partie B) : chaque tirage du journal
//! `traces/rng_trace.log` doit être reproduit au bit près.
//!
//! Le journal reste hors du dépôt (mesures locales) : sans lui, le test l'annonce et s'arrête.
//! Lignes utilisées (mots en hexadécimal) :
//!   `S;image;appelant;graine;=;x;mul;add`             une graine posée
//!   `R;image;appelant;max;x_avant;=;résultat;x_après`  un tirage

use std::path::PathBuf;

use hadron_sim::Rand;

/// Une ligne du journal, découpée.
enum Line {
    Seed {
        frame: u32,
        seed: u32,
    },
    Draw {
        frame: u32,
        max: u32,
        before: u32,
        result: u16,
        after: u32,
    },
}

fn hex(field: &str) -> u32 {
    u32::from_str_radix(field, 16).expect("mot hexadécimal attendu")
}

/// Les lignes `S` et `R` du journal, ou `None` s'il est absent.
fn read_trace() -> Option<Vec<Line>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/rng_trace.log");
    let text = std::fs::read_to_string(path).ok()?;
    let lines = text
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(';').collect();
            let frame = f.get(1)?.parse().ok()?;
            match f[0] {
                "S" => Some(Line::Seed {
                    frame,
                    seed: hex(f[3]),
                }),
                "R" => Some(Line::Draw {
                    frame,
                    max: hex(f[3]),
                    before: hex(f[4]),
                    result: u16::try_from(hex(f[6])).expect("résultat sur 16 bits"),
                    after: hex(f[7]),
                }),
                _ => None, // lectures d'état (G) : rien à recalculer
            }
        })
        .collect();
    Some(lines)
}

/// Chaque tirage pris seul : partir de l'état relevé, tirer, comparer.
#[test]
fn every_draw_matches() {
    let Some(lines) = read_trace() else {
        eprintln!("traces/rng_trace.log absent : test sauté (voir EXP-015)");
        return;
    };
    let mut checked = 0;
    for line in &lines {
        if let Line::Draw {
            frame,
            max,
            before,
            result,
            after,
        } = *line
        {
            let mut rand = Rand::from_seed(before);
            assert_eq!(rand.draw(max), result, "résultat, image {frame}");
            assert_eq!(rand.state(), after, "état après, image {frame}");
            checked += 1;
        }
    }
    assert!(checked > 0, "aucun tirage dans le journal");
    eprintln!("{checked} tirages reproduits");
}

/// Un seul générateur suit tout le combat depuis la graine : on ne lui donne que les `max`,
/// jamais l'état du jeu. Un recul du numéro d'image (sauvegarde d'état rechargée) coupe la
/// chaîne : on reprend alors l'état relevé.
#[test]
fn one_generator_follows_each_combat() {
    let Some(lines) = read_trace() else {
        eprintln!("traces/rng_trace.log absent : test sauté (voir EXP-015)");
        return;
    };
    let mut rand: Option<Rand> = None;
    let mut last_frame = 0;
    let mut followed = 0;
    for line in &lines {
        match *line {
            Line::Seed { frame, seed } => {
                rand = Some(Rand::from_seed(seed));
                last_frame = frame;
            }
            Line::Draw {
                frame,
                max,
                before,
                result,
                ..
            } => {
                if frame < last_frame {
                    rand = None; // sauvegarde d'état rechargée
                }
                last_frame = frame;
                let Some(r) = rand.as_mut() else { continue };
                assert_eq!(r.state(), before, "chaîne rompue, image {frame}");
                assert_eq!(r.draw(max), result, "résultat, image {frame}");
                followed += 1;
            }
        }
    }
    assert!(followed > 0, "aucun tirage après une graine");
    eprintln!("{followed} tirages suivis depuis une graine");
}
