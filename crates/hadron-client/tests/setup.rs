//! La recette d'un combat (Phase 8, sous-étape 7, palier 2) : celle de la ligne de commande
//! et du bouton « Lancer » du banc. Sans ROM, les tests l'annoncent et s'arrêtent.

use hadron_assets::Loadout;
use hadron_client::setup::{DEFAULT_ARENA, Setup, load_fight};
use hadron_sim::handicap::Handicap;
use hadron_sim::training::{FusionChoice, OneHp};

use crate::files::rom;

/// Le réglage par défaut : l'arène du garage, sans lancement, l'équipement des relevés.
#[test]
fn default_setup_loads() {
    let Some(rom) = rom() else { return };
    let setup = Setup::default();
    assert_eq!(setup.arena, DEFAULT_ARENA);
    assert_eq!(setup.loadout, Loadout::default());
    let fight = load_fight(rom, &setup).expect("combat");
    assert!(fight.launch_data.is_none(), "pas de cube au garage");
    assert_eq!(fight.params.venue.name, "stage018");
    assert_eq!(fight.params.handicap, Handicap::Off);
    // La Fusion pure n'est pas permise par défaut (comme les combats relevés du jeu).
    let soul = fight.params.fusion.soul;
    assert!(!soul.allowed && soul.gauge == 0, "Fusion pure : {soul:?}");
}

/// Le vrai combat : lancement depuis le cube, handicap et option d'essai repris du réglage.
#[test]
fn cube_arena_brings_its_launch() {
    let Some(rom) = rom() else { return };
    let setup = Setup {
        arena: "stage001".to_owned(),
        loadout: Loadout::new("LR_01"),
        handicap: Handicap::Down50,
        one_hp: OneHp {
            ours: false,
            foe: true,
        },
        fusion: FusionChoice {
            allowed: true,
            full: true,
        },
        cannon_intro: Some(2),
        foe_ai: None,
        foe_tuning: None,
        foe_whole: false,
        save: None,
    };
    let fight = load_fight(rom, &setup).expect("combat");
    assert!(fight.launch_data.is_some(), "stage001 commence par le cube");
    assert_eq!(fight.params.handicap, Handicap::Down50);
    assert!(fight.ending.is_some(), "stage001 a sa scène de fin");
    // L'adversaire part à 1 PV (le handicap ne compte plus pour lui), nous intacts.
    let duel = fight.params.duel();
    assert_eq!((duel.health.hp, duel.foe_hp()), (1000, 1));
    // La Fusion pure permise, jauge pleine (le maximum de `cmn001`).
    let soul = fight.params.fusion.soul;
    assert!(
        soul.allowed && soul.gauge == soul.max && soul.max > 0,
        "Fusion pure : {soul:?}"
    );
}

/// La Fusion pure permise, jauge vide au départ (`--fusion`).
#[test]
fn fusion_can_start_empty() {
    let Some(rom) = rom() else { return };
    let setup = Setup {
        fusion: FusionChoice {
            allowed: true,
            full: false,
        },
        ..Setup::default()
    };
    let soul = load_fight(rom, &setup).expect("combat").params.fusion.soul;
    assert!(soul.allowed && soul.gauge == 0, "Fusion pure : {soul:?}");
}

/// Une arène inconnue s'arrête au contrôle, avec la liste des arènes.
#[test]
fn unknown_arena_is_reported() {
    let Some(rom) = rom() else { return };
    let setup = Setup {
        arena: "stage1".to_owned(),
        ..Setup::default()
    };
    let error = load_fight(rom, &setup).err().expect("stage1 n'existe pas");
    let text = error.to_string();
    assert!(text.starts_with("arène stage1 : fiche inconnue"), "{text}");
    assert!(text.contains("stage018"));
}

/// Une IA imposée (`--ai`, le banc) remplace celle de l'arène, avec ou sans lancement ; une
/// fiche inconnue est refusée.
#[test]
fn chosen_ai_replaces_the_arena_one() {
    let Some(rom) = rom() else { return };
    let wanted = hadron_assets::load_ai_profile(rom, "freHFA").expect("freHFA");
    // Sans lancement : l'esprit de l'ouverture.
    let garage = Setup {
        foe_ai: Some("freHFA".to_owned()),
        ..Setup::default()
    };
    let fight = load_fight(rom, &garage).expect("combat");
    let mind = fight.opening.expect("ouverture du garage").mind;
    assert_eq!(mind.brain.profile, wanted);
    // Avec lancement : le profil que le lancement donnera à l'esprit.
    let cube = Setup {
        arena: "stage001".to_owned(),
        ..garage.clone()
    };
    let launch = load_fight(rom, &cube).expect("combat").launch_data;
    assert_eq!(launch.expect("lancement").foe_profile, Some(wanted));
    let unknown = Setup {
        foe_ai: Some("cmd999".to_owned()),
        ..Setup::default()
    };
    let text = load_fight(rom, &unknown)
        .err()
        .expect("cmd999 n'existe pas")
        .to_string();
    assert!(text.starts_with("IA cmd999 : fiche inconnue"), "{text}");
}

