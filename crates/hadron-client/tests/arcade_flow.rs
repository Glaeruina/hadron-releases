//! 12.5, A3 (EXP-073) : l'arcade dans la boucle du client (`--game`).
//!
//! Relevés : `teleport.sh` (`traces/teleport/arcade_back/releve/`, la sortie par B) et
//! `teleport_fight.sh` (`traces/teleport/arcade_{win,real,lost}/fight/`, un parcours joué) : la
//! photo de départ, le carnet de la carte (`map_film.log`), ceux des combats, les touches du
//! pilote et une capture par image ; `teleport_seed.sh` (`…/seed/`) : la graine que le jeu pose
//! après chaque combat.
//!
//! Image : une seule boucle (`Adventure`, celle de `--game`) part de la photo, marche jusqu'à la
//! borne, répond *Yes*, sort en arcade (`ArcadeRun`), joue le choix du parcours, puis les combats
//! du parcours l'un après l'autre (page *Enemy*, écran d'avant-combat, combat, ticket de score),
//! le classement après cinq victoires, et reprend la carte, la variable du résultat posée. À la
//! fin, notre partie est comparée à celle du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::arcade_session::ArcadeAssets;
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::day1_fight_frames::{Help, StoryFight, replay_from};
use crate::day1_map_frames::{start, tours};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;
use crate::mission_flow::{MAP_STATE, byte_runs, last_game_photo};
use crate::shop_flow::captured;

/// L'image du premier tour du choix du parcours dans les relevés d'arcade (le chargement de
/// l'écran fini) et le retard de ses captures (juge `arcade_frames`).
const SELECT_FIRST: i64 = 342;
const SELECT_DELAY: i64 = 2;
/// Le classement : son premier tour après l'ouverture de l'écran (ligne `U` du carnet de
/// l'arcade ; juge `arcade_frames` : 12 209 → 12 226), et le gel de la console au tour qui remet
/// un trophée (`TROPHY_STALL`, non imité).
const RANKING_LOAD: i64 = 17;
const TROPHY_STALL: i64 = 4;

/// Ce que la boucle a montré.
#[derive(Debug, Default)]
struct Tally {
    map_tours: usize,
    map_same: usize,
    map_total: usize,
    map_bads: Vec<i64>,
    arcade_tours: usize,
    arcade_bads: Vec<i64>,
    /// Les combats du parcours : leurs tours à la logique identique, leurs images identiques,
    /// les autres.
    fights: usize,
    fight_logic: usize,
    fight_same: usize,
    fight_bads: Vec<i64>,
    /// Le classement : ses tours, ses images différentes.
    ranking_tours: usize,
    ranking_bads: Vec<i64>,
    /// La variable du résultat, et les octets de notre partie qui diffèrent de celle du jeu.
    result: i32,
    block_bads: Vec<usize>,
    /// Les demandes de son de toute la boucle, dans l'ordre.
    sounds: Vec<hadron_sim::sound::SoundRequest>,
    /// Joué en 16:9 ([`play_in`]) : les tours du classement montrés au large, avec son HUD.
    wide: bool,
    wide_ranking: usize,
    /// Dont ceux où un trophée tourne en 3D dans son panneau (une recette au fond large).
    wide_trophy: usize,
}

/// Les images où commence chaque séance de combat du parcours (`npc_film.log`, lignes
/// `US;image;8` : `UpperLoopB` passe à son état 8, la page *Enemy* de l'adversaire).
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

/// L'image où l'écran du classement s'ouvre (`arcade.log`, ligne `U;image;adresse;3`).
fn ranking_opened(dir: &str) -> Option<i64> {
    trace(format!("{dir}/arcade.log"))?.lines().find_map(|l| {
        let f: Vec<&str> = l.split(';').collect();
        (f.len() == 4 && f[0] == "U" && f[3] == "3").then(|| f[1].parse().expect("image"))
    })
}

/// Joue le relevé `name` (son sous-dossier `sub`) entier dans la boucle du client ; `None` sans
/// ROM ni relevé. `help` : l'aide du pilote pendant les combats.
///
/// `lead` : les tours dont les cellules animées de la salle (ses enseignes, qui tournent en
/// boucle depuis l'entrée du héros) ont déjà avancé à la photo de départ : le juge reprend la
/// carte neuve, leur phase est donc cherchée par l'appelant.
fn play(name: &str, sub: &str, help: Help, lead: usize) -> Option<Tally> {
    play_in(name, sub, help, lead, false)
}

