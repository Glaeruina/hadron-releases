//! Le film de Battle Data d'un bout à l'autre dans une seule boucle (EXP-067, Battle Data,
//! partie e) : l'aiguilleur du client (`Adventure`) joue la carte, Battle Data, la carte,
//! Battle Data, la carte, avec les touches que le jeu a lues. Les deux carnets du même film (la
//! carte : `traces/menus/battle_map/map_film.log`, `map_film.lua` sur `battle_data.keys` ;
//! Battle Data : `traces/menus/battle/battle.log`) disent, à chaque tour, quelle scène joue, la
//! manette, et pour la carte le joueur et le générateur, pour Battle Data l'écran, sa liste,
//! l'onglet et la fiche.
//!
//! Puis, après chaque tour de Battle Data, ses deux images (`Adventure::screens_at`) contre les
//! captures du jeu, choisies par les règles mesurées en partie d2d (la 2D d'un tour à sa fin
//! d'image + 2, la 3D à la prise d'effet de son échange + 2, d'après la ligne de balayage
//! relevée : `traces/menus/battle_swap/battle.log`). La séance ne connaît pas la ligne de
//! balayage : elle montre la 3D d'un tour une image avant sa 2D (l'échange avant la ligne 192) ;
//! les captures qu'elle ne peut pas montrer sont comptées à part, et les écarts dans la fenêtre
//! d'un tour lent (non imités, d2d) aussi.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, BattleDataAssets, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::battle_data_replay::FILMS;
use crate::files::{repo_root, rom, trace};
use crate::items_replay::{LoggedTour, sessions};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

const MAP_FILM: &str = "traces/menus/battle_map/map_film.log";
const GAME_BLOCK: &str = "traces/menus/battle_map/save_game.bin";
const SWAPS: &str = "traces/menus/battle_swap/battle.log";

/// La prise d'effet de l'échange de chaque tour, par image du tour (`T`) : l'image du premier
/// échange (`W`) qui suit, + 1 s'il tombe après la ligne 192.
fn latches(text: &str) -> std::collections::HashMap<i64, i64> {
    let mut out = std::collections::HashMap::new();
    let mut waiting = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => waiting = Some(f[1].parse::<i64>().unwrap()),
            "W" => {
                if let Some(tour) = waiting.take() {
                    let (image, line): (i64, i64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                    out.insert(tour, image + i64::from(line >= 192));
                }
            }
            _ => {}
        }
    }
    out
}

/// Les deux écrans d'une image (RGBA, 256 × 192) : le haut, puis le bas.
type Screens = (Vec<u8>, Vec<u8>);

/// L'écran, la liste, l'onglet et la fiche, dans l'ordre de la ligne `T` du carnet (l'état de
/// la scène et `FramesSinceLastTick` mis à part).
fn battle_line(flow: &Adventure) -> Vec<i64> {
    let s = &flow
        .battle
        .as_ref()
        .expect("Battle Data ouvert")
        .scene
        .screen;
    let l = &s.list;
    vec![
        i64::from(s.exit_code),
        i64::from(s.selected),
        i64::from(l.count),
        i64::from(l.visible),
        i64::from(l.cursor),
        i64::from(l.top),
        i64::from(l.held_tours),
        6,
        s.tab as i64,
        s.sheet as i64,
    ]
}

