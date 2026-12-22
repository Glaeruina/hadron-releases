//! 12.4, jour 1, partie e (EXP-073) : la partie neuve dans la boucle du client (`--game`).
//!
//! e1 : Story sans partie ouvre l'écran du nom (`Main` : `SaveGameStateGet` = 0) ; la saisie
//! relevée y est rejouée tour par tour (`rename_probe.lua`), chaque tour dessiné comme le juge
//! de l'écran seul (`name_entry_frames`) ; le nom validé, la boucle part sur la carte du jour 1,
//! montée comme le départ confirmé en c1 (`new_game_map`, le générateur relevé).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets, TitleAssets};
use hadron_client::map_scene::MapScene;
use hadron_formats::Save;
use hadron_sim::Rand;

use crate::assets_common::developer_name;
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{rom, shared_rom, trace};

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const KEYS: &str = "traces/story/day1.keys";

/// L'image du relevé du son du jour 1 (`traces/sound_screens/day1`) où l'écran du nom
/// commence : sa musique, après le dépilement de celle du titre.
const NAME_ENTRY_MUSIC: i64 = 1383;

/// La boucle de `--game` sur une puce vierge (la partie neuve de `complete_save`), avec
/// l'écran-titre et l'écran du nom ; `None` sans ROM.
pub fn new_game_flow() -> Option<Adventure> {
    let rom = rom()?;
    let shared = shared_rom()?;
    let save = hadron_assets::complete_save(
        rom,
        Save {
            system: None,
            game: None,
            records: None,
            broken: false,
        },
    )
    .expect("partie neuve");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let block = save.game.as_ref().expect("bloc de partie").to_bytes();
    let town = hadron_assets::start_map(rom, &block, &saved.player.0).expect("carte de départ");
    let map = town.field.map;
    let mut scene = MapScene::new(town, &saved);
    scene.load_map(rom).expect("carte posée");
    let system = save.system.clone().expect("bloc système");
    let flow = Adventure::new(scene, system, SystemAssets::load(rom).expect("System"))
        .with_title(TitleAssets::load(rom).expect("écran-titre"))
        .with_name_entry(
            hadron_client::name_entry_scene::NameEntryArt::load(rom).expect("écran du nom"),
        )
        // Comme `--game` (`map_app`) : les menus et les annonces de pièces.
        .with_notes(hadron_client::adventure_flow::NotesAssets {
            art: hadron_client::notes_scene::NotesArt::load(rom).expect("Notes"),
            tables: hadron_assets::load_advice_tables(rom).expect("listes de Notes"),
            progress: hadron_assets::notes_progress(rom, &save),
            args: hadron_assets::hero_sheet_args(rom, &save).expect("fiche du héros"),
        })
        .with_items(hadron_client::adventure_flow::ItemsAssets::load(rom).expect("Items"))
        .with_parts(hadron_client::part_get::PartsAssets::load(rom).expect("pièces"))
        .with_battle_data(
            hadron_client::adventure_flow::BattleDataAssets::load(rom, &save).expect("Battle Data"),
        )
        .with_free_battle(
            shared.clone(),
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .with_game(block)
        .with_map_music(hadron_assets::map_music(rom, map as u32).expect("musique"))
        .with_maps(shared);
    Some(flow)
}

/// e1 : l'écran du nom joué dans la boucle (chaque tour dessiné comme l'écran seul), puis la
/// carte du jour 1 montée comme le départ confirmé en c1.
#[test]
#[ignore = "juge de la partie e (≈ 5 s)"]
fn story_opens_the_name_entry_then_day_one() {
    name_entry_then_day_one(0);
}

/// Témoin : les touches lues une image plus tard, l'écran du nom diffère.
#[test]
#[ignore = "témoin de la partie e (≈ 5 s)"]
#[should_panic(expected = "l'écran du nom")]
fn a_shifted_pad_breaks_the_name_entry() {
    if rom().is_none() || trace(PROBE).is_none() {
        panic!("l'écran du nom (ROM ou relevé absents : témoin sans objet)");
    }
    name_entry_then_day_one(1);
}

/// Le juge de e1, les touches lues `shift` images plus tard.
fn name_entry_then_day_one(shift: i64) {
    let Some(mut flow) = new_game_flow() else {
        return;
    };
    if play_name_entry(&mut flow, shift).is_none() {
        return;
    }
    check_day_one_start(&flow);
}

/// La graine du départ du jour 1 relevée (ligne `D` de la sonde de l'écran du nom).
fn day_one_seed(probe: &str) -> u32 {
    probe
        .lines()
        .find(|l| l.starts_with("D;"))
        .and_then(|l| l.split(';').nth(2))
        .map(|v| u32::from_str_radix(v, 16).expect("générateur"))
        .expect("ligne D")
}

/// L'écran du nom joué dans la boucle depuis Story, chaque tour comparé à l'écran seul ; la
/// boucle finit sur la carte du jour 1. `None` sans relevé.
fn play_name_entry(flow: &mut Adventure, shift: i64) -> Option<()> {
    let (Some(probe), Some(keys)) = (trace(PROBE), trace(KEYS)) else {
        eprintln!("relevés de l'écran du nom absents : test ignoré.");
        return None;
    };
    let keys = read_keys(&keys);
    flow.new_game_seed = Some(day_one_seed(&probe));
    let reference = crate::name_entry_frames::replay().expect("écran seul");
    let tours: Vec<(i64, u16)> = probe
        .lines()
        .filter(|l| l.starts_with("R;"))
        .map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (
                f[1].parse().expect("image"),
                f[13].parse().expect("images du tour"),
            )
        })
        .collect();
    // Story choisi (l'écran-titre, déjà jugé, a effacé les logos du démarrage) : la boucle
    // passe à l'écran du nom ; le premier tour lit les touches de son image + 1, chaque tour
    // celles du tour suivant à sa fin.
    flow.logos = None;
    flow.step = Step::NameEntryStart;
    flow.map
        .field
        .pad
        .read(keys_at(&keys, tours[0].0 + 1 + shift).0, 1);
    let mut compared = 0;
    for (k, &(_, frames)) in tours.iter().enumerate() {
        let next = tours.get(k + 1).map_or(tours[k].0 + 2, |t| t.0 + 1) + shift;
        flow.tour(keys_at(&keys, next).0, frames);
        crate::sound_judge::hear(&flow.sounds);
        if k + 1 < tours.len() {
            assert!(
                flow.screens() == reference[k].screens,
                "tour {k} (image {}) : l'écran du nom",
                tours[k].0
            );
            compared += 1;
        }
    }
    eprintln!("écran du nom : {compared} tours identiques dans la boucle");
    assert_eq!(flow.step, Step::Map, "la carte après le nom");
    Some(())
}

