//! La recette du client pour rejouer un film ([`Film`], lu par `hadron-difftest`) : notre Robo
//! armé et équipé selon les réglages lus dans la ROM, l'adversaire simulé ou posé par le film.

use hadron_assets::OurParams;
use hadron_difftest::Film;
use hadron_sim::training::Training;

/// L'arène au départ du film `film` : notre Robo armé et équipé selon `params` ; l'adversaire
/// simulé si le film le note (`react_film.lua`, IA muette), sinon posé par le film à chaque pas.
/// Le décor (collisions, ce qui bouge, pose de notre Robo) reste à poser par l'appelant. Même
/// recette pour la fenêtre (`--film`) et les photos sans fenêtre (`--shots`, `crate::shots`).
pub fn film_training(film: &Film, params: &OurParams) -> Training {
    let (bomb, attack, radius) = params.bomb;
    let (pod, pod_attack, _) = params.pod;
    let training = film
        .start(params.mover)
        .with_gun(params.gun, params.duel)
        .with_bomb(bomb, attack, radius)
        .with_pod(pod, pod_attack, radius)
        .with_charge(params.charge)
        .with_air_charge(params.air_charge)
        .with_effect_lengths(params.effect_lengths)
        .with_heights(params.heights.0, params.heights.1);
    let training = match film.foe(params.foe.clone()) {
        Some(foe) => training.with_simulated(foe),
        None => training,
    };
    // Notre Robo touchable, comme dans le jeu et le test du balayage (EXP-037) : nos propres
    // explosions peuvent nous toucher.
    training.with_hits(params.react)
}
