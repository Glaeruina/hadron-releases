//! 12.5, le combat libre de la borne (EXP-073), L2 : ses écrans rejoués contre le jeu, tour
//! par tour.
//!
//! Relevés : le carnet `free.log` de `free_probe.lua`, pris en relevé léger
//! (`HADRON_LIGHT=free_screens.lua HADRON_EVERY=0 HADRON_ONE_HP=none sh
//! tools/bizhawk-lua/arcade_screens.sh <nom> 10 35` : `traces/teleport/<nom>/min/`), et la
//! photo de la partie au départ du film (`traces/teleport/<nom>/fight/game.bin`).
//!
//! Image : chaque écran est refait avec la manette que le jeu a lue à chaque tour (ligne `AP`) ;
//! avant chaque tour on compare l'état, après chaque tour les sons et les tirages ; à la fin,
//! ce que l'écran rend.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::Rand;

use crate::common::kiosk_log::{arena_visits, setup_visits};
use crate::files::{rom, trace};

/// Les trois films relevés (`tools/bizhawk-lua/teleport/free_*.orders`).
const RELEASES: [&str; 7] = [
    "free_quit",
    "free_fight",
    "free_custom",
    "free_touch",
    "free_many",
    "free_stylus",
    "free_lists",
];

/// Les mots de la ligne `AP` que [`hadron_sim::arena_select::ArenaSelect::words`] refait, dans
/// son ordre : `+8`, `+0xC`, `+0x10`, `+0x14`, `+0x1C` à `+0x34`, l'appel différé (armé,
/// attente), `+0x3A8`, le fondu (actif, valeur, temps), `+0x9D88`.
fn arena_words(w: &[i64]) -> Vec<i64> {
    [
        1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 17, 19, 20, 21, 29,
    ]
    .iter()
    .map(|&k| w[k])
    .collect()
}

#[test]
fn the_arena_choice_follows_the_game() {
    let Some(rom) = rom() else { return };
    for name in RELEASES {
        let Some(text) = trace(format!("traces/teleport/{name}/min/free.log")) else {
            return;
        };
        let Some(save) =
            crate::common::director::dumped_film_save(&format!("traces/teleport/{name}/fight"))
        else {
            eprintln!("traces/teleport/{name}/fight : la photo de la partie manque");
            return;
        };
        let game = save.game.as_ref().expect("partie");
        let visits = arena_visits(&text);
        assert!(!visits.is_empty(), "{name} : aucun passage relevé");
        let mut compared = 0;
        for (n, visit) in visits.iter().enumerate() {
            let mut screen = hadron_assets::load_arena_select(rom, game);
            let mut rand = Rand::from_seed(visit.seed.expect("générateur"));
            for (k, t) in visit.tours.iter().enumerate() {
                let at = format!("{name}, passage {n}, tour {k} (image {})", t.image);
                assert_eq!(screen.words()[..], arena_words(&t.words)[..], "{at} : état");
                let mut pad = t.pad.clone();
                screen.touch = t.touch();
                screen.step(&mut pad, t.frames, &mut rand);
                let sounds: Vec<u8> = screen
                    .sounds
                    .iter()
                    .map(|s| match s {
                        hadron_sim::sound::SoundRequest::Screen(n) => *n,
                        other => panic!("{at} : son inattendu {other:?}"),
                    })
                    .collect();
                assert_eq!(sounds, t.sounds, "{at} : sons");
                assert_eq!(screen.draws, t.draws, "{at} : tirages");
                let last = k == visit.tours.len() - 1;
                assert_eq!(screen.result != 0, last, "{at} : sortie");
                compared += 1;
            }
            // Ce que l'écran rend : une arène (ligne `AN`), ou la sortie.
            match &visit.chosen {
                Some(file) => {
                    assert_eq!(screen.result, 1, "{name}, passage {n} : résultat");
                    assert_eq!(
                        screen.chosen.as_ref(),
                        Some(file),
                        "{name}, passage {n} : arène"
                    );
                }
                None => assert_eq!(screen.result, 2, "{name}, passage {n} : résultat"),
            }
        }
        eprintln!(
            "{name} : {compared} tours du choix de l'arène identiques au jeu ({} passages)",
            visits.len()
        );
    }
}

