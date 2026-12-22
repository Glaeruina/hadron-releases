//! Le film de la réaction (EXP-022, relevé 2, `tools/bizhawk-lua/react_film.lua`) rejoué dans
//! le client : notre Robo depuis la manette seule, l'adversaire **simulé** (IA muette dans le
//! jeu, manette vide chez nous). À chaque pas, l'adversaire du client doit être celui du jeu
//! (lignes `R`, entrée de son `UpdateRobo` = sortie du pas précédent) : position, élan,
//! drapeau, réaction et décomptes, PV, usure, invulnérabilité, coup de face, et ce que sa
//! marionnette joue (état, horloge, case, regard, orientation). Notre Robo aussi doit être à
//! la place du jeu.
//!
//! Le centre de l'adversaire tiré de sa pose (`Foe::center`) doit être le point que le
//! pistolet du jeu vise au pas suivant (lignes `I`). Le film est joué deux fois : avec les
//! points de visée du jeu soufflés, puis sans souffleur (tout calculé par le client).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::OUR_BODY;
use hadron_assets::Venue;
use hadron_assets::{load_our_params, load_poser, load_terrain};
use hadron_difftest::{Film, FoeStart};
use hadron_sim::react::Reaction;

use crate::files::{rom, trace};

#[test]
fn the_reaction_film_replays() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/react_film.log") else {
        return;
    };
    let params = load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY)).expect("réglages");
    let film = Film::parse(&text).expect("film lisible");
    let foe = film
        .foe(params.foe.clone())
        .expect("film à adversaire simulé");

    // Les lignes `R` de l'adversaire, rangées dans le pas du film qu'ouvre la dernière ligne
    // `C` de notre caméra.
    let mut entries: Vec<Option<FoeStart>> = vec![None; film.steps.len()];
    let mut our_cam: Option<String> = None;
    let mut step: Option<usize> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "C" if f.len() >= 52 => {
                let cam = our_cam.get_or_insert_with(|| f[2].to_string());
                if f[2] != cam.as_str() {
                    continue;
                }
                match step {
                    Some(i) => step = Some(i + 1),
                    None if f[3] == "4" => step = Some(0),
                    None => {}
                }
            }
            "R" if f.get(2) == Some(&"2") => {
                if let Some(i) = step.filter(|&i| i < entries.len()) {
                    entries[i] = FoeStart::parse(&f[3..]);
                }
            }
            _ => {}
        }
    }

    let terrain = Arc::new(load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    // Deux passes : la première avec les points de visée du jeu soufflés par le film (lignes
    // `I`) ; la seconde **sans souffleur**, tout calculé par le client (notre canon, notre
    // centre, le centre de l'adversaire tiré de sa pose).
    let mut blind = film.clone();
    for step in &mut blind.steps {
        step.aim = None;
    }
    for (pass, played) in [("soufflée", &film), ("sans souffleur", &blind)] {
        let mut t = played
            .start(params.mover)
            .with_gun(params.gun, params.duel)
            .with_terrain(terrain.clone())
            .with_poser(poser.clone())
            .with_simulated(foe.clone());

        let (mut compared, mut reacting, mut downs, mut centers) = (0, 0, 0, 0);
        for i in 0..film.steps.len() - 1 {
            played.play(i, &mut t);
            let Some(game) = entries[i + 1] else { continue };
            let ours = t.foe.as_ref().expect("adversaire");
            let shown = |m: &hadron_sim::walk::Mover| {
                let w = &m.walker;
                let (state, total) = m.reaction.map_or((0, m.vertical.landing_total), |r| {
                    (r.state(), r.timer().total)
                });
                (
                    w.position.raw(),
                    w.velocity.raw(),
                    w.flag,
                    state,
                    m.countdown(),
                    total,
                )
            };
            let health = |h: &hadron_sim::react::Health| (h.hp, h.wear, h.guard, h.from_front);
            let anim = |a: &hadron_sim::animation::Animator| {
                (a.state, a.clock, a.playing, a.look.raw(), a.rotation)
            };
            assert_eq!(
                (shown(&ours.mover), health(&ours.health)),
                (shown(&game.mover), health(&game.health)),
                "passe {pass}, pas {} du film : adversaire ((position, élan, drapeau, état, \
                 S+0x24, S+0x22), (PV, usure, invulnérabilité, de face))",
                i + 1
            );
            assert_eq!(
                anim(&ours.animator),
                anim(&game.animator),
                "passe {pass}, pas {} du film : animation de l'adversaire",
                i + 1
            );
            assert_eq!(
                t.ours().raw(),
                film.game_ours[i + 1].raw(),
                "passe {pass}, pas {} du film : notre Robo",
                i + 1
            );
            // Le centre de son corps tiré de sa pose : le point que notre pistolet du jeu vise
            // au pas suivant (`S₂ + 0x308`, EXP-021).
            if let Some(game_aim) = film.steps[i + 1].aim {
                assert_eq!(
                    ours.center().map(|c| c.raw()),
                    Some(game_aim.target.raw()),
                    "passe {pass}, pas {} du film : centre de l'adversaire (état {}, horloge {})",
                    i + 1,
                    ours.animator.state,
                    ours.animator.clock
                );
                centers += 1;
            }
            compared += 1;
            if ours.mover.reaction.is_some() {
                reacting += 1;
            }
            if matches!(ours.mover.reaction, Some(Reaction::Down(_))) {
                downs += 1;
            }
        }
        eprintln!(
            "passe {pass} : {compared} pas comparés, dont {reacting} en réaction ({downs} à \
             terre) ; {centers} centres de l'adversaire identiques"
        );
        assert!(reacting > 100 && downs > 50 && centers > 500);
    }
}
