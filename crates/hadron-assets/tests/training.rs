//! L'arène de test du client, sans écran : la manette fait-elle bouger notre Robo ?
//!
//! La simulation elle-même est vérifiée pas à pas contre le jeu dans `hadron-sim`
//! (`tests/walk_chain.rs`) ; ici, on vérifie le **branchement** : réglages lus dans la ROM,
//! ordre caméra → Robo → lecture de la manette, et que la caméra suit le Robo.
//! Sans ROM, le test l'annonce et s'arrête.

use std::path::PathBuf;

use hadron_assets::Loadout;
use hadron_assets::OUR_BODY;
use hadron_assets::Venue;
use hadron_assets::load_mover_params;
use hadron_fx::{Fx32, Vec3};
use hadron_sim::Buttons;
use hadron_sim::training::{FLOOR, OUR_START, Training};

use crate::files::rom;

fn training() -> Option<Training> {
    let rom = rom()?;
    Some(Training::new(
        load_mover_params(rom, OUR_BODY).expect("réglages"),
    ))
}

/// Un tour de boucle du jeu : le pas, puis la lecture des touches tenues.
fn turn(t: &mut Training, held: Buttons) {
    t.step();
    t.read_pad(held);
}

#[test]
fn nothing_held_nothing_moves() {
    let Some(mut t) = training() else { return };
    for _ in 0..60 {
        turn(&mut t, Buttons::NONE);
    }
    assert_eq!(t.ours(), OUR_START);
}

#[test]
fn holding_the_pad_walks_up_to_max_speed() {
    let Some(mut t) = training() else { return };
    for _ in 0..60 {
        turn(&mut t, Buttons::UP);
    }
    let w = &t.mover.walker;
    // 438 par pas jusqu'à 8 356 (Ray Mk II, Standard Legs) : atteinte en 20 pas.
    assert!(w.speed.raw() >= 8354, "vitesse {:?}", w.speed);
    let moved = (w.position - OUR_START).length();
    eprintln!(
        "après 60 pas : {:?}, {:.1} unités parcourues",
        w.position,
        moved.to_f64()
    );
    assert!(moved > Fx32::from_int(80), "trop peu de chemin : {moved:?}");
    assert_eq!(w.position.y, FLOOR, "toujours au sol");
}

#[test]
fn space_jumps_and_lands() {
    let Some(mut t) = training() else { return };
    let mut top = FLOOR;
    // A tenu 10 pas (toutes les poussées), puis lâché jusqu'à l'atterrissage.
    for i in 0..80 {
        turn(&mut t, if i < 10 { Buttons::A } else { Buttons::NONE });
        top = top.max(t.ours().y);
    }
    eprintln!("hauteur maximale : {:.2}", top.to_f64());
    // Hauteur visée 14,0 au-dessus du sol (relevé 19), avec toutes les poussées.
    assert!(top > Fx32::from_int(12), "saut trop bas : {top:?}");
    assert_eq!(t.ours().y, FLOOR, "retombé au sol");
    assert!(!t.mover.vertical.airborne);
}

/// Un Robo construit d'après une ligne de relevé, pour le chef d'orchestre
/// (`hadron_sim::animation::Animator`).
#[allow(clippy::too_many_arguments)]
fn mover(
    t: &Training,
    position: hadron_fx::Vec3,
    velocity: hadron_fx::Vec3,
    direction: hadron_fx::Vec3,
    speed: i32,
    airborne: bool,
    recovering: bool,
    orientation: hadron_fx::Vec3,
) -> hadron_sim::walk::Mover {
    use hadron_sim::vertical::Vertical;
    use hadron_sim::walk::{Mover, Walker};
    let mut vertical = Vertical::on_floor(&t.params.jump);
    vertical.airborne = airborne;
    vertical.recovering = recovering;
    Mover {
        walker: Walker {
            position,
            velocity,
            direction,
            speed: Fx32::from_raw(speed),
            flag: if airborne { 2 } else { 1 },
            ground: hadron_fx::Vec3::new(Fx32::ZERO, Fx32::ONE, Fx32::ZERO),
        },
        vertical,
        airdashes: 0,
        airdash: None,
        orientation,
        shooting: None,
        bombing: None,
        podding: None,
        pausing: None,
        charging: None,
        halted_speed: None,
        cut_recovery: None,
        cut: Default::default(),
        down_flag: false,
        closed_flag: false,
        charge_flag: false,
        rush_flag: false,
        show_flags: 0,
        soiling: Default::default(),
        sounds: Default::default(),
        reaction: None,
        wall: Vec3::ZERO,
        blind_look: None,
        surface: hadron_sim::walk::Surface::default(),
    }
}

