//! EXP-035 : les flottants simples du jeu contre `f32` de Rust.
//!
//! Le relevé `tools/bizhawk-lua/float_trace.lua` note chaque appel des routines flottantes du
//! programme principal (addition, soustraction, multiplication, division, deux comparaisons,
//! conversions) pendant cinq lancements depuis le dé : entrées et sortie. Ici, on refait chaque
//! opération avec `f32` (IEEE 754, arrondi au plus proche) et on compare **les 32 bits**.
//!
//! Image : on fait refaire les mêmes divisions par une autre calculatrice, et on regarde si
//! elle tombe toujours sur exactement le même résultat, jusqu'au dernier chiffre.
//!
//! Journal local (hors dépôt) : `traces/float_trace.log` ; sans lui, le test l'annonce et
//! s'arrête.

use std::collections::BTreeMap;
use std::path::PathBuf;

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).expect("hexadécimal")
}

/// Une lecture possible d'une comparaison : son nom, et le test (résultat 1 si vrai).
type Reading = (&'static str, fn(f32, f32) -> bool);

/// Les lectures possibles d'une comparaison.
const COMPARES: [Reading; 5] = [
    ("a < b", |a, b| a < b),
    ("a <= b", |a, b| a <= b),
    ("a > b", |a, b| a > b),
    ("a >= b", |a, b| a >= b),
    ("a == b", |a, b| a == b),
];

/// Le résultat de `f32` pour une routine, ou `None` pour une comparaison.
fn ours(routine: &str, r0: u32, r1: u32) -> Option<u32> {
    let (a, b) = (f32::from_bits(r0), f32::from_bits(r1));
    Some(match routine {
        "add" => (a + b).to_bits(),
        "sub" => (a - b).to_bits(),
        "mul" => (a * b).to_bits(),
        "div" => (a / b).to_bits(),
        "i2f" => (r0 as i32 as f32).to_bits(),
        // `as` tronque vers zéro (et sature) : à vérifier contre le jeu.
        "f2i" => a as i32 as u32,
        "f2u" => a as u32,
        _ => return None,
    })
}

/// Vrai si le résultat exact de l'opération tombe **pile au milieu** de deux flottants simples
/// voisins (cas où la règle d'arrondi décide : IEEE choisit le voisin pair). Calcul exact en
/// `f64` : un produit de deux `f32` tient dans les 53 bits d'un `f64` ; une somme aussi tant
/// que les exposants sont proches (sinon on ne conclut pas : `false`).
fn tie(routine: &str, a: f32, b: f32) -> bool {
    let (x, y) = (f64::from(a), f64::from(b));
    let exact = match routine {
        "mul" => x * y,
        "add" | "sub" => {
            let sum = if routine == "add" { x + y } else { x - y };
            // Exacte seulement si l'écart d'exposants laisse tout tenir dans 53 bits.
            if (a.abs().log2() - b.abs().log2()).abs() > 28.0 {
                return false;
            }
            sum
        }
        _ => return false,
    };
    if !exact.is_finite() || exact == 0.0 {
        return false;
    }
    let rounded = exact as f32;
    if f64::from(rounded) == exact {
        return false;
    }
    let other = if f64::from(rounded) < exact {
        rounded.next_up()
    } else {
        rounded.next_down()
    };
    (f64::from(rounded) + f64::from(other)) / 2.0 == exact
}

#[test]
fn the_game_floats_are_ieee_singles() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/float_trace.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return;
    };
    // Par routine : (appels, écarts, exemples d'écarts).
    let mut stats: BTreeMap<&str, (usize, usize, Vec<String>)> = BTreeMap::new();
    // Par routine : les appels « pile au milieu » (où l'arrondi au pair est mis à l'épreuve).
    let mut ties: BTreeMap<&str, usize> = BTreeMap::new();
    // Par comparaison : combien d'appels chaque lecture explique.
    let mut compares: BTreeMap<&str, (usize, [usize; 5])> = BTreeMap::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        // Une ligne coupée (émulateur arrêté pendant l'écriture) est ignorée.
        if f[0] != "C" || f.len() < 8 {
            continue;
        }
        let (routine, r0, r1, game) = (f[3], hex(f[4]), hex(f[5]), hex(f[6]));
        match ours(routine, r0, r1) {
            Some(value) => {
                if tie(routine, f32::from_bits(r0), f32::from_bits(r1)) {
                    *ties.entry(routine).or_default() += 1;
                }
                let entry = stats.entry(routine).or_default();
                entry.0 += 1;
                if value != game {
                    entry.1 += 1;
                    if entry.2.len() < 5 {
                        entry.2.push(format!(
                            "{:e} ({r0:08X}) , {:e} ({r1:08X}) → jeu {game:08X}, f32 {value:08X}",
                            f32::from_bits(r0),
                            f32::from_bits(r1)
                        ));
                    }
                }
            }
            None => {
                let entry = compares.entry(routine).or_default();
                entry.0 += 1;
                let (a, b) = (f32::from_bits(r0), f32::from_bits(r1));
                for (i, (_, test)) in COMPARES.iter().enumerate() {
                    if u32::from(test(a, b)) == game {
                        entry.1[i] += 1;
                    }
                }
            }
        }
    }
    let mut wrong = 0;
    for (routine, (count, gaps, examples)) in &stats {
        let tied = ties.get(routine).copied().unwrap_or(0);
        eprintln!("{routine} : {count} appels ({tied} pile au milieu), {gaps} différents de f32");
        for e in examples {
            eprintln!("    {e}");
        }
        wrong += gaps;
    }
    for (routine, (count, explained)) in &compares {
        let readings: Vec<String> = COMPARES
            .iter()
            .zip(explained)
            .filter(|(_, n)| **n == *count)
            .map(|((name, _), _)| (*name).to_owned())
            .collect();
        eprintln!("{routine} : {count} appels, lectures qui expliquent tout : {readings:?}");
        assert!(
            !readings.is_empty(),
            "{routine} : aucune lecture n'explique tous les appels"
        );
    }
    assert!(!stats.is_empty(), "aucun appel relevé");
    assert_eq!(wrong, 0, "des routines diffèrent de f32");
}
