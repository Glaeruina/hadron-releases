//! Le lancement dans le client (EXP-034, palier 6, pas 6b1), sans fenêtre : une partie libre
//! dans le vrai combat de `stage001`, du premier tour de l'intro au combat.
//!
//! L'arbitre lui-même est vérifié au bit près contre le jeu (`hadron-assets/tests/
//! kickoff_trace.rs`) ; ici, on vérifie le raccord avec `Training` : les deux Robos lui sont
//! passés à leur sortie, il reprend la caméra (vitesse du lacet 36) et le compteur de boucle
//! au coup d'envoi, et le combat continue ensuite seul. Et un Robo qui se déploie peut être
//! blessé : un coup déposé dans sa boîte le fait sortir dans le même tour, ses PV baissent et
//! il réagit au tour suivant, comme dans le jeu (EXP-034, relevé 11).
//!
//! Sans ROM, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::load_launch;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_fx::Vec3;
use hadron_sim::Buttons;
use hadron_sim::camera::FIGHT_YAW_SPEED;
use hadron_sim::hit::Blow;
use hadron_sim::kickoff::Phase;
use hadron_sim::training::Training;
use hadron_sim::training::launch::Launch;

use crate::files::{rom, trace};

/// Le lancement du lieu `venue` au premier tour, sans touche.
fn start(rom: &hadron_rom::Rom, venue: &Venue) -> (Launch, Training) {
    let venue = venue.clone();
    let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let data = Arc::new(load_launch(rom, &venue, OUR_BODY).expect("lancement"));
    let mut training = params.duel().with_terrain(terrain).with_poser(poser);
    let launch = Launch::start(data, &mut training);
    (launch, training)
}

/// Un tour sans touche.
fn turn(launch: &mut Launch, training: &mut Training) {
    launch.tick(training);
    training.read_input(Buttons::NONE, false);
}

/// Une partie libre : `pad(tour)` donne nos boutons tenus. Rend le lancement fini, `Training`
/// au coup d'envoi, et le tour de sortie de chaque Robo.
fn play(
    rom: &hadron_rom::Rom,
    venue: &Venue,
    pad: impl Fn(u32) -> Buttons,
) -> (Launch, Training, [u32; 2]) {
    let (mut launch, mut training) = start(rom, venue);
    let mut exits = [0; 2];
    while !launch.done() {
        assert!(launch.turns < 3000, "pas de coup d'envoi après 3 000 tours");
        launch.tick(&mut training);
        for (i, exit) in exits.iter_mut().enumerate() {
            if *exit == 0 && launch.released(i) {
                *exit = launch.turns;
            }
        }
        training.read_input(pad(launch.turns), false);
    }
    (launch, training, exits)
}

#[test]
fn the_launch_hands_the_robos_over_to_the_fight() {
    let Some(rom) = rom() else {
        return;
    };

    // Personne ne touche à rien.
    let (launch, mut training, exits) = play(rom, &Venue::real(), |_| Buttons::NONE);
    eprintln!(
        "sans touche : coup d'envoi au tour {}, sorties aux tours {exits:?}",
        launch.turns
    );
    assert_eq!(launch.kickoff.phase, Phase::Fight);
    assert!(
        launch.released(0) && launch.released(1),
        "les deux Robos passés au combat"
    );
    assert!(training.foe.is_some(), "l'adversaire de nouveau simulé");
    assert!(!training.hold_camera, "Training reprend sa caméra");
    assert_eq!(training.camera.yaw_speed, FIGHT_YAW_SPEED);
    assert_eq!(
        training.bout.loop_ticks, launch.turns,
        "compteur de boucle repris"
    );
    // Comme dans le jeu, sans A ni IA, les deux Robos sortent au même tour (même animation
    // de face, horloge identique) ou presque, puis le combat commence au tour suivant.
    assert!(exits.iter().all(|&t| t > 0 && t <= launch.turns));
    // Le combat continue seul : 300 tours sans panique, notre Robo reste dans l'arène.
    for _ in 0..300 {
        training.tick();
        training.read_input(Buttons::NONE, false);
    }
    let y = training.ours().y.raw();
    assert!(
        (-0x1000..0x40000).contains(&y),
        "notre Robo au sol de l'arène (y = {y})"
    );

    // A martelé (un tour sur deux) : notre Robo sort plus tôt.
    let (_, _, mashed) = play(rom, &Venue::real(), |turn| {
        if turn % 2 == 0 {
            Buttons::A
        } else {
            Buttons::NONE
        }
    });
    eprintln!("A martelé : sorties aux tours {mashed:?}");
    assert!(mashed[0] < exits[0], "le martèlement fait sortir plus tôt");
}

