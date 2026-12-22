//! 12.5, la survie (S3, EXP-073) : les relevés de la survie joués chacun dans une seule boucle
//! du client (`Adventure`) : la carte du commissariat, la commande `SurvivalBattle`, les paliers
//! (l'écran de l'escalier), les combats de la série, puis le retour sur la carte.
//!
//! Relevés : `teleport.sh` (le pilote), puis `HADRON_SURVIVE=1 sh
//! tools/bizhawk-lua/teleport_fight.sh surv_win 21 24 98=1` (`traces/teleport/surv_*/fight/` :
//! la carte, les combats, les photos de la partie, une capture par image, le carnet
//! `survive.log`) et `sh tools/bizhawk-lua/teleport_seed.sh surv_win 21 24 98=1` (les graines
//! d'après-combat) ; le son : `sh tools/bizhawk-lua/teleport_sound.sh surv_win 21 24 98=1`
//! (`traces/sound_screens/surv_win/sound.log`).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_client::survive_session::SurviveAssets;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::day1_fight_frames::{Help, StoryFight, replay_from};
use crate::day1_map_frames::{start, tours};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;
use crate::mission_flow::{MAP_STATE, byte_runs, last_game_photo};
use crate::shop_flow::captured;

/// La carte du commissariat (`police_ent`) et le retard des captures d'un palier (juge
/// `stairs_frames`).
const MAP: u32 = 24;
const LANDING_DELAY: i64 = 1;

/// Ce que la boucle a montré.
#[derive(Debug, Default)]
struct Tally {
    map_tours: usize,
    map_same: usize,
    map_total: usize,
    map_bads: Vec<i64>,
    /// Les paliers : leurs tours, leurs images différentes (hors de la deuxième de chacun, le
    /// reste connu du juge `stairs_frames`).
    landings: usize,
    landing_tours: usize,
    landing_bads: Vec<i64>,
    /// Les combats : leurs tours à la logique identique, leurs images identiques, les autres.
    fights: usize,
    fight_logic: usize,
    fight_same: usize,
    fight_bads: Vec<i64>,
    /// Les trois variables (résultat, récompense, victoires), et les octets de notre partie qui
    /// diffèrent de celle du jeu.
    vars: [i32; 3],
    block_bads: Vec<usize>,
    /// Les demandes de son de toute la boucle, dans l'ordre.
    sounds: Vec<hadron_sim::sound::SoundRequest>,
}

/// L'image de l'émulateur où la boucle part (la photo : le héros libre, ligne `F` de
/// `teleport.log`), dans les carnets de son des relevés de la survie.
const SOUND_SINCE: i64 = 58_113;

/// Le carnet de la survie : le générateur à l'entrée du tirage, les paliers (l'image de
/// l'ouverture, ligne `U`) et les combats (l'adversaire, ligne `F`).
struct Log {
    seed: u32,
    landings: Vec<i64>,
    foes: Vec<String>,
}

fn read_log(dir: &str) -> Option<Log> {
    let text = trace(format!("{dir}/survive.log"))?;
    let mut log = Log {
        seed: 0,
        landings: Vec::new(),
        foes: Vec::new(),
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => log.seed = u32::from_str_radix(f[2], 16).expect("générateur"),
            "U" => {
                let image: i64 = f[1].parse().expect("image");
                if log.landings.last().is_none_or(|&last| image > last + 20) {
                    log.landings.push(image);
                }
            }
            "F" => log.foes.push(f[6].to_owned()),
            _ => {}
        }
    }
    Some(log)
}

/// Les images où commence chaque séance de combat (`npc_film.log`, lignes `US;image;8` :
/// `UpperLoopB` passe à son état 8, la page *Enemy* de l'adversaire).
fn fight_starts(dir: &str) -> Vec<i64> {
    trace(format!("{dir}/npc_film.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f.len() >= 3 && f[0] == "US" && f[2] == "8").then(|| f[1].parse().expect("image"))
        })
        .collect()
}

