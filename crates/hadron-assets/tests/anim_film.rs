//! Le film de l'animation (EXP-019, relevé 14, `tools/bizhawk-lua/anim_film.lua`) rejoué dans
//! le client, notre Robo armé et posé (`Training::with_poser`) : à chaque pas, notre Robo doit
//! être à la place du jeu ; l'état, l'horloge d'animation, le regard et l'orientation décidés
//! par `Training::animator` doivent être ceux du jeu (lignes `X`, entrée d'`UpdateRobo` =
//! sortie du pas précédent) ; le bout du canon et le centre de notre corps calculés
//! (`Training::computed_aim`) doivent être ceux que le pistolet du jeu a utilisés (lignes `I`).
//!
//! Le film contient marche, course, recul, pas de côté, sauts, airdash, tirs au sol et en
//! l'air, et des pivots à l'arrêt. Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Venue;
use hadron_assets::{
    OUR_BODY, OUR_GUN, OUR_LEGS, TARGET_BODY, load_aim_height, load_duel, load_gun_params_of,
    load_mover_params_with_legs, load_poser, load_terrain,
};
use hadron_difftest::Film;

use crate::files::{rom, trace};

/// Ce que le jeu note à l'entrée d'`UpdateRobo` (ligne `X`) pour l'animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GameAnim {
    state: i32,
    clock: i32,
    look: [i32; 3],
    turn: i8,
    sees: u8,
    rotation: [i32; 9],
    airdashes: i8,
}

fn game_anim(f: &[&str]) -> GameAnim {
    let n = |k: usize| f[k].parse::<i64>().expect("nombre") as i32;
    GameAnim {
        state: n(15),
        clock: n(19),
        look: [n(20), n(21), n(22)],
        turn: n(23) as i8,
        sees: n(24) as u8,
        rotation: std::array::from_fn(|k| n(25 + k)),
        airdashes: n(34) as i8,
    }
}

#[test]
fn the_animation_film_replays() {
    if let Some(compared) = replay("anim_film", OUR_BODY) {
        assert_eq!(compared, 358);
    }
}

