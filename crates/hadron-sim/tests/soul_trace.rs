//! La jauge de la Fusion pure contre le jeu (EXP-032) : chaque pas de notre Robo relevé par
//! `tools/bizhawk-lua/soul_probe.lua` (relevé 1, arène de test) et `soul_real.lua` (relevé 2,
//! vrai combat), rejoué par [`Soul::try_activate`] et [`Soul::update`].
//!
//! Méthode : pour chaque paire de pas consécutifs, la jauge est rebâtie depuis la ligne `P`
//! du premier (l'objet `G` entier), l'activation est tentée si une ligne `A` tombe à ce pas,
//! la mise à jour est appliquée (son retour comparé à la ligne `U`), puis les changements
//! d'état faits par la boucle du combat entre les deux pas (lignes `E`, la scène : morceau 3)
//! sont recopiés ; le résultat doit être l'objet `G` du second pas. Les paires où le script
//! a forcé la jauge (repères `#;…jauge forcée`) sont sautées.
//!
//! Sans les relevés, le test l'annonce et se termine.

use std::path::PathBuf;

use hadron_sim::soul::{FUSION_MODE, Soul, SoulState, SoulUpdate};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Un pas de notre Robo : la jauge au début du pas, et la saleté est-elle au-dessus de sa
/// photo (relevé 2 seulement).
struct Step {
    frame: i32,
    soul: Soul,
    dirty: bool,
}

/// La jauge rangée à partir du champ `at` d'une ligne `P` (les 15 mots de `G`).
fn soul_at(f: &[&str], at: usize) -> Soul {
    let g = |k: usize| n(f[at + k]);
    Soul {
        paused: g(0) != 0,
        automatic: g(1) != 0,
        state: SoulState::from_raw(g(2)).expect("état de 0 à 3"),
        gauge: g(3),
        mode: g(4) as u16,
        max: g(5),
        scene_turn: g(6),
        allowed: g(8) != 0,
        after: g(9),
    }
}

/// Relevé 2 : un compteur de saleté au-dessus de sa photo `S + 0x344` ? Compteurs du corps
/// (demi-mots 1 à 7), pistolet, bombe, pod, et les deux des jambes.
fn above_snapshot(f: &[&str]) -> bool {
    const COUNTERS: usize = 29; // 12 + 2 + 2 + 2 + 4 demi-mots pointés
    const SNAPSHOT: usize = 51; // la photo, 22 demi-mots
    let pairs = (1..8)
        .map(|k| (COUNTERS + k, SNAPSHOT + k))
        .chain([
            (41, SNAPSHOT + 12),
            (43, SNAPSHOT + 14),
            (45, SNAPSHOT + 16),
        ])
        .chain([(47, SNAPSHOT + 18), (48, SNAPSHOT + 19)]);
    pairs.into_iter().any(|(c, s)| n(f[c]) > n(f[s]))
}

/// Ce que le test a vu : paires comparées, activations, fins de fusion, rinçages.
#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    pairs: usize,
    activations: usize,
    ends: usize,
    rinses: usize,
}

/// Rejoue un relevé ; `g_at` = le champ où commence `G` dans les lignes `P`, `dirt` = le
/// relevé porte la saleté. `None` s'il est absent.
fn replay(name: &str, g_at: usize, dirt: bool) -> Option<Seen> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../traces/{name}.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : relevé ignoré.", path.display());
        return None;
    };
    let mut steps = Vec::new();
    let (mut tries, mut returns, mut states, mut forced) = (vec![], vec![], vec![], vec![]);
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "P" if f[2] == "1" => steps.push(Step {
                frame: n(f[1]),
                soul: soul_at(&f, g_at),
                dirty: dirt && above_snapshot(&f),
            }),
            "A" if f[3] == "1" => tries.push(n(f[1])),
            "U" if f[2] == "1" => returns.push((n(f[1]), n(f[3]))),
            "E" if f[3] == "1" => states.push((n(f[1]), n(f[4]))),
            "#" if f[1].contains("jauge forcée") => forced.push(n(f[2])),
            _ => {}
        }
    }
    let mut seen = Seen::default();
    for pair in steps.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        if forced.iter().any(|&m| now.frame <= m && m <= next.frame) {
            continue;
        }
        let mut soul = now.soul;
        if tries.contains(&now.frame) && soul.try_activate(FUSION_MODE) {
            seen.activations += 1;
        }
        let mut rinsed = false;
        let result = soul.update(|| {
            rinsed = true;
            now.dirty
        });
        seen.rinses += usize::from(rinsed);
        // Le retour comparé à la ligne U de ce pas (absente = 0).
        let game = returns
            .iter()
            .find(|(f, _)| *f == now.frame)
            .map_or(0, |r| r.1);
        let ours = match result {
            SoulUpdate::Calm => 0,
            SoulUpdate::Boosted => 4,
            SoulUpdate::Ended => 5,
        };
        assert_eq!(ours, game, "{name}, pas de l'image {} : retour", now.frame);
        seen.ends += usize::from(result == SoulUpdate::Ended);
        // La boucle du combat entre les deux pas (la scène, morceau 3) : on recopie.
        let between: Vec<_> = states
            .iter()
            .filter(|(f, _)| now.frame <= *f && *f < next.frame)
            .collect();
        if let Some((_, state)) = between.last() {
            soul.state = SoulState::from_raw(*state).expect("état");
            soul.scene_turn = next.soul.scene_turn;
        }
        assert_eq!(
            soul, next.soul,
            "{name}, pas de l'image {} → {}",
            now.frame, next.frame
        );
        seen.pairs += 1;
    }
    Some(seen)
}

#[test]
fn gauge_matches_the_game() {
    // Relevé 1 : témoin, une fusion entière, l'après-fusion sans saleté (rinçage aussitôt
    // fini), une 2ᵉ activation.
    if let Some(seen) = replay("soul_probe", 5, false) {
        assert_eq!(
            seen,
            Seen {
                pairs: 798,
                activations: 2,
                ends: 1,
                rinses: 1
            }
        );
    }
    // Relevé 2 : vrai combat ; le rinçage trouve de la boue 30 fois, puis plus.
    if let Some(seen) = replay("soul_real", 4, true) {
        assert_eq!(
            seen,
            Seen {
                pairs: 1087,
                activations: 1,
                ends: 1,
                rinses: 31
            }
        );
    }
}
