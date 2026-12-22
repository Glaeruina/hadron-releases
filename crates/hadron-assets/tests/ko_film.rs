//! Le film du KO (EXP-023, relevé 4, `tools/bizhawk-lua/ko_film.lua`) rejoué dans le client :
//! au garage, drapeau « pas de KO » baissé, l'adversaire à 100 PV, IA muette. Nos balles le
//! mettent KO ; puis le ralenti (un pas sur deux tours, manettes vides), le fondu et le
//! verdict. À chaque pas, l'adversaire et notre Robo doivent être ceux du jeu (comme
//! `react_film.rs`), PV compris (remis à 0 par l'affichage) ; le verdict doit tomber au même
//! tour que dans le jeu (ligne `J`, après le dernier pas). Le centre de l'adversaire tiré de
//! sa pose doit être le point visé du jeu ; une copie aveugle (sans les points de visée du
//! film) doit rester identique pas après pas.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::OUR_BODY;
use hadron_assets::Venue;
use hadron_assets::{load_our_params, load_poser, load_terrain};
use hadron_difftest::{Film, FoeStart};
use hadron_sim::bout::{Bout, Phase, Verdict};

use crate::files::{rom, trace};

#[test]
fn the_ko_film_replays() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/ko_film.log") else {
        return;
    };
    let params = load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY)).expect("réglages");
    let film = Film::parse(&text).expect("film lisible");
    let foe = film
        .foe(params.foe.clone())
        .expect("film à adversaire simulé");

    // Les lignes `R` de l'adversaire, rangées dans le pas du film qu'ouvre la dernière ligne
    // `C` de notre caméra ; le compteur de boucle du premier tour du KO (ligne `Q`) et le
    // nombre de pas commencés avant lui.
    let mut entries: Vec<Option<FoeStart>> = vec![None; film.steps.len()];
    let mut our_cam: Option<String> = None;
    let mut step: Option<usize> = None;
    let mut first_ko: Option<(u32, usize)> = None;
    let mut verdict_after: Option<usize> = None;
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
            "Q" if first_ko.is_none() => {
                let started = step.map_or(0, |i| i + 1);
                first_ko = Some((f[3].parse().expect("compteur"), started));
            }
            "J" => verdict_after = step.map(|i| i + 1),
            _ => {}
        }
    }
    let (ko_counter, before_ko) = first_ko.expect("le relevé contient un KO");
    let start_ticks = ko_counter - before_ko as u32;

    let terrain = Arc::new(load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let mut t = film
        .start(params.mover)
        .with_gun(params.gun, params.duel)
        .with_terrain(terrain.clone())
        .with_poser(poser.clone())
        .with_simulated(foe);
    // Le film règle l'arbitre lui-même (drapeau baissé, compteur de boucle) : le même que
    // celui qu'on vient de déduire à la main.
    assert_eq!(t.bout, Bout::new(false, start_ticks));
    // La copie aveugle : le même film sans ses points de visée (lignes `I`), tout calculé par
    // le client ; jouée au même rythme, elle doit rester identique à la copie soufflée.
    let mut blind = film.clone();
    for step in &mut blind.steps {
        step.aim = None;
    }
    let mut v = blind
        .start(params.mover)
        .with_gun(params.gun, params.duel)
        .with_terrain(terrain.clone())
        .with_poser(poser.clone())
        .with_simulated(blind.foe(params.foe.clone()).expect("adversaire"));

    let mut ko_step = None;
    let (mut compared, mut centers) = (0, 0);
    for i in 0..film.steps.len() {
        assert!(
            !matches!(t.bout.phase, Phase::Over(_)),
            "pas {i} du film : combat déjà fini"
        );
        film.play(i, &mut t);
        blind.play(i, &mut v);
        assert_eq!(
            (&v.foe, v.mover, v.health, v.bout),
            (&t.foe, t.mover, t.health, t.bout),
            "pas {} du film : copie aveugle",
            i + 1
        );
        if ko_step.is_none() && matches!(t.bout.phase, Phase::Ko { .. }) {
            ko_step = Some(i);
        }
        let Some(game) = entries.get(i + 1).copied().flatten() else {
            continue;
        };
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
            "pas {} du film : adversaire ((position, élan, drapeau, état, S+0x24, S+0x22), \
             (PV, usure, invulnérabilité, de face)) ; arbitre {:?}",
            i + 1,
            t.bout.phase
        );
        assert_eq!(
            anim(&ours.animator),
            anim(&game.animator),
            "pas {} du film : animation de l'adversaire",
            i + 1
        );
        assert_eq!(
            t.ours().raw(),
            film.game_ours[i + 1].raw(),
            "pas {} du film : notre Robo",
            i + 1
        );
        // Le centre de l'adversaire tiré de sa pose : le point visé du pas suivant.
        if let Some(game_aim) = film.steps.get(i + 1).and_then(|s| s.aim) {
            assert_eq!(
                ours.center().map(|c| c.raw()),
                Some(game_aim.target.raw()),
                "pas {} du film : centre de l'adversaire",
                i + 1
            );
            centers += 1;
        }
        compared += 1;
    }
    let ko_step = ko_step.expect("KO simulé");
    eprintln!(
        "{compared} pas comparés, {centers} centres de l'adversaire ; KO au pas {ko_step} (compteur de boucle {start_ticks} au \
         départ) ; {} pas de ralenti",
        film.steps.len() - ko_step - 1
    );
    assert_eq!(ko_step + 1, before_ko, "le KO tombe au pas du jeu");
    assert_eq!(
        verdict_after,
        Some(film.steps.len()),
        "verdict après le dernier pas"
    );
    assert_eq!(t.bout.phase, Phase::Over(Verdict::Win));
    assert_eq!(t.foe_hp(), 0);

    // Le même film, un tour par créneau comme le client côte à côte (`play_tick`) : les tours
    // sans pas comptés à part, puis ceux d'après le dernier pas ; même partie, même fin.
    let mut u = film
        .start(params.mover)
        .with_gun(params.gun, params.duel)
        .with_terrain(Arc::new(
            load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"),
        ))
        .with_poser(Arc::new(load_poser(rom, OUR_BODY).expect("pose")))
        .with_simulated(film.foe(params.foe.clone()).expect("adversaire"));
    let (mut next, mut ticks) = (0, 0);
    while next < film.steps.len() {
        if film.play_tick(next, &mut u) {
            next += 1;
        }
        ticks += 1;
    }
    while u.bout.turn() == hadron_sim::bout::Turn::KoDisplay {
        u.tick();
        ticks += 1;
    }
    assert_eq!(u, t, "lecture tour par tour");
    eprintln!("{ticks} tours pour {} pas", film.steps.len());
}
