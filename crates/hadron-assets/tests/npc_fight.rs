//! Le combat du PNJ de combat libre contre le jeu (EXP-070, 11.4) : les combats des deux films
//! (`npc_film.lua` → `garage_film.lua`, lignes `M` le départ, `K` chaque tour, `Q` les deux
//! Robos, `J` nos touches) rejoués comme le client monte « l'adversaire entier » d'une fiche
//! (`cmd001` : son Robo, son arène, son IA), avec notre Robo et sa saleté de la sauvegarde.
//!
//! Image : le combat filmé ; on le refait avec les mêmes touches et on compare les deux Robos à
//! chaque tour, jusqu'au KO.
//!
//! La graine du combat (`UpperLoopSeed`) n'est pas relevée : elle est remontée depuis l'état du
//! générateur au premier tour (le nombre de tirages avant lui, cherché).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::{
    BOYC_COMMANDER, Venue, load_body_poser, load_commander_robo, load_launch, load_our_params,
    load_terrain,
};
use hadron_formats::GameBlock;
use hadron_sim::Buttons;
use hadron_sim::Rand;
use hadron_sim::bout::Phase;
use hadron_sim::training::Training;
use hadron_sim::training::launch::Launch;

use crate::common::{dumped_save, dumped_saved_game};
use crate::files::{rom, trace};

/// Les carnets, nos PV ramenés à 1 (la défaite), et pour chaque combat le dernier tour où les
/// deux Robos sont identiques au jeu (`None` : jusqu'au bout) ; le lancement entier (phases 0 à 4)
/// l'est dans les trois combats.
/// Un combat relevé : son carnet, l'adversaire (fiche `perform/commander`), qui est à 1 PV
/// (nous, l'adversaire), les pièces rendues propres (`npc_clean.lua`), et pour chaque combat du
/// carnet le dernier tour permis avant un écart.
struct Log {
    path: &'static str,
    commander: &'static str,
    one_hp: (bool, bool),
    clean: bool,
    same_until: &'static [Option<usize>],
}

const LOGS: [Log; 5] = [
    // Les films de la défaite et de la victoire, relevés une seconde fois avec les photos de la
    // partie (`block_dump.lua`, `blocks.log` : la saleté jugée à chaque photo).
    Log {
        path: "traces/npc/blocks_lose/garage.log",
        commander: BOYC_COMMANDER,
        one_hp: (true, false),
        clean: false,
        same_until: &[None, None],
    },
    Log {
        path: "traces/npc/blocks_win/garage.log",
        commander: BOYC_COMMANDER,
        one_hp: (false, false),
        clean: false,
        same_until: &[None],
    },
    // Sur place : bombes, pods, pivots ; des coups reçus pendant chacun (retours du
    // développeur, 2026-12-01).
    Log {
        path: "traces/npc/hits/garage.log",
        commander: BOYC_COMMANDER,
        one_hp: (false, false),
        clean: false,
        same_until: &[None],
    },
    // Sur place : R tenu (la visée de la bombe et ses pivots), puis un pod ; des coups reçus
    // pendant un pivot à l'arrêt (tour 1510), la visée (1893, 2217, 3412), un pod (3340).
    Log {
        path: "traces/npc/hits2/garage.log",
        commander: BOYC_COMMANDER,
        one_hp: (false, false),
        clean: false,
        same_until: &[None],
    },
    // La récompense de `girlb` (EXP-071, 12.2 d) : Amy (`cmd119`, `stage002`) à 1 PV, nos
    // pièces propres.
    Log {
        path: "traces/npc/reward/garage.log",
        commander: "cmd119",
        one_hp: (false, true),
        clean: true,
        same_until: &[None],
    },
];

/// Les photos de la partie (`block_dump.lua`) : image du film, bloc de partie.
pub(crate) fn photos(text: &str) -> Vec<(i64, Vec<u8>)> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f.len() == 4 && f[0] == "D" && f[2] == "game").then(|| {
                let bytes = (0..f[3].len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&f[3][i..i + 2], 16).expect("hexa"))
                    .collect();
                (f[1].parse().expect("image"), bytes)
            })
        })
        .collect()
}

