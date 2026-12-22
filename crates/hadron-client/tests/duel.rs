//! Le combat complet, sans écran (Phase 7, sous-étape 5, palier 3) : l'adversaire, armé et
//! piloté par l'IA factice (`hadron_sim::dummy`, L2), contre notre Robo qui ne touche à rien.
//!
//! Ce n'est pas une comparaison avec le jeu (l'IA est la nôtre) : on vérifie le
//! **branchement** : ses balles nous touchent, nous réagissons comme l'adversaire réagit aux
//! nôtres (même code, vérifié au bit près sur lui, EXP-022), l'arbitre nous déclare vaincus
//! (EXP-023), et deux parties identiques donnent le même résultat (déterminisme).
//! Sans ROM, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::OUR_BODY;
use hadron_assets::Venue;
use hadron_assets::{load_our_params, load_terrain};
use hadron_sim::Buttons;
use hadron_sim::bout::{Phase, Verdict};
use hadron_sim::react::Reaction;
use hadron_sim::training::Training;

use crate::files::rom;

/// Au plus 3 minutes de combat (un tour ≈ 1/30 s).
const MAX_TICKS: usize = 30 * 180;

fn duel() -> Option<Training> {
    let rom = rom()?;
    let params = load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"));
    Some(params.duel().with_terrain(terrain))
}

/// Ce qui s'est passé pendant une partie.
#[derive(Debug, PartialEq, Eq)]
struct Story {
    ticks: usize,
    flinches: usize,
    downs: usize,
    phase: Phase,
    our_hp: i32,
    foe_hp: i32,
}

fn play(mut t: Training) -> (Story, Training) {
    let (mut flinches, mut downs) = (0, 0);
    let mut before = None;
    let mut ticks = 0;
    while ticks < MAX_TICKS && !matches!(t.bout.phase, Phase::Over(_)) {
        t.tick();
        t.read_pad(Buttons::NONE);
        ticks += 1;
        let now = t.mover.reaction.map(|r| std::mem::discriminant(&r));
        if now != before {
            match t.mover.reaction {
                Some(Reaction::Flinch(_)) => flinches += 1,
                Some(Reaction::Down(_)) => downs += 1,
                _ => {}
            }
        }
        before = now;
    }
    let story = Story {
        ticks,
        flinches,
        downs,
        phase: t.bout.phase,
        our_hp: t.health.hp,
        foe_hp: t.foe_hp(),
    };
    (story, t)
}

#[test]
fn the_dummy_beats_a_robo_that_does_nothing() {
    let Some(t) = duel() else { return };
    let (story, _) = play(t.clone());
    eprintln!("{story:?}");
    assert_eq!(story.phase, Phase::Over(Verdict::Loss), "{story:?}");
    assert_eq!((story.our_hp, story.foe_hp), (0, 1000));
    assert!(story.flinches > 0 && story.downs > 0, "{story:?}");
    // Le même combat, rejoué : exactement le même.
    let (again, _) = play(t);
    assert_eq!(again, story);
}

/// Palier 0 de la sous-étape 5 : le même combat au lieu du vrai combat (`stage001`, contre
/// `TF_01`, [`Venue::real()`]). Tout ce que le client charge pour `--arena stage001` se lit
/// (modèle de l'arène, `TF_01` assemblé avec ses animations), les deux Robos partent de leurs
/// places, et l'IA factice finit le combat comme au garage, de façon déterministe.
#[test]
fn the_dummy_fights_in_the_real_bout_arena() {
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::real();
    // Ce que `main.rs` charge avant d'ouvrir la fenêtre.
    hadron_client::training::load_actors(rom, &venue, &Loadout::new(OUR_BODY))
        .expect("Robos assemblés");
    let arena =
        hadron_client::training::load_arena(rom, &venue, &Loadout::new(OUR_BODY)).expect("arène");
    let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
    let t = params
        .duel()
        .with_terrain(arena.terrain.clone())
        .with_poser(arena.poser.clone());
    assert_eq!(t.ours(), venue.our_start);
    assert_eq!(t.target, venue.foe_start);
    let (story, _) = play(t.clone());
    eprintln!("{story:?}");
    assert_eq!(story.phase, Phase::Over(Verdict::Loss), "{story:?}");
    let (again, _) = play(t);
    assert_eq!(again, story);
}
