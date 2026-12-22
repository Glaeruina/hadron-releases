//! L'écran Items contre le jeu, tour par tour (EXP-067, Items, partie c) : les carnets de
//! `tools/bizhawk-lua/items_film.lua` (`traces/menus/items/items.log`, la sauvegarde du
//! développeur, deux séances ; `traces/menus/items_unlock/items.log`, tous les objets, une
//! séance), depuis `explo-map.State`.
//!
//! Chaque séance (du premier tour à la sortie de la boucle, ligne `E`) est rejouée par
//! `hadron_sim::parts_viewer::ItemsScreen` avec la manette que le jeu a lue à chaque tour
//! (lignes `G`) : après chaque tour, l'écran et la liste (ligne `T`), les deux fondus (`F`) et
//! les sons demandés (`S`) doivent être ceux du jeu ; la séance doit finir au tour où le jeu sort.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::keys;
use hadron_sim::fade::ScreenFade;
use hadron_sim::parts_viewer::ItemsScreen;

use crate::common::system_sessions as sessions;
use crate::files::trace;

/// Les deux carnets, et le nombre de séances de chacun.
const LOGS: [(&str, usize); 3] = [
    ("traces/menus/items/items.log", 2),
    ("traces/menus/items_unlock/items.log", 1),
    ("traces/menus/items_freecam/items.log", 1),
];

/// L'écran dans l'ordre de la ligne `T` : sortie, entrée montrée, liste (entrées, lignes
/// visibles, curseur, ligne du haut, tours tenus, sons permis).
fn screen_line(s: &ItemsScreen) -> Vec<i64> {
    let l = &s.list;
    vec![
        if s.leaving { -1 } else { 2 },
        i64::from(s.selected),
        i64::from(l.count),
        i64::from(l.visible),
        i64::from(l.cursor),
        i64::from(l.top),
        i64::from(l.held_tours),
        6,
    ]
}

/// Un fondu dans l'ordre de la ligne `F` : écran, en cours, sens, couleur, pas, niveau, attente.
fn fade_line(f: &ScreenFade) -> Vec<i64> {
    vec![
        i64::from(f.screen),
        i64::from(f.active),
        i64::from(f.out),
        i64::from(f.white),
        i64::from(f.step),
        i64::from(f.level),
        i64::from(f.delay),
    ]
}

#[test]
fn the_items_screen_follows_the_game() {
    let mut compared = 0;
    let mut shown = 0;
    let mut suspended = 0;
    for (log, expected) in LOGS {
        let Some(text) = trace(log) else { return };
        // Les fins d'image (`R`) commencent avant le premier tour (les `FrameEnd(2)` de la mise en
        // place) : ce juge ne s'en sert pas.
        let text: String = text
            .lines()
            .filter(|l| !l.starts_with("R;"))
            .map(|l| format!("{l}\n"))
            .collect();
        let sessions = sessions(&text);
        assert_eq!(sessions.len(), expected, "{log} : séances");
        for (n, (tours, end)) in sessions.iter().enumerate() {
            let count = tours[0].screen[2] as i32;
            let mut screen = ItemsScreen::new(count, false);
            for (k, tour) in tours.iter().enumerate() {
                let at = format!("{log}, séance {n}, tour {k} (image {})", tour.image);
                // La caméra libre (état 10 de la scène, relevé) avec L, X ou Y tenu suspend le pas
                // (`RoboViewerFreeCamKeyHeld`).
                let held = tour.pad[3];
                let free_cam_held =
                    tour.screen[8] == 10 && held & (keys::L | keys::X | keys::Y) != 0;
                suspended += usize::from(free_cam_held);
                let ours = screen.tour(held, tour.pad[1], free_cam_held);
                assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
                assert_eq!(screen_line(&screen), tour.screen[..8], "{at} : écran");
                for s in 0..2 {
                    assert_eq!(
                        fade_line(&screen.fades[s]),
                        tour.fades[s],
                        "{at} : fondu {s}"
                    );
                }
                shown += usize::from(ours.shown.is_some());
                assert_eq!(
                    ours.done,
                    k == tours.len() - 1,
                    "{at} : sortie (fin à l'image {end})"
                );
                compared += 1;
            }
        }
    }
    eprintln!(
        "{compared} tours identiques au jeu (écran, liste, fondus, sons), {shown} montres, \
         {suspended} suspendus par la caméra libre"
    );
}