/// La carte du jour 1 de la boucle, comme le départ confirmé en c1 (`new_game_map`, même
/// générateur).
fn check_day_one_start(flow: &Adventure) {
    let rom = rom().expect("ROM");
    let seed = flow.new_game_seed.expect("graine");
    let save = hadron_assets::complete_save(
        rom,
        Save {
            system: None,
            game: None,
            records: None,
            broken: false,
        },
    )
    .expect("partie neuve");
    let mut block = save.game.expect("bloc").to_bytes();
    let mine = developer_name(rom).expect("rom/cra-usa.sav");
    let start = hadron_assets::new_game_map(rom, &mut block, &mine, Rand::from_seed(seed))
        .expect("départ du jour 1");
    let (ours, game) = (&flow.map.field, &start.field);
    assert_eq!(flow.map.player_name(), mine, "le nom saisi");
    assert_eq!(ours.map, game.map, "la carte");
    assert_eq!(ours.state, game.state, "l'état du directeur");
    assert_eq!(ours.rand.state(), game.rand.state(), "le générateur");
    assert_eq!(
        (ours.camera.x, ours.camera.y),
        (game.camera.x, game.camera.y),
        "la caméra"
    );
    let vars = |b: &[u8]| hadron_assets::game_vars(b);
    assert_eq!(
        vars(&flow.game.as_ref().expect("partie").0),
        vars(&block),
        "les variables du jour 1"
    );
}

