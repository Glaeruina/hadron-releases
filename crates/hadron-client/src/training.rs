//! Ce que le client prépare pour **dessiner** le combat de [`Training`](hadron_sim::training::Training) : l'arène affichée et
//! son plan des collisions ([`Arena`]), les Robos assemblés et animés ([`load_actors`]).
//! Depuis le palier 2 de l'intermède « ménage et optimisation » (2026-11-22), la logique du
//! combat est dans `hadron_sim::training`, et ses chargements depuis la ROM dans
//! `hadron-assets` (`load_our_params`, `load_terrain`, `load_poser`…).

use std::sync::Arc;

use hadron_assets::{
    AssetError, Loadout, PartKind, Venue, body_model_path, body_motion_names, body_sheet,
    load_assembled_robo, load_body_poser, load_model_scale, load_terrain,
};
use hadron_rom::Rom;
use hadron_sim::arena::ArenaMotion;
use hadron_sim::training::Poser;
use hadron_sim::walk::Terrain;

use crate::animation::Actor;

/// L'arène, prête à dessiner : son modèle affiché, et son plan des collisions (vue de
/// débogage).
pub struct Arena {
    pub model: hadron_assets::RoboScene,
    pub collision: Vec<crate::collision::ShapeVertex>,
    /// Le monde des collisions et la bulle de notre Robo, pour la simulation.
    pub terrain: Arc<Terrain>,
    /// De quoi poser notre Robo au bit près (points de visée du pistolet).
    pub poser: Arc<Poser>,
    /// Ce qui bouge dans l'arène (blocs, décor animé, tapis ; EXP-036, palier 3).
    pub motion: ArenaMotion,
}

/// L'arène du lieu `venue`, lue dans la ROM, pour notre Robo équipé de `loadout` (son corps
/// donne sa bulle, son pistolet le bout du canon de sa pose).
pub fn load_arena(rom: &Rom, venue: &Venue, loadout: &Loadout) -> Result<Arena, AssetError> {
    let hit = hadron_assets::load_robo(rom, &venue.collision, &[])?;
    let terrain = load_terrain(rom, venue, &loadout.body)?;
    let gun_model = hadron_assets::gun_model_path(rom, &loadout.gun)?;
    let debris = venue
        .debris
        .as_deref()
        .map_or(0, |archive| hadron_assets::load_debris_length(rom, archive));
    let motion =
        hadron_assets::load_arena_motion(rom, &venue.model, venue.belt_speed, &terrain.world)?
            .with_debris(debris)
            .with_decor_cues(venue.decor_cues);
    Ok(Arena {
        motion,
        model: hadron_assets::load_robo(rom, &venue.model, &[])?,
        collision: crate::collision::collision_shape(&hit),
        terrain: Arc::new(terrain),
        poser: Arc::new(load_body_poser(rom, &loadout.body, &gun_model)?),
    })
}

/// Les deux Robos assemblés (le nôtre, équipé de `loadout`, puis l'adversaire du lieu
/// `venue`), avec toutes les animations de la table de leur corps et l'échelle de leur fiche.
pub fn load_actors(
    rom: &Rom,
    venue: &Venue,
    loadout: &Loadout,
) -> Result<(Actor, Actor), AssetError> {
    Ok((
        load_equipped_actor(rom, loadout)?,
        load_actor(rom, &venue.foe_body, &venue.foe_part_paths())?,
    ))
}

/// Notre Robo équipé de `loadout`, assemblé : ses quatre modèles nommés par les fiches du bon
/// (aussi l'aperçu du banc d'essai).
pub fn load_equipped_actor(rom: &Rom, loadout: &Loadout) -> Result<Actor, AssetError> {
    // `each_ref` prête chaque chemin (`&String` → `&str`) sans recopier le tableau.
    let parts = loadout.part_models(rom)?;
    let parts = parts.each_ref().map(|(kind, path)| (*kind, path.as_str()));
    load_actor(rom, &loadout.body, &parts)
}

/// Un Robo assemblé : le corps `body` et les pièces `parts`, avec toutes les animations de
/// la table de son corps et l'échelle de sa fiche.
pub fn load_actor(rom: &Rom, body: &str, parts: &[(PartKind, &str)]) -> Result<Actor, AssetError> {
    let table = body_motion_names(rom, body)?;
    // Toute la table (une case par état du jeu, `hadron_sim::animation`), sans doublon :
    // `RRD` y figure trois fois.
    let mut paths: Vec<String> = Vec::new();
    for name in table.iter().filter(|name| !name.is_empty()) {
        let path = format!("model_lo/body_motion/{name}.nsbcalz");
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    // L'animation de l'état 37 (l'attaque chargée en l'air), hors de la table, pour les corps
    // qui ont cette attaque (`body + 0x1FA` = 2, `UG_05` ; EXP-037).
    let alt_attack =
        if hadron_assets::load_air_charge_params(rom, &body_sheet(body), hadron_assets::CLEAN)?
            .is_some()
        {
            hadron_assets::alt_attack_name(rom)?
        } else {
            None
        };
    if let Some(name) = &alt_attack {
        paths.push(format!("model_lo/body_motion/{name}.nsbcalz"));
    }
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let scene = load_assembled_robo(rom, &body_model_path(rom, body)?, parts, &paths)?;
    let scale = load_model_scale(rom, &body_sheet(body))?;
    Ok(Actor::new(scene, &table)
        .with_scale(scale)
        .with_alt_attack(alt_attack))
}
