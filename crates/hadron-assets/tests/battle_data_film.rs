//! L'écran Battle Data contre le jeu, tour par tour (EXP-067, Battle Data, partie c) : les
//! carnets de `tools/bizhawk-lua/battle_data_film.lua` (`traces/menus/battle/battle.log`, la
//! sauvegarde du développeur ; `traces/menus/battle_unlock/battle.log`, toutes les pièces ;
//! deux séances chacun), depuis `explo-map.State`.
//!
//! Chaque séance est rejouée par `hadron_sim::parts_viewer::BattleDataScreen` avec la manette
//! que le jeu a lue à chaque tour (lignes `G`) : après chaque tour, l'écran, la liste, l'onglet et
//! la fiche (ligne `T`), les deux fondus (`F`) et les sons demandés (`S`) doivent être ceux du
//! jeu ; la séance doit finir au tour où le jeu sort. Le son 23 vient de la 3D (une pièce animée
//! prête, `EndRoboPartsMarkReady`), pas de l'écran : il est mis à part.
//!
//! Sans le relevé, le test l'annonce et s'arrête.

use hadron_sim::fade::ScreenFade;
use hadron_sim::parts_viewer::BattleDataScreen;

use crate::common::system_sessions as sessions;
use crate::files::trace;

/// Les carnets ; deux séances chacun.
const LOGS: [&str; 3] = [
    "traces/menus/battle/battle.log",
    "traces/menus/battle_unlock/battle.log",
    "traces/menus/battle_icons/battle.log",
];

/// Le son de la 3D, mis à part.
const PART_READY: u8 = 23;

/// L'écran dans l'ordre de la ligne `T` : sortie, entrée montrée, liste (entrées, lignes
/// visibles, curseur, ligne du haut, tours tenus, sons permis) ; puis, après l'état de la scène et
/// `FramesSinceLastTick` (pas simulés ici), l'onglet et la fiche.
fn screen_line(s: &BattleDataScreen) -> (Vec<i64>, Vec<i64>) {
    let l = &s.list;
    (
        vec![
            i64::from(s.exit_code),
            i64::from(s.selected),
            i64::from(l.count),
            i64::from(l.visible),
            i64::from(l.cursor),
            i64::from(l.top),
            i64::from(l.held_tours),
            6,
        ],
        vec![s.tab as i64, s.sheet as i64],
    )
}

/// Un fondu dans l'ordre de la ligne `F`.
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
fn the_battle_data_screen_follows_the_game() {
    let mut compared = 0;
    let mut shown = 0;
    let mut rebuilt = 0;
    for log in LOGS {
        let Some(text) = trace(log) else { return };
        let text: String = text
            .lines()
            .filter(|l| !l.starts_with("R;"))
            .map(|l| format!("{l}\n"))
            .collect();
        let sessions = sessions(&text);
        assert_eq!(sessions.len(), 2, "{log} : séances");
        // Le nombre de pièces de chaque onglet, lu là où le film l'a visité (aucun onglet vide
        // dans ces films : la ligne « NO DATA » n'y est pas).
        let mut counts = [0; 6];
        for t in sessions.iter().flat_map(|(tours, _)| tours) {
            counts[t.screen[10] as usize] = t.screen[2] as i32;
        }
        assert!(counts.iter().all(|&c| c > 0), "{log} : un onglet jamais vu");
        for (n, (tours, end)) in sessions.iter().enumerate() {
            let mut screen = BattleDataScreen::new(counts, -1, false);
            for (k, tour) in tours.iter().enumerate() {
                let at = format!("{log}, séance {n}, tour {k} (image {})", tour.image);
                let ours = screen.tour(tour.pad[3], tour.pad[1]);
                let theirs: Vec<u8> = tour
                    .sounds
                    .iter()
                    .copied()
                    .filter(|&s| s != PART_READY)
                    .collect();
                assert_eq!(ours.sounds, theirs, "{at} : sons");
                let (list, tab) = screen_line(&screen);
                assert_eq!(list, tour.screen[..8], "{at} : écran");
                assert_eq!(tab, tour.screen[10..12], "{at} : onglet et fiche");
                for s in 0..2 {
                    assert_eq!(
                        fade_line(&screen.fades[s]),
                        tour.fades[s],
                        "{at} : fondu {s}"
                    );
                }
                shown += usize::from(ours.shown.is_some());
                rebuilt += usize::from(ours.rebuilt);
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
        "{compared} tours identiques au jeu (écran, liste, onglet, fiche, fondus, sons), \
         {shown} montres, {rebuilt} listes reconstruites"
    );
}
