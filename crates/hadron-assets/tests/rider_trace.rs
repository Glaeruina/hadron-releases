//! Le Robo dans son dé contre le jeu (EXP-034, palier 4, pas 4b) : les cinq lancements du
//! relevé 6 (`tools/bizhawk-lua/cube_robo.lua`).
//!
//! Le relevé donne, à chaque tour de boucle : la phase et l'état du gestionnaire des dés
//! (ligne `T`), les deux Robos au début du tour (`R…T`), les deux dés au début du tour (`D`),
//! puis les deux Robos à l'entrée du pas du combat (`R…P`), s'il y en a un.
//!
//! Pour chaque tour : nos deux Robos comparés à la photo du début du tour ; la phase jouée
//! (phase 1 : le Robo suit son dé d'avant la mise à jour, et monte à bord au tir ; phases 3 et
//! 4 : placé au fond de son dé d'**après** la mise à jour, la photo du tour suivant) ; comparés
//! à la photo de l'entrée du pas ; puis le pas dans le dé ouvert (boutons tenus relevés,
//! longueur de l'animation `DICE_*` lue dans la ROM). Un Robo sorti (`S + 2` = 3) passe à
//! `UpdateRobo` : on cesse de le comparer ici (pas 4d).
//!
//! Sans ROM ou sans `traces/cube_robo.log`, le test l'annonce et s'arrête.

use crate::common;

use common::{Bytes, die_from, rider_from};
use hadron_sim::rider::{DICE_FIRST_SLOT, DiceBody, Rider, released};

use crate::files::{rom, trace};

/// Les corps des deux Robos du vrai combat.
const BODIES: [&str; 2] = ["SP_07", "TF_01"];

/// Un tour de boucle relevé.
#[derive(Default)]
struct Turn<'a> {
    image: &'a str,
    phase: i32,
    stage: i32,
    start: Vec<&'a [&'a str]>,
    dice: Vec<&'a [&'a str]>,
    step: Vec<&'a [&'a str]>,
}

fn turns<'a>(scene: &str, lines: &'a [Vec<&'a str>]) -> Vec<Turn<'a>> {
    let mut out: Vec<Turn> = Vec::new();
    for f in lines.iter().filter(|f| f.len() > 2 && f[1] == scene) {
        match f[0] {
            "T" => out.push(Turn {
                image: f[2],
                phase: f[4].parse().expect("phase"),
                stage: f[5].parse().unwrap_or(-1),
                ..Turn::default()
            }),
            "R" if !out.is_empty() => {
                let turn = out.last_mut().expect("tour");
                let words = &f[5..];
                if f[3] == "T" {
                    turn.start.push(words);
                } else {
                    turn.step.push(words);
                }
            }
            "D" if !out.is_empty() => out.last_mut().expect("tour").dice.push(&f[4..]),
            _ => {}
        }
    }
    out
}

fn compare(scene: &str, image: &str, moment: &str, ours: &Rider, game: &Rider, n: usize) {
    assert_eq!(
        ours, game,
        "{scene} image {image} ({moment}) Robo {n} différent du jeu"
    );
}

#[test]
fn the_robos_ride_their_dice_like_the_game() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/cube_robo.log") else {
        return;
    };
    let clips = BODIES.map(|b| hadron_assets::load_body_clips(rom, b).expect("animations"));
    let rigs = BODIES.map(|b| hadron_assets::load_body_rig(rom, b).expect("squelette"));
    let scales = BODIES.map(|b| {
        hadron_assets::load_model_scale(rom, &format!("perform/body/{b}.bin")).expect("échelle")
    });
    let markers = BODIES.map(|b| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/body/{b}.bin")).expect("fiche");
        i16::from_le_bytes([sheet[0x184], sheet[0x185]])
    });
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
    let mut scenes: Vec<&str> = Vec::new();
    for f in &lines {
        if f.len() > 1 && !scenes.contains(&f[1]) {
            scenes.push(f[1]);
        }
    }
    for scene in scenes {
        let turns = turns(scene, &lines);
        let first = turns
            .iter()
            .position(|t| t.start.len() == 2)
            .expect("Robos");
        let mut riders: Vec<Rider> = turns[first]
            .start
            .iter()
            .map(|w| rider_from(&Bytes::robo(w)))
            .collect();
        let (mut compared, mut exits) = (0, [None; 2]);
        let mut fight_from = None;
        let mut handed_over = [false; 2];
        for k in first..turns.len() {
            let turn = &turns[k];
            if turn.start.len() != 2 {
                continue;
            }
            // Début du tour.
            for (n, (rider, words)) in riders.iter().zip(&turn.start).enumerate() {
                let game = rider_from(&Bytes::robo(words));
                // Un Robo dehors est comparé une fois encore, au premier tour après sa sortie
                // (l'état que `UpdateRobo` reprend), puis laissé au combat.
                if game.aboard == 3 && rider.aboard == 3 {
                    if handed_over[n] {
                        continue;
                    }
                    handed_over[n] = true;
                }
                compare(scene, turn.image, "début", rider, &game, n + 1);
                compared += 1;
            }
            // L'arbitre : les deux dehors au début d'un tour de phase 4 → phase 5 au suivant.
            if turn.phase == 4 && released(&[riders[0], riders[1]]) {
                let next = turns.get(k + 1).map(|t| t.phase);
                assert_eq!(
                    next,
                    Some(5),
                    "{scene} image {} : phase 5 attendue au tour suivant",
                    turn.image
                );
                fight_from = Some(turns[k + 1].image);
            }
            // La phase.
            match turn.phase {
                1 if turn.dice.len() == 2 => {
                    for (rider, words) in riders.iter_mut().zip(&turn.dice) {
                        rider.follow(&die_from(&Bytes::die(words)));
                    }
                    if turns.get(k + 1).is_some_and(|t| t.stage == 5) {
                        for rider in &mut riders {
                            rider.board();
                        }
                    }
                }
                3 | 4 => {
                    let after = &turns[k + 1];
                    for n in 0..2 {
                        let die = die_from(&Bytes::die(after.dice[n]));
                        riders[n].in_die(&die, markers[n]);
                    }
                }
                _ => {}
            }
            // Le pas du combat.
            if turn.step.len() == 2 {
                for n in 0..2 {
                    let game = rider_from(&Bytes::robo(turn.step[n]));
                    if game.aboard == 3 && riders[n].aboard == 3 {
                        continue;
                    }
                    compare(scene, turn.image, "pas", &riders[n], &game, n + 1);
                    compared += 1;
                    if riders[n].aboard == 2 {
                        // Les boutons du Robo sont écrits pendant le pas, avant sa mise à jour :
                        // ceux qu'il lit sont sur la photo du début du tour suivant.
                        let held = Bytes::robo(turns[k + 1].start[n]).u16(0x3AC0);
                        let slot = (DICE_FIRST_SLOT + riders[n].dice_animation) as usize;
                        let body = DiceBody {
                            rig: &rigs[n],
                            clip: clips[n][slot].as_ref().expect("animation de dé"),
                            scale: scales[n],
                        };
                        if riders[n].step(held, body, n, &mut Vec::new()) {
                            exits[n] = Some(turn.image);
                        }
                    }
                }
            }
        }
        eprintln!(
            "{scene} : {compared} Robos identiques au jeu, sorties aux images {exits:?}, combat dès {fight_from:?}"
        );
        assert!(fight_from.is_some(), "{scene} : jamais en phase 5");
        assert!(
            exits.iter().all(Option::is_some),
            "{scene} : un Robo n'est pas sorti"
        );
    }
}
