//! Les démos du Garage contre le jeu, tour par tour (EXP-067, Garage, G7 partie c) : les
//! carnets de `tools/bizhawk-lua/garage_film.lua` joués sans aucune touche depuis l'écran-titre
//! (`titre-grg1.State`, `titre-grg2.State`).
//!
//! Chaque démo est rejouée par `hadron_sim::garage::Garage` en mode 7 (`Garage::demo`), avec la
//! fiche d'équipement de la démo (`hadron_assets::demo_loadout`) posée sur la partie de la
//! sauvegarde, et **les touches de l'enregistrement** (`title/grg0n.binlz`) : au tour k (0 le
//! premier), la manette de l'enregistrement k, le stylet de l'enregistrement k + 1 passé par
//! `TouchState::update`. Le carnet ne sert qu'à juger : la manette et le stylet lus, la scène,
//! les sons, la sortie, les luminosités (la boucle de `garage_diorama::play_session`), et les
//! ms de la minuterie à chaque tour où le jeu la lit.
//!
//! Sans le relevé ou la ROM, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_sim::garage::{Garage, TouchState, exits};

use crate::files::{rom, trace};
use crate::garage_customize::{changes, parse};
use crate::garage_diorama::play_session;

/// Les carnets des deux démos.
const LOGS: [&str; 2] = [
    "traces/menus/garage/demo1/garage.log",
    "traces/menus/garage/demo2/garage.log",
];
/// Les délais des deux démos (demande `+0x64`, `UpperLoopStateGarageBySeries`).
const DELAYS: [u64; 2] = [45_000, 100_000];

/// Ce que le carnet dit de la minuterie : les tics de départ (`KS`), et à chaque image où le
/// jeu la lit, les tics lus et les ms calculées (`KT`, `KM`) ; la fiche de la démo (`DL`).
#[derive(Default)]
struct Clock {
    start: u64,
    reads: HashMap<i64, (u64, u64)>,
    record: Vec<u8>,
}

fn clock(text: &str) -> Clock {
    let mut c = Clock::default();
    let mut ticks = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let hex = |v: &str| u64::from_str_radix(v, 16).expect("hexa");
        match f[0] {
            "KS" => c.start = hex(f[2]) | hex(f[3]) << 32,
            "KT" => ticks = hex(f[2]) | hex(f[3]) << 32,
            "KM" => {
                let ms = f[2].parse::<u64>().expect("ms") | f[3].parse::<u64>().expect("ms") << 32;
                c.reads.insert(f[1].parse().expect("image"), (ticks, ms));
            }
            "DL" => {
                c.record = (0..f[1].len())
                    .step_by(2)
                    .map(|k| u8::from_str_radix(&f[1][k..k + 2], 16).expect("hexa"))
                    .collect();
            }
            _ => {}
        }
    }
    c
}

