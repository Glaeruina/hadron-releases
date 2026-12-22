//! Le Garage autour de l'écran d'avant-combat contre le jeu (EXP-070, 11.4) : les passages des
//! deux films (`npc_film.lua` → `garage_film.lua`, lignes `V`, `T`, `G`, `P`, `S`) rejoués par
//! `hadron_sim::garage::Garage::before_battle` : la page *Enemy* d'entrée (mode 4), le bouton
//! *Enemy* (mode 3) et le bouton *Garage* (mode 2).
//!
//! Sans relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::common::{dumped_save, dumped_saved_game};
use crate::files::{rom, trace};
use crate::garage_film::{scene_line, sessions};

const LOGS: [&str; 2] = ["traces/npc/lose/garage.log", "traces/npc/win/garage.log"];

/// Le mode de chaque passage (ligne `V` : image, scène, mode).
fn modes(text: &str) -> Vec<u8> {
    text.lines()
        .filter(|l| l.starts_with("V;"))
        .map(|l| l.rsplit(';').next().expect("mode").parse().expect("mode"))
        .collect()
}

#[test]
fn the_pre_battle_garage_follows_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (dumped_saved_game(rom), dumped_save()) else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    // Les pièces ne servent qu'aux cadrages de la vitrine, absents des lignes `T` : les nôtres
    // conviennent aussi pour le Robo de l'adversaire (mode 3), dont la vitrine est jugée au dessin.
    let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces");
    for log in LOGS {
        let Some(text) = trace(log) else { return };
        let modes = modes(&text);
        let mut compared = 0;
        for (n, (s, &mode)) in sessions(&text).iter().zip(&modes).enumerate() {
            let mut garage = Garage::before_battle(mode, [0; 5], true).with_parts(parts.clone(), 0);
            let mut pad = Pad::default();
            for (k, tour) in s.tours.iter().enumerate() {
                let at = format!(
                    "{log}, passage {n} (mode {mode}), tour {k} (image {})",
                    tour.image
                );
                assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
                let frames = tour.t[10] as u16;
                let before = if k == 0 {
                    frames
                } else {
                    s.tours[k - 1].t[10] as u16
                };
                pad.read(tour.pad[3], before);
                assert_eq!(
                    [pad.pressed, pad.released, pad.held],
                    tour.pad[1..4],
                    "{at} : touches"
                );
                let p = &tour.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                let ours = garage.tour(&mut pad, touch, i32::from(frames));
                assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
                assert_eq!(ours.done, k == s.tours.len() - 1, "{at} : sortie");
                compared += 1;
            }
        }
        eprintln!("{log} : {compared} tours identiques au jeu");
    }
}
