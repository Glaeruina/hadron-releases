//! *Diorama* d'un bout à l'autre dans une seule boucle du client (EXP-067, Garage, G6 partie e) :
//! l'aiguilleur (`Adventure`) joue la carte, le Garage, *View Diorama*, *Pose Robo*, *Change
//! Diorama*, puis la carte, avec les touches et le stylet que le jeu a lus ; chaque capture
//! contre l'image du client qu'elle montre, datée comme pour *Customize*
//! ([`crate::garage_cus_flow`]). Les carnets de chaque film (relevés dans un seul passage, la
//! carte comprise : `traces/menus/garage/<film>/`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use crate::garage_cus_flow::{FlowFilm, play};

/// Un film d'après son dossier `traces/menus/garage/<nom>/`.
const fn film(
    dir: &'static str,
    map: &'static str,
    game: &'static str,
    garage: &'static str,
) -> FlowFilm {
    FlowFilm {
        map,
        game,
        garage,
        swaps: garage,
        captures: dir,
        sound: None,
    }
}

macro_rules! dio_film {
    ($name:literal) => {
        film(
            concat!("traces/menus/garage/", $name),
            concat!("traces/menus/garage/", $name, "/map_film.log"),
            concat!("traces/menus/garage/", $name, "/save_game.bin"),
            concat!("traces/menus/garage/", $name, "/garage.log"),
        )
    };
}

/// Le dernier tour du film est-il un tour de carte (`E`, la sortie du Garage, notée) ?
fn film_ends_on_the_map(film: &FlowFilm) -> bool {
    crate::files::trace(film.garage).is_some_and(|text| text.contains("\nE;"))
}

/// La boucle jouée, ses captures, puis la partie en mémoire à la fin contre celle du jeu
/// (`save_game_end.bin`), l'état de la carte (12 octets à `0x5344`) mis à part.
///
fn check(film: &FlowFilm) {
    let Some((same, differ, _, block, _)) = play(film) else {
        return;
    };
    eprintln!(
        "{same} captures identiques, {} différentes {differ:?}",
        differ.len()
    );
    assert!(same > 3000, "trop peu de captures comparées");
    // Un seul tour de `drawers`, l'aperçu d'un tiroir au décor différent : le jeu recopie le fond
    // par sa file pendant un tour de trois images (le chargement de la console, non imité).
    let known: &[i64] = match film.captures {
        "traces/menus/garage/drawers" => &[6543, 6544, 6545],
        _ => &[],
    };
    assert_eq!(differ, known, "captures différentes");
    let end = std::fs::read(
        crate::files::repo_root()
            .join(film.captures)
            .join("save_game_end.bin"),
    )
    .expect("partie de la fin");
    let state = 0x5344;
    let wrong: Vec<usize> = (0..end.len().min(block.len()))
        .filter(|&k| !(state..state + 12).contains(&k) && end[k] != block[k])
        .collect();
    // Le film fini dans le Garage : rien n'est encore rangé dans notre partie (à la sortie).
    if !film_ends_on_the_map(film) {
        return;
    }
    eprintln!(
        "partie à la fin : {} octets différents {:x?}",
        wrong.len(),
        &wrong[..wrong.len().min(16)]
    );
    assert!(wrong.is_empty(), "la partie en mémoire à la fin");
}

/// *View Diorama*, *Pose Robo*, la liste (la sauvegarde du développeur). Lent : dans la
/// batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn view_and_pose_play_in_one_loop() {
    check(&FlowFilm {
        sound: Some("garage_diorama"),
        ..dio_film!("diorama")
    });
}

/// *Change Diorama*, tous les dioramas possédés. Lent.
#[test]
#[ignore]
fn change_diorama_plays_in_one_loop() {
    check(&dio_film!("diorama_list"));
}

/// *Pose Robo* : *TURN*, *PARTS*, *DIORAMA*, la pose gardée. Lent.
#[test]
#[ignore]
fn pose_plays_in_one_loop() {
    check(&dio_film!("diorama_pose"));
}

/// Les mêmes touches en main gauche (*System*, *Lefty* : `garage_films.sh`, M6-c0). Lent.
#[test]
#[ignore]
fn pose_plays_left_handed() {
    check(&dio_film!("diorama_pose_left"));
}

/// La fiche entière d'un tiroir (pose, caméra, diorama, place, sens des pièces) : posée, rangée,
/// changée, vue en aperçu, chargée, puis le Garage rouvert sur elle (`garage_films.sh`, M6-c0,
/// EXP-074), tous les dioramas possédés. Lent.
#[test]
#[ignore]
fn drawers_keep_the_whole_decor() {
    check(&dio_film!("drawers"));
}

/// Les membres poussés contre le corps (la contrainte, `garage_films.sh`, M6-c0, lot f, EXP-074).
/// Lent.
#[test]
#[ignore]
fn pushed_limbs_stop_like_the_game() {
    check(&dio_film!("limits_a"));
}

/// La pose spéciale de `LT_01`, tenue à travers tous les écrans du Garage, puis à sa
/// réouverture (tout débloqué). Lent.
#[test]
#[ignore]
fn the_special_pose_plays_in_one_loop() {
    check(&dio_film!("special"));
}

/// La pose spéciale de `SP_03` (squelette JM), rangée dans un tiroir et reprise. Lent.
#[test]
#[ignore]
fn the_special_pose_goes_through_the_drawers() {
    check(&dio_film!("special_jm"));
}