/// Joue le relevé `name` entier dans la boucle du client ; `None` sans ROM ni relevé. `help` :
/// l'aide du pilote pendant les combats.
fn play(name: &str, help: Help) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/teleport/{name}/fight");
    let (Some(save), Some(film), Some(log)) = (
        dumped_film_save(&dir),
        trace(format!("{dir}/map_film.log")),
        read_log(&dir),
    ) else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let keys = read_keys(&trace(format!("traces/teleport/{name}/play/play.keys"))?);
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut map, _) = resume_map(rom, &dir, &saved.player.0)?;
    let block = std::fs::read(repo_root().join(&dir).join("game.bin")).expect("partie en mémoire");
    map.field.scene.money = i32::from_le_bytes(block[0x18..0x1C].try_into().unwrap());
    map.field.scene.dirt = hadron_assets::owned_dirt(&block);
    let mut scene = MapScene::new(map, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_items(hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items"))
    .with_parts(hadron_client::part_get::PartsAssets::load(rom).expect("pièces"))
    .with_garage(garage)
    .with_free_battle(
        shared.clone(),
        saved.loadout.clone(),
        Some(std::sync::Arc::new(save.clone())),
    )
    .with_survive(SurviveAssets::load(shared.clone()).expect("survie"))
    .with_map_music(hadron_assets::map_music(rom, MAP).expect("musique de la carte"))
    .with_game(block)
    .with_maps(shared)
    .already_started();

    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let mut tally = Tally::default();
    crate::sound_judge::start_hearing();
    // Les dessins de la carte : rang du tour dont la tête suit, empreinte, première image à part.
    let mut drawn: Vec<(usize, u64, Option<u64>)> = Vec::new();
    let (mut loading, mut opened) = (0, 0);
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        let field = &flow.map.field;
        let is_loading = field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some();
        flow.tour(next.keys, next.tick.unwrap_or(now.since));
        crate::sound_judge::hear(&flow.sounds);
        match flow.step {
            Step::Map => {
                // Les six tours de chargement ne dessinent pas ; le septième entre et joue.
                loading = if is_loading { loading + 1 } else { 0 };
                if (1..=6).contains(&loading) {
                    n += 1;
                    continue;
                }
                loading = 0;
                let (top, bottom) = flow.screens_at(false);
                let at = start(&ts, n + 1) + 2;
                crate::shop_flow::save_pair(&dir, at - 2, at + 3, |_| {
                    (top.clone(), bottom.clone())
                });
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    fingerprint(&t, &b)
                });
                drawn.push((n + 1, fingerprint(&top, &bottom), first));
            }
            // La carte est sortie en survie : toute la série jouée par la boucle.
            Step::SurviveStart => {
                opened += 1;
                play_survive(&mut flow, name, &dir, help, &keys, &log, &mut tally);
                assert_eq!(
                    flow.step,
                    Step::MapReturn,
                    "{name} : la carte après la survie"
                );
                // La carte reprise, son premier tour.
                flow.tour(next.keys, 2);
                crate::sound_judge::hear(&flow.sounds);
            }
            other => panic!(
                "{name} : tour {n} (image {}) : étape inattendue {other:?}",
                now.image
            ),
        }
        // (`HADRON_SOFT=1` : le diagnostic, les écarts affichés au lieu d'arrêter.)
        let ours = (flow.map.field.state, flow.map.field.rand.state());
        if std::env::var("HADRON_SOFT").is_ok() {
            if ours != (next.state, next.rand) || opened > 0 {
                eprintln!(
                    "  tour {n} (image {}) : nous {:?} {:08X}, le jeu {:?} {:08X}",
                    now.image, ours.0, ours.1, next.state, next.rand
                );
            }
        } else {
            assert_eq!(
                ours,
                (next.state, next.rand),
                "{name} : après le tour {n} (image {}) : l'état et le générateur de la carte",
                now.image
            );
        }
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(opened, 1, "{name} : une survie ouverte");
    // Les images de la carte : le dessin d'un tour se voit dès le départ du suivant + 2 ; sa
    // dernière image peut montrer la première du tour d'après.
    for w in drawn.windows(2) {
        let (from, to) = (start(&ts, w[0].0) + 2, start(&ts, w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(&dir, g) else {
                continue;
            };
            tally.map_total += 1;
            let expected = match w[1].2 {
                Some(first) if g == to - 1 && to - from > 1 => first,
                _ => w[0].1,
            };
            if game == expected {
                tally.map_same += 1;
            } else {
                tally.map_bads.push(g);
            }
        }
    }
    // Les trois variables de la demande, sur la carte.
    let request = flow.map.field.scene.survive.expect("demande de la survie");
    tally.vars = [request.result_var, request.money_var, request.wins_var]
        .map(|v| flow.map.field.scene.vars[v as usize]);
    // La partie : la nôtre, à la fin de la boucle, contre la dernière photo de celle du jeu
    // (l'état rangé de la carte à part).
    if let Some(theirs) = last_game_photo(&dir) {
        let mut ours = flow.game.as_ref().expect("partie").0.clone();
        hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
        tally.block_bads = (0..ours.len().min(theirs.len()))
            .filter(|i| !MAP_STATE.contains(i))
            .filter(|&i| ours[i] != theirs[i])
            .collect();
    }
    eprintln!(
        "{name} : {} tours de carte, carte {} images sur {} ; {} paliers, {} tours, écarts {:?} ; \
         {} combats, {} tours à la logique identique, {} images identiques, {} différentes {:?} ; \
         résultat, récompense, victoires {:?} ; partie : {} octets différents {:X?}",
        tally.map_tours,
        tally.map_same,
        tally.map_total,
        tally.landings,
        tally.landing_tours,
        tally.landing_bads,
        tally.fights,
        tally.fight_logic,
        tally.fight_same,
        tally.fight_bads.len(),
        crate::day1_fight_frames::runs(&tally.fight_bads),
        tally.vars,
        tally.block_bads.len(),
        byte_runs(&tally.block_bads),
    );
    tally.sounds = crate::sound_judge::heard();
    Some(tally)
}