/// Le regard en mouvement, par le chef d'orchestre de la simulation
/// (`hadron_sim::animation`), contre le jeu (`traces/facing_trace.log` : attente, marche à
/// droite, saut, marche en s'éloignant, attente). Chaque ligne `X` donne, à l'entrée
/// d'`UpdateRobo`, la rotation du modèle écrite au pas **précédent** et l'état du Robo ; le pas
/// calculé depuis la ligne `i` doit donner **au bit près** la rotation de la ligne `i + 1`.
/// La ligne de vue (`S + 0`) est celle du jeu, notée en fin de ligne (ajoutée au relevé en
/// Phase 7 : le recalculer, même hauteur de visée pour les deux Robos, se trompait au pas
/// 5015).
#[test]
fn facing_rule_follows_the_game() {
    use hadron_fx::Vec3;
    use hadron_sim::animation::{Animator, Context, state};
    use hadron_sim::training::START_DIRECTION;

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/facing_trace.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("trace absente ({}) : test ignoré.", path.display());
        return;
    };
    let Some(t) = training() else { return };
    let rows: Vec<Vec<i32>> = text
        .lines()
        .filter(|l| l.starts_with("X;"))
        .map(|l| l.split(';').skip(2).map(|v| v.parse().unwrap()).collect())
        .collect();
    let v3 = |r: &[i32], i: usize| Vec3::from_raw([r[i], r[i + 1], r[i + 2]]);
    // Le chef d'orchestre enchaîne tout le relevé. Le jeu garde le vecteur de regard
    // `S + 0xF4`, que le relevé ne note pas (le recalculer depuis la rotation arrondie ne
    // retombe pas sur le même angle) : on attend le premier pas en mouvement, où le regard est
    // recalculé entièrement ; avant, on recopie seulement la rotation du jeu.
    let mut animator = Animator::new(START_DIRECTION);
    let moving = [
        state::AIM_WALK,
        state::AIM_RUN,
        state::AIM_BACK_WALK,
        state::AIM_BACK_RUN,
        state::WALK,
        state::RUN,
    ];
    let (mut checked, mut seen, mut waited) = (0, 0, 0);
    for pair in rows.windows(2) {
        let (r, next) = (&pair[0], &pair[1]);
        // Colonnes : matrice (9), direction (3), orientation (3), élan (3), position (3),
        // adversaire (3), vitesse au sol, reprise, touches tenues, ligne de vue.
        let recovering = r[25] > 0 || next[25] > 0;
        let in_air = |row: &[i32]| row[19] != FLOOR.raw();
        let before = mover(
            &t,
            v3(r, 18),
            v3(r, 15),
            v3(r, 9),
            r[24],
            in_air(r),
            recovering,
            v3(r, 12),
        );
        let after = mover(
            &t,
            v3(next, 18),
            v3(next, 15),
            v3(next, 9),
            next[24],
            in_air(next),
            recovering,
            v3(next, 12),
        );
        let target = v3(r, 21);
        let sees = r[27] != 0;
        let ctx = Context {
            bomb: None,
            pod_launch: None,
            // Pas de DOWN de lave dans ces tests.
            lava_span: 30,
            sees,
            target,
            max_speed: t.params.walk.max_speed,
            airdash_prep: t.params.airdash.prep_steps,
            gun: None,
            from_front: false,
            shake: 0,
            facing: None,
            eye: hadron_sim::animation::EYE_OFFSET,
            other_shooting: false,
        };
        animator.step(&before, &after, &ctx);
        if checked == 0 && !moving.contains(&animator.state) {
            animator.rotation = next[0..9].try_into().unwrap();
            waited += 1;
            continue;
        }
        assert_eq!(
            animator.rotation.as_slice(),
            &next[0..9],
            "rotation du modèle (vue : {sees}), position {:?}",
            v3(r, 18)
        );
        checked += 1;
        if sees {
            seen += 1;
        }
    }
    eprintln!(
        "rotation identique au jeu sur {checked} pas ({seen} adversaire en vue) ; \
         {waited} pas avant le premier mouvement"
    );
    assert_eq!((checked, waited), (83, 16));
}

