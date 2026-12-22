//! Toutes les arènes comme lieu de combat (Phase 8, sous-étape 6, palier 1 ; EXP-036).
//!
//! 1. La règle générale (départs = repères `nul_1p` / `nul_2p` + 0,1) redonne exactement
//!    l'affiche relevée du garage, et les départs des dés de `stage001` (EXP-034).
//! 2. Chaque fiche qui nomme des collisions donne une affiche, et un combat contre l'IA
//!    factice y tourne 600 pas (20 s) sans que personne ne tombe à travers le sol.
//!
//! Sans ROM, chaque test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_assets::{Venue, VenueError, street_start_camera};
use hadron_fx::{Fx32, Vec3};
use hadron_rom::Rom;
use hadron_sim::Buttons;
use hadron_sim::training::launch::LaunchSite;

use crate::files::{repo_root, rom, trace};

/// L'affiche lue par la règle générale, sans passer par les affiches relevées.
fn generic(rom: &Rom, name: &str) -> Result<Venue, VenueError> {
    Venue::from_stage(&hadron_assets::load_stage(rom, name)?)
}

#[test]
fn the_generic_rule_gives_back_the_recorded_venues() {
    let Some(rom) = rom() else { return };

    // Le garage : mêmes chemins, intro et adversaire ; départs : les repères (±60 ; 0 ; 0), là
    // où le jeu trouve les Robos, en l'air, à leur premier pas (EXP-062,
    // `arena_test_ai_combat.log`) : l'affiche relevée est exactement celle de la règle.
    let read = generic(rom, "stage018").expect("garage");
    assert!(read.start_airborne, "départ en l'air sur les repères");
    assert_eq!(read, Venue::garage());

    // Le vrai combat : mêmes fichiers ; départs = là où les dés partent (`Rider::start`,
    // (∓60 ; 0 ; −10), EXP-034).
    let real = Venue::real();
    let read = generic(rom, "stage001").expect("stage001");
    assert_eq!(
        (&read.collision, &read.model, &read.intro),
        (&real.collision, &real.model, &real.intro)
    );
    let at = |x: i32| Vec3::new(Fx32::from_int(x), Fx32::ZERO, Fx32::from_int(-10));
    assert_eq!((read.our_start, read.foe_start), (at(-60), at(60)));
    // Et le lancement : les repères `nul_1p`, `nul_2p`, `nul_cannon` redonnent les places
    // relevées à EXP-034 (départs des dés, base du canon).
    assert_eq!(read.launch, real.launch);
    assert_eq!(read.launch, Some(LaunchSite::STAGE001));
}

#[test]
fn odd_sheets_are_handled() {
    let Some(rom) = rom() else { return };

    // `stage997` : fond et décor seulement.
    assert!(matches!(
        generic(rom, "stage997"),
        Err(VenueError::NoCollision(_))
    ));
    // `stage028` écrit `nul_1P` : le jeu cherche `nul_1p`, ne le trouve pas, et part de
    // l'origine (relevé 13 d'EXP-036, H-047 réfutée) ; le joueur 2 part de `nul_2p`, composé
    // avec la racine du modèle, montée de 5 : (34 ; 17 ; −36).
    let venue = generic(rom, "stage028").expect("stage028");
    assert_eq!(venue.our_start, Vec3::ZERO);
    let place = Vec3::new(Fx32::from_int(34), Fx32::from_int(17), Fx32::from_int(-36));
    assert_eq!(venue.foe_start, place);
    // `stage048` : décor et collisions de `stage047` (la fiche les nomme).
    let venue = generic(rom, "stage048").expect("stage048");
    assert_eq!(venue.collision, "stage/stage047_HIT.lz/stg.nsbmd");
}