/// [`play`], avec l'écran large (13.6) allumé dès la carte si `wide`.
fn play_in(name: &str, sub: &str, help: Help, lead: usize, wide: bool) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/teleport/{name}/{sub}");
    let (Some(save), Some(film)) = (dumped_film_save(&dir), trace(format!("{dir}/map_film.log")))
    else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let keys = read_keys(&trace(format!("traces/teleport/{name}/play/play.keys"))?);
    // Les captures : une par image dans `releve/` (le même film ; `fight/` peut n'avoir que
    // celles des écrans de l'arcade) ; sans `releve/` (relevé lourd seul : `arcade_fusion`),
    // celles du dossier.
    let releve = format!("traces/teleport/{name}/releve");
    let shots = if repo_root().join(&releve).join("00002.png").exists() {
        releve
    } else {
        dir.clone()
    };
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
    .with_arcade(ArcadeAssets::load(shared.clone()).expect("arcade"))
    // La musique de la salle d'arcade (la carte 35), demandée au retour.
    .with_map_music(hadron_assets::map_music(rom, 35).expect("musique de la carte"))
    .with_game(block)
    .with_maps(shared)
    .already_started();

    for cell in &mut flow.map.field.cells {
        for _ in 0..lead {
            cell.player.tick(&cell.sequence, 0x1000);
        }
    }
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let mut tally = Tally {
        wide,
        ..Tally::default()
    };
    if wide {
        flow.enhancements.widescreen = true;
        flow.enhancements.resolution = 4;
    }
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
                // Diagnostic (`HADRON_PAIR=<image>`) : nos écrans à côté de la capture.
                let at = start(&ts, n + 1) + 2;
                crate::shop_flow::save_pair(&shots, at - 2, at + 3, |_| {
                    (top.clone(), bottom.clone())
                });
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    fingerprint(&t, &b)
                });
                drawn.push((n + 1, fingerprint(&top, &bottom), first));
            }
            // La carte est sortie en arcade : toute l'arcade jouée par la boucle.
            Step::ArcadeStart => {
                opened += 1;
                play_arcade(&mut flow, name, (&dir, &shots), help, &keys, &mut tally);
                assert_eq!(
                    flow.step,
                    Step::MapReturn,
                    "{name} : la carte après l'arcade"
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
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "{name} : après le tour {n} (image {}) : l'état et le générateur de la carte",
            now.image
        );
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(opened, 1, "{name} : une arcade ouverte");
    // Les images de la carte : le dessin d'un tour se voit dès le départ du suivant + 2 ; sa
    // dernière image peut montrer la première du tour d'après.
    for w in drawn.windows(2) {
        let (from, to) = (start(&ts, w[0].0) + 2, start(&ts, w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(&shots, g) else {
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
    // La variable du résultat (0x53), sur la carte.
    let var = flow.map.field.scene.arcade.expect("demande de l'arcade") as usize;
    tally.result = flow.map.field.scene.vars[var];
    // La partie : la nôtre, à la fin de la boucle, contre la dernière photo de celle du jeu
    // (comme `mission_flow` : l'état rangé de la carte à part).
    if let Some(theirs) = last_game_photo(&dir) {
        let mut ours = flow.game.as_ref().expect("partie").0.clone();
        hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
        tally.block_bads = (0..ours.len().min(theirs.len()))
            .filter(|i| !MAP_STATE.contains(i))
            .filter(|&i| ours[i] != theirs[i])
            .collect();
    }
    eprintln!(
        "{name} : {} tours de carte, carte {} images sur {} ; choix du parcours {} tours ; {} \
         combats, {} tours à la logique identique, {} images identiques, {} différentes {:?} ; \
         classement {} tours, écarts {:?} ; résultat {} ; partie : {} octets différents {:X?}",
        tally.map_tours,
        tally.map_same,
        tally.map_total,
        tally.arcade_tours,
        tally.fights,
        tally.fight_logic,
        tally.fight_same,
        tally.fight_bads.len(),
        crate::day1_fight_frames::runs(&tally.fight_bads),
        tally.ranking_tours,
        tally.ranking_bads,
        tally.result,
        tally.block_bads.len(),
        byte_runs(&tally.block_bads),
    );
    tally.sounds = crate::sound_judge::heard();
    Some(tally)
}

/// L'arcade, de son ouverture à sa sortie : le choix du parcours (un tour par image depuis la
/// fin du chargement de l'écran ; chaque tour lit à sa fin les touches de l'image suivante), puis,
/// le parcours confirmé, ses combats sous le juge des séances de combat, et le classement.
fn play_arcade(
    flow: &mut Adventure,
    name: &str,
    (dir, shots): (&str, &str),
    help: Help,
    keys: &std::collections::BTreeMap<i64, (u16, bool)>,
    tally: &mut Tally,
) {
    let chosen = |flow: &Adventure| flow.arcade.as_ref().is_some_and(|a| a.series().is_some());
    let mut g = SELECT_FIRST;
    loop {
        flow.tour(keys_at(keys, g + 1).0, 1);
        crate::sound_judge::hear(&flow.sounds);
        if flow.step != Step::Arcade {
            return;
        }
        tally.arcade_tours += 1;
        assert_eq!(flow.frames_per_tour(), 1, "{name} : un tour par image");
        let (top, bottom) = flow.screens_at(false);
        if captured(shots, g + SELECT_DELAY).is_some_and(|c| c != fingerprint(&top, &bottom)) {
            tally.arcade_bads.push(g);
        }
        if chosen(flow) {
            break;
        }
        g += 1;
        assert!(g < SELECT_FIRST + 2000, "{name} : l'arcade ne finit pas");
    }
    // Les combats : la fiche du parcours Lv. 1 donne les adversaires ; chaque séance commence à
    // l'image relevée, et la boucle doit l'avoir quittée à la fin de son relevé.
    let rom = rom().expect("ROM");
    let sheet = hadron_assets::load_arcade_course(rom, 0).expect("parcours");
    let folder: &'static str = Box::leak(format!("{dir}/").into_boxed_str());
    for (k, &from) in fight_starts(dir).iter().enumerate() {
        let commander = sheet.commander_names()[k].clone();
        let fight = StoryFight {
            dir: folder,
            commander: Box::leak(commander.into_boxed_str()),
            rules: "sys_arcade",
            help,
            mission: None,
        };
        let t = replay_from(&fight, 0, Some(flow), from).expect("relevé du combat");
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
    // La suite : une série perdue rend la carte au tour suivant ; cinq victoires ouvrent le
    // classement, un tour par image, la manette lue comme au choix du parcours.
    let Some(opened) = ranking_opened(dir) else {
        flow.tour(0, 1);
        crate::sound_judge::hear(&flow.sounds);
        return;
    };
    let mut g = opened + RANKING_LOAD;
    flow.map.field.pad.read(keys_at(keys, g - 1).0, 1);
    flow.map.field.pad.read(keys_at(keys, g).0, 1);
    loop {
        flow.tour(keys_at(keys, g + 1).0, 1);
        crate::sound_judge::hear(&flow.sounds);
        if flow.step != Step::Arcade {
            return;
        }
        let ranking = flow.arcade.as_ref().expect("arcade");
        assert!(ranking.ranking_open(), "{name} : le classement ouvert");
        // Le gel de la console au tour qui remet un trophée : son dessin paraît après.
        if ranking.trophy_loaded() {
            g += TROPHY_STALL;
        }
        tally.ranking_tours += 1;
        assert_eq!(
            flow.frames_per_tour(),
            1,
            "{name} : le classement, un tour par image"
        );
        let (top, bottom) = flow.screens_at(false);
        if captured(shots, g + SELECT_DELAY).is_some_and(|c| c != fingerprint(&top, &bottom)) {
            tally.ranking_bads.push(g);
        }
        if tally.wide {
            let score = flow.garage_hud().and_then(|v| v.score);
            let ((top, _), [recipe, _]) = flow.screens_hd(false);
            let wide = top.len() == 342 * 192 * 4
                || recipe.as_ref().is_some_and(|r| r.back_wide.is_some());
            tally.wide_ranking += usize::from(wide && score.as_ref().is_some_and(|s| s.ranking));
            tally.wide_trophy += usize::from(recipe.is_some_and(|r| r.back_wide.is_some()));
            if tally.ranking_tours % 40 == 1 {
                wide_photo(
                    flow,
                    &format!("{name}_classement_{:04}", tally.ranking_tours),
                );
            }
        }
        g += 1;
        assert!(g < opened + 4000, "{name} : le classement ne finit pas");
    }
}

/// La phase des enseignes de la salle à la photo : celle qui rend le plus d'images de la carte
/// (cherchée sur `arcade_back`, le film le plus court ; la photo de départ est la même partout).
fn sign_phase() -> Option<(usize, Tally)> {
    let mut best: Option<(usize, Tally)> = None;
    for lead in 0..64 {
        let t = play("arcade_back", "releve", Help::None, lead)?;
        let done = t.map_same == t.map_total;
        if best.as_ref().is_none_or(|b| t.map_same > b.1.map_same) {
            best = Some((lead, t));
        }
        if done {
            break;
        }
    }
    best
}

/// Le choix du parcours quitté par B, dans la boucle du client.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_arcade_left_by_b_plays_in_one_loop() {
    let Some((lead, t)) = sign_phase() else {
        return;
    };
    eprintln!("arcade_back, enseignes avancées de {lead} tours : {t:?}");
    assert_eq!(t.arcade_tours, 190, "tours du choix du parcours");
    assert_eq!(t.arcade_bads, Vec::<i64>::new(), "le choix du parcours");
    assert_eq!(t.map_same, t.map_total, "la carte : {t:?}");
    assert_eq!(t.result, 0, "le résultat : rien n'est joué");
}

/// Un parcours relevé : son film, l'aide du pilote, ce qu'on en attend (combats joués, résultat)
/// et ses images différentes connues (première, dernière, raison).
struct Course {
    name: &'static str,
    help: Help,
    fights: usize,
    result: i32,
    known: &'static [(i64, i64, &'static str)],
}

/// Les deux Robos à terre, leurs étiquettes de PV superposées : l'ordre de leurs sprites, un
/// reste du dessin du combat (pas de l'arcade), vu pour la première fois ici.
const TAGS: &str = "les étiquettes de PV des deux Robos à terre, superposées (dessin du combat)";

const COURSES: [Course; 4] = [
    // Le parcours Lv. 1 gagné, l'adversaire à 1 PV : cinq combats, le classement, trois trophées.
    Course {
        name: "arcade_win",
        help: Help::FoeOneHp,
        fights: 5,
        result: 1,
        known: &[
            (1719, 1719, crate::day1_fight_frames::LOAD_DMA),
            (11507, 11620, TAGS),
        ],
    },
    // Les vrais combats : le premier gagné, le second perdu à la fin du temps.
    Course {
        name: "arcade_real",
        help: Help::None,
        fights: 2,
        result: -1,
        known: &[
            (6647, 6647, crate::day1_fight_frames::LOAD_DMA),
            (14187, 14187, "une image du combat, à nommer"),
        ],
    },
    // Le premier combat perdu par KO (nos PV à 1).
    Course {
        name: "arcade_lost",
        help: Help::OursOneHp,
        fights: 1,
        result: -1,
        known: &[(1737, 1737, crate::day1_fight_frames::LOAD_DMA)],
    },
    // Le Garage d'avant-combat de la série (M6-c0) : quatre colonnes, sans *Polish*, et les pièces
    // propres alors que celles de la partie sont sales ; puis la scène de fin sautée par A.
    Course {
        name: "arcade_garage",
        help: Help::OursOneHp,
        fights: 1,
        result: -1,
        known: &[(3352, 3352, crate::day1_fight_frames::LOAD_DMA)],
    },
];

/// Les parcours relevés, chacun dans une seule boucle du client : la carte, le choix du
/// parcours, les combats (logique et images, hors des restes nommés), le classement (à ses 9
/// pixels connus près), le résultat et la partie, identiques au jeu.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_arcade_courses_play_in_one_loop() {
    let Some((lead, _)) = sign_phase() else {
        return;
    };
    crate::par::films(COURSES.len(), |k| {
        let c = &COURSES[k];
        let t = play(c.name, "fight", c.help, lead)?;
        let name = c.name;
        assert!(t.map_total > 400, "{name} : trop peu d'images de carte");
        // `arcade_garage` a forcé la saleté au niveau 7, après le chargement de la fiche du bas :
        // les niveaux vont de 1 à 4, le jeu y lit une texture hors de son archive (noire).
        if name != "arcade_garage" {
            assert_eq!(t.map_same, t.map_total, "{name} : carte {:?}", t.map_bads);
        }
        assert_eq!(t.arcade_bads, Vec::<i64>::new(), "{name} : le choix");
        assert_eq!(t.fights, c.fights, "{name} : les combats joués");
        assert!(t.fight_logic > 100, "{name} : la logique des combats");
        let unknown: Vec<i64> = t
            .fight_bads
            .iter()
            .copied()
            .filter(|n| !c.known.iter().any(|k| (k.0..=k.1).contains(n)))
            .collect();
        assert!(unknown.is_empty(), "{name} : combats {unknown:?}");
        assert!(t.fight_bads.len() <= 23, "{name} : cliquet des restes");
        // Le classement : seulement après cinq victoires ; ses 9 images à un pixel du trophée.
        assert_eq!(t.ranking_tours > 0, c.result > 0, "{name} : le classement");
        assert!(t.ranking_bads.len() <= 9, "{name} : {:?}", t.ranking_bads);
        assert_eq!(t.result, c.result, "{name} : la variable du résultat");
        assert!(
            t.block_bads.is_empty(),
            "{name} : partie {:X?}",
            byte_runs(&t.block_bads)
        );
        // Le son de toute la boucle, là où il est relevé (`teleport_sound.sh`) : il échoue au
        // premier écart.
        if let Some((passages, _)) = check_sound(name, &t.sounds, SOUND_SINCE) {
            assert!(passages > 20, "{name} : trop peu de passages de son");
        }
        Some((0, Vec::<()>::new(), 0))
    });
}

/// 13.6 : le classement au large à la fin d'une vraie série : `arcade_win` (cinq combats gagnés,
/// trois trophées) rejoué avec l'écran large allumé dès la carte. Chaque tour du classement montre
/// l'image large et le HUD du classement, et les trophées remis tournent en 3D dans leur panneau ;
/// photos `out/garage_hud/arcade_win_classement_*.png` (sans la 3D).
/// Témoin : le même relevé avec les écrans de la DS, aucun tour au large.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_ranking_is_wide_after_a_real_series() {
    let Some(t) = play_in("arcade_win", "fight", Help::FoeOneHp, 0, true) else {
        return;
    };
    assert_eq!((t.fights, t.result), (5, 1), "la série gagnée");
    assert!(
        t.ranking_tours > 100,
        "{} tours de classement",
        t.ranking_tours
    );
    assert_eq!(
        t.wide_ranking, t.ranking_tours,
        "chaque tour du classement au large"
    );
    // (Le trophée n'est que dans la 3D : les photos, faites sans la carte graphique, ne le montrent
    // pas.)
    assert!(
        t.wide_trophy > 100,
        "{} tours avec un trophée",
        t.wide_trophy
    );
    let t = play("arcade_win", "fight", Help::FoeOneHp, 0).expect("relevé");
    assert_eq!(t.wide_ranking, 0, "le témoin");
}