/// La survie, de son ouverture à sa sortie : chaque palier (un tour par image depuis son premier
/// tour ; chaque tour lit à sa fin les touches de l'image suivante), puis le combat qu'il lance,
/// sous le juge des séances de combat.
fn play_survive(
    flow: &mut Adventure,
    name: &str,
    dir: &str,
    help: Help,
    keys: &std::collections::BTreeMap<i64, (u16, bool)>,
    log: &Log,
    tally: &mut Tally,
) {
    let starts = fight_starts(dir);
    let folder: &'static str = Box::leak(format!("{dir}/").into_boxed_str());
    for (k, &opened) in log.landings.iter().enumerate() {
        // Le premier tour du palier : l'image qui suit son ouverture au carnet.
        let first = opened + 1;
        flow.map.field.pad.read(keys_at(keys, first - 1).0, 1);
        flow.map.field.pad.read(keys_at(keys, first).0, 1);
        let mut g = first;
        loop {
            flow.tour(keys_at(keys, g + 1).0, 1);
            crate::sound_judge::hear(&flow.sounds);
            if flow.step != Step::Survive {
                // L'abandon : la carte au tour suivant.
                tally.landings += 1;
                return;
            }
            if k == 0 && g == first {
                // Le tirage, fait à l'ouverture : celui du jeu.
                let queue = &flow.survive.as_ref().expect("survie").series.queue;
                let mut game = hadron_sim::Rand::from_seed(log.seed);
                assert_eq!(
                    queue,
                    &hadron_sim::survive::draw_queue(&mut game),
                    "{name} : la file tirée (le générateur de la carte à la sortie)"
                );
            }
            tally.landing_tours += 1;
            let (top, bottom) = flow.screens_at(false);
            // (La deuxième image de chaque palier : le titre à moitié montré, reste connu.)
            if g != first + 1
                && captured(dir, g + LANDING_DELAY).is_some_and(|c| c != fingerprint(&top, &bottom))
            {
                tally.landing_bads.push(g);
            }
            if flow
                .survive
                .as_ref()
                .is_some_and(|s| s.fight_due().is_some())
            {
                break;
            }
            g += 1;
            assert_eq!(
                flow.frames_per_tour(),
                1,
                "{name} : le palier, un tour par image"
            );
            assert!(g < first + 2000, "{name} : le palier {k} ne finit pas");
        }
        tally.landings += 1;
        // Le combat : l'adversaire du carnet ; la séance commence à l'image relevée, et la
        // boucle doit l'avoir quittée à la fin de son relevé.
        let due = flow
            .survive
            .as_ref()
            .and_then(|s| s.fight_due())
            .expect("combat");
        assert_eq!(due, log.foes[k], "{name} combat {k} : l'adversaire");
        let fight = StoryFight {
            dir: folder,
            commander: Box::leak(log.foes[k].clone().into_boxed_str()),
            rules: hadron_assets::SURVIVE_RULES,
            help,
            mission: None,
        };
        let t = replay_from(&fight, 0, Some(flow), starts[k]).expect("relevé du combat");
        assert!(t.logic > 0, "{name} combat {k} : aucun tour comparé");
        assert!(
            flow.free_battle.is_none(),
            "{name} combat {k} : la séance n'a pas rendu la main"
        );
        tally.fights += 1;
        tally.fight_logic += t.logic;
        tally.fight_same += t.same;
        tally.fight_bads.extend(t.differ);
    }
    // Une défaite au dernier combat : la carte au tour suivant.
    flow.tour(0, 1);
    crate::sound_judge::hear(&flow.sounds);
}

