//! Les films (validation de la Phase 5) : un relevé BizHawk rejoué dans le client donne-t-il
//! le même parcours que dans le jeu ? On compare, avant chaque pas, la position de notre
//! Robo simulé à celle du jeu, et on compte les pas identiques jusqu'au premier écart.
//!
//! Notre Robo se déplace dans la vraie arène des collisions (`stage018_HIT`, EXP-018) : il
//! glisse le long des murs et des obstacles comme dans le jeu.
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::path::PathBuf;
use std::sync::Arc;

use hadron_assets::Venue;
use hadron_assets::{OUR_BODY, OUR_GUN};
use hadron_assets::{load_duel, load_gun_params_of, load_mover_params, load_poser, load_terrain};
use hadron_difftest::Film;
use hadron_sim::camera::CameraView;

use crate::files::{repo_root, rom};

/// Rejoue `name` dans l'arène du garage ; rend (pas identiques avant le premier écart, nombre
/// de pas, pas en REAR).
fn replay(name: &str) -> Option<(usize, usize, usize)> {
    replay_in(name, &Venue::garage())
}

/// Rejoue `name` dans l'arène du lieu `venue`.
fn replay_in(name: &str, venue: &Venue) -> Option<(usize, usize, usize)> {
    let root = repo_root();
    let rom = rom()?;
    let Ok(text) = std::fs::read_to_string(root.join("traces").join(name)) else {
        eprintln!("traces/{name} absent : test ignoré.");
        return None;
    };
    let film = Film::parse(&text).expect("film lisible");
    // Armé et posé comme dans le jeu : la poussée entre Robos lit ses rayons dans le duel, et
    // notre centre dans la pose (EXP-021). Personne n'y appuie sur B.
    let mut training = film
        .start(load_mover_params(rom, OUR_BODY).expect("réglages"))
        .with_terrain(Arc::new(load_terrain(rom, venue, OUR_BODY).expect("arène")))
        .with_gun(
            load_gun_params_of(rom, OUR_BODY, OUR_GUN).expect("pistolet"),
            load_duel(rom, venue, OUR_BODY).expect("duel"),
        )
        .with_poser(Arc::new(load_poser(rom, OUR_BODY).expect("pose")));
    let mut same = None;
    let mut rear = 0;
    // Vitesse du lacet donnée par le match (et non par `UpdateCamera`) : en vrai combat, 0 au
    // départ, puis 36 quand l'adversaire sort de son cube (écrivain `[INCONNU]`, palier 5 de la
    // sous-étape 5). Le test l'adopte du film et le compte, comme `walk_chain.rs`.
    let mut adopted = 0;
    // La ligne de vue que chaque pas lit : la nôtre contre celle que le jeu a notée.
    let (mut sight_same, mut sight_noted) = (0, 0);
    for i in 0..film.steps.len() {
        if let Some(game) = film.steps[i].sees {
            sight_noted += 1;
            if training.sees == game {
                sight_same += 1;
            } else {
                eprintln!("{name} : ligne de vue différente avant le pas {i} (jeu : {game})");
            }
        }
        if same.is_none() && training.ours() != film.game_ours[i] {
            let d = (training.ours() - film.game_ours[i]).length();
            let [x, y, z] = film.game_ours[i].raw().map(|v| f64::from(v) / 4096.0);
            eprintln!(
                "{name} : premier écart avant le pas {i} : {:.3} unités \
                 (notre Robo dans le jeu en x {x:.2}, y {y:.2}, z {z:.2})",
                d.to_f64()
            );
            same = Some(i);
        }
        if training.camera.view == CameraView::Rear {
            rear += 1;
        }
        let game_speed = film.steps[i].camera.yaw_speed;
        if training.camera.yaw_speed != game_speed {
            eprintln!(
                "{name} : vitesse du lacet {} → {game_speed} avant le pas {i} (adoptée du jeu)",
                training.camera.yaw_speed
            );
            training.camera.yaw_speed = game_speed;
            adopted += 1;
        }
        film.play(i, &mut training);
    }
    let same = same.unwrap_or(film.steps.len());
    eprintln!(
        "{name} : {same} pas identiques sur {} ({rear} en vue REAR) ; \
         ligne de vue identique {sight_same} fois sur {sight_noted}",
        film.steps.len()
    );
    assert_eq!(
        sight_same, sight_noted,
        "{name} : ligne de vue différente du jeu"
    );
    // Au garage, la caméra tourne dès le départ : rien à adopter. En vrai combat, une seule
    // fois (la sortie de l'adversaire).
    let expected = usize::from(*venue != Venue::garage());
    assert_eq!(
        adopted, expected,
        "{name} : vitesse du lacet adoptée {adopted} fois"
    );
    Some((same, film.steps.len(), rear))
}

/// Le relevé de Select : marche, saut et deux bascules de caméra. Identique au jeu de bout
/// en bout, y compris au pas 355, où le jeu repousse notre Robo, retombant d'un saut,
/// contre le mur de l'arène (x ≈ −76) : premier écart tant que l'arène n'avait pas de murs
/// (EXP-018).
#[test]
fn select_film_is_identical_with_the_wall() {
    let Some((same, total, rear)) = replay("select_trace.log") else {
        return;
    };
    assert_eq!(same, total, "notre Robo s'écarte du jeu");
    assert!(
        rear > 100,
        "{rear} pas en REAR seulement : Select mal rejoué ?"
    );
}