/// Les réglages retouchés dans le banc remplacent ceux de la fiche, avec ou sans lancement.
#[test]
fn tuned_ai_reaches_the_mind() {
    let Some(rom) = rom() else { return };
    let mut tuned = hadron_assets::load_ai_profile(rom, "freHFA").expect("freHFA");
    tuned.gun.allowed = 0;
    tuned.react_percent = [100; 6];
    let garage = Setup {
        foe_ai: Some("freHFA".to_owned()),
        foe_tuning: Some(tuned),
        ..Setup::default()
    };
    let fight = load_fight(rom, &garage).expect("combat");
    assert_eq!(fight.opening.expect("ouverture").mind.brain.profile, tuned);
    let cube = Setup {
        arena: "stage001".to_owned(),
        ..garage
    };
    let launch = load_fight(rom, &cube).expect("combat").launch_data;
    assert_eq!(launch.expect("lancement").foe_profile, Some(tuned));
}

/// L'adversaire entier (`--ai-whole`, la case du banc) : `cmd045` (`BB_01` armé de
/// `gun010`, `bomb054`, `pod054`, `leg025`) dans son arène, `stage008`, quelle que soit
/// l'arène choisie.
#[test]
fn whole_foe_brings_its_robo_and_arena() {
    let Some(rom) = rom() else { return };
    let setup = Setup {
        foe_ai: Some("cmd045".to_owned()),
        foe_whole: true,
        ..Setup::default()
    };
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = &fight.params.venue;
    assert_eq!(venue.name, "stage008");
    assert_eq!(venue.foe_profile, "cmd045");
    assert_eq!(venue.foe_body, "BB_01");
    assert_eq!(venue.foe_legs, "perform/leg/leg025.bin");
    let gear = venue.foe_gear.as_ref().expect("pièces de la fiche");
    assert_eq!(
        [&gear.gun, &gear.bomb, &gear.pod, &gear.legs],
        ["gun010", "bomb054", "pod054", "leg025"]
    );
    // La case seule ne fait rien sans fiche d'IA.
    let alone = Setup {
        foe_whole: true,
        ..Setup::default()
    };
    let fight = load_fight(rom, &alone).expect("combat");
    assert_eq!(
        fight.params.venue,
        load_fight(rom, &Setup::default())
            .expect("combat")
            .params
            .venue
    );
}

/// Balayage : l'adversaire entier de chacune des 323 fiches `commander` se charge, dessin
/// fidèle, scène de fin et son compris.
#[test]
#[ignore = "lent : les 323 fiches commander (cargo test -- --include-ignored)"]
fn every_whole_foe_loads() {
    let Some(rom) = rom() else { return };
    let failures: Vec<String> = hadron_assets::sheet_names(rom, "commander")
        .into_iter()
        .filter_map(|sheet| {
            let setup = Setup {
                foe_ai: Some(sheet.clone()),
                foe_whole: true,
                ..Setup::default()
            };
            // Le combat, et ce que `load_fight` laisse manquer sans erreur : le dessin fidèle,
            // la scène de fin, le son.
            match load_fight(rom, &setup) {
                Err(error) => Some(format!("{sheet} : {error:#}")),
                Ok(fight) => {
                    let missing = [
                        ("dessin fidèle", fight.software.is_none()),
                        ("scène de fin", fight.ending.is_none()),
                        ("son", fight.sound.is_none()),
                    ];
                    let missing: Vec<&str> = missing
                        .iter()
                        .filter(|(_, absent)| *absent)
                        .map(|(what, _)| *what)
                        .collect();
                    (!missing.is_empty()).then(|| format!("{sheet} : sans {}", missing.join(", ")))
                }
            }
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// La saleté de départ : celle de la sauvegarde, pour les pièces équipées, à leur rang dans le
/// catalogue (EXP-066) ; celle des relevés de combat d'EXP-063.
#[test]
fn the_save_dirties_our_parts() {
    let Some(rom) = rom() else { return };
    let Some(save) = crate::assets_common::combat_save() else {
        return;
    };
    let setup = Setup {
        arena: "stage001".to_owned(),
        save: Some(std::sync::Arc::new(save)),
        ..Setup::default()
    };
    let fight = load_fight(rom, &setup).expect("combat");
    let dirt = fight
        .params
        .fusion
        .dirt
        .expect("saleté active en vrai combat");
    assert_eq!(dirt.body.counters, [3275; 7]);
    assert_eq!(
        (
            dirt.gun.counter,
            dirt.bomb.counter,
            dirt.pod.counter,
            dirt.legs.counters
        ),
        (3553, 3317, 3311, [3265; 2])
    );
    assert_eq!(fight.params.fusion.before, dirt, "photo d'avant la fusion");
}
