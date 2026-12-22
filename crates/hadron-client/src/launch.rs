//! Ce que le client fait du lancement depuis le cube ([`Launch`] : `hadron_sim::training::launch`
//! ; ses données lues dans la ROM : `hadron_assets::load_launch`, depuis le palier 2 de
//! l'intermède « ménage et optimisation », 2026-11-22) : les marionnettes à poser pendant le
//! lancement ([`puppets`]).

use hadron_sim::rider::{DICE_FIRST_SLOT, Rider};

use crate::animation::Actor;
use hadron_sim::training::Training;
use hadron_sim::training::launch::Launch;

/// Les marionnettes pendant le lancement : un Robo sorti montre ce que son chef
/// d'orchestre décide (comme en combat) ; dans son dé ouvert, l'animation de la face
/// (`DICE_*`) à son horloge, tourné comme le dé.
pub fn puppets(launch: &Launch, actors: &mut (Actor, Actor), training: &Training) {
    let show = |actor: &mut Actor, rider: &Rider| {
        if rider.aboard == 2 {
            let slot = DICE_FIRST_SLOT + rider.dice_animation;
            actor.show_slot(usize::try_from(slot).unwrap_or(0), rider.clock, rider.look);
        }
    };
    if launch.released(0) {
        actors.0.show(&training.animator);
    } else {
        show(&mut actors.0, launch.rider(0));
    }
    match (&training.foe, launch.released(1)) {
        (Some(foe), true) => actors.1.show(&foe.animator),
        _ => show(&mut actors.1, launch.rider(1)),
    }
}
