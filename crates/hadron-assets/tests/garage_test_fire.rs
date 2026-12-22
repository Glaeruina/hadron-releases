//! *Test Fire* contre le jeu (EXP-067, Garage, G3 partie c) : le carnet de
//! `tools/bizhawk-lua/garage_film.lua` sur `garage_test_fire.keys` (sauvegarde du développeur),
//! quatre allers-retours Garage → entraînement → Garage, rejoués d'un seul fil.
//!
//! Chaque séance du Garage est rejouée comme celles de G2 (`garage_customize.rs`) ; la
//! suivante est rouverte avec la fiche que la précédente a rendue (`Garage::test_fire_exit`,
//! `Garage::resume`). Entre deux séances, l'entraînement (`hadron_assets::test_fire::start`,
//! avec les pièces de cette fiche) est rejoué tour par tour : à chaque début de tour (ligne
//! `K`), la phase, le générateur et les deux Robos (lignes `Q` : place, élan, état, PV) ; puis
//! la manette que ce tour a lue (ligne `J`). Le combat finit au tour où le jeu sort.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use hadron_assets::Loadout;
use hadron_sim::Buttons;
use hadron_sim::adventure::Pad;
use hadron_sim::bout::Phase;
use hadron_sim::garage::{Garage, TestFireExit, Touch};
use hadron_sim::training::Training;

use crate::common::{Bytes, dumped_save, dumped_saved_game, hex};
use crate::files::{rom, trace};
use crate::garage_customize::{changes, log_parts, parse, scene_line};
use crate::screen_sound::MusicLog;

const LOG: &str = "traces/menus/garage/test_fire_pad/garage.log";
/// Le relevé de la vitrine sur le même film (`garage_cus_view.lua`) : à chaque tour du Garage,
/// la file de tâches (`Q`) et le Robo (`S`).
const VIEW: &str = "traces/menus/garage/tf_view/garage_cus_view.log";

/// La file de tâches et le Robo de la vitrine, comme les lignes `Q` (le nombre de tâches, puis
/// les 8 premières) et `S` (les 5 états des pièces, les bits, la pose, les 5 animations).
fn showcase(g: &Garage) -> (Vec<String>, Vec<String>) {
    let v = &g.view;
    let mut queue = vec![v.queue.len().to_string()];
    queue.extend(v.queue.iter().take(8).map(|j| format!("{:X}", j.address())));
    let mut state: Vec<String> = v.states.iter().map(i32::to_string).collect();
    state.push(format!("{:X}", v.bits));
    state.push(v.pose.to_string());
    state.extend(v.anim_on.iter().map(|&b| i32::from(b).to_string()));
    (queue, state)
}

/// Un tour de combat relevé : image, tour, phase, les deux Robos, la manette lue.
struct FightTour<'a> {
    image: i64,
    tour: i64,
    phase: i32,
    robos: Vec<Vec<&'a str>>,
    held: Option<u16>,
}

/// Les combats du carnet, dans l'ordre : leurs tours.
fn fights(text: &str) -> Vec<Vec<FightTour<'_>>> {
    let mut out: Vec<Vec<FightTour>> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "M" => out.push(Vec::new()),
            "K" => out.last_mut().expect("combat").push(FightTour {
                image: f[1].parse().expect("image"),
                tour: f[2].parse().expect("tour"),
                phase: f[3].parse().expect("phase"),
                robos: Vec::new(),
                held: None,
            }),
            "Q" => {
                if let Some(t) = out.last_mut().and_then(|c| c.last_mut()) {
                    t.robos.push(f[2..].to_vec());
                }
            }
            "J" => {
                if let Some(t) = out.last_mut().and_then(|c| c.last_mut()) {
                    t.held = Some(hex(f[2]) as u16);
                }
            }
            _ => {}
        }
    }
    out
}

/// Ce qu'on compare d'un Robo : place, élan, état d'animation, PV.
type Seen = ([i32; 3], [i32; 3], i32, i32);

fn seen_game(words: &[&str]) -> Seen {
    let b = Bytes::robo(words);
    (
        b.vec(0x70).raw(),
        b.vec(0x7C).raw(),
        b.i32(0x48),
        b.i32(0x34),
    )
}

