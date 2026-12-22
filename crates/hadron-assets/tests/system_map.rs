//! La carte autour de l'écran System contre le jeu (EXP-067, System, partie e2) : le film de
//! System (`system.keys`, depuis `explo-map.State`, le départ de `map_walk.rs`) relevé côté
//! carte par `map_film.lua` (`HADRON_NO_PROBE=1`, `traces/menus/system_map/`). Chaque tour de la
//! carte est rejoué par `hadron_sim::adventure` : A sur l'icône System, la carte qui s'éteint
//! puis s'arrête, et au retour la carte reprise (`Field::come_back`) qui se rallume.
//!
//! Image : le carnet a un trou pendant l'écran System ; on vérifie que notre carte s'arrête
//! juste avant le trou, et qu'elle repart après comme celle du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::{Field, Menu};

use crate::common::dumped_saved_game;
use crate::files::rom;
use crate::map_walk::{Tour, anim_lines, menu_of, pad_of, player_line, setup_with};

const FILM: &str = "traces/menus/system_map/map_film.log";

/// Nos fondus dans l'ordre de la ligne `F`.
fn fade_line(field: &Field) -> Vec<i64> {
    field
        .fades
        .iter()
        .flat_map(|f| [i64::from(f.active), i64::from(f.out), i64::from(f.level)])
        .collect()
}

/// Ce que nous montrons après un tour, comparé à la ligne du tour suivant ; l'écart en clair.
fn compare(field: &Field, now: &Tour, next: &Tour) -> Result<(), String> {
    // L'étiquette, l'icône validée et les icônes permises ne sont pas dans la ligne `M`.
    let menu = Menu {
        label: None,
        picked: None,
        enabled: [false; 7],
        ..field.menu.clone()
    };
    let checks = [
        ("état", field.state == next.state),
        ("menu", menu == menu_of(next)),
        ("manette", field.pad == pad_of(next)),
        (
            "joueur",
            player_line(&field.actors[field.player]) == next.player,
        ),
        ("caméra", (field.camera.x, field.camera.y) == next.camera),
        ("générateur", field.rand.state() == next.rand),
        ("chibis", anim_lines(field) == next.anims),
        ("fondus", fade_line(field) == next.fades),
    ];
    match checks.iter().find(|(_, ok)| !ok) {
        None => Ok(()),
        Some((what, _)) => Err(format!(
            "après le tour de l'image {} : {what} différent ; fondus nous {:?} jeu {:?} ; menu nous {menu:?} jeu {:?}",
            now.image,
            fade_line(field),
            next.fades,
            menu_of(next)
        )),
    }
}

/// Rejoue le carnet ; `keep_chibis` : la carte reprise garde les animations d'avant (un témoin
/// qui doit s'écarter). Rend les tours identiques et les passages, ou le premier écart.
fn replay(mut field: Field, tours: &[Tour], keep_chibis: bool) -> Result<(usize, usize), String> {
    let (mut checked, mut passages) = (0, 0);
    for pair in tours.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        // La manette lue à la fin du tour compte les images du tour (`FramesSinceLastTick`).
        let frames = now.tick.expect("ligne F");
        let done = field.tour(next.keys, frames);
        let gap = next.image - now.image > 100;
        if done != gap {
            return Err(format!(
                "image {} : notre carte s'arrête : {done}, le carnet s'interrompt : {gap}",
                now.image
            ));
        }
        if done {
            if field.leaving != Some(8) {
                return Err(format!("écran demandé : {:?}, pas System", field.leaving));
            }
            let before = field.chibis.clone();
            // Le premier dessin de la carte reprise lit la manette telle que le jeu l'a
            // laissée : celle du carnet au premier tour d'après.
            field.come_back(next.keys, 2);
            if keep_chibis {
                field.chibis = before;
            }
            field.pad = pad_of(next);
            passages += 1;
        }
        compare(&field, now, next)?;
        checked += 1;
    }
    Ok((checked, passages))
}

/// La carte du départ, les icônes permises d'après la sauvegarde relevée.
fn start() -> Option<(Field, Vec<Tour>)> {
    let (mut field, tours) = setup_with(FILM)?;
    let rom = rom().expect("ROM");
    field.menu.enabled = dumped_saved_game(rom).map_or([true; 7], |s| s.menu_enabled);
    assert!(field.menu.enabled[4], "System permis");
    Some((field, tours))
}

#[test]
fn the_map_leaves_for_system_and_comes_back_like_the_game() {
    let Some((field, tours)) = start() else {
        return;
    };
    let (checked, passages) = replay(field, &tours, false).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("{checked} tours de la carte identiques au jeu, dont {passages} passages par System");
    assert_eq!(passages, 2, "deux séances de System dans le film");
}

/// Le juge voit la reprise : des chibis qui ne repartiraient pas de leur première page
/// s'écartent du jeu.
#[test]
fn the_film_sees_the_reloaded_chibis() {
    let Some((field, tours)) = start() else {
        return;
    };
    let e = replay(field, &tours, true).expect_err("sans rechargement, le film devrait s'écarter");
    eprintln!("chibis gardés : {e}");
}
