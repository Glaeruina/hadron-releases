//! L'écran Notes contre le jeu, tour par tour (EXP-067, Notes, partie c) : le carnet de
//! `tools/bizhawk-lua/notes_film.lua` (`traces/menus/notes/notes.log`, touches de `notes.keys`,
//! la sauvegarde du développeur ; `traces/menus/notes_unlock/notes.log`, `notes_unlock.keys`,
//! entrées débloquées dans la mémoire de l'émulateur ; `traces/menus/notes_quick/notes.log`,
//! `notes_quick.keys`, les touches pendant que les onglets glissent).
//!
//! Chaque séance de l'écran (ligne `A` : la mémoire de l'écran au départ ; ligne `E` : le code de
//! sortie) est rejouée par `hadron_sim::notes::NotesScreen`, avec les touches que le jeu a lues
//! (lignes `G`) et le stylet (ligne `T`) : après chaque tour, l'état de l'écran et de la liste
//! (ligne `T`), les sons communs (`S`) et les pages tournées (`C`) doivent être ceux du jeu ; la
//! séance doit sortir au tour où le jeu sort, avec son code.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_assets::load_advice_tables;
use hadron_sim::notes::NotesScreen;

use crate::common::{
    NOTES_LOGS, notes_progress, notes_screen_line as screen_line, notes_sessions, notes_state,
    notes_traced_line as traced_line,
};
use crate::files::{rom, trace};

#[test]
fn the_notes_screen_follows_the_game() {
    let Some(rom) = rom() else { return };
    let tables = load_advice_tables(rom).expect("overlay 3");
    let mut compared = 0;
    let mut exits = Vec::new();
    for log in NOTES_LOGS {
        let Some(text) = trace(log) else { return };
        let (sessions, unlock) = notes_sessions(&text);
        for (n, session) in sessions.iter().enumerate() {
            let progress = notes_progress(session, unlock);
            let mut screen =
                NotesScreen::new(notes_state(&session.start), tables.clone(), progress);
            let first = &session.tours[0];
            assert_eq!(
                screen_line(&screen),
                traced_line(&first.t),
                "{log}, séance {n} : départ (image {})",
                first.image
            );
            screen.frame();
            let last = session.tours.len() - 1;
            for (k, tour) in session.tours.iter().enumerate().skip(1) {
                let at = format!("{log}, séance {n}, tour {k} (image {})", tour.image);
                let (pressed, held) = (tour.pad[1], tour.pad[3]);
                let ours = screen.tour(held, pressed, tour.t[20] != 0);
                assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
                assert_eq!(ours.cues, tour.cues, "{at} : pages tournées");
                assert_eq!(screen_line(&screen), traced_line(&tour.t), "{at} : écran");
                let exit = ours.exit.map(i64::from);
                if k == last {
                    assert_eq!(exit, session.exit, "{at} : sortie");
                } else {
                    assert_eq!(exit, None, "{at} : sortie trop tôt");
                }
                screen.frame();
                compared += 1;
            }
            exits.push(session.exit.expect("ligne E"));
        }
    }
    eprintln!("{compared} tours identiques au jeu (écran, liste, sons, pages), sorties {exits:?}");
    assert_eq!(
        exits,
        [-2, -2, -5, -2, -2],
        "les cinq séances des trois films"
    );
}