/// 13.6 : le rêve au large : l'écran du haut seul dès son premier tour et jusqu'à la carte, ses
/// touches sur une ligne (maquette R2). Témoin : l'écran du bas de la DS choisi, les deux écrans.
#[test]
#[ignore = "≈ 10 s"]
fn the_dream_has_its_wide_hud() {
    use hadron_client::hud_wide::{HudArt, HudPainter, HudStyle};
    let Some(mut flow) = new_game_flow() else {
        return;
    };
    if play_name_entry(&mut flow, 0).is_none() {
        return;
    }
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    let art = HudArt::load(rom().expect("ROM")).expect("images");
    let single = |flow: &Adventure, style: HudStyle| {
        let settings = hadron_client::enhancements::Enhancements {
            hud: style,
            ..flow.enhancements.clone()
        };
        let v = flow.hud().expect("le HUD du rêve");
        assert!(!v.board && v.keys.len() == 6, "{:?}", v.keys);
        let frame = HudPainter::default().frame(&settings, &v, &art, 0);
        frame.is_some_and(|f| f.single_screen && !f.band)
    };
    let mut fought = 0;
    for k in 0..3000 {
        let before = flow.step;
        flow.tour(if k % 8 == 0 { 1 } else { 0 }, flow.frames_per_tour());
        if flow.step == Step::FreeBattle {
            fought += 1;
            for style in HudStyle::ALL {
                if fought % 50 == 1 || style == HudStyle::Plates {
                    assert!(single(&flow, style), "tour {fought}, {style:?}");
                }
            }
        } else if before == Step::FreeBattle {
            break;
        }
    }
    assert!(fought > 500, "le rêve entier : {fought} tours");
}

/// e2 : chaque film de l'histoire joué dans la boucle (le stylet du film des touches), dessiné
/// comme le juge des films (d4) ; fini, la boucle reprend la carte.
#[test]
#[ignore = "juge de la partie e (≈ 3 s)"]
fn story_movies_play_in_the_loop() {
    use crate::assets_common::movie_log::{read, read_touch, touch_at};
    let Some(mut flow) = new_game_flow() else {
        return;
    };
    let Some(keys) = trace(KEYS) else {
        eprintln!("film des touches absent : test ignoré.");
        return;
    };
    flow = flow.with_story_movies(
        hadron_client::adventure_flow::StoryMovies::load(rom().expect("ROM")).expect("films"),
    );
    let touches = read_touch(&keys);
    for (dir, state) in [("f0", 0xD), ("f2", 0xF)] {
        let (Some(reference), Some((start, _, _, tours, _))) =
            (crate::day1_movie_frames::replay(dir), read(dir))
        else {
            eprintln!("relevé du film {dir} absent : test ignoré.");
            return;
        };
        flow.step = flow.start_story_movie(state);
        assert_eq!(flow.step, Step::Movie, "le film de l'état {state:#X}");
        for (k, game) in tours.iter().enumerate() {
            let touch = touch_at(&touches, start + game.image);
            flow.touching = touch.is_some();
            if let Some(at) = touch {
                flow.touch_at = at;
            }
            flow.tour(0, 4);
            assert!(flow.screens() == reference[k].1, "film {dir}, tour {k}");
        }
        // Le carnet s'arrête au dernier tour dessiné ; suit le fondu de sortie.
        let mut extra = 0;
        while flow.step == Step::Movie && extra < 64 {
            flow.tour(0, 4);
            extra += 1;
        }
        assert_eq!(
            flow.step,
            Step::MapReturn,
            "la carte reprise après le film {dir}"
        );
        eprintln!(
            "film {dir} : {} tours identiques dans la boucle, fin {extra} tour(s) après",
            tours.len()
        );
        flow.tour(0, 2);
        assert_eq!(flow.step, Step::Map, "la carte");
    }
}