#[test]
fn garage_demos_follow_the_game() {
    let Some(rom) = rom() else { return };
    let Some(save) = crate::common::dumped_save() else {
        return;
    };
    let game = save.game.as_ref().expect("partie");
    for (demo, log_path) in LOGS.into_iter().enumerate() {
        let Some(text) = trace(log_path) else { return };
        let log = parse(&text);
        let clock = clock(&text);
        let record = hadron_assets::demo_loadout(rom, demo).expect("fiche de la démo");
        assert_eq!(
            record, clock.record,
            "{log_path} : fiche d'équipement de la démo"
        );
        // La partie du mode 9, contre les tables relevées à l'entrée du Garage
        // (`garage_demo_tables.lua`) : possession, dioramas, objets, saleté.
        let demo_game = hadron_assets::demo_game(rom, game, demo).expect("partie de la démo");
        let block = demo_game.to_bytes();
        let dir = std::path::Path::new(log_path)
            .parent()
            .expect("dossier")
            .join("tables");
        let read = |f: &str| std::fs::read(crate::files::repo_root().join(dir.join(f)));
        if let (Ok(tables), Ok(records)) = (read("mode_tables.bin"), read("mode_records.bin")) {
            // `0x020C9100` + : la table des pièces `0x2AC`, les dioramas `0x1B4`, les objets `0x178`.
            for (name, ours, theirs, n) in [
                ("pièces", 0xE4, 0x2AC, 0x132),
                ("dioramas", 0x29, 0x1B4, 0x7C),
                ("objets", 0xA5, 0x178, 0x3C),
            ] {
                assert_eq!(
                    block[ours..ours + n],
                    tables[theirs..theirs + n],
                    "{log_path} : table du mode 9, {name}"
                );
            }
            assert_eq!(
                block[0x220..0x220 + 0x8F8],
                records[..],
                "{log_path} : saleté du mode 9"
            );
            eprintln!(
                "{log_path} : tables du mode 9 identiques (possession, dioramas, objets, saleté)"
            );
        }
        let mut demo_save = save.clone();
        demo_save.game = Some(demo_game.clone());
        let saved = hadron_assets::read_saved_game(rom, &demo_save).expect("partie lue");
        let parts =
            hadron_assets::garage_parts(rom, &demo_game, &saved.loadout).expect("pièces du Garage");
        let input =
            hadron_assets::pose_input(rom, &demo_game, &saved.loadout.body, &parts.dioramas)
                .expect("pose");
        let replay = hadron_assets::Replay::load(rom, &format!("grg0{}", demo + 1))
            .expect("touches enregistrées");
        assert_eq!(log.sessions.len(), 1, "{log_path} : une seule séance");
        let (tours, bright) = &log.sessions[0];

        // La démo entière, avec les touches de l'enregistrement.
        let open = |delay: u64| {
            let mut g =
                Garage::demo([0; 5], delay, clock.start).with_parts(parts.clone(), tours[0].rand);
            g.enter(input.clone());
            g
        };
        // L'état du stylet avant la démo (levé, à la place gardée de l'écran-titre) : le relevé
        // d'avant du premier tour. Levé, sa place ne compte pas pour le Garage.
        let p0 = &tours[0].touch;
        let before = std::array::from_fn(|i| p0[i] as u16);
        let start_touch = TouchState {
            prev: before,
            cur: before,
        };
        let mut garage = open(DELAYS[demo]);
        let mut touch = start_touch;
        let mut timed = 0;
        let mut worn = garage.parts.equipped[0];
        let played = play_session(&mut garage, tours, log_path, true, &mut |k, tour, g| {
            let at = format!("{log_path}, tour {k} (image {})", tour.image);
            // Un autre corps porté : son squelette, comme le client (`GarageSession::tour`).
            if g.parts.equipped[0] != worn {
                worn = g.parts.equipped[0];
                let body = &g.parts.catalogs[0].lines[worn].file;
                let input = hadron_assets::pose_input(rom, &demo_game, body, &g.parts.dioramas)
                    .expect("pose");
                g.change_body(input);
            }
            let word = replay.pad_word(k);
            touch.update(replay.sample(k + 1));
            let state: Vec<i64> = touch
                .prev
                .iter()
                .chain(&touch.cur)
                .map(|&v| i64::from(v))
                .collect();
            assert_eq!(word, tour.pad[3], "{at} : manette rejouée");
            assert_eq!(state[..], tour.touch[..8], "{at} : stylet rejoué");
            let c = g.demo.as_mut().expect("minuterie");
            if let Some(&(ticks, ms)) = clock.reads.get(&tour.image) {
                c.now = ticks;
                assert_eq!(c.elapsed_ms(), ms, "{at} : ms écoulées");
                timed += 1;
            }
            (word, touch.touch())
        });
        assert_eq!(garage.exit_code, 0x1000_0000, "{log_path} : sortie par B");
        let game_b = changes(bright.iter().copied());
        let ours_b = changes(played.shown);
        assert_eq!(
            ours_b[..game_b.len()],
            game_b[..],
            "{log_path} : luminosités"
        );
        eprintln!(
            "{log_path} : {} tours identiques au jeu (touches rejouées), dont {} de la caméra et {} des os ; {timed} lectures de la minuterie",
            played.compared, played.cams, played.bones
        );

        // Témoin : un délai de 20 s. La simulation coupe la démo au premier tour où le jeu
        // compte plus de 20 000 ms (fondu 5), et sort 5 tours plus tard (la sortie se lit au
        // tour qui suit la fin du fondu).
        let cut = tours
            .iter()
            .position(|t| clock.reads.get(&t.image).is_some_and(|r| r.1 > 20_000))
            .expect("tour au-delà de 20 s");
        let mut g = open(20_000);
        let mut touch = start_touch;
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut ended = None;
        for (k, tour) in tours.iter().enumerate() {
            touch.update(replay.sample(k + 1));
            if let Some(&(ticks, _)) = clock.reads.get(&tour.image) {
                g.demo.as_mut().expect("minuterie").now = ticks;
            }
            pad.read(replay.pad_word(k), tour.t[10] as u16);
            if g.tour(&mut pad, touch.touch(), tour.t[10] as i32).done {
                ended = Some(k);
                break;
            }
        }
        assert_eq!(
            g.exit_code,
            exits::DEMO_TIMEOUT,
            "{log_path} : témoin, code"
        );
        assert_eq!(ended, Some(cut + 6), "{log_path} : témoin, tour de sortie");

        // Témoin : une vraie touche au tour 300 (prêt) coupe la démo (fondu 6, résultat 10).
        let mut g = open(DELAYS[demo]);
        let mut touch = start_touch;
        let mut pad = hadron_sim::adventure::Pad::default();
        let mut code = 0;
        for (k, tour) in tours.iter().enumerate() {
            touch.update(replay.sample(k + 1));
            g.demo.as_mut().expect("minuterie").live = k >= 300;
            pad.read(replay.pad_word(k), tour.t[10] as u16);
            if g.tour(&mut pad, touch.touch(), tour.t[10] as i32).done {
                code = g.exit_code;
                break;
            }
        }
        assert_eq!(code, exits::DEMO_CUT, "{log_path} : témoin, vraie touche");
    }
}