fn seen_ours(t: &Training) -> [Seen; 2] {
    let foe = t.foe.as_ref().expect("adversaire");
    [
        (
            t.mover.walker.position.raw(),
            t.mover.walker.velocity.raw(),
            t.animator.state,
            t.health.hp,
        ),
        (
            foe.mover.walker.position.raw(),
            foe.mover.walker.velocity.raw(),
            foe.animator.state,
            foe.health.hp,
        ),
    ]
}

/// Le numéro de phase du jeu, une fois le combat ouvert (phases 0 et 2 : les deux tours
/// d'ouverture, jugés par la place des Robos).
fn phase_number(p: Phase) -> Option<i32> {
    match p {
        Phase::Fight => Some(5),
        Phase::Pause => Some(0x12),
        Phase::Leaving { .. } => Some(9),
        _ => None,
    }
}

/// Rejoue un entraînement ; rend le générateur à sa fin (le Garage suivant le reprend).
fn check_fight(
    rom: &hadron_rom::Rom,
    game: &hadron_formats::GameBlock,
    n: usize,
    ours: &Loadout,
    tours: &[FightTour],
) -> u32 {
    let mut training =
        hadron_assets::test_fire::start(rom, ours, Some(game)).expect("entraînement");
    for (k, tour) in tours.iter().enumerate() {
        let at = format!("combat {n}, tour {} (image {})", tour.tour, tour.image);
        assert_eq!(tour.tour, k as i64, "{at} : tours relevés dans l'ordre");
        if k >= 2 {
            assert_eq!(
                phase_number(training.bout.phase),
                Some(tour.phase),
                "{at} : phase"
            );
        }
        // Le générateur de la ligne `K` est lu après la pensée de l'adversaire du tour (que
        // `tick` fait avec le pas) : seul celui de la fin est comparé (le Garage suivant).
        let game: Vec<Seen> = tour.robos.iter().map(|w| seen_game(w)).collect();
        assert_eq!(
            seen_ours(&training)[..],
            game[..],
            "{at} : Robos (nous, adversaire)"
        );
        training.tick();
        let held = Buttons::from_bits(tour.held.unwrap_or(0));
        training.read_input(held, false);
    }
    assert!(
        matches!(training.bout.phase, Phase::Left { .. }),
        "combat {n} : quitté après le dernier tour relevé ({:?})",
        training.bout.phase
    );
    training.rand.state()
}