/// Les combats du jour 1, dans l'ordre de la journée (leurs relevés, faits sur le même film).
fn day_fights() -> [crate::day1_fight_frames::StoryFight; 6] {
    use crate::day1_fight_frames::{DREAM, battle};
    [
        DREAM,
        battle("traces/story/day1/fights/w24000/out/", "cmd001"),
        battle("traces/story/day1/fights/w33000/out/", "cmd002"),
        battle("traces/story/day1/fights/w38000/out/", "cmd004"),
        battle("traces/story/day1/fights/w42000/out/", "cmd005"),
        battle("traces/story/day1/fights/w47000/out/", "cmd006"),
    ]
}

/// e4 : le jour 1 entier dans une seule boucle du client, depuis Story : l'écran du nom, puis
/// chaque tour de la carte du relevé (l'état du directeur et le générateur comparés à la tête du
/// tour suivant), les combats joués par la boucle (leur juge, logique et images) et les films.
/// `HADRON_UNTIL=<image>` arrête le rejeu après cette image.
#[test]
#[ignore = "juge de la partie e (le jour entier)"]
fn the_whole_day_one_plays_in_one_loop() {
    whole_day_one(false);
}

/// Le même jour en 16:9 (13.6) : la même logique, et pas un tour sur les deux écrans de la DS. Le
/// juge des écrans oubliés (l'objet reçu l'était jusqu'au 2026-12-21).
#[test]
#[ignore = "juge du 16:9 (le jour entier)"]
fn day_one_never_falls_back_to_the_ds_screens() {
    whole_day_one(true);
}