#[test]
#[ignore = "lent (≈ 62 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_battle_data_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let (Some(map_text), Some(battle_text)) =
        (trace(MAP_FILM), trace(format!("{}/battle.log", FILMS[0])))
    else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let Ok(game) = std::fs::read(repo_root().join(GAME_BLOCK)) else {
        eprintln!("{GAME_BLOCK} absent : test ignoré.");
        return;
    };
    let (_, battle_sessions) = sessions(&battle_text);
    // Les fenêtres des tours lents (plus de 2 images), comme en d2d : de la fin d'image du tour
    // d'avant à la sienne + 2.
    let slow_windows: Vec<(i64, i64)> = battle_sessions
        .iter()
        .flat_map(|s| {
            let ends: Vec<i64> = std::iter::once(s.setup_end)
                .chain(s.tours.iter().map(|t| t.frame_end))
                .collect();
            ends.windows(2)
                .filter(|w| w[1] - w[0] > 2)
                .map(|w| (w[0], w[1] + 2))
                .collect::<Vec<_>>()
        })
        .collect();
    let Some(swaps) = trace(SWAPS) else { return };
    let latch = latches(&swaps);
    // La prise d'effet de l'échange du tour qui suit chaque tour (par image du tour).
    let next_latch: std::collections::HashMap<i64, i64> = battle_sessions
        .iter()
        .flat_map(|s| {
            s.tours
                .windows(2)
                .filter_map(|w| Some((w[0].image, *latch.get(&w[1].image)?)))
                .collect::<Vec<_>>()
        })
        .collect();
    let in_slow = |frame: i64| slow_windows.iter().any(|&(a, b)| frame > a && frame <= b);

    // Les tours des deux scènes, rangés par image ; pour Battle Data, son tour relevé.
    let mut events: Vec<(Event, Option<&LoggedTour>)> = map_events(&map_text)
        .into_iter()
        .map(|e| (e, None))
        .collect();
    for session in &battle_sessions {
        for t in &session.tours {
            let mut line = t.t[..8].to_vec();
            line.extend_from_slice(&t.t[10..12]);
            events.push((
                Event {
                    image: t.image,
                    system: true,
                    keys: t.pad[3],
                    frames: u16::try_from(t.t[9]).expect("images"),
                    pad: pad_of(&t.pad),
                    line,
                },
                Some(t),
            ));
        }
    }
    events.sort_by_key(|(e, _)| e.image);

    let block = save.system.clone().expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let battle = BattleDataAssets::load(rom, &save).expect("Battle Data");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_battle_data(battle)
        .with_game(game)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let images: Vec<i64> = events.iter().map(|(e, _)| e.image).collect();
    let mut sound = SoundJudge::default();

    let captures = repo_root().join(FILMS[0]);
    let shot = |frame: i64| -> Option<Vec<u8>> {
        Some(
            image::open(captures.join(format!("{frame:05}.png")))
                .ok()?
                .to_rgba8()
                .into_raw(),
        )
    };
    let (mut same, mut differ, mut slow_differ, mut skipped) = (0, Vec::new(), 0, 0);
    let mut compare = |frame: i64, (top, bottom): &Screens| {
        let slow = in_slow(frame);
        let Some(shot) = shot(frame) else { return };
        if top[..] == shot[..256 * 192 * 4] && bottom[..] == shot[256 * 192 * 4..] {
            same += 1;
        } else if slow {
            slow_differ += 1;
        } else {
            differ.push(frame);
        }
    };
    // La seconde image du tour d'avant, sa fin d'image et la prise d'effet de son échange.
    let mut previous: Option<(Screens, i64, i64)> = None;

    let (mut checked, mut passages) = (0, Vec::new());
    for (k, (e, tour)) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            sound.add_before(&images, k, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if flow.step == Step::BattleStart {
            passages.push((flow.step, e.image));
        }
        let at = format!(
            "tour de l'image {} ({})",
            e.image,
            if e.system { "Battle Data" } else { "carte" }
        );
        assert_eq!(
            matches!(flow.step, Step::BattleStart | Step::Battle),
            e.system,
            "{at} : la scène qui joue"
        );
        let pad = &flow.map.field.pad;
        if e.system {
            let keys = |p: &Pad| (p.pressed, p.released, p.held);
            assert_eq!(keys(pad), keys(&e.pad), "{at} : touches");
        } else {
            assert_eq!(*pad, e.pad, "{at} : manette");
            assert_eq!(our_line(&flow), e.line, "{at} : état");
        }
        let next_keys = events.get(k + 1).map_or(0, |(n, _)| n.keys);
        flow.tour(next_keys, e.frames);
        sound.add_at(&images, k, e.system, &mut flow);
        if let Some(t) = tour {
            assert_eq!(battle_line(&flow), e.line, "{at} : écran");
            // Les captures dont la 2D est celle du tour d'avant : la 3D de ce tour si son
            // échange a pris effet au plus tard à N − 2 (la première image de ce tour), sinon
            // celle du tour d'avant (sa seconde image) si la sienne a pris effet.
            let session = flow.battle.as_ref().expect("Battle Data ouvert");
            let current = (session.images(true), session.images(false));
            let now = latch.get(&t.image).copied().unwrap_or(t.image);
            let after = next_latch.get(&t.image).copied().unwrap_or(i64::MAX);
            if let Some((prev_second, prev_end, prev_latch)) = previous.take() {
                for frame in prev_end + 2..t.frame_end + 2 {
                    if after <= frame - 2 {
                        // Deux échanges dans la même image : la capture montre déjà la 3D du
                        // tour suivant.
                        skipped += 1;
                    } else if now <= frame - 2 {
                        compare(frame, &current.0);
                    } else if prev_latch <= frame - 2 {
                        compare(frame, &prev_second);
                    } else {
                        skipped += 1;
                    }
                }
            }
            previous = Some((current.1, t.frame_end, now));
            let session_of = battle_sessions
                .iter()
                .find(|s| s.tours.last().is_some_and(|x| x.image == t.image));
            if let Some(s) = session_of {
                let (second, end, _) = previous.take().expect("dessin");
                for frame in end + 2..=s.exit {
                    compare(frame, &second);
                }
            }
        }
        checked += 1;
    }
    eprintln!("{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?}");
    if let Some(n) = sound.check("battle_data", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    assert_eq!(passages.len(), 4, "deux allers et deux retours");
    eprintln!(
        "captures de Battle Data : {same} identiques, {slow_differ} différentes dans la fenêtre \
         d'un tour lent (non imité), {skipped} que la séance ne montre pas (échange après la \
         ligne 192, ou deux échanges dans une image), {} différentes ailleurs {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(same > 1500, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures de Battle Data différentes");
}

