//! Le film du tir (EXP-019, relevé 5, `tools/bizhawk-lua/shot_film.lua`) rejoué dans le
//! client, notre Robo armé : à chaque pas, notre Robo doit être à la place du jeu, et le
//! pistolet (en-tête et dix cases de balles) dans l'état du jeu à la sortie d'`UpdateGun`
//! (lignes `O`). Les points de visée viennent du film (os animés, pas encore calculés).
//!
//! Le film contient un tir au repos, un tir en marchant, un tir en l'air (figé, descente,
//! atterrissage différé, annulations pendant la reprise) et B tenu longtemps (un seul tir).
//!
//! Phase 8, sous-étape 2 (EXP-026) : le même film avec d'autres pistolets, équipés en mémoire
//! (`tools/bizhawk-lua/gun_film.lua` → `traces/shot_film_<pistolet>.log`) ; un test par
//! pistolet.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Venue;
use hadron_assets::{OUR_BODY, OUR_GUN};
use hadron_assets::{load_duel, load_gun_params_of, load_mover_params, load_terrain};
use hadron_difftest::Film;
use hadron_fx::Vec3;

use crate::gun_view::{GunView, view, view_of_line};

use crate::files::{repo_root, rom};

/// Le Basic Gun (EXP-019) : quatre tirs complets (repos, en marchant, en l'air, B tenu) de
/// 3 salves.
#[test]
fn shots_match_the_game() {
    check_film(OUR_GUN, "traces/shot_film.log", 12);
}

/// `GU_SNIPER` (EXP-026) : une seule balle par tir, trois phases de vol (5, 6, 46 pas) ; quatre
/// tirs d'une salve.
#[test]
fn sniper_shots_match_the_game() {
    check_film("gun005", "traces/shot_film_gun005.log", 4);
}

/// Rejoue le film `log`, notre Robo armé du pistolet `gun` (nom de fichier de sa fiche), et
/// vérifie chaque pas ; `volleys` = nombre de salves attendues dans le film.
fn check_film(gun: &str, log: &str, volleys: usize) {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(root.join(log)) else {
        eprintln!("{log} absent : test ignoré.");
        return;
    };
    let film = Film::parse(&text).expect("film lisible");
    // Les sorties du pistolet dans le jeu (image, vue), rangées dans le pas du film qu'ouvre
    // la dernière ligne `C` de notre caméra (la première caméra notée, comme `Film::parse`).
    // Le relevé commence au milieu d'un pas : sa toute première ligne `O` n'a pas de pas.
    let mut outputs: Vec<Option<(u32, GunView)>> = vec![None; film.steps.len()];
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
            "O" => {
                if let Some(s) = step {
                    outputs[s] = Some((f[1].parse().expect("image"), view_of_line(&f)));
                }
            }
            _ => {}
        }
    }
    let outputs: Vec<(u32, GunView)> = outputs.into_iter().map_while(|o| o).collect();

    let mut training = film
        .start(load_mover_params(rom, OUR_BODY).expect("réglages"))
        .with_terrain(Arc::new(
            load_terrain(rom, &Venue::garage(), OUR_BODY).expect("arène"),
        ))
        .with_gun(
            load_gun_params_of(rom, OUR_BODY, gun).expect("pistolet"),
            load_duel(rom, &Venue::garage(), OUR_BODY).expect("duel"),
        );
    let mut checked = 0;
    let mut seen = 0;
    for (i, (frame, game_gun)) in outputs.iter().enumerate() {
        assert_eq!(
            training.ours(),
            film.game_ours[i],
            "{gun} : notre Robo, avant le pas de l'image {frame}"
        );
        film.play(i, &mut training);
        let state = &training.armament.as_ref().expect("armé").gun;
        assert_eq!(
            view(state),
            *game_gun,
            "{gun} : pistolet, pas de l'image {frame}"
        );
        if state.recoil != Vec3::ZERO {
            seen += 1;
        }
        checked += 1;
    }
    eprintln!("{log} : {checked} pas identiques au jeu (Robo et pistolet), {seen} salves");
    assert_eq!(seen, volleys, "{gun} : salves dans le film");
    // Tout le film.
    assert_eq!(checked, outputs.len());
    eprintln!("({} pas dans le film)", film.steps.len());
}
