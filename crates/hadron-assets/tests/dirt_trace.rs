//! La saleté et ses effets contre le jeu (EXP-032, relevé 2 : `tools/bizhawk-lua/soul_real.lua`,
//! vrai combat, `SP_07`) : niveaux, salissure de fin de fusion, photo, rinçage,
//! multiplicateurs et réglages des jambes, à chaque pas de notre Robo.
//!
//! Règle du pas (code lu, `0x020F9944..0x020F9AE0`) : les réglages sont d'abord recalculés avec
//! des facteurs 1,0 ; puis la jauge ([`hadron_sim::soul`]) ; si elle rend 4 (fusion), les
//! multiplicateurs suivent le mode 1 ; si elle rend 5 (fin), le mode 0 ; sinon, jauge au
//! repos, multiplicateurs et réglages avec la saleté ; sinon (activée, scène), rien.
//!
//! Sans ROM ou sans relevé, le test l'annonce et se termine.

use hadron_assets::{body_stats, dirt_rules, load_tuning, mode_factors};
use hadron_formats::{BODY_SIZE, Body, COMMON_SIZE, Common, read_exact};
use hadron_sim::dirt::{BodyDirt, Dirt, FUSION_SOIL_LEVELS, LegsDirt, Multipliers, PartDirt};

use crate::files::{repo_root, rom};

const BODY: &str = "perform/body/SP_07.bin";
const LEGS: &str = "perform/leg/leg001.bin";
const COMMON: &str = "perform/common/cmn001.bin";

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// La saleté rangée dans 22 demi-mots : corps (12), pistolet, bombe, pod (2 chacun), jambes
/// (4) ; le même ordre que les compteurs pointés et que la photo `S + 0x344`.
fn dirt_from(hw: &[u16]) -> Dirt {
    let byte = |k: usize| -> i8 {
        let word = hw[8 + k / 2];
        (if k.is_multiple_of(2) {
            word & 0xFF
        } else {
            word >> 8
        }) as i8
    };
    let part = |at: usize| {
        // Le niveau en +2 et sa copie en +3 sont égaux dans tout le relevé.
        assert_eq!(hw[at + 1] & 0xFF, hw[at + 1] >> 8, "niveau et copie");
        PartDirt {
            counter: hw[at],
            level: (hw[at + 1] & 0xFF) as i8,
        }
    };
    Dirt {
        body: BodyDirt {
            kind: (hw[0] & 0xFF) as i8,
            counters: std::array::from_fn(|k| hw[1 + k]),
            levels: std::array::from_fn(byte),
            level: byte(7),
        },
        gun: part(12),
        bomb: part(14),
        pod: part(16),
        legs: LegsDirt {
            counters: [hw[18], hw[19]],
            levels: [(hw[20] & 0xFF) as i8, (hw[20] >> 8) as i8],
            level: (hw[21] & 0xFF) as i8,
        },
    }
}

/// Un pas de notre Robo, au début du pas.
struct Step {
    frame: i32,
    state: i32,
    after: i32,
    multipliers: Multipliers,
    tuning: [u32; 3],
    dirt: Dirt,
    snapshot: Dirt,
}

fn step(f: &[&str]) -> Step {
    let hw = |from: usize| -> Vec<u16> { (from..from + 22).map(|i| n(f[i]) as u16).collect() };
    let m = |i: usize| n(f[20 + i]) as u16;
    Step {
        frame: n(f[1]),
        state: n(f[6]),
        after: n(f[13]),
        multipliers: Multipliers {
            gun: m(0),
            bomb: m(1),
            pod: m(2),
            charge: m(3),
            defense: m(4),
        },
        tuning: [n(f[25]) as u32, n(f[26]) as u32, n(f[27]) as u32],
        dirt: dirt_from(&hw(29)),
        snapshot: dirt_from(&hw(51)),
    }
}

/// Ce que le test a vérifié.
#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    pairs: usize,
    soils: usize,
    rinses: usize,
    fusion: usize,
    dirty: usize,
}

/// Ce qui sert à toutes les paires : règles, facteurs, fiche, réglages de base des jambes.
struct Context {
    rules: hadron_sim::dirt::DirtRules,
    factors: hadron_sim::dirt::ModeFactors,
    stats: hadron_sim::dirt::BodyStats,
    base: [u32; 3],
}

fn context() -> Option<Context> {
    let rom = rom()?;
    let common: Common = read_exact(
        &hadron_assets::plain_file(rom, COMMON).expect("cmn001"),
        COMMON_SIZE,
    )
    .expect("cmn001 lisible");
    let body: Body = read_exact(
        &hadron_assets::plain_file(rom, BODY).expect("fiche"),
        BODY_SIZE,
    )
    .expect("fiche lisible");
    let (tuning, _) = load_tuning(rom, BODY, LEGS).expect("réglages");
    Some(Context {
        rules: dirt_rules(&common),
        factors: mode_factors(&common),
        stats: body_stats(&body),
        base: [
            tuning.ground_max_speed.raw() as u32,
            tuning.value_3a1c.raw() as u32,
            tuning.airdash_speed.raw() as u32,
        ],
    })
}