#[test]
fn test_fire_follows_the_game() {
    let Some(rom) = rom() else { return };
    let Some(saved) = dumped_saved_game(rom) else {
        return;
    };
    let Some(save) = dumped_save() else { return };
    let game = save.game.as_ref().expect("partie");
    // `HADRON_G3_LOG=<carnet>` : un autre carnet (pour explorer un nouveau relevé).
    let path = std::env::var("HADRON_G3_LOG").unwrap_or_else(|_| LOG.to_owned());
    let Some(text) = trace(&path) else { return };
    let log = parse(&text);
    let fights = fights(&text);
    let parts = log_parts(rom, game, &saved.loadout, &log, &path);
    assert_eq!(
        log.sessions.len(),
        fights.len() + 1,
        "une séance de plus que de combats"
    );
    let view = trace(VIEW);
    let lines = |tag: &str, skip: usize| -> Vec<Vec<String>> {
        view.iter()
            .flat_map(|v| v.lines())
            .filter(|l| l.starts_with(tag))
            .map(|l| l.split(';').skip(skip).map(str::to_owned).collect())
            .collect()
    };
    let (queues, robos) = (lines("Q;", 10), lines("S;", 2));
    let mut seen = 0;
    let mut exit: Option<TestFireExit> = None;
    let (mut garage_tours, mut fight_tours) = (0, 0);
    for (n, (tours, bright)) in log.sessions.iter().enumerate() {
        let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
        if let Some(e) = &exit {
            garage = garage.resume(e);
        }
        let mut pad = Pad::default();
        let mut shown = vec![garage.fade.brightness()];
        let mut music = MusicLog::new(log.starts[n]);
        for (k, tour) in tours.iter().enumerate() {
            let at = format!("séance {n}, tour {k} (image {})", tour.image);
            assert_eq!(scene_line(&garage), tour.t[..10], "{at} : scène");
            if garage.in_list {
                assert_eq!(garage.list.words()[..], tour.list[..], "{at} : liste");
            }
            assert_eq!(garage.rand.state(), tour.rand, "{at} : générateur");
            let frames = tour.t[10] as u16;
            let before = if k == 0 {
                frames
            } else {
                tours[k - 1].t[10] as u16
            };
            pad.read(tour.pad[3], before);
            assert_eq!(
                [pad.pressed, pad.released, pad.held],
                tour.pad[1..4],
                "{at} : touches"
            );
            assert_eq!(pad.counters[..], tour.pad[4..16], "{at} : compteurs");
            let p = &tour.touch;
            let touch = Touch {
                was_down: p[2] == 1,
                down: p[6] == 1,
                x: p[4] as i32,
                y: p[5] as i32,
            };
            let ours = garage.tour(&mut pad, touch, i32::from(frames));
            assert_eq!(ours.sounds, tour.sounds, "{at} : sons");
            assert_eq!(ours.done, k == tours.len() - 1, "{at} : sortie");
            music.add(
                k,
                tour.image,
                tours.get(k + 1).map(|t| t.image),
                &ours.music,
            );
            if ours.done {
                music.check("garage_test_fire", &format!("séance {n}"));
            }
            // Le tour de sortie ne dessine pas : pas de ligne `Q` ni `S`.
            if view.is_some() && !ours.done {
                let (queue, state) = showcase(&garage);
                assert_eq!(
                    queues[seen][..queue.len()],
                    queue[..],
                    "{at} : file de la vitrine"
                );
                assert_eq!(robos[seen][..12], state[..], "{at} : Robo de la vitrine");
                seen += 1;
            }
            shown.push(garage.fade.brightness());
            garage_tours += 1;
        }
        let theirs = changes(bright.iter().copied());
        let ours = changes(shown);
        assert_eq!(theirs[..], ours[..theirs.len()], "séance {n} : luminosités");
        exit = garage.test_fire_exit();
        let Some(fight) = fights.get(n) else {
            assert_eq!(exit, None, "séance {n} : la dernière sort vers la carte");
            break;
        };
        let e = exit.unwrap_or_else(|| panic!("séance {n} : sortie vers l'entraînement"));
        let file = |slot: usize| parts.catalogs[slot].lines[e.lines[slot]].file.clone();
        let ours = Loadout {
            body: file(0),
            gun: file(1),
            bomb: file(2),
            pod: file(3),
            legs: file(4),
        };
        let rand = check_fight(rom, game, n, &ours, fight);
        // Le Garage suivant reprend le générateur où le combat l'a laissé.
        if let Some((next, _)) = log.sessions.get(n + 1) {
            assert_eq!(
                next[0].rand, rand,
                "combat {n} : générateur rendu au Garage"
            );
        }
        fight_tours += fight.len();
    }
    eprintln!(
        "{path} : {garage_tours} tours du Garage (vitrine : {seen}) et {fight_tours} tours d'entraînement identiques au jeu"
    );
}

/// M6-c0, lot d (EXP-074) : les films de combos de Notes (`notes_movies` : `cmb001`, `cmb002`
/// coupé par B, `cmb020`), les deux Robos tour par tour comme le jeu.
#[test]
fn the_combo_films_follow_the_game() {
    let Some(rom) = rom() else { return };
    let Some(text) = trace("traces/teleport/notes_movies/fight/garage.log") else {
        return;
    };
    for (tours, film) in fights(&text).iter().zip([1, 2, 20]) {
        let demo = hadron_assets::Demo::combo(rom, film).expect("film");
        let replay = hadron_assets::Replay::load(rom, &demo.line.replay).expect("touches");
        let mut training = demo.start(rom).expect("combat");
        let mut compared = 0;
        for (k, tour) in tours.iter().enumerate() {
            // Le fondu de fin, ou la coupure du joueur : le film lui-même est fini.
            if k >= 2 && tour.phase != 5 {
                break;
            }
            let game: Vec<Seen> = tour.robos.iter().map(|w| seen_game(w)).collect();
            assert_eq!(
                seen_ours(&training)[..],
                game[..],
                "cmb{film:03}, tour {k} (image {}) : Robos",
                tour.image
            );
            training.tick();
            let (held, touched) = replay.turn_input(k);
            training.read_input(held, touched);
            compared += 1;
        }
        eprintln!("cmb{film:03} : {compared} tours identiques au jeu");
        assert!(compared > 150, "cmb{film:03} : trop court");
    }
}