/// Une série relevée : son nom, l'aide du pilote, ce qu'elle rend (résultat, récompense,
/// victoires).
struct Series {
    name: &'static str,
    help: Help,
    vars: [i32; 3],
    /// Le cliquet des images de combat différentes du jeu (écran d'avant-combat, combat, scène
    /// de fin).
    bad_images: usize,
}

const SERIES: [Series; 3] = [
    // L'abandon au premier palier.
    Series {
        name: "surv_quit",
        help: Help::FoeOneHp,
        vars: [0, 0, 0],
        bad_images: 0,
    },
    // Le premier combat perdu (nos PV à 1).
    Series {
        name: "surv_lost",
        help: Help::OursOneHp,
        vars: [2, 0, 0],
        bad_images: 0,
    },
    // Trois victoires (l'adversaire à 1 PV), puis l'abandon.
    Series {
        name: "surv_win",
        help: Help::FoeOneHp,
        vars: [0, 0, 3],
        bad_images: 0,
    },
];

/// Les séries relevées, chacune dans une seule boucle : la carte, les paliers et la logique des
/// combats identiques au jeu, ce que la série rend, et la partie à la fin.
#[test]
#[ignore = "lent : rejoue les relevés de la survie dans la boucle"]
fn the_survival_series_play_in_one_loop() {
    let only = std::env::var("HADRON_SURVIVE").ok();
    for s in SERIES
        .iter()
        .filter(|s| only.as_ref().is_none_or(|o| s.name.contains(o.as_str())))
    {
        let Some(t) = play(s.name, s.help) else {
            continue;
        };
        assert_eq!(
            t.vars, s.vars,
            "{} : résultat, récompense, victoires",
            s.name
        );
        assert!(
            t.landing_bads.is_empty(),
            "{} : paliers différents du jeu {:?}",
            s.name,
            t.landing_bads
        );
        assert!(
            t.block_bads.is_empty(),
            "{} : la partie à la fin ({} octets différents)",
            s.name,
            t.block_bads.len()
        );
        assert_eq!(
            t.map_same, t.map_total,
            "{} : images de la carte {:?}",
            s.name, t.map_bads
        );
        // Le son de toute la boucle, là où il est relevé (`teleport_sound.sh`) : il échoue au
        // premier écart.
        if let Some((passages, _)) = crate::arcade_flow::check_sound(s.name, &t.sounds, SOUND_SINCE)
        {
            assert!(passages > 10, "{} : trop peu de passages de son", s.name);
        }
        assert!(
            t.fight_bads.len() <= s.bad_images,
            "{} : {} images de combat différentes du jeu (cliquet : {})",
            s.name,
            t.fight_bads.len(),
            s.bad_images
        );
    }
}

