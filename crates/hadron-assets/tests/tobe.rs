//! 12.6, l'écran « à suivre » (T2, EXP-073) : la logique de `hadron_sim::tobe` contre le jeu, tour
//! par tour.
//!
//! Le carnet de `tools/bizhawk-lua/tobe_film.lua` (`traces/teleport/<film>/movie/tobe.log`, par
//! `teleport_movie.sh` avec `HADRON_MOVIE_SCRIPT=tobe_film.lua`), joué avec les touches du pilote :
//! à l'entrée de chaque tour (`E`), les champs de l'écran (libre, tâches, fini, état, compteur,
//! choix, fondu, appel différé) et la luminosité des deux moteurs. Notre tour suit, avec les
//! touches pressées à l'image du tour + `offset`.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::tobe::Tobe;

use crate::common::items_view::{keys_at, read_keys};
use crate::files::trace;

/// `MASTER_BRIGHT` d'une luminosité (−16 à 16).
fn master_bright(v: i32) -> i64 {
    match v {
        v if v < 0 => 0x8000 | i64::from(-v),
        v if v > 0 => 0x4000 | i64::from(v),
        _ => 0,
    }
}

/// Rejoue l'écran du film `film` : les tours identiques, ou le premier écart.
fn replay(film: &str, offset: i64) -> Option<Result<usize, String>> {
    let dir = format!("traces/teleport/{film}");
    let log = trace(format!("{dir}/movie/tobe.log"))?;
    let keys = read_keys(&trace(format!("{dir}/play/play.keys"))?);
    let mut ours: Option<Tobe> = None;
    let mut tours = 0;
    for line in log.lines().filter(|l| l.starts_with("E;")) {
        let v: Vec<i64> = line
            .split(';')
            .skip(1)
            .map(|x| x.parse().expect("nombre"))
            .collect();
        let image = v[0];
        let t = ours.get_or_insert_with(|| Tobe::new((v[8] >> 12) as i32));
        let mine = [
            i64::from(t.idle),
            i64::from(t.busy),
            i64::from(t.done),
            i64::from(t.state),
            i64::from(t.counter),
            i64::from(t.choice),
            i64::from(t.fade.active),
            i64::from(t.fade.value),
            i64::from(t.fade.time),
            i64::from(t.delayed.is_some()),
            i64::from(t.delayed.unwrap_or(0)),
            master_bright(t.brightness[0]),
            master_bright(t.brightness[1]),
        ];
        if mine[..] != v[1..] {
            return Some(Err(format!(
                "{film}, tour {tours} (image {image}) : nous {mine:?}, jeu {:?}",
                &v[1..]
            )));
        }
        let (held, touch) = keys_at(&keys, image + offset);
        let (before, _) = keys_at(&keys, image + offset - 1);
        t.touch_held = touch;
        t.step(held & !before, 1);
        tours += 1;
    }
    Some(Ok(tours))
}

/// Les touches lues à l'image du tour + 1, comme le générique (le carnet compte un cran avant
/// le film des touches).
const KEYS_SHIFT: i64 = 1;

#[test]
fn the_to_be_continued_screen_plays_like_the_game() {
    for film in ["tobe21_yes", "tobe21_no"] {
        match replay(film, KEYS_SHIFT) {
            None => eprintln!("{film} : relevé absent, ignoré."),
            Some(Ok(n)) => eprintln!("{film} : {n} tours identiques au jeu"),
            Some(Err(e)) => panic!("{e}"),
        }
    }
}

/// Témoin : la droite lue une image trop tôt, le choix de `tobe21_no` change de tour.
#[test]
fn an_early_key_breaks_the_screen() {
    let Some(r) = replay("tobe21_no", KEYS_SHIFT - 1) else {
        return;
    };
    assert!(
        r.is_err(),
        "témoin : l'écran passe avec les touches décalées"
    );
}

/// Les images de l'écran : le logo (cellule 4, quatre sprites de 64 × 64), les boutons et le
/// curseur ; le son `se_title_app` trouvé ; le cube (`versus/cube.lz`) : 12 cellules (la cellule
/// k aux tuiles 4k), une séquence qui nomme les cellules 1 à 12.
#[test]
fn the_to_be_continued_art_loads() {
    let Some(rom) = crate::files::rom() else {
        return;
    };
    let art = hadron_assets::tobe_screen::load_tobe_art(rom).expect("images");
    assert_eq!(art.obj.cells.cells.len(), 8);
    assert_eq!(art.obj.cells.cells[4].objs.len(), 4, "le logo");
    assert!(art.title_app.is_some(), "se_title_app");
    let cells = hadron_formats::read_cell_bank(
        &hadron_assets::plain_file(rom, "versus/cube.lz/obj_128.NCER").expect("cellules"),
    )
    .expect("cellules");
    assert_eq!(cells.cells.len(), 12);
    assert_eq!(cells.cells[3].objs[0].attributes[2] & 0x3FF, 12);
}
