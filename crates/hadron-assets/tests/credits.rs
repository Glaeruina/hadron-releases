//! 12.6, le générique (G2, EXP-073) : la logique de `hadron_sim::credits` contre le jeu, pas par
//! pas.
//!
//! Le carnet de `tools/bizhawk-lua/credits_film.lua` (`traces/teleport/credits19/movie/`,
//! `teleport_movie.sh` avec `HADRON_MOVIE_SCRIPT=credits_film.lua`), joué avec les touches du
//! pilote : à l'entrée de chaque pas (`E`), l'état de la scène et des deux pistes (compteur,
//! rendez-vous, adresse de la commande) ; puis les six calques (`L` : BG, x, y, glissement,
//! fondu). Notre pas suit, avec les touches pressées à cette image.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::credits::Credits;

use crate::common::items_view::{keys_at, read_keys};
use crate::files::{rom, trace};

const DIR: &str = "traces/teleport/credits19";

/// Rejoue le générique, les touches lues à l'image du pas + `offset` : les pas identiques, ou
/// le premier écart.
fn replay(offset: i64) -> Option<Result<usize, String>> {
    let rom = rom()?;
    let log = trace(format!("{DIR}/movie/credits.log"))?;
    let keys = read_keys(&trace(format!("{DIR}/play/play.keys"))?);
    let script = hadron_assets::load_credits_script(rom).expect("scripts du générique");
    let mut ours = Credits::new(
        script.tracks.clone(),
        script.interrupt.clone(),
        script.init,
        false,
    );
    let lines: Vec<Vec<&str>> = log.lines().map(|l| l.split(';').collect()).collect();
    let mut steps = 0;
    for (k, line) in lines.iter().enumerate() {
        if line[0] != "E" {
            continue;
        }
        let num = |i: usize| line[i].parse::<i64>().expect("nombre");
        let image = num(1);
        let mut theirs = vec![num(2)];
        let mut mine = vec![i64::from(ours.state)];
        for t in 0..2 {
            theirs.push(num(3 + 3 * t));
            theirs.push(num(4 + 3 * t));
            theirs.push(i64::from_str_radix(line[5 + 3 * t], 16).expect("adresse"));
            let track = &ours.tracks[t];
            mine.push(i64::from(track.counter));
            mine.push(i64::from(track.sync));
            mine.push(i64::from(ours.pc_address(t, script.starts)));
        }
        if mine != theirs {
            return Some(Err(format!(
                "pas {steps} (image {image}) : nous {mine:?}, jeu {theirs:?}"
            )));
        }
        // Les six calques qui suivent la ligne `E`.
        for (n, l) in lines[k + 1..k + 7].iter().enumerate() {
            let v: Vec<i64> = l[3..].iter().map(|x| x.parse().expect("nombre")).collect();
            let layer = &ours.layers[n];
            let m = [
                i64::from(layer.bg),
                i64::from(layer.x.value),
                i64::from(layer.y.value),
                i64::from(layer.x.n),
                i64::from(layer.x.t),
                i64::from(layer.alpha.value),
                i64::from(layer.alpha.n),
                i64::from(layer.alpha.t),
            ];
            if m[..] != v[..] {
                return Some(Err(format!(
                    "pas {steps} (image {image}), calque {n} : nous {m:?}, jeu {v:?}"
                )));
            }
        }
        // Les touches pressées à cette image : tenues, et pas à l'image d'avant.
        let (held, touch) = keys_at(&keys, image + offset);
        let (before, _) = keys_at(&keys, image + offset - 1);
        ours.step(held & !before, touch);
        steps += 1;
    }
    if ours.running() {
        return Some(Err(format!(
            "{steps} pas : le générique n'a pas fini chez nous"
        )));
    }
    Some(Ok(steps))
}

/// Le carnet compte l'image d'un pas un cran avant le film des touches (`screens.lua`) : A pressé à
/// l'écran « END » se lit à l'image du pas + 1 (le seul décalage qui rend tous les pas).
const KEYS_SHIFT: i64 = 1;

#[test]
fn the_credits_play_like_the_game() {
    match replay(KEYS_SHIFT) {
        None => eprintln!("relevé du générique absent : test ignoré."),
        Some(Ok(n)) => eprintln!("générique : {n} pas identiques au jeu"),
        Some(Err(e)) => panic!("{e}"),
    }
}

/// Témoin : A lu une image trop tôt, l'attente de l'écran « END » ne finit pas au même pas.
#[test]
fn an_early_a_breaks_the_credits() {
    let Some(r) = replay(KEYS_SHIFT - 1) else {
        return;
    };
    assert!(r.is_err(), "témoin : le générique passe avec A décalé");
}

/// Les images du générique : les 26 fonds de la table des écrans (leurs places en mémoire vidéo,
/// celles des `BGxCNT` relevés), les 102 lignes du jeu 10, « END ».
#[test]
fn the_credits_art_loads() {
    let Some(rom) = rom() else {
        return;
    };
    let art = hadron_assets::load_credits_art(rom).expect("images du générique");
    assert_eq!((art.bgs.len(), art.lines.len()), (26, 102));
    // credit1A (256 couleurs, BG3CNT = 0x2287), credit1As (0x2410), credit7B (0x0291).
    let places: Vec<_> = [0, 1, 24]
        .iter()
        .map(|&n| {
            let b = &art.bgs[n];
            (b.screen_base, b.char_base, b.color256, b.extended, b.size)
        })
        .collect();
    assert_eq!(
        places,
        [
            (2, 1, true, true, 0),
            (4, 4, false, false, 0),
            (2, 4, true, true, 0)
        ]
    );
    for line in &art.lines[97..] {
        eprintln!("{line:?}");
    }
    assert_eq!(art.end_tiles_at, 0x4000);
}