/// Rejoue un relevé ; `None` s'il est absent.
///
/// Après le repère `#;saleté forcée` (relevé 4), les compteurs ont été écrits sans que les
/// octets de niveau suivent : ces octets sont périmés jusqu'à la salissure, qui recalcule
/// tout. Pendant ce temps, les niveaux ne sont pas vérifiés (le jeu, lui, lit les octets
/// périmés : les multiplicateurs restent comparables).
fn replay(ctx: &Context, name: &str) -> Option<Seen> {
    let log = repo_root().join(format!("traces/{name}.log"));
    let Ok(text) = std::fs::read_to_string(&log) else {
        eprintln!("{} absent : relevé ignoré.", log.display());
        return None;
    };
    let Context {
        rules,
        factors,
        stats,
        base,
    } = ctx;
    let mut steps = Vec::new();
    let mut returns = Vec::new();
    let mut forced = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "P" if f[2] == "1" => steps.push(step(&f)),
            "U" if f[2] == "1" => returns.push((n(f[1]), n(f[3]))),
            "#" if f[1] == "saleté forcée" => forced.push(n(f[2])),
            _ => {}
        }
    }

    let mut seen = Seen::default();
    let mut stale = false;
    for pair in steps.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        let at = format!("{name}, pas de l'image {} → {}", now.frame, next.frame);
        let written = forced.iter().any(|&m| now.frame <= m && m <= next.frame);
        stale |= written;
        let update = returns
            .iter()
            .find(|(f, _)| *f == now.frame)
            .map_or(0, |r| r.1);
        // 2. La fin de la fusion : photo, puis salissure (qui recalcule tous les niveaux).
        if update == 5 {
            let mut soiled = now.dirt;
            soiled.soil(rules, FUSION_SOIL_LEVELS);
            assert_eq!(soiled, next.dirt, "{at} : salissure");
            assert_eq!(next.snapshot, now.dirt, "{at} : photo");
            seen.soils += 1;
            stale = false;
        } else if now.after != 0 && now.after + 1 > hadron_sim::soul::AFTER_HOLD {
            // 3. Le rinçage, et la fin de l'après-fusion quand il n'y a plus rien.
            let mut rinsed = now.dirt;
            let moved = rinsed.rinse_toward(&now.snapshot, rules);
            assert_eq!(rinsed, next.dirt, "{at} : rinçage");
            assert_eq!(moved, next.after != 0, "{at} : fin de l'après-fusion");
            seen.rinses += 1;
        } else if !written {
            assert_eq!(next.dirt, now.dirt, "{at} : saleté inchangée");
        }
        // 1. Les niveaux suivent les compteurs (sauf octets périmés).
        if !stale {
            let mut refreshed = next.dirt;
            refreshed.refresh(rules);
            assert_eq!(refreshed, next.dirt, "{at} : niveaux");
        }

        // 4 et 5. Multiplicateurs et réglages des jambes.
        let (multipliers, leg) = match update {
            4 => {
                seen.fusion += 1;
                (Multipliers::of_mode(stats, factors, 1), [256; 3])
            }
            5 => (Multipliers::of_mode(stats, factors, 0), [256; 3]),
            _ if next.state == 0 => {
                seen.dirty += 1;
                (
                    Multipliers::dirty(stats, factors, rules, &next.dirt),
                    rules.leg_factors(&next.dirt.legs),
                )
            }
            _ => (now.multipliers, [256; 3]),
        };
        assert_eq!(next.multipliers, multipliers, "{at} : multiplicateurs");
        let expected: [u32; 3] =
            std::array::from_fn(|k| base[k].wrapping_mul(u32::from(leg[k])) >> 8);
        assert_eq!(next.tuning, expected, "{at} : réglages des jambes");
        seen.pairs += 1;
    }
    Some(seen)
}

#[test]
fn dirt_matches_the_game() {
    let Some(ctx) = context() else { return };
    // Relevé 2 : pièces propres (niveau 1), une fusion entière.
    if let Some(seen) = replay(&ctx, "soul_real") {
        assert_eq!(
            seen,
            Seen {
                pairs: 1088,
                soils: 1,
                rinses: 31,
                fusion: 450,
                dirty: 618
            }
        );
    }
    // Relevé 4 : compteurs variés (niveaux 1 à 7), fusion écourtée.
    if let Some(seen) = replay(&ctx, "soul_dirt") {
        assert_eq!(
            seen,
            Seen {
                pairs: 673,
                soils: 1,
                rinses: 31,
                fusion: 35,
                dirty: 623
            }
        );
    }
}
