//! L'entraînement du Garage, *Test Fire* (EXP-067, Garage, G3) : le combat que lance
//! `UpperLoopC` pour la demande 3 de `GameFlowLoop`.
//!
//! Image : le petit terrain derrière la cabine d'essayage. L'arène de test (`stage018`), le
//! mannequin `try001` (`SP_05` sans arme, qui bouge mais n'attaque pas), notre Robo avec les
//! pièces que le Garage lui passe par leurs noms ; rien d'autre ne change d'un essai à l'autre.

use std::sync::Arc;

use hadron_formats::GameBlock;
use hadron_rom::Rom;
use hadron_sim::Rand;
use hadron_sim::training::Training;
use hadron_sim::training::mind::FoeMind;

use crate::{AssetError, CLEAN, Loadout, Venue, body_sheet};

/// Le combat de l'entraînement avec nos pièces `ours`, ouvert (phase 0 au premier tour)
/// `[CRA][code lu ; voir docs/re/systems/garage-test-fire.md]` : `UpperLoopC` ne donne pas de
/// graine (le combat part de 0) ; seul l'adversaire a une fiche (`MatchSetupSetTryName(1,
/// "try001")`) ; les règles de `sys_trial` (sans limite de temps, sans KO : le drapeau du
/// duel, mise en page 5 de la pause) ; l'ouverture sans lancement de l'arène de test
/// (EXP-062) ; rien ne salit (`trial.bin` `+0xC` = 0).
///
/// `game` : la partie, dont la saleté des pièces portées teinte notre Robo et pèse sur ses
/// réglages (des jambes sales le ralentissent) `[CRA][CONFIRMÉ EXP-074 : test_fire_gauge]` ;
/// `None` : propres, la Fusion pas débloquée.
pub fn start(rom: &Rom, ours: &Loadout, game: Option<&GameBlock>) -> Result<Training, AssetError> {
    let venue = Venue::garage();
    let body = ours.body.as_str();
    let mut params = crate::load_our_params(rom, &venue, ours)?;
    if let Some(game) = game {
        crate::StartDirt::of(rom, game, ours).apply(&mut params.fusion);
    }
    if let Some(fusion) = &mut params.foe.fusion {
        fusion.dirt = None;
    }
    let terrain = crate::load_terrain(rom, &venue, body)?;
    let motion = crate::load_arena_motion(rom, &venue.model, venue.belt_speed, &terrain.world)?;
    let gun_model = crate::gun_model_path(rom, &ours.gun)?;
    let poser = crate::load_body_poser(rom, body, &gun_model)?;
    let mut training = params
        .duel()
        .with_terrain(Arc::new(terrain))
        .with_arena(motion)
        .with_poser(Arc::new(poser));
    // `duel` permet le KO (l'arène de test du client sert de combat complet) ; l'entraînement
    // du jeu, non (`sys_trial [3]` = 1 : Start quitte, mise en page 5 de la pause).
    training.bout.no_ko = true;
    training.mind = Some(FoeMind::new(
        crate::load_ai_profile(rom, &venue.foe_profile)?,
        Some(crate::load_charge_params(
            rom,
            &body_sheet(&venue.foe_body),
            CLEAN,
        )?),
    ));
    // La Fusion pure : interdite, mais la jauge gardée est montrée (éteinte) une fois débloquée.
    let (unlocked, kept) = game.map_or((false, 0), |g| {
        (g.game_var(0x1B) == 2, crate::fusion_gauge(&g.to_bytes()))
    });
    crate::fusion_prep(
        rom,
        crate::Request::Trial,
        &crate::load_battle_rules(rom, "sys_trial")?,
        &venue.foe_profile,
        unlocked,
        kept,
    )?
    .apply(&mut training);
    training.rand = Rand::from_seed(0);
    let intro = match venue.intro.as_deref() {
        Some(name) => Some(Arc::new(crate::load_intro_path(rom, name)?)),
        None => None,
    };
    training.open_without_launch(intro);
    Ok(training)
}