/// La survie au large (13.6), dans la boucle : le palier sous son HUD (E3), *Yes* d'un clic ; le menu
/// d'avant-combat ; le combat sur l'écran du haut seul, la série dans le HUD, la pendule sortie de
/// l'image du jeu pour le coin ; le combat rendu au palier. Témoins : le HUD des menus éteint, les
/// écrans de la DS ; la disposition *DS screen*, les deux écrans.
#[test]
fn the_survival_has_its_wide_hud() {
    use hadron_client::hud_wide::{HudArt, HudPainter, HudStyle, Place, SurviveScore};
    use hadron_sim::adventure::keys::A;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(save) = dumped_film_save("traces/teleport/surv_quit/fight") else {
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_free_battle(
        shared.clone(),
        saved.loadout.clone(),
        Some(std::sync::Arc::new(save.clone())),
    )
    .with_survive(SurviveAssets::load(shared).expect("survie"))
    .with_game(save.game.clone().expect("partie").to_bytes())
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.enhancements.hud = HudStyle::Plates;
    flow.step = Step::SurviveStart;
    let tour = |flow: &mut Adventure, key: u16| flow.tour(key, flow.frames_per_tour());
    let wide = |flow: &Adventure| flow.screens_hd(false).0.0.len() == 342 * 192 * 4;
    for _ in 0..60 {
        tour(&mut flow, 0);
    }
    let stairs = |flow: &Adventure| flow.garage_hud().and_then(|v| v.stairs);
    assert!(wide(&flow) && stairs(&flow).expect("le palier").yes == Some(true));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::Dungeon].into();
    tour(&mut flow, 0);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let click = |flow: &mut Adventure, at: (i32, i32)| {
        (flow.touching, flow.touch_at) = (true, at);
        tour(flow, 0);
        flow.touching = false;
    };
    click(&mut flow, hadron_sim::stairs::BUTTONS[1]);
    let ready = |flow: &Adventure| flow.garage_hud().is_some_and(|v| v.ready.is_some());
    let menu = (0..2000).any(|k| {
        tour(&mut flow, if k > 60 && k % 8 == 0 { A } else { 0 });
        ready(&flow)
    });
    assert!(menu, "le menu d'avant-combat");
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    let battle = hadron_sim::ready::choice::BATTLE;
    click(&mut flow, hadron_sim::ready::place(false, battle));
    let fight = (0..400).any(|_| {
        tour(&mut flow, 0);
        flow.hud().is_some()
    });
    assert!(fight, "le combat");
    // Le lancement (A), puis le combat engagé.
    for k in 0..200 {
        tour(&mut flow, if k % 8 == 0 { A } else { 0 });
    }
    let values = flow.hud().expect("HUD");
    assert_eq!(values.survive, Some(SurviveScore { wins: 0, cents: 0 }));
    assert!(values.fusion.is_some_and(|f| f.full), "la jauge pleine");
    let clocks = |v: &hadron_client::hud_wide::HudValues| {
        v.labels.iter().filter(|l| l.place == Place::Clock).count()
    };
    assert_eq!(clocks(&values), 1, "la pendule au coin");
    let art = HudArt::load(rom).expect("images");
    let frame = |flow: &Adventure| {
        let mut painter = HudPainter::default();
        painter
            .frame(&flow.enhancements, &values, &art, 0)
            .expect("feuille")
    };
    assert!(frame(&flow).single_screen, "l'écran du haut seul");
    // Sans l'écran large, la pendule revient dans l'image du jeu.
    flow.enhancements.widescreen = false;
    for _ in 0..3 {
        tour(&mut flow, 0);
    }
    assert_eq!(clocks(&flow.hud().expect("HUD")), 0);
}