/// Select (Tab) : un appui = une bascule, juste après le pas de caméra ; tenu, il ne
/// rebascule pas ; en vue REAR, l'œil passe derrière notre Robo.
#[test]
fn select_switches_to_the_rear_view_once_per_press() {
    use hadron_sim::camera::CameraView;
    let Some(mut t) = training() else { return };
    for _ in 0..30 {
        turn(&mut t, Buttons::NONE);
    }
    // Lecture qui voit Select : le pas suivant est encore en vue de dessus, puis bascule.
    turn(&mut t, Buttons::SELECT);
    assert_eq!(t.camera.view, CameraView::Overhead);
    turn(&mut t, Buttons::SELECT);
    assert_eq!(t.camera.view, CameraView::Rear);
    assert_eq!(t.camera.fade, Fx32::from_int(12), "fondu de 12 pas lancé");
    // Select toujours tenu : pas de nouvelle bascule.
    for _ in 0..40 {
        turn(&mut t, Buttons::SELECT);
    }
    assert_eq!(t.camera.view, CameraView::Rear);
    assert_eq!(t.camera.fade, Fx32::ZERO, "fondu fini");
    // Derrière notre Robo : l'œil est plus loin de l'adversaire que notre Robo.
    let eye_to_enemy = (t.camera.eye - t.target).length();
    let ours_to_enemy = (t.ours() - t.target).length();
    assert!(eye_to_enemy > ours_to_enemy, "œil pas derrière notre Robo");
    // Relâché puis rappuyé : retour à la vue de dessus, fondu de 24 pas.
    turn(&mut t, Buttons::NONE);
    turn(&mut t, Buttons::SELECT);
    turn(&mut t, Buttons::NONE);
    assert_eq!(t.camera.view, CameraView::Overhead);
    assert_eq!(t.camera.fade, Fx32::from_int(24));
}

/// L'arrêt, par le chef d'orchestre de la simulation (`hadron_sim::animation`), contre le jeu
/// (`traces/observe_trace.log`, EXP-017 relevé 21 : notre Robo immobile, l'adversaire se
/// promène autour de la caisse). Chaque ligne `V` donne le regard final du pas, la ligne de
/// vue (`S + 0`), le compteur de virage, l'état et l'horloge d'animation. On lit le premier
/// pas, puis le chef d'orchestre enchaîne seul, au bit près.
#[test]
fn stand_rule_follows_the_game() {
    use hadron_fx::Vec3;
    use hadron_sim::animation::{Animator, Context};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/observe_trace.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("trace absente ({}) : test ignoré.", path.display());
        return;
    };
    let Some(t) = training() else { return };
    // Colonnes : image, regard (3), sp+0x148 (3), position (3), adversaire (3), vitesse,
    // vue, compteur, état, horloge, décalage (3).
    let rows: Vec<Vec<i32>> = text
        .lines()
        .filter(|l| l.starts_with("V;"))
        .map(|l| l.split(';').skip(1).map(|v| v.parse().unwrap()).collect())
        .collect();
    // Au début, notre Robo finit sa reprise d'atterrissage (état 17) : l'arrêt commence au
    // premier pas de repos (états 5, 6, 7 ou 11).
    let standing = |r: &[i32]| matches!(r[16], 5 | 6 | 7 | 11);
    let first = rows
        .iter()
        .position(|r| standing(r))
        .expect("un pas de repos");
    let rows = &rows[first..];
    let v3 = |r: &[i32], i: usize| Vec3::from_raw([r[i], r[i + 1], r[i + 2]]);
    let mut animator = Animator::new(v3(&rows[0], 1));
    animator.state = rows[0][16];
    animator.playing = rows[0][16];
    animator.turn = rows[0][15] as i8;
    animator.clock = rows[0][17];
    let (mut pivots, mut seen) = (0, 0);
    for r in &rows[1..] {
        assert_eq!(r[13], 0, "image {} : notre Robo bouge", r[0]);
        let sees = r[14] != 0;
        let still = mover(
            &t,
            v3(r, 7),
            Vec3::ZERO,
            v3(r, 1),
            0,
            false,
            false,
            Vec3::ZERO,
        );
        let ctx = Context {
            bomb: None,
            pod_launch: None,
            // Pas de DOWN de lave dans ces tests.
            lava_span: 30,
            sees,
            target: v3(r, 10),
            max_speed: t.params.walk.max_speed,
            airdash_prep: t.params.airdash.prep_steps,
            gun: None,
            from_front: false,
            shake: 0,
            facing: None,
            eye: hadron_sim::animation::EYE_OFFSET,
            other_shooting: false,
        };
        animator.step(&still, &still, &ctx);
        let at = format!("image {}", r[0]);
        assert_eq!(animator.look, v3(r, 1), "{at} : regard");
        assert_eq!(i32::from(animator.turn), r[15], "{at} : compteur de virage");
        assert_eq!(animator.state, r[16], "{at} : état");
        assert_eq!(animator.clock, r[17], "{at} : horloge d'animation");
        if animator.turn != 0 {
            pivots += 1;
        }
        if sees {
            seen += 1;
        }
    }
    eprintln!(
        "arrêt : {} pas identiques ({seen} adversaire en vue, {pivots} en plein pivot)",
        rows.len() - 1
    );
    assert!(pivots > 20 && seen > 100);
}

