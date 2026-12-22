//! Les démos de combat de l'écran-titre (EXP-068, partie f-c1) : la table des démos lue dans le
//! programme ARM9, et le match d'une ligne monté comme le jeu, jusqu'au premier tour des
//! carnets `traces/demo_btl01.log` et `demo_btl02.log` (`demo_film.lua`).
//!
//! Sans ROM, le test l'annonce et s'arrête ; sans carnet, seule la table est jugée.

use hadron_assets::{DEMO_COUNT, Demo, DemoLine};
use hadron_sim::bout::Phase;

use crate::common::{Bytes, hex};
use crate::files::{repo_root, rom};

#[test]
fn the_demo_table_is_read() {
    let Some(rom) = rom() else { return };
    // Les deux lignes relevées en f-b (`g_demoTable`, fiche title-screen.md).
    let expected = [
        (
            "dem001",
            "dem002",
            0x0003_235F,
            "btl01",
            40,
            "SF_01",
            "MG_01",
            "stage014",
        ),
        (
            "dem003",
            "dem004",
            0x000E_F30A,
            "btl02",
            45,
            "LR_01",
            "TF_01",
            "stage022",
        ),
    ];
    for (rank, (ours, foe, seed, replay, seconds, body, foe_body, stage)) in
        expected.into_iter().enumerate()
    {
        let demo = Demo::load(rom, rank).expect("démo");
        assert_eq!(
            demo.line,
            DemoLine {
                ours: ours.to_owned(),
                foe: foe.to_owned(),
                seed,
                replay: replay.to_owned(),
                seconds,
                no_icon: false,
            }
        );
        assert_eq!(demo.ours.body, body);
        assert_eq!(demo.venue.foe_body, foe_body);
        assert_eq!(demo.venue.foe_profile, foe);
        assert_eq!(demo.venue.name, stage);
        assert!(demo.venue.launch.is_none(), "ni cube ni lancement");
        // `perform/rule/demo.bin + 4`, les règles `sys_demo` n'en imposant pas.
        assert_eq!(demo.time_limit, 120);
    }
    // La 3ᵉ ligne n'est pas une démo de l'écran-titre : c'est « Soulboost », le dernier film de
    // *Movies* (relevé `notes_soulboost`, carnet `garage.log` : les deux Robos partent des repères de
    // l'arène).
    let film = Demo::combo(rom, hadron_assets::COMBO_FILMS).expect("Soulboost");
    assert_eq!(
        film.line,
        DemoLine::load(rom, DEMO_COUNT).expect("3ᵉ ligne")
    );
    assert_eq!(
        (film.line.ours.as_str(), film.line.replay.as_str()),
        ("dem007", "btl04")
    );
    assert_eq!(
        (film.ours.body.as_str(), film.venue.name.as_str()),
        ("BB_02", "stage001")
    );
    let place = |v: hadron_fx::Vec3| v.raw().map(|c| c / 4096);
    assert_eq!(place(film.venue.our_start), [-60, 0, -10]);
    assert_eq!(place(film.venue.foe_start), [60, 0, -10]);
    assert!(
        DemoLine::load(rom, DEMO_COUNT + 1).is_err(),
        "pas de 4ᵉ ligne"
    );
}

#[test]
fn the_demo_opens_like_the_game() {
    let Some(rom) = rom() else { return };
    for (rank, film) in ["demo_btl01.log", "demo_btl02.log"].into_iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(repo_root().join("traces").join(film)) else {
            eprintln!("traces/{film} absent : ouverture non jugée.");
            continue;
        };
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split(';').collect()).collect();
        // Le premier tour : son générateur au début (ligne `AI`, mot 3), puis les deux Robos
        // (lignes `R;…;T`, la position en `S + 0x70`).
        let rand = lines
            .iter()
            .find(|f| f[0] == "AI")
            .map(|f| hex(f[3]))
            .expect("ligne AI");
        let starts: Vec<[i32; 3]> = lines
            .iter()
            .filter(|f| f.len() > 5 && f[0] == "R" && f[3] == "T")
            .take(2)
            .map(|f| Bytes::robo(&f[5..]).vec(0x70).raw())
            .collect();

        let mut training = Demo::load(rom, rank)
            .expect("démo")
            .start(rom)
            .expect("combat de la démo");
        assert_eq!(
            training.rand.state(),
            rand,
            "{film} : générateur au premier tour"
        );
        let foe = training
            .foe
            .as_ref()
            .expect("adversaire")
            .mover
            .walker
            .position;
        assert_eq!(
            [training.ours().raw(), foe.raw()],
            [starts[0], starts[1]],
            "{film} : places de départ"
        );
        // Les phases 0 et 2, sans pas, puis le combat (lignes `T` : 0, 2, 5).
        assert_eq!(training.opening, 2, "{film} : deux tours d'ouverture");
        training.tick();
        training.tick();
        assert_eq!(training.opening, 0);
        assert_eq!(
            training.bout.phase,
            Phase::Fight,
            "{film} : combat au 3ᵉ tour"
        );
        assert_eq!(
            training.fight_steps, 0,
            "{film} : aucun pas pendant l'ouverture"
        );

        // La fin : la pendule (3 600 au départ) passe sous `(120 − durée) × 30` au pas
        // `durée × 30 + 1` (lignes `T` : 1 201 et 1 351 tours de combat), puis 16 tours de
        // fondu (phase 13) ; on saute le combat en avançant la pendule.
        let seconds = [40, 45][rank];
        training.fight_steps = seconds * 30 - 1;
        training.tick();
        assert_eq!(
            training.bout.phase,
            Phase::Fight,
            "{film} : encore le combat"
        );
        training.tick();
        assert_eq!(training.bout.phase, Phase::Leaving { result: 0xC });
        for _ in 0..15 {
            training.tick();
        }
        assert_eq!(training.bout.phase, Phase::Leaving { result: 0xC });
        training.tick();
        assert_eq!(
            training.bout.phase,
            Phase::Left { result: 0xC },
            "{film} : 16 tours de fondu"
        );
    }
}