#[test]
fn a_fight_runs_in_every_arena() {
    let Some(rom) = rom() else { return };

    let mut checked = 0;
    for name in hadron_assets::stage_names(rom) {
        let venue = match Venue::load(rom, &name) {
            Ok(venue) => venue,
            // Pas une arène de combat : rien à jouer.
            Err(VenueError::NoCollision(_)) => continue,
            Err(e) => panic!("{name} : {e}"),
        };
        let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
        let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("collisions"));
        let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
        let mut training = params.duel().with_terrain(terrain).with_poser(poser);

        // Notre Robo ne fait rien ; l'IA factice joue l'adversaire.
        let mut lowest = training.ours().y;
        for _ in 0..600 {
            training.read_input(Buttons::NONE, false);
            training.tick();
            lowest = lowest.min(training.ours().y);
        }
        // Les coups de l'IA peuvent nous faire tomber d'une plateforme (jusqu'à 14 plus bas,
        // `stage040`) ; 30 sous le départ, on serait passé à travers le sol.
        let fell = venue.our_start.y - lowest;
        assert!(
            fell < Fx32::from_int(30),
            "{name} : notre Robo est descendu de {fell:?} sous son départ"
        );
        checked += 1;
    }
    // Les 46 fiches qui nomment des collisions (EXP-036, palier 0).
    assert_eq!(checked, 46);
}

/// Notre Robo à son premier pas, dans les arènes sans lancement relevées (EXP-036, relevé 1 :
/// `traces/stage_world_<arène>.log`, lignes `P` du Robo 1, le nôtre) : au premier
/// `UpdateRobo`, le jeu le trouve sur le repère ; on compare la position et l'élan **après**
/// ce pas (2ᵉ ligne `P`, prise à l'entrée du pas suivant). Sans relevé, l'arène est sautée.
#[test]
fn the_first_step_matches_the_game_in_street_arenas() {
    let Some(rom) = rom() else { return };
    let root = repo_root();

    let mut checked = 0;
    for name in hadron_assets::stage_names(rom) {
        let Ok(text) = std::fs::read_to_string(root.join(format!("traces/stage_world_{name}.log")))
        else {
            continue;
        };
        let layout = hadron_assets::load_stage(rom, &name).expect("fiche");
        if layout.launch {
            continue;
        }
        // Les lignes `P;image;1;position (3);élan (3)` de notre Robo.
        let ours: Vec<Vec<i32>> = text
            .lines()
            .filter(|l| l.starts_with("P;"))
            .map(|l| {
                l.split(';')
                    .skip(2)
                    .map(|v| v.parse().expect("nombre"))
                    .collect()
            })
            .filter(|f: &Vec<i32>| f[0] == 1)
            .collect();
        let vec3 = |f: &[i32]| Vec3::from_raw([f[0], f[1], f[2]]);

        let venue = Venue::from_stage(&layout).expect("affiche");
        assert_eq!(venue.our_start, vec3(&ours[0][1..4]), "{name} : départ");
        let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
        let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("collisions"));
        let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
        let mut training = params.duel().with_terrain(terrain).with_poser(poser);
        training.read_input(Buttons::NONE, false);
        training.tick();
        let walker = &training.mover.walker;
        let (position, velocity) = (vec3(&ours[1][1..4]), vec3(&ours[1][4..7]));
        assert_eq!(walker.position, position, "{name} : après le premier pas");
        if SLOPE_PENDING.contains(&name.as_str()) {
            // Écart connu : la gravité de pente (palier 3). Quand elle sera écrite, ce test
            // échouera ici : retirer l'arène de `SLOPE_PENDING`.
            assert_ne!(walker.velocity, velocity, "{name} : écart corrigé ?");
            eprintln!("{name} : position identique, élan en attente (pente)");
        } else {
            assert_eq!(
                walker.velocity, velocity,
                "{name} : élan après le premier pas"
            );
            eprintln!("{name} : premier pas identique au jeu");
        }
        checked += 1;
    }
    eprintln!("{checked} arènes sans lancement comparées");
}

/// Les arènes au premier pas encore différent du jeu : aucune. (Le petit élan de `stage030`,
/// x = −3, vient de l'atterrissage sur la pente : les Robos partent en l'air, pas 3d.)
const SLOPE_PENDING: &[&str] = &[];