/// La touche branchée dans le client (EXP-020) : notre Robo armé tire (B) sur l'adversaire
/// posé à 20 devant lui, sans obstacle entre eux ; chaque balle qui touche retire 31 PV.
#[test]
fn our_bullets_take_hit_points() {
    let Some(rom) = rom() else {
        return;
    };
    let params = hadron_assets::load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY))
        .expect("réglages");
    let terrain = std::sync::Arc::new(
        hadron_assets::load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"),
    );
    let mut t = params.training().with_terrain(terrain);
    t.target = OUR_START + hadron_fx::Vec3::from_raw([20 << 12, 0, 0]);
    turn(&mut t, Buttons::B);
    for _ in 0..120 {
        turn(&mut t, Buttons::NONE);
    }
    let hp = t.armament.as_ref().expect("armé").foe_hp;
    let lost = hadron_sim::hit::START_HP - hp;
    assert!(lost > 0, "aucune touche");
    assert_eq!(lost % 31, 0, "PV perdus : {lost}");
    eprintln!("PV de l'adversaire : {hp}");
}

/// Le handicap branché dans le client (EXP-033) : le combat complet (`duel`) fait partir
/// l'adversaire avec 1 000, 750, 500 ou 250 PV, nous toujours avec 1 000 ; ses PV vus par
/// l'adversaire simulé et par notre pistolet sont les mêmes ; un combat relancé (Entrée)
/// garde le handicap.
#[test]
fn the_handicap_sets_the_foe_start_hp() {
    use hadron_sim::handicap::Handicap;
    let Some(rom) = rom() else {
        return;
    };
    let plain = hadron_assets::load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY))
        .expect("réglages");
    for (handicap, expected) in [
        (Handicap::Off, 1000),
        (Handicap::Down25, 750),
        (Handicap::Down50, 500),
        (Handicap::Down75, 250),
    ] {
        let params = hadron_assets::OurParams {
            handicap,
            ..plain.clone()
        };
        for t in [params.duel(), params.duel()] {
            assert_eq!(t.health.hp, 1000, "{handicap:?} : nos PV");
            assert_eq!(t.foe_hp(), expected, "{handicap:?} : PV de l'adversaire");
            let gun = t.armament.as_ref().expect("armé").foe_hp;
            assert_eq!(gun, expected, "{handicap:?} : PV comptés par le pistolet");
        }
    }
}

/// La réaction branchée dans le client (EXP-022) : l'adversaire simulé, posé à 20 devant notre
/// Robo, reçoit nos balles sans arrêt (B toutes les 8 lectures). On doit le voir sursauter, aller
/// au DOWN, se relever ; perdre 31 PV par balle debout et 9 à terre ; reculer sous les coups.
#[test]
fn our_bullets_make_the_foe_react() {
    use hadron_sim::react::Reaction;
    let Some(rom) = rom() else {
        return;
    };
    let params = hadron_assets::load_our_params(rom, &Venue::garage(), &Loadout::new(OUR_BODY))
        .expect("réglages");
    let terrain = std::sync::Arc::new(
        hadron_assets::load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"),
    );
    let mut t = params
        .training()
        .with_terrain(terrain)
        .with_foe(params.foe.clone());
    let start = OUR_START + Vec3::from_raw([20 << 12, 0, 0]);
    t.foe.as_mut().expect("adversaire").mover.walker.position = start;
    t.target = start;
    let (mut flinches, mut downs, mut get_ups) = (0, 0, 0);
    let mut losses = std::collections::BTreeSet::new();
    let mut previous = None;
    let mut hp = hadron_sim::hit::START_HP;
    for i in 0..900 {
        turn(&mut t, if i % 8 < 2 { Buttons::B } else { Buttons::NONE });
        let foe = t.foe.as_ref().expect("adversaire");
        let now = foe.mover.reaction.map(Reaction::state);
        if now != previous {
            match now {
                Some(9) => flinches += 1,
                Some(10) => downs += 1,
                Some(12) => get_ups += 1,
                _ => {}
            }
            previous = now;
        }
        if foe.health.hp != hp {
            losses.insert(hp - foe.health.hp);
            hp = foe.health.hp;
        }
        // Les PV affichés suivent ceux de l'adversaire simulé.
        assert_eq!(t.armament.as_ref().expect("armé").foe_hp, hp);
    }
    let foe = t.foe.as_ref().expect("adversaire");
    let pushed = (foe.mover.walker.position - start).length();
    eprintln!(
        "sursauts {flinches}, DOWN {downs}, relevés {get_ups}, pertes {losses:?}, PV {hp}, \
         recul {:.1}",
        pushed.to_f64()
    );
    assert!(flinches > 0 && downs > 0 && get_ups > 0);
    assert!(
        losses.contains(&31) && losses.contains(&9),
        "pertes : {losses:?}"
    );
    assert!(pushed > Fx32::from_int(5), "l'adversaire n'a pas reculé");
}