/// Le relevé de la marche : le jeu y pousse notre Robo contre la caisse (premier écart au
/// pas 319 tant que l'arène n'avait pas d'obstacles). Identique de bout en bout (EXP-018).
#[test]
fn walk_film_is_identical_with_the_crate() {
    let Some((same, total, _)) = replay("walk_trace.log") else {
        return;
    };
    assert_eq!(same, total, "{same} pas identiques sur {total} seulement");
}

/// Le relevé des sauts (EXP-017, relevé 16), joué jusqu'ici sur sol plat par
/// `hadron-sim/tests/walk_chain.rs`, qui reprenait du jeu le pas poussé par le décor : rejoué
/// ici avec l'arène, identique de bout en bout (intermède rattrapage L0, ménage).
///
/// Celui des airdashes (relevé 17) reste à `walk_chain.rs` : au pas 373, l'adversaire, piloté
/// par l'IA du jeu et posé par le film, nous pousse ; son centre de fin de pas n'est pas relevé
/// (pas de lignes `I`), le client le voit à sa place du début du pas (L2, Phase 10).
#[test]
fn jump_film_is_identical_in_the_arena() {
    let Some((same, total, _)) = replay("jump_trace.log") else {
        return;
    };
    assert_eq!(same, total, "{same} pas identiques sur {total} seulement");
}

/// Le film de la descente de la caisse (EXP-018, relevé 6) : notre Robo, posé sur la caisse,
/// marche jusqu'à tomber du bord, atterrit, s'immobilise pendant la reprise, puis repart.
/// Vu par le développeur : sans la vitesse au sol remise à 0 en l'air, il glissait au lieu
/// de s'arrêter.
#[test]
fn fall_film_is_identical_off_the_crate() {
    let Some((same, total, _)) = replay("fall_film.log") else {
        return;
    };
    assert_eq!(same, total, "{same} pas identiques sur {total} seulement");
}

/// Le film de la ligne de vue en marchant (EXP-018, relevé 8) : allers-retours près de la
/// caisse, qui cache puis découvre l'adversaire. La ligne de vue se calcule avec notre
/// position **après** notre pas : ce film le distingue (`replay` compare chaque pas).
#[test]
fn sight_film_is_identical_while_walking() {
    let Some((same, total, _)) = replay("sight_film.log") else {
        return;
    };
    assert_eq!(same, total, "{same} pas identiques sur {total} seulement");
}

/// Le film de l'observation à l'arrêt (relevé 21) : immobile, quelques pas en zone libre,
/// immobile. Identique au jeu de bout en bout ; la ligne de vue du jeu est notée à chaque
/// pas, et la nôtre (calculée contre l'arène, `Training::look`) lui est comparée par
/// `replay` (EXP-018, relevé 8).
#[test]
fn watch_film_is_identical_and_carries_the_line_of_sight() {
    let Some((same, total, _)) = replay("watch_film.log") else {
        return;
    };
    assert_eq!(same, total, "notre Robo s'écarte du jeu");
    let text = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/watch_film.log"),
    )
    .expect("relevé");
    let film = Film::parse(&text).expect("film lisible");
    let seen = film.steps.iter().filter(|s| s.sees == Some(true)).count();
    let hidden = film.steps.iter().filter(|s| s.sees == Some(false)).count();
    eprintln!("ligne de vue : {seen} pas en vue, {hidden} caché");
    assert_eq!(seen + hidden, total, "ligne de vue manquante");
    assert!(seen > 50 && hidden > 50);
}

/// Palier 0 de la sous-étape 5 (lieu du vrai combat) : le relevé `real_trace` (EXP-017,
/// relevé 18 : marche, sauts et airdash dans le vrai combat de `vrai-combat-deploye.State`,
/// l'adversaire `TF_01` piloté par l'IA du jeu et posé par le film) rejoué dans **`stage001`**,
/// contre l'affiche du vrai combat ([`Venue::real()`]).
///
/// Identique au jeu jusqu'au premier coup reçu, pas 103 (image 4346 : sous-état 9, état 27),
/// glissement contre un mur de `stage001` compris (pas 48, normale (0, 0, 1)). Ce coup vient
/// du pistolet de l'adversaire, piloté par l'IA du jeu (Phase 10) : le film pose l'adversaire
/// sans arme. La vitesse du lacet (0 → 36 au pas 34, quand l'adversaire sort de son cube) est
/// adoptée du jeu : c'est le palier 5.
#[test]
fn real_film_in_stage001() {
    /// Le premier pas où l'IA du jeu nous touche.
    const FIRST_HIT: usize = 103;
    let Some((same, total, _)) = replay_in("real_trace.log", &Venue::real()) else {
        return;
    };
    assert_eq!(
        same, FIRST_HIT,
        "{same} pas identiques sur {total} (attendu : jusqu'au premier coup reçu)"
    );
}
