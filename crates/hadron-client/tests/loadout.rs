//! Le bon de commande de notre Robo (Phase 8, sous-étape 7, palier 1) : le corps et ses
//! quatre pièces au choix. Sans ROM, les tests l'annoncent et s'arrêtent.

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::{OUR_PARTS, load_our_params};
use hadron_client::training::{load_actors, load_arena};

use crate::files::rom;

/// Le bon par défaut nomme, par ses fiches, les quatre modèles que le combat charge pour
/// notre Robo (`load_trace.lua`, [`OUR_PARTS`]) : la règle « second nom de la fiche » redonne
/// ce que le jeu fait, au moins pour l'équipement des relevés.
#[test]
fn default_loadout_names_the_loaded_models() {
    let Some(rom) = rom() else { return };
    let models = Loadout::default().part_models(rom).expect("modèles");
    for ((kind, path), (want_kind, want_path)) in models.iter().zip(OUR_PARTS) {
        assert_eq!((*kind, path.as_str()), (want_kind, want_path));
    }
}

/// Une faute de frappe s'arrête au contrôle, avec la famille et ses fiches.
#[test]
fn unknown_sheet_is_reported() {
    let Some(rom) = rom() else { return };
    assert!(Loadout::default().check(rom).is_ok());
    let typo = Loadout {
        gun: "gun1".to_owned(),
        ..Loadout::default()
    };
    let error = typo.check(rom).expect_err("gun1 n'existe pas");
    assert_eq!((error.label, error.name.as_str()), ("pistolet", "gun1"));
    assert_eq!(error.known.len(), 74);
    assert!(
        error
            .to_string()
            .starts_with("pistolet gun1 : fiche inconnue")
    );
}

/// Chaque fiche de pièce de la ROM donne des réglages, une case du bon à la fois ; et une
/// autre pièce change bien les réglages correspondants.
#[test]
fn every_part_sheet_loads() {
    let Some(rom) = rom() else { return };
    let venue = Venue::garage();
    let base = load_our_params(rom, &venue, &Loadout::default()).expect("réglages");
    for family in ["gun", "bomb", "pod", "leg"] {
        for sheet in hadron_assets::sheet_names(rom, family) {
            let mut loadout = Loadout::default();
            match family {
                "gun" => loadout.gun = sheet.clone(),
                "bomb" => loadout.bomb = sheet.clone(),
                "pod" => loadout.pod = sheet.clone(),
                _ => loadout.legs = sheet.clone(),
            }
            load_our_params(rom, &venue, &loadout).unwrap_or_else(|e| panic!("{loadout} : {e}"));
        }
    }
    // `gun005` (`GU_SNIPER`) et `leg009` (`LG_FEATHER`, EXP-027) : autres réglages.
    let other = Loadout {
        gun: "gun005".to_owned(),
        legs: "leg009".to_owned(),
        ..Loadout::default()
    };
    let params = load_our_params(rom, &venue, &other).expect("réglages");
    assert_ne!(params.gun, base.gun);
    assert_ne!(params.mover, base.mover);
    assert_eq!(params.bomb, base.bomb);
}

/// Un équipement éloigné de celui des relevés s'assemble en entier : dessin, arène (pose avec
/// le bout de son canon), réglages.
#[test]
fn foreign_loadout_assembles() {
    let Some(rom) = rom() else { return };
    let venue = Venue::garage();
    let loadout = Loadout {
        body: "LR_01".to_owned(),
        gun: "gun005".to_owned(),
        bomb: "bomb002".to_owned(),
        pod: "pod002".to_owned(),
        legs: "leg009".to_owned(),
    };
    loadout.check(rom).expect("fiches connues");
    load_actors(rom, &venue, &loadout).expect("Robos assemblés");
    load_arena(rom, &venue, &loadout).expect("arène");
    load_our_params(rom, &venue, &loadout).expect("réglages");
}

/// L'attaque chargée en l'air (EXP-037) : `UG_05` charge l'animation de son état 37
/// (`ATK_UG05B`, hors de la table du corps), `SP_07` non.
#[test]
fn air_attack_animation_is_loaded_for_ug05_only() {
    let Some(rom) = rom() else { return };
    let has = |body: &str| {
        hadron_client::training::load_equipped_actor(rom, &Loadout::new(body))
            .expect("Robo assemblé")
            .scene
            .animations
            .iter()
            .any(|a| a.name == "ATK_UG05B")
    };
    assert!(has("UG_05"));
    assert!(!has("SP_07"));
}