/// EXP-025, relevé 3 (`body_film.lua`) : le même film, notre Robo équipé d'un autre corps
/// (`equip_body.lua`) : échelle 1,5 (`LR_01`) et 1,3 (`LS_01`), modèle emprunté (`SP_12`),
/// bassin le plus haut (`UG_05`), autres familles d'animations (`TF_01`, `SP_03`).
#[test]
fn the_animation_film_replays_with_other_bodies() {
    // Chaque corps est rejoué à part : un écart chez l'un n'empêche pas de voir les autres.
    // `None` : le film entier doit être identique au jeu. `Some(écart)` : un écart connu,
    // pas encore reproduit ; le test vérifie qu'il casse toujours exactement là (s'il
    // avance ou recule, la liste est à mettre à jour).
    let bodies: [(&str, Option<&str>); 18] = [
        // Un corps par famille restante (EXP-025, relevé 8).
        ("AB_01", None),
        ("FV_01", None),
        ("BB_01", None),
        ("SV_01", None),
        ("WS_01", None),
        ("FO_01", None),
        ("SS_01", None),
        // Animations de transformation sans interpolation (options de l'animation, bit 0).
        ("LT_01", None),
        ("SP_10", None),
        ("MG_01", None),
        ("SF_01", None),
        ("UG_04", None),
        ("LR_01", None),
        ("LS_01", None),
        // Image négative de `WPN_STIFF` ; B au pas où une reprise d'un pas s'achève.
        ("TF_01", None),
        // Airdash des types 2 et 3 (sous-état 7, `0x020F6EC4`, puis état 35).
        ("UG_05", None),
        ("SP_03", None),
        // Bulle de collision sous les pieds : rebond d'un pas sur l'autre, dès le départ.
        ("SP_12", None),
    ];
    let mut failures = Vec::new();
    for (body, known) in bodies {
        let outcome = std::panic::catch_unwind(|| replay(&format!("body_film_{body}"), body));
        let message = match outcome {
            Ok(None) => continue,
            Ok(Some(compared)) if compared > 300 => None,
            Ok(Some(compared)) => Some(format!("{body} : {compared} pas comparés")),
            Err(panic) => Some(
                panic
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| format!("{body} : échec")),
            ),
        };
        match (known, message) {
            (None, None) => {}
            (Some(gap), Some(m)) if m.contains(&format!("{body} : {gap}")) => {}
            (None, Some(m)) => failures.push(m),
            (Some(gap), m) => failures.push(format!(
                "{body} : écart connu « {gap} » changé : {}",
                m.unwrap_or_else(|| "film entier identique".to_owned())
            )),
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// EXP-021, relevé 2 (`push_film.lua`) : on traverse à la marche l'adversaire tenu en place,
/// aller et retour ; nos positions restent celles du jeu, poussée comprise.
#[test]
fn the_push_film_replays() {
    if let Some(compared) = replay("push_film", OUR_BODY) {
        assert_eq!(compared, 79);
    }
}

/// EXP-027, relevé 2 (`legs_film.lua`) : le même film, notre `SP_07` équipé de jambes aux
/// réglages extrêmes : gravité (`LG_FEATHER`), saut (`LG_HI_JUMP`), virage (`LG_FOMULA`), élan
/// de l'airdash (`LG_BOOSTER`), airdash en plus (`LG_PLUSONE`).
#[test]
fn the_animation_film_replays_with_other_legs() {
    // (jambes, corps, nom du film). Relevé 3 : `LS_01` (type 1, double saut) avec `LG_PLUSONE`
    // récupère 4 airdashes à l'atterrissage (`extra_count` = 3 + `extra_bonus` 1), 3 avec les
    // Standard Legs.
    let films = [
        ("leg009", OUR_BODY, "legs_film_leg009"),
        ("leg002", OUR_BODY, "legs_film_leg002"),
        ("leg004", OUR_BODY, "legs_film_leg004"),
        ("leg027", OUR_BODY, "legs_film_leg027"),
        ("leg025", OUR_BODY, "legs_film_leg025"),
        ("leg025", "LS_01", "legs_film_leg025_LS_01"),
        ("leg001", "LS_01", "legs_film_leg001_LS_01"),
    ];
    let mut failures = Vec::new();
    for (legs, body, film) in films {
        let outcome = std::panic::catch_unwind(|| replay_with_legs(film, body, legs));
        match outcome {
            Ok(None) => {}
            Ok(Some(compared)) if compared > 300 => {}
            Ok(Some(compared)) => failures.push(format!("{film} : {compared} pas comparés")),
            Err(panic) => failures.push(format!(
                "{film} : {}",
                panic
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| "échec".to_owned())
            )),
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Rejoue `traces/<nom>.log` (notre Robo au corps `body`) depuis la manette seule et compare
/// chaque pas ; rend le nombre de pas d'animation comparés (`None` sans ROM ou sans relevé).
fn replay(name: &str, body: &str) -> Option<usize> {
    replay_with_legs(name, body, OUR_LEGS)
}

/// Comme [`replay`], notre Robo portant les jambes `legs` (nom de fichier de leur fiche).
fn replay_with_legs(name: &str, body: &str, legs: &str) -> Option<usize> {
    let rom = rom()?;
    let text = trace(format!("traces/{name}.log"))?;
    let film = Film::parse(&text).expect("film lisible");
    // Les lignes `X` (entrée d'`UpdateRobo`), rangées dans le pas du film qu'ouvre la
    // dernière ligne `C` de notre caméra (comme les lignes `O` de shot_film.rs).
    let mut entries: Vec<Option<GameAnim>> = vec![None; film.steps.len()];
    let mut our_cam: Option<String> = None;
    let mut step: Option<usize> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "C" => {
                let cam = our_cam.get_or_insert_with(|| f[2].to_string());
                if f[2] == cam.as_str() {
                    step = Some(step.map_or(0, |s| s + 1));
                }
            }
            "X" => {
                if let Some(s) = step.filter(|&s| s < entries.len()) {
                    entries[s] = Some(game_anim(&f));
                }
            }
            _ => {}
        }
    }
    let known = entries.iter().filter(|e| e.is_some()).count();

    // Le client tel qu'il joue : `Training` armé et posé ; son chef d'orchestre part de
    // l'état noté au premier pas du film (`Film::start`).
    let poser = Arc::new(load_poser(rom, body).expect("pose de notre Robo"));
    let mut training = film
        .start(load_mover_params_with_legs(rom, body, legs).expect("réglages"))
        .with_terrain(Arc::new(
            load_terrain(rom, &Venue::garage(), body).expect("arène"),
        ))
        .with_gun(
            load_gun_params_of(rom, body, OUR_GUN).expect("pistolet"),
            load_duel(rom, &Venue::garage(), body).expect("duel"),
        )
        .with_poser(poser)
        .with_heights(
            load_aim_height(rom, body).expect("hauteur visée"),
            load_aim_height(rom, TARGET_BODY).expect("hauteur visée"),
        );
    let first = entries[0].expect("première ligne X");
    assert_eq!(
        training.animator.state, first.state,
        "départ lu dans le film"
    );
    assert_eq!(
        training.animator.clock, first.clock,
        "départ lu dans le film"
    );
    let mut aimed = 0;
    let mut compared = 0;
    let mut states = std::collections::BTreeMap::<i32, usize>::new();
    for i in 0..film.steps.len() {
        assert_eq!(
            training.ours(),
            film.game_ours[i],
            "{body} : notre Robo, avant le pas n° {i}"
        );
        film.play(i, &mut training);
        let animator = training.animator;
        // La pose de ce pas : le bout du canon et le centre du corps calculés par
        // `Training`, contre ceux que le pistolet du jeu a utilisés à ce pas (lignes `I`).
        if let Some(game_aim) = film.steps[i].aim {
            let ours = training.computed_aim.expect("points de visée calculés");
            assert_eq!(
                ours.muzzle, game_aim.muzzle,
                "{body} : bout du canon, pas n° {i}"
            );
            assert_eq!(
                ours.own_center, game_aim.own_center,
                "{body} : centre du corps, pas n° {i}"
            );
            aimed += 1;
        }
        // La ligne `X` du pas suivant : l'entrée d'`UpdateRobo`, c'est-à-dire notre sortie.
        let Some(Some(game)) = entries.get(i + 1) else {
            continue;
        };
        // La vue calculée à la fin de ce pas, celle que le pas suivant lira.
        assert_eq!(training.sees as u8, game.sees, "{body} : vue au pas n° {i}");
        let ours = GameAnim {
            state: animator.state,
            clock: animator.clock,
            look: animator.look.raw(),
            turn: animator.turn,
            sees: game.sees,
            rotation: animator.rotation,
            airdashes: training.mover.airdashes,
        };
        assert_eq!(ours, *game, "{body} : animation après le pas n° {i}");
        compared += 1;
        *states.entry(game.state).or_default() += 1;
    }
    eprintln!(
        "{name} : {} pas identiques au jeu (déplacements) ; {known} lignes X rangées",
        film.steps.len()
    );
    eprintln!("animation identique au jeu sur {compared} pas ; pas par état : {states:?}");
    eprintln!("bout du canon et centre du corps identiques au jeu sur {aimed} pas");
    Some(compared)
}