/// Le jour 1 rejoué ; `wide` : en 16:9, sans comparer les images.
fn whole_day_one(wide: bool) {
    use crate::assets_common::movie_log::{read, read_touch, touch_at};
    use crate::day1_map_frames::tours;
    let Some(mut flow) = new_game_flow() else {
        return;
    };
    let (Some(film), Some(keys_text)) =
        (trace("traces/story/day1/releve/map_film.log"), trace(KEYS))
    else {
        eprintln!("relevé du jour 1 absent : test ignoré.");
        return;
    };
    flow = flow.with_story_movies(
        hadron_client::adventure_flow::StoryMovies::load(rom().expect("ROM")).expect("films"),
    );
    // L'écran-titre (jugé ailleurs) a déjà ouvert le son.
    flow = flow.already_started();
    // La seule amélioration PC allumée dans un juge (ADR-0015) : les sauvegardes automatiques.
    // Ce juge prouve ainsi qu'allumées, elles ne changent rien au jeu (chaque tour comparé).
    flow.enhancements.autosave = true;
    let mut bare: Vec<(i64, String)> = Vec::new();
    crate::sound_judge::start_hearing();
    if play_name_entry(&mut flow, 0).is_none() {
        return;
    }
    check_day_one_start(&flow);
    // (L'écran du nom et le départ, comparés à la console, en 4:3.)
    if wide {
        flow.enhancements.widescreen = true;
        flow.enhancements.resolution = 2;
    }
    let keys = read_keys(&keys_text);
    let touches = read_touch(&keys_text);
    let ts = tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let until: Option<i64> = std::env::var("HADRON_UNTIL")
        .ok()
        .and_then(|v| v.parse().ok());
    let fights = day_fights();
    let (mut fought, mut movies, mut logic) = (0, 0, 0);
    // Les dessins de la carte : (rang du tour du carnet dont la tête suit, empreinte, première
    // image à part, première image selon la durée du tour) ; les tours de chargement n'en font
    // pas (la manette seule).
    let mut drawn: Vec<(usize, u64, Option<u64>, bool)> = Vec::new();
    let mut autosaves: Vec<(String, i64, usize, Vec<u8>)> = Vec::new();
    let mut loading = 0;
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        if until.is_some_and(|u| now.image > u) {
            break;
        }
        let frames = next.tick.unwrap_or(now.since);
        // Comme le juge de la carte : un long tour de l'état 0x24 relit la manette.
        if now.state == 0x24 && (5..=100).contains(&(next.image - now.image)) {
            flow.map.field.pad.read(keys_at(&keys, now.image + 2).0, 1);
        }
        let field = &flow.map.field;
        let is_loading = field.loading().is_some()
            || field.loading_named().is_some()
            || field.loading_day().is_some();
        flow.tour(next.keys, frames);
        if wide {
            let one = flow.hud().is_some()
                || flow.map_hud().is_some()
                || flow.garage_hud().is_some()
                || flow.film_here();
            if !one {
                bare.push((now.image, format!("{:?}", flow.step)));
            }
            if now.image % 8 == 0 {
                let recipes = flow.screens_hd(false).1;
                assert!(
                    recipes.iter().flatten().count() < 2,
                    "image {} : deux écrans pour une seule toile",
                    now.image
                );
            }
        }
        crate::sound_judge::hear(&flow.sounds);
        if let Some((name, block)) = &flow.autosave {
            autosaves.push((name.clone(), now.image, flow.map.field.map, block.clone()));
        }
        match flow.step {
            Step::Map => {
                // Les six tours de chargement ne dessinent pas ; le septième entre et joue.
                loading = if is_loading { loading + 1 } else { 0 };
                if (1..=6).contains(&loading) {
                    n += 1;
                    continue;
                }
                loading = 0;
                if wide {
                    let field = &flow.map.field;
                    let ours = (field.state, field.rand.state());
                    assert_eq!(ours, (next.state, next.rand), "16:9, après le tour {n}");
                    (logic, n) = (logic + 1, n + 1);
                    continue;
                }
                let (top, bottom) = flow.screens_at(false);
                // Diagnostic : nos écrans du tour visible à l'image `HADRON_DUMP` (départ du
                // suivant + 2), dans `target/tmp/day1_flow/`.
                if let Ok(v) = std::env::var("HADRON_DUMP")
                    && v.split(',')
                        .any(|a| a.parse::<i64>().ok() == Some(next.image + 2))
                {
                    let dir = crate::files::repo_root().join("target/tmp/day1_flow");
                    std::fs::create_dir_all(&dir).expect("dossier");
                    image::save_buffer(
                        dir.join(format!("{}.png", next.image + 2)),
                        &[top.as_slice(), &bottom].concat(),
                        256,
                        384,
                        image::ColorType::Rgba8,
                    )
                    .expect("image");
                }
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    crate::fingerprint::fingerprint(&t, &b)
                });
                drawn.push((
                    n + 1,
                    crate::fingerprint::fingerprint(&top, &bottom),
                    first,
                    flow.announcer.first_image_depends_on_timing(),
                ));
            }
            Step::FreeBattleStart => {
                if std::env::var("HADRON_SEED").is_ok() {
                    eprintln!(
                        "GRAINE du combat (boucle) : {:08X}",
                        flow.map.field.rand.state()
                    );
                }
                let f = fights.get(fought).expect("un combat de trop");
                fought += 1;
                let tally = crate::day1_fight_frames::replay(f, 0, Some(&mut flow))
                    .expect("relevé du combat");
                eprintln!(
                    "combat {fought} (image {}) : {} tours de logique identiques, {} images identiques, {} différentes",
                    now.image,
                    tally.logic,
                    tally.same,
                    tally.differ.len()
                );
                assert_eq!(flow.step, Step::Map, "la carte après le combat {fought}");
            }
            Step::Movie => {
                let dir = if flow.movie.as_ref().is_some_and(|m| m.number == 1) {
                    "f0"
                } else {
                    "f2"
                };
                let (start, _, _, movie_tours, _) = read(dir).expect("relevé du film");
                for game in &movie_tours {
                    let touch = touch_at(&touches, start + game.image);
                    flow.touching = touch.is_some();
                    if let Some(at) = touch {
                        flow.touch_at = at;
                    }
                    flow.tour(0, 4);
                    crate::sound_judge::hear(&flow.sounds);
                }
                flow.touching = false;
                let mut extra = 0;
                while flow.step == Step::Movie && extra < 64 {
                    flow.tour(0, 4);
                    crate::sound_judge::hear(&flow.sounds);
                    extra += 1;
                }
                assert_eq!(flow.step, Step::MapReturn, "la carte après le film {dir}");
                flow.tour(next.keys, 2);
                crate::sound_judge::hear(&flow.sounds);
                movies += 1;
                eprintln!("film {dir} (image {}) : joué, la carte reprise", now.image);
            }
            other => panic!(
                "tour {n} (image {}) : étape inattendue {other:?}",
                now.image
            ),
        }
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "après le tour {n} (image {}) : l'état et le générateur de la carte (jeu : tête de \
             l'image {})",
            now.image,
            next.image
        );
        logic += 1;
        n += 1;
    }
    eprintln!("jour 1 : {logic} tours de carte identiques, {fought} combats, {movies} films");
    if wide {
        assert!(
            bare.is_empty(),
            "aux écrans de la DS (image, étape) : {bare:?}"
        );
        return;
    }
    // Les sauvegardes automatiques (amélioration PC, ADR-0015) : deux dans ce film, le dernier
    // tour libre du jour 1 puis le premier du jour 2 ; chaque copie de la partie se relit et
    // reprend à pied, celle du jour 2 sur la carte où elle a été prise. (La partie en mémoire
    // n'en est pas changée : le bloc comparé plus bas à la photo du jeu.)
    if until.is_none() {
        let names: Vec<&str> = autosaves.iter().map(|a| a.0.as_str()).collect();
        assert_eq!(names, ["jour01.fin", "jour02"], "les copies écrites");
        let rom = rom().expect("ROM");
        for (name, image, map, block) in &autosaves {
            let save = Save {
                system: Some(flow.block.clone()),
                game: Some(hadron_formats::GameBlock::from_bytes(block).expect("bloc relu")),
                records: Some(flow.records.clone()),
                broken: false,
            };
            let saved = hadron_assets::read_saved_game(rom, &save).expect("partie relue");
            let again =
                hadron_client::adventure_flow::resumed_map(rom, block, &saved).expect("carte");
            assert_eq!(again.field.state, 0, "{name} : reprise à pied");
            if name == "jour02" {
                assert_eq!(again.field.map, *map, "{name} : la carte reprise");
            }
            eprintln!(
                "sauvegarde automatique {name} : image {image}, jour {}, carte {}, relue",
                hadron_assets::game_day(block),
                again.field.map
            );
        }
    }
    // Le passage au jour 2 : ce que le script `director` donne sans rien montrer (un chiffon de
    // plus, les objets de l'histoire), dans la table des objets de la partie.
    if until.is_none() {
        let end = std::fs::read(
            crate::files::repo_root().join("traces/story/day1/releve/save_game_end.bin"),
        )
        .expect("photo de la fin du jour 1");
        assert_eq!(end[0x5340], 2, "la photo est du jour 2");
        let block = &flow.game.as_ref().expect("partie").0;
        // Tout le bloc hors de l'état rangé de la carte (écrit seulement par une sauvegarde) :
        // l'argent, la classe du nom, les pièces, la saleté, les équipements, les records.
        for (what, range) in [
            ("la partie", 0x14..0x2F24),
            ("le jour", 0x5340..0x5342),
            ("la fiche de joueur", 0x5438..0x56B4),
        ] {
            let differ: Vec<String> = range
                .filter(|&k| block[k] != end[k])
                .map(|k| format!("{k:#X} nous {:02X} jeu {:02X}", block[k], end[k]))
                .collect();
            assert!(differ.is_empty(), "{what} : {differ:?}");
        }
        // Les variables, tenues par la carte en cours.
        let theirs = hadron_assets::game_vars(&end);
        let differ: Vec<_> = (0..256)
            .filter(|&n| flow.map.field.scene.vars[n] != theirs[n])
            .map(|n| (n, flow.map.field.scene.vars[n], theirs[n]))
            .collect();
        assert!(differ.is_empty(), "variables (n°, nous, jeu) : {differ:X?}");
        // La partie sauvée là puis relue : la chambre du jour 2, les mêmes personnages au même
        // endroit, les mêmes portes, les mêmes variables.
        let mut saved = block.clone();
        hadron_assets::store_map_state(&mut saved, &flow.map.field, 0);
        let rom = rom().expect("ROM");
        let table = hadron_assets::map_table(rom).expect("table des cartes");
        let back = hadron_assets::start_field(rom, &table, &saved, "Player").expect("reprise");
        let here = &flow.map.field;
        let who = |f: &hadron_sim::adventure::Field| -> Vec<_> {
            let actors = f.actors.iter();
            actors
                .map(|a| (a.name.clone(), a.x >> 15, a.y >> 15, a.facing, a.present))
                .collect()
        };
        assert_eq!(hadron_assets::game_day(&saved), 2, "le jour sauvé");
        assert_eq!(back.map, here.map, "la carte reprise");
        assert_eq!(who(&back), who(here), "les personnages repris");
        assert_eq!(back.scene.vars, here.scene.vars, "les variables reprises");
        assert_eq!(back.doors.len(), here.doors.len(), "les portes reprises");
    }
    // Le son (relevé `traces/sound_screens/day1`, EXP-073) : les passages (pile, jeux de sons,
    // musiques, arrêts, pas), puis les sons communs, chacun dans l'ordre, depuis la
    // musique de l'écran du nom.
    let mut sound = crate::sound_judge::SoundJudge::default();
    sound.add_unplaced(&crate::sound_judge::heard());
    if let Some(n) = sound.check_passages_since("day1", until.is_some(), NAME_ENTRY_MUSIC) {
        eprintln!("{n} passages du son identiques au jeu, dans l'ordre");
    }
    if until.is_none()
        && let Some(n) = sound.check_common_since("day1", NAME_ENTRY_MUSIC)
    {
        eprintln!("{n} sons communs identiques au jeu, dans l'ordre");
    }
    // Les images de la carte, comme le juge de la carte (d3) : le dessin d'un tour se voit dès
    // le départ du suivant + 2 ; sa dernière image peut montrer la première du tour d'après.
    let game = crate::fingerprint::game_fingerprints(crate::fingerprint::DAY1_FRAMES)
        .expect("empreintes du jour 1");
    let start = |k: usize| crate::day1_map_frames::start(&ts, k);
    let (mut same, mut total, mut bads) = (0, 0, Vec::new());
    for w in drawn.windows(2) {
        let (from, to) = (start(w[0].0) + 2, start(w[1].0) + 2);
        if to - from > 100 || to as usize >= game.len() {
            continue;
        }
        for g in from..to {
            total += 1;
            let expected = match w[1].2 {
                Some(first) if g == to - 1 && to - from > 1 => first,
                _ => w[0].1,
            };
            let lagging = w[1].3 && g == to - 1 && game[g as usize] == w[0].1;
            if game[g as usize] == expected || lagging {
                same += 1;
            } else if bads.len() < 30 {
                bads.push(g);
            }
        }
    }
    eprintln!("carte : {same} images identiques sur {total} ; premiers écarts {bads:?}");
    assert!(
        total > 40_000,
        "trop peu d'images de la carte comparées : {total}"
    );
    assert_eq!(
        same, total,
        "la carte du jour 1 diffère du jeu dans la boucle"
    );
}