#[test]
fn a_deploying_robo_can_be_hurt() {
    let Some(rom) = rom() else {
        return;
    };

    // Pour chaque Robo (nous, puis l'adversaire) : on attend que son dé s'ouvre, on dépose dans
    // sa boîte une balle du Basic Gun de l'autre (comme `AddHit` pendant le pas du combat).
    for robo in 0..2 {
        let (mut launch, mut training) = start(rom, &Venue::real());
        while launch.rider(robo).aboard != 2 {
            assert!(launch.turns < 3000, "dé jamais ouvert");
            turn(&mut launch, &mut training);
        }
        let opened = launch.turns;
        let armament = training.armament.as_mut().expect("armé");
        let hit = armament.params.ground.phases[0].hit;
        let blow = Blow {
            kind: 1,
            direction: Vec3::from_raw([0x1000, 0, 0]),
            attack: armament.duel.attack,
            scale: 256,
            class: 0,
        };
        match robo {
            0 => training.mailbox.add(&blow, &hit),
            _ => armament.foe.add(&blow, &hit),
        }
        let hp = |t: &Training| if robo == 0 { t.health.hp } else { t.foe_hp() };
        let before = hp(&training);

        // Même tour : il sort de son dé (le pas dans le dé lit la boîte, `S + 0x376`).
        turn(&mut launch, &mut training);
        assert_eq!(
            launch.rider(robo).aboard,
            3,
            "Robo {robo} sorti par le coup"
        );
        assert_eq!(hp(&training), before, "PV pas encore retirés");
        // Tour suivant : son premier pas de combat ouvre sa boîte (dégâts, réaction).
        turn(&mut launch, &mut training);
        assert!(launch.released(robo), "Robo {robo} passé au combat");
        let after = hp(&training);
        let reacting = match robo {
            0 => training.mover.reaction.is_some(),
            _ => training
                .foe
                .as_ref()
                .is_some_and(|f| f.mover.reaction.is_some()),
        };
        eprintln!(
            "Robo {robo} : dé ouvert au tour {opened}, touché, sorti au tour {}, PV {before} → {after}, réaction {reacting}",
            launch.turns - 1
        );
        assert!(after < before, "Robo {robo} blessé");
        assert!(reacting, "Robo {robo} réagit au coup");
    }
}