/// Les mots de la ligne `EP` que [`hadron_sim::free_setup::FreeSetup::words`] refait, dans son
/// ordre : `+0` à `+0xC`, le fondu (actif, valeur, temps), l'appel différé (armé, attente),
/// `+0x3FC8` à `+0x3FDC`.
fn setup_words(w: &[i64]) -> Vec<i64> {
    [0, 1, 2, 3, 4, 5, 6, 14, 15, 27, 28, 29, 30, 31, 32]
        .iter()
        .map(|&k| w[k])
        .collect()
}

#[test]
fn the_free_battle_screen_follows_the_game() {
    use hadron_sim::free_setup::FreeSetup;
    let Some(rom) = rom() else { return };
    for name in &RELEASES[1..] {
        let Some(text) = trace(format!("traces/teleport/{name}/min/free.log")) else {
            return;
        };
        let Some(save) =
            crate::common::director::dumped_film_save(&format!("traces/teleport/{name}/fight"))
        else {
            eprintln!("traces/teleport/{name}/fight : la photo de la partie manque");
            return;
        };
        let game = save.game.as_ref().expect("partie");
        let saved = hadron_assets::read_saved_game(rom, &save).expect("partie lue");
        let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces");
        let visits = setup_visits(&text);
        assert!(!visits.is_empty(), "{name} : aucun passage relevé");
        // Au premier passage, le CPU porte notre Robo ; ensuite, ce que le passage d'avant a
        // rendu.
        let (mut mine, mut cpu, mut kept) = (parts.equipped, parts.equipped, None);
        let mut compared = 0;
        for (n, visit) in visits.iter().enumerate() {
            let mut screen = FreeSetup::new(parts.clone(), mine, cpu, kept);
            let mut rand = Rand::from_seed(visit.seed.expect("générateur"));
            for (k, t) in visit.tours.iter().enumerate() {
                let at = format!("{name}, passage {n}, tour {k} (image {})", t.image);
                assert_eq!(screen.words()[..], setup_words(&t.words)[..], "{at} : état");
                if screen.list_state != 0 {
                    assert_eq!(screen.list.words()[..], t.words[33..42], "{at} : liste");
                }
                let mut pad = t.pad.clone();
                screen.touch = t.touch();
                screen.step(&mut pad, t.frames, &mut rand);
                let sounds: Vec<u8> = screen
                    .sounds
                    .iter()
                    .map(|s| match s {
                        hadron_sim::sound::SoundRequest::Screen(n) => *n,
                        other => panic!("{at} : son inattendu {other:?}"),
                    })
                    .collect();
                assert_eq!(sounds, t.sounds, "{at} : sons");
                assert_eq!(screen.draws, t.draws, "{at} : tirages");
                // (Un film peut finir dans l'écran : ce passage-là n'a pas de ligne `EQ`.)
                let last = k == visit.tours.len() - 1 && !visit.request.is_empty();
                assert_eq!(screen.result != 0, last, "{at} : sortie");
                compared += 1;
            }
            if visit.request.is_empty() {
                continue;
            }
            // Ce que l'écran rend (`FreeBattleCollectResult`) : le résultat, le côté, le CPU,
            // POW, RNG, OPR, et les pièces des deux Robos.
            let at = format!("{name}, passage {n}");
            let s = screen.settings;
            assert_eq!(
                [
                    i64::from(screen.result),
                    i64::from(s.side),
                    i64::from(s.cpu_on),
                    i64::from(s.pow),
                    i64::from(s.rng),
                    i64::from(s.opr)
                ],
                [
                    visit.request[1],
                    visit.request[4],
                    visit.request[5],
                    visit.request[6],
                    visit.request[7],
                    visit.request[8]
                ],
                "{at} : demande"
            );
            assert_eq!(
                screen.part_files(1)[..],
                visit.mine[..5],
                "{at} : mes pièces"
            );
            assert_eq!(
                screen.part_files(0)[..],
                visit.cpu[..5],
                "{at} : pièces du CPU"
            );
            (cpu, mine, kept) = (screen.loadouts[0], screen.loadouts[1], Some(s));
        }
        eprintln!(
            "{name} : {compared} tours de l'écran FREE BATTLE identiques au jeu ({} passages, \
             fiche d'IA {})",
            visits.len(),
            kept.expect("réglages").ai_sheet()
        );
    }
}