/// Les 12 compteurs de saleté des pièces de `loadout` dans la partie, dans l'ordre du combat
/// (corps 7, gun, bombe, pod, jambes 2).
fn dirt_counters(
    rom: &hadron_rom::Rom,
    game: &GameBlock,
    loadout: &hadron_assets::Loadout,
) -> Vec<u16> {
    use hadron_formats::PartFamily;
    [
        (PartFamily::Body, &loadout.body),
        (PartFamily::Gun, &loadout.gun),
        (PartFamily::Bomb, &loadout.bomb),
        (PartFamily::Pod, &loadout.pod),
        (PartFamily::Legs, &loadout.legs),
    ]
    .into_iter()
    .flat_map(|(family, name)| {
        let index = hadron_assets::part_index(rom, family, name).expect("pièce");
        game.part_dirt(family, index).counters
    })
    .collect()
}

pub(crate) use crate::common::fight_log::{
    FightTour, Seen, fights, seen_game, seen_ours, souls_ours,
};

/// Le générateur remonté de `n` tirages.
fn rand_back(mut state: u32, n: usize) -> u32 {
    let m: u32 = 0x5D58_8B65;
    let mut inv: u32 = m;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(m.wrapping_mul(inv)));
    }
    for _ in 0..n {
        state = state.wrapping_sub(0x0026_9EC3).wrapping_mul(inv);
    }
    state
}

/// Les pièces rendues propres comme `npc_clean.lua` : chaque niveau de saleté au-dessus de 1
/// ramené à 1 (comme `free_battle_frames`).
fn clean_parts(game: &GameBlock) -> GameBlock {
    let mut block = game.to_bytes();
    // (Les lignes des catalogues : `PartCatalogCount`.)
    for (family, lines) in hadron_formats::PartFamily::ALL
        .into_iter()
        .zip([58, 63, 53, 56, 27])
    {
        let (table, size, count, levels) = family.dirt_layout();
        for line in 0..lines {
            let at = table + size * line + levels;
            for b in &mut block[at..at + count] {
                if *b as i8 > 1 {
                    *b = 1;
                }
            }
        }
    }
    GameBlock::from_bytes(&block).expect("partie")
}

#[test]
fn the_npc_fight_follows_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (dumped_saved_game(rom), dumped_save()) else {
        return;
    };
    let loadout = &saved.loadout;
    for Log {
        path: log,
        commander,
        one_hp,
        clean,
        same_until,
    } in LOGS
    {
        let Some(text) = trace(log) else { return };
        let game = if clean {
            &clean_parts(save.game.as_ref().expect("partie"))
        } else {
            save.game.as_ref().expect("partie")
        };
        let photos = trace(log.replace("garage.log", "blocks.log"))
            .map(|t| photos(&t))
            .unwrap_or_default();
        let fights = fights(&text);
        let (compared, dirt_checked) = judge_fights(
            rom,
            log,
            &fights,
            &photos,
            game,
            loadout,
            commander,
            one_hp,
            same_until,
            &|t| t,
            &|_| {},
            &|_| false,
        );
        eprintln!(
            "{log} : {compared} tours identiques au jeu ; saleté identique à {dirt_checked} photos"
        );
    }
}