/// Fabrique la sauvegarde d'essai de la survie, `out/essai-survie.sav` (jamais versionnée) : une
/// copie de la sauvegarde du développeur (`rom/cra-usa.sav`, intouchée) dont le bloc de partie
/// est celui de la photo de départ des relevés de la survie (jour 21), la carte rangée dans le
/// commissariat `police_ent` : `--game --no-title` y reprend, devant la porte du donjon (A
/// l'ouvre).
#[test]
#[ignore = "fabrique out/essai-survie.sav pour l'essai du développeur"]
fn make_the_survive_trial_save() {
    let Some(rom) = rom() else {
        return;
    };
    let dir = "traces/teleport/surv_quit/fight";
    let Some(save) = dumped_film_save(dir) else {
        eprintln!("{dir} absent : rien de fabriqué.");
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (mut map, _) = resume_map(rom, dir, &saved.player.0).expect("carte de la photo");
    // Devant la porte, tourné vers elle : A suffit (la photo est à l'entrée du hall).
    let hero = map.field.player;
    let hero = &mut map.field.actors[hero];
    (hero.x, hero.y) = (176 << 12, 96 << 12);
    (hero.facing, hero.prev_facing) = (3, 3);
    let mut block = std::fs::read(repo_root().join(dir).join("game.bin")).expect("partie");
    // Comme *Save* sur la carte : l'état du directeur à 0 (on reprend à pied, menu fermé).
    hadron_assets::store_map_state(&mut block, &map.field, 0);
    // L'état de la partie (`+0x14`) : 1, une partie en cours (la photo, prise en mémoire sans
    // enregistrement, le porte encore à 0 : *Story* mènerait à la saisie du nom).
    block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
    let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    let out = repo_root().join("out/essai-survie.sav");
    std::fs::create_dir_all(out.parent().expect("dossier")).expect("dossier out");
    std::fs::write(&out, &chip).expect("écriture");
    // Relue : la partie est valide, et la carte rangée est bien le commissariat.
    let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
    let game = read.game.expect("bloc de partie relu").to_bytes();
    assert_eq!(
        hadron_assets::stored_map(&game),
        Some(MAP as usize),
        "la carte rangée"
    );
    eprintln!("{} : fabriquée, carte rangée {MAP}", out.display());
}

/// Diagnostic (`HADRON_DIFF="notre image.png;capture.png"`) : ce qui diffère entre une image
/// sortie par un juge (`HADRON_DUMP`) et la capture du jeu, bande par bande.
#[test]
#[ignore = "diagnostic : deux images comparées"]
fn a_dumped_image_against_its_capture() {
    let Ok(pair) = std::env::var("HADRON_DIFF") else {
        return;
    };
    let (ours, theirs) = pair.split_once(';').expect("deux chemins");
    let read = |p: &str| {
        image::open(repo_root().join(p))
            .expect("image")
            .to_rgba8()
            .into_raw()
    };
    let (ours, theirs) = (read(ours), read(theirs));
    eprintln!("{}", crate::arcade_frames::describe(&theirs, &ours));
    crate::arcade_frames::crop("jeu", &theirs);
    crate::arcade_frames::crop("nous", &ours);
}