/// H-060 : l'attaque chargée touche un Robo encore dans son dé, comme les balles. Relevé
/// (`tools/bizhawk-lua/cube_hit.lua`, scène `charge`, `traces/cube_hit_h060.log`) : nous
/// sortons les premiers, posés à 12 unités (en x) du dé ouvert de l'adversaire, X tapé ; la
/// ruée le touche dans son dé (genre 5, 161 de dégâts bruts) au pas qui suit l'image 4200.
///
/// Le pas du combat seul, dans la géométrie du relevé : notre place de départ, et à chaque pas
/// la place et le centre de l'adversaire dans son dé (son dé, dans Hadron, n'atterrit pas au
/// même endroit : son canon est orienté par son IA, Phase 10).
#[test]
fn the_charge_hits_a_deploying_robo() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(log) = trace("traces/cube_hit_h060.log") else {
        return;
    };
    // Les lignes `T` de la scène : image, puis 26 champs par Robo (place en 20..23, centre en
    // 23..26, boîte aux lettres en 4..16).
    let turns: Vec<Vec<&str>> = log
        .lines()
        .map(|l| l.split(';').collect::<Vec<_>>())
        .filter(|f| f[0] == "T" && f[1] == "charge")
        .skip_while(|f| f[2].parse::<u32>().unwrap() < 4184)
        .collect();
    let vec3 = |f: &[&str]| Vec3::from_raw([0, 1, 2].map(|k| f[k].parse::<i32>().unwrap()));
    // Les 26 champs du Robo `n` (0 : nous, 1 : l'adversaire).
    fn robo<'a>(t: &'a [&'a str], n: usize) -> &'a [&'a str] {
        &t[5 + 26 * n..31 + 26 * n]
    }
    let venue = Venue::real();
    let params = load_our_params(rom, &venue, &Loadout::new(OUR_BODY)).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let mut training = params.duel().with_terrain(terrain).with_poser(poser);
    training.mover.walker.position = vec3(&robo(&turns[0], 0)[20..23]);

    // Tant que l'adversaire est dans son dé au début du pas (`S + 2` = 2) : après, le coup
    // l'a fait sortir et le jeu reprend la poussée entre Robos, que ce test ne joue pas.
    let mut hit = None;
    for pair in turns.windows(2).take_while(|p| robo(&p[0], 1)[0] == "2") {
        let (now, next) = (&pair[0], &pair[1]);
        // X lu avant le pas qui suit l'image 4192 : la charge part dans ce pas, comme le jeu.
        let x = if now[2] == "4192" {
            Buttons::X
        } else {
            Buttons::NONE
        };
        training.read_input(x, false);
        training.deploying[1] = Some(vec3(&robo(now, 1)[23..26]));
        training.target = vec3(&robo(now, 1)[20..23]);
        training.step();
        let at = format!("pas de l'image {}", now[2]);
        assert_eq!(
            training.ours(),
            vec3(&robo(next, 0)[20..23]),
            "{at} : notre place"
        );
        // Ce que visent la charge, la bombe et le pod : le centre dans le dé, pas la pose de
        // l'adversaire simulé, périmée tant qu'il ne fait pas de pas (ici, par hasard, près du
        // dé du jeu ; dans le client, son dé retombe ailleurs, sur le canon).
        assert_eq!(
            training.centers.map(|c| c.1),
            training.deploying[1],
            "{at} : centre visé"
        );
        let mail = &training.armament.as_ref().expect("armé").foe;
        if hit.is_none() && mail.kind != 0 {
            hit = Some((now[2], mail.kind, mail.damage));
        }
    }
    // Le coup du jeu : genre 5 et 161 de dégâts bruts dans la boîte (relevé, image 4203).
    assert_eq!(
        hit,
        Some(("4200", 5, 161)),
        "la ruée touche le Robo dans son dé au pas du jeu"
    );
}

/// Le lancement dans **chaque** arène à cube (fiche + 0x178 = 1, EXP-036) : départs des dés sur
/// les repères, canon sur `nul_cannon` ; sans touche, le coup d'envoi arrive et les deux
/// Robos passent au combat. Le jeu au bit près est vérifié par `hadron-assets/tests/
/// kickoff_trace.rs` dans cinq arènes ; ici, on vérifie que toutes se jouent.
#[test]
fn a_launch_runs_in_every_cube_arena() {
    let Some(rom) = rom() else {
        return;
    };
    let mut played = 0;
    for name in hadron_assets::stage_names(rom) {
        let Ok(venue) = Venue::load(rom, &name) else {
            continue;
        };
        if venue.launch.is_none() {
            continue;
        }
        let (launch, _, exits) = play(rom, &venue, |_| Buttons::NONE);
        assert_eq!(launch.kickoff.phase, Phase::Fight, "{name} : coup d'envoi");
        assert!(exits.iter().all(|&t| t > 0), "{name} : sorties {exits:?}");
        played += 1;
    }
    // 46 arènes de combat, dont 7 sans cube (H-048) : 018, 030, 037, 038, 039, 047, 048.
    assert_eq!(played, 39);
}