/// Battle Data et Notes relus à chaque ouverture (M6-c0, lot b) : une pièce gagnée depuis le
/// lancement a sa ligne, un combat compté change la fiche, le jour et le nom sont ceux de la
/// partie en mémoire, pas ceux du lancement.
#[test]
fn the_screens_read_the_game_as_it_is_now() {
    let Some(mut flow) = crate::day1_flow::new_game_flow() else {
        return;
    };
    let rom = crate::files::rom().expect("ROM");
    let open = |flow: &mut Adventure, step: Step| {
        flow.step = step;
        flow.tour(0, 2);
    };
    open(&mut flow, Step::BattleStart);
    let guns = |flow: &Adventure| {
        let content = &flow.battle.as_ref().expect("Battle Data").scene.content;
        (content.rows[1].len(), content.records[0].wins())
    };
    assert_eq!(
        guns(&flow),
        (1, 0),
        "une partie neuve : gun001, aucun combat"
    );
    flow.battle = None;
    let (block, _) = flow.game.as_mut().expect("partie");
    assert!(hadron_assets::give_part(rom, block, 8, "gun002", 1));
    block[0x5438 + 2] = 3;
    hadron_assets::set_game_day(block, 12);
    flow.map.field.scene.vars[0x38] = 5;
    flow.block.player_name[..5].copy_from_slice(b"Robo\0");
    open(&mut flow, Step::BattleStart);
    assert_eq!(guns(&flow), (2, 3), "le gun gagné, les trois victoires");
    flow.battle = None;
    open(&mut flow, Step::NotesStart);
    let notes = &flow.notes.as_ref().expect("Notes").scene;
    assert_eq!(
        (notes.screen.progress.day, notes.screen.progress.var_38),
        (12, 5)
    );
    assert_eq!(notes.args[0], "Robo");
}

/// 13.6 : Battle Data au large par la boucle du client : la liste sur l'image élargie, la souris
/// (un onglet, une ligne), R, la sortie vers la carte. Témoin : le réglage éteint, les deux écrans
/// de la DS et une souris sans effet.
#[test]
fn battle_data_has_its_wide_hud() {
    use hadron_client::garage_hud::RecordsValues;
    use hadron_sim::adventure::keys;
    use hadron_sim::garage::Pick;
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    hadron_client::hd::set_wanted(true);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_battle_data(BattleDataAssets::load(rom, &save).expect("Battle Data"))
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.step = Step::BattleStart;
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        flow.garage_pick = pick;
        for k in 0..n {
            flow.tour(if k == 0 { key } else { 0 }, 2);
        }
    };
    let records = |flow: &Adventure| -> Option<RecordsValues> { flow.garage_hud()?.records };
    let wide = |flow: &Adventure| {
        let (_, [top, _]) = flow.screens_hd(false);
        top.is_some_and(|recipe| recipe.back_wide.is_some())
    };
    tours(&mut flow, 0, None, 80);
    let shown = records(&flow).expect("Battle Data");
    assert!(shown.tab == 0 && shown.line == 0 && !shown.rows.is_empty());
    assert!(wide(&flow), "la vitrine sur toute la largeur");
    flow.enhancements.ds_screens = [WidePart::BattleData].into();
    tours(&mut flow, 0, Some(Pick::Entry(1)), 60);
    assert!(records(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let place = |flow: &Adventure| {
        let v = records(flow).expect("Battle Data");
        (v.tab, v.line)
    };
    assert_eq!(place(&flow), (0, 0), "la souris sans effet, réglage éteint");
    tours(&mut flow, 0, Some(Pick::Entry(1)), 60);
    tours(&mut flow, 0, Some(Pick::Line(1)), 60);
    assert_eq!(place(&flow), (1, 1));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    let sheet = records(&flow).expect("Battle Data").sheet;
    tours(&mut flow, keys::R, None, 5);
    let shown = records(&flow).expect("Battle Data");
    assert!(shown.sheet != sheet && shown.line == 1, "R garde la ligne");
    tours(&mut flow, keys::B, None, 60);
    assert!(
        flow.battle.is_none() && records(&flow).is_none(),
        "la carte"
    );
}
