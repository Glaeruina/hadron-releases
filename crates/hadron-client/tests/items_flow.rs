//! Le film d'Items d'un bout à l'autre dans une seule boucle (EXP-067, Items, partie e) :
//! l'aiguilleur du client (`Adventure`) joue la carte, Items, la carte, Items, la carte, avec les
//! touches que le jeu a lues. Les deux carnets du même film (la carte :
//! `traces/menus/items_map/map_film.log`, `map_film.lua` sur `items.keys` ; Items :
//! `traces/menus/items/items.log`) disent, à chaque tour, quelle scène joue, la manette, et pour
//! la carte le joueur et le générateur, pour Items l'écran et sa liste.
//!
//! Puis, après chaque tour d'Items, ses deux images (`Adventure::screens_at`) contre les
//! captures du jeu : la première contre l'image où le nouvel objet se montre déjà, la seconde
//! contre les images où la 2D du tour se montre (les règles de d2d).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, ItemsAssets, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::files::{repo_root, rom, trace};
use crate::items_replay::{FILMS, LoggedTour, film};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

const MAP_FILM: &str = "traces/menus/items_map/map_film.log";
const GAME_BLOCK: &str = "traces/menus/items_map/save_game.bin";

/// Les deux écrans d'une image (RGBA, 256 × 192) : le haut, puis le bas.
type Screens = (Vec<u8>, Vec<u8>);

/// L'écran et la liste dans l'ordre de la ligne `T` du carnet d'Items.
fn items_line(flow: &Adventure) -> Vec<i64> {
    let session = flow.items.as_ref().expect("Items ouvert");
    let s = &session.scene.screen;
    let l = &s.list;
    vec![
        if s.leaving { -1 } else { 2 },
        i64::from(s.selected),
        i64::from(l.count),
        i64::from(l.visible),
        i64::from(l.cursor),
        i64::from(l.top),
        i64::from(l.held_tours),
        6,
        if session.scene.item.free_cam { 10 } else { 9 },
    ]
}