/// La caméra de départ d'un combat de rue (`street_start_camera`) contre celle du jeu à la
/// sortie du 3ᵉ pas de l'intro (EXP-036, relevé 3 : `traces/street_camera.log`, lignes `E`
/// de la caméra du joueur 1 ; œil, point visé, inclinaison voulue, lacet, sa vitesse,
/// horloge). Sans relevé, le test l'annonce et s'arrête.
#[test]
fn the_street_start_camera_matches_the_game() {
    let Some(rom) = rom() else { return };
    let Some(text) = trace("traces/street_camera.log") else {
        return;
    };
    let mut checked = 0;
    for arena in ["stage030", "stage037", "stage047"] {
        let scene = format!("{arena}_rien");
        // Les sorties de la caméra du joueur 1, dans l'ordre ; la 3ᵉ termine l'intro.
        let exits: Vec<Vec<i32>> = text
            .lines()
            .map(|l| l.split(';').collect::<Vec<_>>())
            .filter(|f| f[0] == "E" && f[1] == scene && f[3] == "021C94A0")
            .map(|f| f[4..].iter().map(|w| w.parse().expect("mot")).collect())
            .collect();
        let game = &exits[2];
        let half = |offset: usize| {
            let word = game[offset / 4] as u32;
            if offset.is_multiple_of(4) {
                word as u16
            } else {
                (word >> 16) as u16
            }
        };
        let venue = Venue::load(rom, arena).expect("affiche");
        assert!(venue.street, "{arena} : combat de rue");
        let intro = hadron_assets::load_intro_path(rom, venue.intro.as_deref().expect("intro"))
            .expect("intro");
        let ours = street_start_camera(&venue.camera_params(), &intro);
        assert_eq!(
            (
                ours.eye.raw().to_vec(),
                ours.target.raw().to_vec(),
                ours.pitch.raw(),
                ours.yaw.raw(),
                ours.yaw_speed,
                ours.clock.raw(),
            ),
            (
                game[5..8].to_vec(),
                game[8..11].to_vec(),
                half(0x78),
                half(0x76),
                half(0x88) as i16,
                game[0x8C / 4],
            ),
            "{arena} : caméra à la fin de l'intro"
        );
        checked += 1;
    }
    eprintln!("{checked} caméras de départ identiques au jeu");
}

/// Le coup de lave ne touche que le Robo qui est dans la lave (EXP-036, relevé 24) : dans le
/// jeu, l'adversaire ne perd rien quand notre Robo est dans la fosse de `stage009` (relevés 16,
/// 18, 23) ; le drapeau `dmg` d'un pas ne vient que des contacts de ce Robo. (Défaut corrigé :
/// notre client recopiait notre lave chez l'adversaire, constat du développeur.)
#[test]
fn lava_hurts_only_the_robo_in_it() {
    let Some(rom) = rom() else { return };
    let venue = Venue::load(rom, "stage009").expect("affiche");
    let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("collisions"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let mut training = params.duel().with_terrain(terrain).with_poser(poser);
    // Notre Robo au milieu de la fosse d'un coin ; l'adversaire sans IA, sur le sol.
    let pit = Vec3::from_raw([276_480, -8192 + 410, -276_480]);
    training.mover.walker.position = pit;
    training.mover.vertical.y = pit.y;
    let foe = training.foe.as_mut().expect("adversaire");
    foe.brain = None;
    let floor = Vec3::from_raw([0, 410, 0]);
    foe.mover.walker.position = floor;
    foe.mover.vertical.y = floor.y;
    training.target = floor;
    for _ in 0..300 {
        training.read_input(Buttons::NONE, false);
        training.tick();
    }
    let foe_hp = training.foe.as_ref().expect("adversaire").health.hp;
    assert!(
        training.health.hp < 1000,
        "notre Robo, dans la lave, est touché"
    );
    assert_eq!(foe_hp, 1000, "l'adversaire, sur le sol, ne l'est pas");
}