/// L'écran du haut au large et la feuille du HUD par-dessus, agrandis ×4 : une photo
/// `out/garage_hud/<name>.png`.
pub(crate) fn wide_photo(flow: &Adventure, name: &str) {
    let Some(rom) = rom() else { return };
    let art = hadron_client::hud_wide::HudArt::load(rom).expect("images du HUD");
    let values = flow.garage_hud().expect("HUD");
    let mut painter = hadron_client::garage_hud::GarageHudPainter::default();
    let frame = (painter.frame(&flow.enhancements, &values, &art, 0)).expect("feuille");
    // Avec le trophée en 3D, l'écran du haut est l'image de la DS (256 pixels, la 3D comprise) et
    // une recette au fond large (380 pixels au classement) : recomposés en 342 pixels.
    let ((top, _), [recipe, _]) = flow.screens_hd(false);
    let top = match recipe
        .as_ref()
        .and_then(|r| r.back_wide.as_ref().map(|b| (b, &r.composite)))
    {
        Some((back, ds)) if top.len() != 342 * 192 * 4 => {
            let wide = back.len() / (4 * 192);
            let mut out = vec![0u8; 342 * 192 * 4];
            for (k, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (k % 342, k / 342);
                let from = match x.checked_sub(43).filter(|&dx| dx < 256) {
                    Some(dx) => &ds[4 * (y * 256 + dx)..],
                    None => &back[4 * (y * wide + x + (wide - 342) / 2)..],
                };
                px.copy_from_slice(&from[..4]);
            }
            out
        }
        _ => top,
    };
    let (w, h) = (frame.width as usize, frame.height as usize);
    let [rx, ry, rw, rh] = frame.region.map(|v| v as usize);
    let mut photo = vec![255u8; 4 * w * h];
    for (k, out) in photo.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (k % w, k / w);
        let (sx, sy) = (x * 342 / w, y * 192 / h);
        out[..3].copy_from_slice(&top[4 * (sy * 342 + sx)..][..3]);
        if (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y) {
            let over = &frame.rgba[4 * ((y - ry) * rw + x - rx)..][..4];
            let a = u32::from(over[3]);
            for c in 0..3 {
                out[c] = ((u32::from(over[c]) * a + u32::from(out[c]) * (255 - a)) / 255) as u8;
            }
        }
    }
    let dir = repo_root().join("out/garage_hud");
    std::fs::create_dir_all(&dir).expect("dossier");
    image::save_buffer(
        dir.join(format!("{name}.png")),
        &photo,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .expect("photo");
}