/// Rejoue les combats `fights` d'un carnet contre l'adversaire entier de la fiche `commander`,
/// avec notre Robo `loadout` et la saleté de `game`, nos PV et ceux de l'adversaire à 1 selon
/// `one_hp`, et compare les deux Robos à chaque tour (le combat `n` peut s'écarter après le tour
/// `same_until[n]`) ; la saleté est comparée à chaque photo de la partie prise pendant un combat.
/// `setup` règle le combat avant son départ (les règles de la fiche `subject`), `each_tour`
/// après chaque tour (une aide du relevé). Rend le nombre
/// de tours comparés et de photos.
#[allow(clippy::too_many_arguments)]
pub(crate) fn judge_fights(
    rom: &hadron_rom::Rom,
    log: &str,
    fights: &[Vec<FightTour>],
    photos: &[(i64, Vec<u8>)],
    game: &GameBlock,
    loadout: &hadron_assets::Loadout,
    commander: &str,
    one_hp: (bool, bool),
    same_until: &[Option<usize>],
    setup: &dyn Fn(Training) -> Training,
    each_tour: &dyn Fn(&mut Training),
    touching: &dyn Fn(i64) -> bool,
) -> (usize, usize) {
    {
        let (foe, stage) = load_commander_robo(rom, commander).expect("adversaire");
        let mut venue = Venue::load(rom, &stage).expect("arène");
        venue.foe_profile = commander.to_owned();
        venue.set_foe(rom, foe).expect("Robo de l'adversaire");
        let profile = hadron_assets::load_ai_profile(rom, commander).expect("profil");
        let foe_charge =
            hadron_assets::load_charge_params(rom, &hadron_assets::body_sheet(&venue.foe_body), 0)
                .expect("attaque chargée de l'adversaire");
        let mut dirt_checked = 0;
        let mut compared = 0;
        for (n, tours) in fights.iter().enumerate() {
            let mut params = load_our_params(rom, &venue, loadout).expect("réglages");
            hadron_assets::StartDirt::of(rom, game, loadout).apply(&mut params.fusion);
            (params.one_hp.ours, params.one_hp.foe) = one_hp;
            let terrain = load_terrain(rom, &venue, &loadout.body).expect("collisions");
            let motion = hadron_assets::load_arena_motion(
                rom,
                &venue.model,
                venue.belt_speed,
                &terrain.world,
            )
            .expect("ce qui bouge");
            let gun_model = hadron_assets::gun_model_path(rom, &loadout.gun).expect("pistolet");
            let poser = load_body_poser(rom, &loadout.body, &gun_model).expect("pose");
            let base = setup(params.duel())
                .with_terrain(Arc::new(terrain))
                .with_arena(motion)
                .with_poser(Arc::new(poser));
            let mut data = load_launch(rom, &venue, &loadout.body).expect("lancement");
            data.foe_profile = Some(profile);
            data.foe_charge = Some(foe_charge);
            let data = Arc::new(data);
            // La graine : celle qui, après le départ du lancement et le premier tour, donne le
            // générateur relevé au premier tour.
            // Le lancement part du premier tour de l'intro (phase 0), comme l'arbitre du jeu.
            let start = 0;
            let first = &tours[start];
            let found = (0..4000).find_map(|k| {
                let mut t = base.clone();
                t.rand = Rand::from_seed(rand_back(first.rand, k));
                let mut l = Launch::start(data.clone(), &mut t);
                l.tick(&mut t);
                (t.rand.state() == first.rand).then_some((k, t, l))
            });
            let Some((k, mut training, launch)) = found else {
                panic!("{log}, combat {n} : graine introuvable");
            };
            eprintln!("{log}, combat {n} : graine à {k} tirages du premier tour");
            let mut launch = Some(launch);
            training.read_input(
                Buttons::from_bits(first.held.unwrap_or(0)),
                touching(first.image),
            );
            // La saleté de notre combat un tour plus tôt (une photo prise en plein tour).
            let mut dirt_before: Option<Vec<u16>> = None;
            for (k, tour) in tours.iter().enumerate().skip(start + 1) {
                let at = format!("{log}, combat {n}, tour {k} (image {})", tour.image);
                // La jauge de Fusion pure des deux Robos (lignes `QS`, M6-b), à chaque tour où le
                // relevé la note, lancement compris (l'IA d'un adversaire sorti peut l'activer).
                if !tour.souls.is_empty() && souls_ours(&training)[..] != tour.souls[..] {
                    eprintln!(
                        "{at} (phase {}) : premier écart des jauges
  nous {:?}
  jeu  {:?}",
                        tour.phase,
                        souls_ours(&training),
                        tour.souls
                    );
                    let allowed = same_until[n].expect("aucun écart permis dans ce combat");
                    assert!(k > allowed, "{at} : écart avant le tour {allowed}");
                    break;
                }
                // La phase de l'arbitre du lancement (0 à 4), puis celle du combat.
                if tour.phase <= 4 {
                    let phase = launch.as_ref().map(|l| l.kickoff.phase.code());
                    assert_eq!(phase, Some(tour.phase), "{at} : phase du lancement");
                }
                // Les Robos comparés dès le combat (phase 5) : pendant le lancement, le dé et la
                // sortie sont tenus par `Launch` (jugés par les juges du lancement).
                // La phase de l'arbitre du combat, là où la nôtre a un numéro du jeu : 5 le
                // combat, 6 le KO, 14 la fin du temps du rêve (EXP-073).
                // La scène de la Fusion pure gèle le combat : l'arbitre du jeu passe en phase 16
                // (la nôtre) ou 17 (celle de l'adversaire) ; la nôtre la tient dans la jauge.
                let scene = |f: Option<&hadron_sim::training::Fusion>| {
                    f.is_some_and(|f| f.soul.state == hadron_sim::soul::SoulState::Scene)
                };
                let ours = match training.bout.phase {
                    Phase::Fight if scene(training.fusion.as_ref()) => Some(16),
                    Phase::Fight
                        if scene(training.foe.as_ref().and_then(|f| f.fusion.as_ref())) =>
                    {
                        Some(17)
                    }
                    Phase::Fight => Some(5),
                    Phase::Ko { .. } => Some(6),
                    Phase::TimeUp { .. } => Some(7),
                    Phase::Leaving { result: 3 } => Some(14),
                    _ => None,
                };
                if tour.phase >= 5
                    && let Some(ours) = ours
                {
                    assert_eq!(ours, tour.phase, "{at} : phase du combat");
                }
                if tour.phase >= 5 {
                    let game: Vec<Seen> = tour.robos.iter().map(|w| seen_game(w)).collect();
                    if seen_ours(&training)[..] != game[..] {
                        eprintln!(
                            "{at} : premier écart des Robos
  nous {:?}
  jeu  {game:?}",
                            seen_ours(&training)
                        );
                        let allowed = same_until[n].expect("aucun écart permis dans ce combat");
                        assert!(k > allowed, "{at} : écart avant le tour {allowed}");
                        break;
                    }
                    compared += 1;
                }
                // La saleté de la partie photographiée avant ce tour (fin d'image F, ce tour
                // commençant après F) : celle de notre combat après le tour d'avant. Si ce tour
                // d'avant a commencé dans l'image F même (deux tours partis coup sur coup après
                // une image lente), il n'est pas forcément fini à la photo : la saleté d'un tour
                // plus tôt est admise aussi (EXP-073, mis_time_up : tours 937 et 938 aux images
                // 3 499 et 3 500, photo à 3 500).
                for (f, block) in photos
                    .iter()
                    .filter(|(f, _)| k > start + 1 && tours[k - 1].image <= *f && *f < tour.image)
                {
                    let ours = training
                        .fusion
                        .as_ref()
                        .and_then(|f| f.dirt)
                        .expect("saleté")
                        .counters()
                        .to_vec();
                    let game =
                        dirt_counters(rom, &GameBlock::from_bytes(block).expect("partie"), loadout);
                    let mid_turn = tours[k - 1].image == *f && dirt_before.as_ref() == Some(&game);
                    assert!(
                        game == ours || mid_turn,
                        "{at} : compteurs de saleté : jeu {game:?}, nous {ours:?}"
                    );
                    dirt_checked += 1;
                }
                dirt_before = training
                    .fusion
                    .as_ref()
                    .and_then(|f| f.dirt)
                    .map(|d| d.counters().to_vec());
                // Le coup d'envoi passé, le combat avance seul (comme le client et `ai_fight`).
                match launch.as_mut().filter(|l| !l.done()) {
                    Some(l) => l.tick(&mut training),
                    None => {
                        launch = None;
                        training.tick();
                    }
                }
                each_tour(&mut training);
                training.read_input(
                    Buttons::from_bits(tour.held.unwrap_or(0)),
                    touching(tour.image),
                );
            }
        }
        (compared, dirt_checked)
    }
}