/// Un combat lancé par l'écran FREE BATTLE : l'arène rendue par le choix d'avant, et la
/// demande de l'écran (réglages, mes pièces, celles du CPU).
struct Launched {
    /// Le générateur du jeu à la sortie de l'écran (la dernière ligne `RN`) : le combat le
    /// continue, sans graine à lui.
    seed: u32,
    stage: String,
    settings: hadron_sim::free_setup::Settings,
    mine: Vec<String>,
    cpu: Vec<String>,
}

/// Les combats d'un carnet, dans l'ordre : une ligne `EQ` de résultat 1, avec la dernière
/// arène annoncée (`AN`).
fn launched(text: &str) -> Vec<Launched> {
    let mut stage = String::new();
    let mut seed = 0;
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "AN" => stage = f[2].to_owned(),
            "RN" => seed = u32::from_str_radix(f[2], 16).expect("générateur"),
            "EQ" => {
                let w: Vec<i32> = f[2]
                    .split(',')
                    .map(|w| i32::from_str_radix(w, 16).expect("hexa"))
                    .collect();
                if w[1] == 1 {
                    let names = |s: &str| s.split(',').map(str::to_owned).collect::<Vec<_>>();
                    out.push(Launched {
                        seed,
                        stage: stage.clone(),
                        settings: hadron_sim::free_setup::Settings {
                            side: w[4],
                            cpu_on: w[5] != 0,
                            pow: w[6],
                            rng: w[7],
                            opr: w[8],
                        },
                        mine: names(f[3]),
                        cpu: names(f[4]),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

fn loadout(names: &[String]) -> hadron_assets::Loadout {
    hadron_assets::Loadout {
        body: names[0].clone(),
        gun: names[1].clone(),
        bomb: names[2].clone(),
        pod: names[3].clone(),
        legs: names[4].clone(),
    }
}

/// Les combats relevés (`traces/teleport/<nom>/fight/`) et l'aide du pilote : `free_floor`
/// est le film de `free_fight` rejoué avec l'adversaire à 1 PV (`HADRON_ONE_HP=foe`), pour le
/// KO interdit.
const FIGHTS: [(&str, bool); 3] = [
    ("free_fight", false),
    ("free_custom", false),
    ("free_floor", true),
];

/// La phase de l'arbitre du jeu, une fois le combat ouvert (les deux tours d'ouverture,
/// phases 0 et 2, sont jugés par la place des Robos) : 5 le combat, `0x12` la pause, puis la
/// sortie choisie au menu : 9 *Quit*, 10 *Back to Stage Selection*, 11 *Back to
/// Customization* (notre résultat + 1).
fn phase_number(p: hadron_sim::bout::Phase) -> Option<i32> {
    use hadron_sim::bout::Phase;
    match p {
        Phase::Fight => Some(5),
        Phase::Pause => Some(0x12),
        Phase::Leaving { result } => Some(result + 1),
        _ => None,
    }
}

#[test]
fn the_kiosk_fights_follow_the_game() {
    use crate::npc_fight::{fights, seen_game, seen_ours};
    use hadron_sim::Buttons;
    let Some(rom) = rom() else { return };
    let rules = hadron_assets::load_battle_rules(rom, hadron_assets::KIOSK_RULES).expect("règles");
    assert!(rules.no_ko, "sys_free interdit le KO");
    for (name, foe_one_hp) in FIGHTS {
        let dir = format!("traces/teleport/{name}/fight/");
        let (Some(text), Some(garage)) = (
            trace(format!("{dir}free.log")),
            trace(format!("{dir}garage.log")),
        ) else {
            return;
        };
        let launched = launched(&text);
        let fights = fights(&garage);
        assert_eq!(fights.len(), launched.len(), "{name} : un combat par START");
        for (n, (l, tours)) in launched.iter().zip(&fights).enumerate() {
            let (ours, cpu, sheet) = (loadout(&l.mine), loadout(&l.cpu), l.settings.ai_sheet());
            let fight = hadron_assets::KioskFight {
                stage: &l.stage,
                ours: &ours,
                cpu: &cpu,
                ai_sheet: &sheet,
                // La partie des relevés n'a pas débloqué la Fusion : ni jauge ni invite.
                unlocked: false,
                kept: 0,
            };
            let mut training =
                hadron_assets::start_kiosk_fight(rom, &fight, &rules, l.seed).expect("combat");
            // L'aide du pilote n'écrit que les PV courants de l'adversaire.
            if foe_one_hp {
                training = training.with_hp([rules.start_hp[0], 1]);
            }
            // Le plus bas et le plus haut des PV du CPU : le KO interdit se voit quand il
            // encaisse à 1 PV.
            let (mut lowest, mut hits, mut spared) = (i32::MAX, 0, 0);
            for (k, tour) in tours.iter().enumerate() {
                let at = format!("{name}, combat {n}, tour {k} (image {})", tour.image);
                if k >= 2 {
                    assert_eq!(
                        phase_number(training.bout.phase),
                        Some(tour.phase),
                        "{at} : phase"
                    );
                }
                let seen: Vec<_> = tour.robos.iter().map(|w| seen_game(w)).collect();
                assert_eq!(
                    seen_ours(&training)[..],
                    seen[..],
                    "{at} : Robos (nous, CPU)"
                );
                lowest = lowest.min(seen[1].3);
                hits = hits.max(training.foe.as_ref().map_or(0, |f| f.health.combo.best));
                training.tick();
                // L'aide réécrit 1 à chaque fin d'image tant que l'adversaire a plus de 1 PV :
                // un coup reçu à 1 PV, que le KO interdit ramène près du maximum, est effacé.
                if let (true, Some(foe)) = (foe_one_hp, training.foe.as_mut())
                    && foe.health.hp > 1
                {
                    foe.health.hp = 1;
                    spared += 1;
                }
                training.read_input(Buttons::from_bits(tour.held.unwrap_or(0)), false);
            }
            eprintln!(
                "{name}, combat {n} ({}, {}, {:?}) : {} tours identiques au jeu ; PV du CPU au plus bas {lowest}, son plus gros combo subi {hits}, {spared} coups encaissés à 1 PV",
                l.stage,
                l.settings.ai_sheet(),
                l.cpu,
                tours.len()
            );
            // Le témoin du KO interdit : à 1 PV, l'adversaire a encaissé sans tomber.
            if foe_one_hp {
                assert!(spared > 1, "{name}, combat {n} : aucun coup reçu à 1 PV");
            }
        }
    }
}

/// Diagnostic, avant d'écrire un scénario qui passe par une liste de pièces : les onglets et les
/// lignes de chaque liste pour la partie des relevés, avec les octets de `HADRON_POKE`
/// (« décalage=octet,… » en hexadécimal, comme `teleport.sh`) ; `*` : la pièce portée.
#[test]
#[ignore = "diagnostic : le contenu des listes de pièces d'une partie"]
fn the_part_lists_of_the_released_game() {
    use hadron_sim::garage::customize::PartList;
    let Some(rom) = rom() else { return };
    let dir = "traces/teleport/free_fight/fight";
    let Some(mut save) = crate::common::director::dumped_film_save(dir) else {
        return;
    };
    let mut block = save.game.as_ref().expect("partie").to_bytes();
    for pair in std::env::var("HADRON_POKE").unwrap_or_default().split(',') {
        if let Some((at, v)) = pair.split_once('=') {
            let at = usize::from_str_radix(at, 16).expect("décalage");
            block[at] = u8::from_str_radix(v, 16).expect("octet");
        }
    }
    save.game = Some(hadron_formats::GameBlock::from_bytes(&block).expect("partie"));
    let game = save.game.as_ref().expect("partie");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie lue");
    let parts = hadron_assets::garage_parts(rom, game, &saved.loadout).expect("pièces");
    for (slot, catalog) in parts.catalogs.iter().enumerate() {
        let list = PartList::setup(slot, catalog, parts.equipped[slot]);
        eprintln!(
            "liste {slot} : {} onglets, ouverte sur l'onglet {} ligne {}",
            list.tab_count, list.tab, list.row
        );
        for tab in 1..=list.tab_count {
            let lines: Vec<String> = catalog
                .tab_lines(tab)
                .into_iter()
                .map(|k| {
                    let l = &catalog.lines[k];
                    let worn = if k == parts.equipped[slot] { "*" } else { "" };
                    format!("{}{worn}({:X})", l.file, l.flags)
                })
                .collect();
            eprintln!("  onglet {tab} : {}", lines.join(" "));
        }
    }
}