#[test]
#[ignore = "lent (≈ 24 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_items_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let Some(map_text) = trace(MAP_FILM) else {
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
    let Some(items_film) = film(rom, FILMS[0]) else {
        return;
    };

    // Les tours des deux scènes, rangés par image ; pour Items, son tour relevé.
    let mut events: Vec<(Event, Option<&LoggedTour>, bool)> = map_events(&map_text)
        .into_iter()
        .map(|e| (e, None, false))
        .collect();
    for session in &items_film.sessions {
        let mut before = session.setup_end;
        for t in &session.tours {
            // Le stylet que lit ce tour : celui de l'image qui suit la fin du tour d'avant.
            let touch = items_film.touches.contains(&(before + 1));
            before = t.frame_end;
            events.push((
                Event {
                    image: t.image,
                    system: true,
                    keys: t.pad[3],
                    frames: u16::try_from(t.t[9]).expect("images"),
                    pad: pad_of(&t.pad),
                    line: t.t[..9].to_vec(),
                },
                Some(t),
                touch,
            ));
        }
    }
    events.sort_by_key(|(e, _, _)| e.image);

    let block = save.system.clone().expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let items = ItemsAssets::load(rom).expect("Items");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_items(items)
        .with_game(game)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let images: Vec<i64> = events.iter().map(|(e, _, _)| e.image).collect();
    let mut sound = SoundJudge::default();

    // Les captures d'Items et nos images : (image du film, première image ou non).
    let captures = repo_root().join(FILMS[0]);
    let shot = |frame: i64| -> Option<Vec<u8>> {
        Some(
            image::open(captures.join(format!("{frame:05}.png")))
                .ok()?
                .to_rgba8()
                .into_raw(),
        )
    };
    let (mut same, mut differ) = (0, Vec::new());
    let mut compare = |frame: i64, (top, bottom): &Screens| {
        let Some(shot) = shot(frame) else { return };
        if top[..] == shot[..256 * 192 * 4] && bottom[..] == shot[256 * 192 * 4..] {
            same += 1;
        } else {
            differ.push(frame);
        }
    };
    // La seconde image du tour d'avant, et sa fin d'image (au départ d'une séance : la mise en
    // place, que l'aiguilleur fait avec le premier tour ; ses images ne sont pas jugées ici).
    let mut previous: Option<(Screens, i64)> = None;

    let (mut checked, mut passages) = (0, Vec::new());
    for (k, (e, tour, touch)) in events.iter().enumerate() {
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            sound.add_before(&images, k, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if flow.step == Step::ItemsStart {
            passages.push((flow.step, e.image));
        }
        let at = format!(
            "tour de l'image {} ({})",
            e.image,
            if e.system { "Items" } else { "carte" }
        );
        assert_eq!(
            matches!(flow.step, Step::ItemsStart | Step::Items),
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
        flow.touching = *touch;
        let next_keys = events.get(k + 1).map_or(0, |(n, _, _)| n.keys);
        flow.tour(next_keys, e.frames);
        sound.add_at(&images, k, e.system, &mut flow);
        if let Some(t) = tour {
            // La caméra libre se lit dans l'état de la scène noté au même tour.
            assert_eq!(items_line(&flow), e.line, "{at} : écran");
            // Partie e : les captures dont la 2D est celle du tour d'avant (k = j − 1) sont
            // maintenant décidées (règles de d2d) : l'objet de ce tour s'il en dessine un et
            // que son échange est passé au plus tard à N − 3 (la première image de ce tour),
            // sinon la seconde image du tour d'avant.
            let session = flow.items.as_ref().expect("Items ouvert");
            let current = (
                session.images(true),
                session.images(false),
                t.image,
                session.has_object(),
            );
            if let Some((prev_second, prev_end)) = previous.take() {
                for frame in prev_end + 2..t.frame_end + 2 {
                    let ahead = current.3 && current.2 <= frame - 3;
                    compare(frame, if ahead { &current.0 } else { &prev_second });
                }
            }
            previous = Some((current.1, t.frame_end));
            // Le dernier tour d'une séance : sa seconde image jusqu'à la sortie.
            let session_of = items_film
                .sessions
                .iter()
                .find(|s| s.tours.last().is_some_and(|x| x.image == t.image));
            if let Some(s) = session_of {
                let (second, end) = previous.take().expect("dessin");
                for frame in end + 2..=s.exit {
                    compare(frame, &second);
                }
            }
        }
        checked += 1;
    }
    eprintln!("{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?}");
    if let Some(n) = sound.check("items", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    assert_eq!(passages.len(), 4, "deux allers et deux retours");
    eprintln!(
        "captures d'Items : {same} identiques, {} différentes {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(same > 1500, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures d'Items différentes");
}

/// 13.6 : Items au large par la boucle du client : la collection sur l'image élargie, la souris, la
/// caméra libre au clic sur l'objet, B deux fois jusqu'à la carte. Témoin : le réglage éteint, les
/// deux écrans de la DS et une souris sans effet.
#[test]
fn the_items_screen_has_its_wide_hud() {
    use hadron_client::garage_hud::ItemsValues;
    use hadron_sim::adventure::keys;
    use hadron_sim::garage::Pick;
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_items(ItemsAssets::load(rom).expect("Items"))
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.step = Step::ItemsStart;
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        flow.garage_pick = pick;
        for k in 0..n {
            flow.tour(if k == 0 { key } else { 0 }, 2);
        }
    };
    let items = |flow: &Adventure| -> Option<ItemsValues> { flow.garage_hud()?.items };
    hadron_client::hd::set_wanted(true);
    let wide = |flow: &Adventure| {
        let (_, [top, _]) = flow.screens_hd(false);
        top.is_some_and(|recipe| recipe.back_wide.is_some())
    };
    tours(&mut flow, 0, None, 60);
    let shown = items(&flow).expect("la collection");
    assert!(shown.files.len() > 4 && shown.line == 0, "{shown:?}");
    assert!(wide(&flow), "le décor sur toute la largeur");
    flow.enhancements.ds_screens = [WidePart::Items].into();
    tours(&mut flow, 0, Some(Pick::Line(3)), 12);
    assert!(items(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let line = |flow: &Adventure| items(flow).expect("la collection").line;
    assert_eq!(line(&flow), 0, "la souris sans effet, réglage éteint");
    tours(&mut flow, 0, Some(Pick::Line(3)), 12);
    assert_eq!(line(&flow), 3);
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    // Le stylet sur l'objet : la caméra libre, les cadres partis.
    flow.touching = true;
    tours(&mut flow, 0, None, 1);
    flow.touching = false;
    tours(&mut flow, 0, None, 12);
    assert_eq!(items(&flow).expect("Items").free, 1.0);
    tours(&mut flow, keys::B, None, 20);
    let shown = items(&flow).expect("B ramène à la collection");
    assert_eq!((shown.free, shown.line, flow.step), (0.0, 3, Step::Items));
    tours(&mut flow, keys::B, None, 60);
    assert!(flow.items.is_none() && items(&flow).is_none(), "la carte");
}

/// Fabrique la sauvegarde d'essai d'Items et de Battle Data `out/essai-items.sav` (jamais
/// versionnée) : une copie de `out/essai-after21.sav` (l'après-jeu) avec les 24 objets qui ont un
/// nom, toutes les pièces et toutes les arènes, sur la carte.
#[test]
#[ignore = "fabrique la sauvegarde d'essai du développeur"]
fn make_the_items_trial_save() {
    let Some(rom) = rom() else { return };
    let out = repo_root().join("out");
    let Ok(mut chip) = std::fs::read(out.join("essai-after21.sav")) else {
        eprintln!("out/essai-after21.sav absent : rien de fabriqué.");
        return;
    };
    let save = hadron_formats::read_save(&chip).expect("sauvegarde");
    let mut block = save.game.as_ref().expect("partie").to_bytes();
    let rows = hadron_assets::item_rows(rom, &[0x0F; 30]).expect("catalogue");
    let named: Vec<_> = rows.iter().filter(|r| !r.name.is_empty()).collect();
    assert_eq!(named.len(), 24);
    for row in named {
        // Vu et possédé (`ITEM_FLAGS`).
        block[0xA5 + row.line] |= 3;
    }
    let all = hadron_client::battle_data_scene::AllParts::load(rom).expect("pièces");
    for (rows, genre) in all.rows.iter().zip(hadron_sim::parts_viewer::TAB_GENRES) {
        for row in rows {
            hadron_assets::give_part(rom, &mut block, genre, &row.file, 1);
        }
    }
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block).expect("bloc");
    std::fs::write(out.join("essai-items.sav"), &chip).expect("écriture");
    let read = hadron_formats::read_save(&chip).expect("sauvegarde relue");
    let game = read.game.expect("partie");
    assert_eq!(game.to_bytes()[0xA5..0xC3], block[0xA5..0xC3]);
    let owned = hadron_client::battle_data_scene::owned_rows(rom, &game).expect("lignes");
    assert!(owned == all.rows, "{:?}", owned.each_ref().map(Vec::len));
}