/// Témoin : `arcade_lost` joué sans l'aide de son relevé (nos PV pas mis à 1) : le combat que
/// la boucle a monté s'écarte du jeu (le juge regarde bien les combats de la boucle).
#[test]
#[ignore = "lent (≈ 15 s) : --include-ignored à la clôture d'une étape"]
#[should_panic(expected = "la logique s'écarte du jeu")]
fn another_help_breaks_the_arcade_loop() {
    if play("arcade_lost", "fight", Help::None, 0).is_none() {
        panic!("la logique s'écarte du jeu (ROM ou relevé absents : témoin sans objet)");
    }
}

/// Fabrique la sauvegarde d'essai de l'arcade, `out/essai-arcade.sav` (jamais versionnée) : une
/// copie de la sauvegarde du développeur (`rom/cra-usa.sav`, intouchée) dont le bloc de partie
/// est celui de la photo de départ des relevés d'arcade (jour 10, le parcours Lv. 1 ouvert), la
/// carte rangée dans la salle d'arcade `sta_ac_room` : `--game --no-title` y reprend, à quelques
/// pas de la borne de droite.
#[test]
#[ignore = "fabrique out/essai-arcade.sav pour l'essai du développeur"]
fn make_the_arcade_trial_save() {
    let Some(rom) = rom() else {
        return;
    };
    let dir = "traces/teleport/arcade_back/releve";
    let Some(save) = dumped_film_save(dir) else {
        eprintln!("{dir} absent : rien de fabriqué.");
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (map, _) = resume_map(rom, dir, &saved.player.0).expect("carte de la photo");
    let mut block = std::fs::read(repo_root().join(dir).join("game.bin")).expect("partie");
    // Comme *Save* sur la carte : l'état du directeur à 0 (on reprend à pied, menu fermé).
    hadron_assets::store_map_state(&mut block, &map.field, 0);
    // L'état de la partie (`+0x14`) : 1, une partie en cours (la photo, prise en mémoire sans
    // enregistrement, le porte encore à 0 : *Story* mènerait à la saisie du nom).
    block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
    let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    let out = repo_root().join("out/essai-arcade.sav");
    std::fs::create_dir_all(out.parent().expect("dossier")).expect("dossier out");
    std::fs::write(&out, &chip).expect("écriture");
    // Relue : la partie est valide, et la carte rangée est bien la salle d'arcade (n° 35).
    let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
    let game = read.game.expect("bloc de partie relu").to_bytes();
    assert_eq!(
        hadron_assets::stored_map(&game),
        Some(35),
        "la carte rangée"
    );
    eprintln!("{} : fabriquée, carte rangée 35", out.display());
}

/// Diagnostic : un parcours dans la boucle (`HADRON_ARCADE=arcade_win`, `arcade_real` ou
/// `arcade_lost` ; `HADRON_LEAD` : la phase des enseignes, 0 sinon), sans rien exiger.
#[test]
#[ignore = "diagnostic de l'arcade dans la boucle"]
fn an_arcade_course_loop_diagnostic() {
    let Ok(name) = std::env::var("HADRON_ARCADE") else {
        return;
    };
    let help = match name.as_str() {
        "arcade_win" => Help::FoeOneHp,
        "arcade_lost" | "arcade_garage" => Help::OursOneHp,
        _ => Help::None,
    };
    let lead = std::env::var("HADRON_LEAD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let Some(t) = play(&name, "fight", help, lead) else {
        return;
    };
    // `HADRON_SOUND=1` : nos demandes de son contre celles du relevé (échoue au premier écart).
    if std::env::var("HADRON_SOUND").is_ok() {
        check_sound(&name, &t.sounds, SOUND_SINCE);
    }
}

/// L'image de l'émulateur où la boucle part (la photo : le héros libre, ligne `F` de
/// `teleport.log`), dans les carnets de son des relevés téléportés.
const SOUND_SINCE: i64 = 61_002;

/// Le son de toute la boucle contre le relevé `traces/sound_screens/<name>/sound.log`
/// (`teleport_sound.sh`) : les passages (jeux de sons, pile, musiques, arrêts) dans l'ordre, puis
/// les sons communs dans l'ordre, depuis l'image `since` de l'émulateur (le départ de la boucle).
/// Rend leurs nombres ; `None` sans relevé.
pub(crate) fn check_sound(
    name: &str,
    sounds: &[hadron_sim::sound::SoundRequest],
    since: i64,
) -> Option<(usize, usize)> {
    let mut sound = crate::sound_judge::SoundJudge::default();
    sound.add_unplaced(sounds);
    let passages = sound.check_passages_since(name, false, since)?;
    let common = sound.check_common_since(name, since)?;
    eprintln!("{name} : son : {passages} passages et {common} sons communs comme le jeu");
    Some((passages, common))
}

/// Les restes nommés d'`arcade_fusion`.
const FUSION_KNOWN: &[(i64, i64, &str)] = &[
    (1682, 1682, crate::mission_flow::SILHOUETTE_TEAR),
    (1721, 1721, crate::mission_flow::SILHOUETTE_TEAR),
    (1760, 1760, crate::mission_flow::SILHOUETTE_TEAR),
    (1800, 1800, crate::mission_flow::SILHOUETTE_TEAR),
    (1839, 1839, crate::mission_flow::SILHOUETTE_TEAR),
    (1879, 1879, crate::mission_flow::SILHOUETTE_TEAR),
    (1918, 1918, crate::mission_flow::SILHOUETTE_TEAR),
    (1958, 1958, crate::mission_flow::SILHOUETTE_TEAR),
    (1998, 1998, crate::mission_flow::SILHOUETTE_TEAR),
    (2038, 2038, crate::mission_flow::SILHOUETTE_TEAR),
    (2078, 2078, crate::mission_flow::SILHOUETTE_TEAR),
    (2117, 2117, crate::mission_flow::SILHOUETTE_TEAR),
    (2157, 2157, crate::mission_flow::SILHOUETTE_TEAR),
    (2197, 2197, crate::mission_flow::SILHOUETTE_TEAR),
    (2236, 2236, crate::mission_flow::SILHOUETTE_TEAR),
    (2276, 2276, crate::mission_flow::SILHOUETTE_TEAR),
    (2316, 2316, crate::mission_flow::SILHOUETTE_TEAR),
    (2356, 2356, crate::mission_flow::SILHOUETTE_TEAR),
    (2396, 2396, crate::mission_flow::SILHOUETTE_TEAR),
    (2436, 2436, crate::mission_flow::SILHOUETTE_TEAR),
    (2475, 2475, crate::mission_flow::SILHOUETTE_TEAR),
    (2515, 2515, crate::mission_flow::SILHOUETTE_TEAR),
    (2554, 2554, crate::mission_flow::SILHOUETTE_TEAR),
    (2558, 2558, crate::mission_flow::SILHOUETTE_TEAR),
    (6022, 6022, crate::day1_fight_frames::LOAD_DMA),
];

/// M6-b, b4 (EXP-074) : l'arcade après le jour 8 (`arcade_fusion`, la variable `0x1B` à 2),
/// dans une seule boucle du client : la jauge de la série montrée, notre Fusion au premier
/// combat, la jauge reprise vide aux suivants ; trois combats (deux victoires, une défaite).
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_unlocked_arcade_plays_in_one_loop() {
    let Some((lead, _)) = sign_phase() else {
        return;
    };
    let Some(t) = play("arcade_fusion", "fight", Help::None, lead) else {
        return;
    };
    let runs = |v: &[i64]| byte_runs(&v.iter().map(|&n| n as usize).collect::<Vec<_>>());
    eprintln!(
        "arcade_fusion : carte {} sur {} ({:?}) ; choix {:?} ; {} combats, {} tours de logique, \
         {} images identiques, écarts {:?} ; classement {:?} ; résultat {} ; partie {:X?}",
        t.map_same,
        t.map_total,
        runs(&t.map_bads),
        runs(&t.arcade_bads),
        t.fights,
        t.fight_logic,
        t.fight_same,
        runs(&t.fight_bads),
        t.ranking_bads,
        t.result,
        byte_runs(&t.block_bads)
    );
    assert_eq!(t.map_same, t.map_total, "carte");
    assert!(t.arcade_bads.is_empty(), "le choix");
    assert_eq!(t.fights, 3, "les combats joués");
    let unknown: Vec<i64> = t
        .fight_bads
        .iter()
        .copied()
        .filter(|n| !FUSION_KNOWN.iter().any(|k| (k.0..=k.1).contains(n)))
        .collect();
    assert!(unknown.is_empty(), "les combats : {unknown:?}");
    assert!(t.block_bads.is_empty(), "la partie");
}

/// M6-b, b4 : la sauvegarde d'essai de la Fusion débloquée, `out/essai-fusion.sav` (jamais
/// versionnée) : celle de l'arcade (`make_the_arcade_trial_save`), la variable de partie 0x1B à
/// 2 (comme les scripts du jour 8) et la jauge gardée pleine (bloc + `0xB18` = 256) : la carte
/// montre la jauge qui clignote, l'arcade et les combats la préparent.
#[test]
#[ignore = "fabrique out/essai-fusion.sav pour l'essai du développeur"]
fn make_the_fusion_trial_save() {
    make_the_arcade_trial_save();
    let Ok(mut chip) = std::fs::read(repo_root().join("out/essai-arcade.sav")) else {
        return;
    };
    let read = hadron_formats::read_save(&chip).expect("sauvegarde");
    let mut block = read.game.expect("bloc de partie").to_bytes();
    let var = 0x2F24 + 4 * 0x1B;
    block[var..var + 4].copy_from_slice(&2i32.to_le_bytes());
    hadron_assets::set_fusion_gauge(&mut block, 256);
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    let out = repo_root().join("out/essai-fusion.sav");
    std::fs::write(&out, &chip).expect("écriture");
    let game = hadron_formats::read_save(&chip)
        .expect("relue")
        .game
        .expect("partie");
    assert_eq!(game.game_var(0x1B), 2, "la Fusion débloquée");
    assert_eq!(
        hadron_assets::fusion_gauge(&game.to_bytes()),
        256,
        "la jauge"
    );
    eprintln!("{} : fabriquée", out.display());
}

/// 13.6 : l'arcade au large par la boucle du client : le menu d'avant-combat à trois boutons, la page
/// *Score* ouverte au stylet et quittée par B. Témoin : le réglage éteint, les écrans de la DS.
#[test]
fn the_arcade_score_has_its_wide_hud() {
    use hadron_client::garage_hud::GarageHudValues;
    use hadron_sim::adventure::keys::{A, B, R, START};
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(save) = dumped_film_save("traces/teleport/arcade_back/releve") else {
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
    .with_arcade(ArcadeAssets::load(shared).expect("arcade"))
    .with_game(save.game.clone().expect("partie").to_bytes())
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.step = Step::ArcadeStart;
    let tour = |flow: &mut Adventure, key: u16| flow.tour(key, flow.frames_per_tour());
    let hud = |flow: &Adventure| -> GarageHudValues { flow.garage_hud().unwrap_or_default() };
    let wide = |flow: &Adventure| flow.screens_hd(false).0.0.len() == 342 * 192 * 4;
    // Le choix du parcours, son HUD ; la souris sur le parcours visé ouvre la question. Témoin : le
    // réglage éteint, les écrans de la DS.
    for _ in 0..60 {
        tour(&mut flow, 0);
    }
    let choice = hud(&flow).courses.expect("le choix du parcours");
    assert!(!choice.courses.is_empty() && choice.question.is_none() && wide(&flow));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::Arcade].into();
    tour(&mut flow, 0);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    flow.garage_pick = Some(hadron_sim::garage::Pick::Line(0));
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    assert!(hud(&flow).courses.is_some_and(|c| c.question.is_some()));
    tour(&mut flow, B);
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    // A, un tour sur deux : le parcours, *Yes*, la page *Enemy*, jusqu'au menu.
    let ready = (0..4000).any(|k| {
        tour(&mut flow, if k % 8 == 0 { A } else { 0 });
        hud(&flow).ready.is_some()
    });
    assert!(ready, "le menu d'avant-combat");
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    let menu = hud(&flow).ready.expect("le menu");
    assert_eq!(menu.row.len(), 3, "Garage, Score, Enemy");
    // *Score*, au stylet.
    let (x, y) = hadron_sim::ready::place(true, hadron_sim::ready::choice::HIDDEN);
    (flow.touching, flow.touch_at) = (true, (x, y));
    tour(&mut flow, 0);
    flow.touching = false;
    for _ in 0..80 {
        tour(&mut flow, 0);
    }
    let score = hud(&flow).score.expect("la page Score");
    assert!(!score.ranking && score.total == Some(0) && score.course == 0);
    assert!(wide(&flow));
    assert_eq!(flow.frames_per_tour(), 1, "un tour par image, comme le jeu");
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    // (Ouverte depuis l'écran d'avant-combat : elle suit les combats.)
    flow.enhancements.ds_screens = [WidePart::Battles].into();
    tour(&mut flow, 0);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    tour(&mut flow, B);
    for _ in 0..60 {
        tour(&mut flow, 0);
    }
    let menu = hud(&flow).ready.expect("revenu au menu");
    assert_eq!(menu.chosen, hadron_sim::ready::choice::HIDDEN, "sur Score");
    assert_eq!(flow.frames_per_tour(), 2, "le menu");
    // *Test Fire* du Garage (R), puis le vrai combat : l'écran du haut seul et le HUD au large, comme
    // dans l'histoire (signalé par le développeur : les deux écrans de la DS).
    flow.enhancements.hud = hadron_client::hud_wide::HudStyle::Plates;
    let art = hadron_client::hud_wide::HudArt::load(rom).expect("images du HUD");
    let alone = |flow: &Adventure| {
        let mut painter = hadron_client::hud_wide::HudPainter::default();
        (flow
            .hud()
            .and_then(|v| painter.frame(&flow.enhancements, &v, &art, 0)))
        .is_some_and(|frame| frame.single_screen)
    };
    let touch = |flow: &mut Adventure, button: i32| {
        flow.touch_at = hadron_sim::ready::place(true, button);
        flow.touching = true;
        tour(flow, 0);
        flow.touching = false;
    };
    touch(&mut flow, hadron_sim::ready::choice::GARAGE);
    let open = (0..400).any(|_| {
        tour(&mut flow, 0);
        hud(&flow).entry.is_some() && hud(&flow).light == 1.0
    });
    assert!(open && !alone(&flow), "notre Garage");
    let trial = (0..400).any(|k| {
        tour(&mut flow, if k % 8 == 0 { R } else { 0 });
        (flow.free_battle.as_ref()).is_some_and(|f| f.trial_session().is_some())
    });
    assert!(trial, "l'entraînement");
    for _ in 0..10 {
        tour(&mut flow, 0);
    }
    assert!(
        alone(&flow) && flow.our_hp().is_some(),
        "Test Fire au large"
    );
    // « START Back » (il clignote) : petit, dans le coin en haut à droite de l'image large, plus
    // dans l'image du jeu.
    let start_back = (0..80).find_map(|_| {
        tour(&mut flow, 0);
        let values = flow.hud()?;
        let start_back = hadron_client::hud_wide::Place::StartBack;
        (values.labels.iter().any(|l| l.place == start_back)).then_some(values)
    });
    let values = start_back.expect("START Back");
    let frame = hadron_client::hud_wide::HudPainter::default()
        .frame(&flow.enhancements, &values, &art, 0)
        .expect("feuille");
    let (w, h) = (frame.width as usize, frame.height as usize);
    let mut photo = vec![0u8; 4 * w * h];
    let (top, _) = flow.screens_at(false);
    let [rx, ry, rw, rh] = frame.region.map(|v| v as usize);
    let (mut left, mut low, mut right) = (w, 0, 0);
    for (k, out) in photo.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (k % w, k / w);
        let dx = (x / 4).wrapping_sub(43);
        if dx < 256 {
            out[..3].copy_from_slice(&top[4 * (y / 4 * 256 + dx)..][..3]);
        }
        out[3] = 255;
        if (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y) {
            let over = &frame.rgba[4 * ((y - ry) * rw + x - rx)..][..4];
            let a = u32::from(over[3]);
            for c in 0..3 {
                out[c] = ((u32::from(over[c]) * a + u32::from(out[c]) * (255 - a)) / 255) as u8;
            }
            if a > 0 && x > w / 2 && y < h / 4 {
                (left, low, right) = (left.min(x), low.max(y), right.max(x));
            }
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/garage_hud");
    std::fs::create_dir_all(&dir).expect("dossier");
    image::save_buffer(
        dir.join("start_back.png"),
        &photo,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .expect("photo");
    assert_eq!(right + 1, w - 4 * 4, "à 4 pixels DS du bord");
    assert!(left > w * 4 / 5 && low < h / 8, "petit : {left}, {low}");
    let back = (0..400).any(|k| {
        // (Start au Garage lancerait le combat.)
        let trial = (flow.free_battle.as_ref()).is_some_and(|f| f.trial_session().is_some());
        tour(&mut flow, if trial && k % 8 == 0 { START } else { 0 });
        hud(&flow).entry.is_some() && hud(&flow).light == 1.0
    });
    assert!(back, "revenu au Garage");
    let menu = (0..400).any(|k| {
        tour(&mut flow, if k % 8 == 0 { B } else { 0 });
        hud(&flow).ready.is_some()
    });
    assert!(menu, "revenu au menu");
    for _ in 0..60 {
        tour(&mut flow, 0);
    }
    (flow.free_battle.as_mut().expect("combat")).set_one_hp(hadron_sim::training::OneHp {
        ours: true,
        foe: true,
    });
    touch(&mut flow, hadron_sim::ready::choice::BATTLE);
    let fight = (0..400).any(|_| {
        tour(&mut flow, 0);
        alone(&flow)
    });
    assert!(fight && flow.step == Step::Arcade, "le combat au large");
    // Jusqu'au bout (les deux à 1 PV) : jamais les deux écrans de la DS, du combat à la page
    // *Enemy* suivante, ou à la carte après une défaite.
    use hadron_client::garage_hud::EndBody;
    let (mut ends, mut tours) = (0, 0);
    while flow.step == Step::Arcade && hud(&flow).foe.is_none() {
        tour(
            &mut flow,
            if tours % 12 < 4 {
                B
            } else {
                (tours % 12 == 8) as u16 * A
            },
        );
        if flow.step != Step::Arcade || flow.free_battle.is_none() {
            break;
        }
        assert!(alone(&flow) || flow.garage_hud().is_some(), "tour {tours}");
        if let Some(end) = hud(&flow).ending {
            ends += usize::from(!matches!(end.body, EndBody::Nothing));
            let (_, [recipe, _]) = flow.screens_hd(false);
            assert!(wide(&flow) || recipe.is_some_and(|r| r.back_wide.is_some()));
        }
        tours += 1;
        assert!(tours < 8000, "le combat ne finit pas");
    }
    assert!(
        ends > 10,
        "le ticket ou « GAME OVER » : {ends} tours sur {tours}"
    );
}
