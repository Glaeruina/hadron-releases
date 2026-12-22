//! Le film de System d'un bout à l'autre dans une seule boucle (EXP-067, System, partie e4b) :
//! l'aiguilleur du client (`hadron_client::adventure_flow::Adventure`) joue la carte, System,
//! la carte, System, la carte, avec les touches que le jeu a lues ; les deux carnets du même
//! film (la carte : `traces/menus/system_map/map_film.log` ; System :
//! `traces/menus/system_tours/system_film.log`) disent, au début de chaque tour, ce que nous
//! devons montrer : quelle scène joue, la manette, et pour la carte le joueur et le générateur,
//! pour System l'écran (ses réglages lus dans le bloc système au départ de chaque séance).
//!
//! Le dessin de chaque scène est jugé ailleurs (`system_top.rs`, `system_bottom.rs`,
//! `system_map_frames.rs`) ; ici, les passages de l'une à l'autre et ce qu'elles se passent (la
//! manette, le bloc système). À la fin, le bloc enregistré est celui du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::assets_common::{SYSTEM_TOURS_LOG, system_sessions};
use crate::files::{repo_root, rom, trace};
use crate::sound_judge::SoundJudge;

const MAP_FILM: &str = "traces/menus/system_map/map_film.log";

/// Un tour du jeu, de l'une ou l'autre scène, au début duquel le carnet dit l'état.
pub struct Event {
    pub image: i64,
    pub system: bool,
    /// Les touches tenues que ce tour lit (celles qu'a lues la fin du tour d'avant), les images
    /// du tour d'avant (`FramesSinceLastTick`), la manette entière.
    pub keys: u16,
    pub frames: u16,
    pub pad: Pad,
    /// La carte : le joueur (`P`) et le générateur (`R`) ; System : l'écran (`T`, 7 champs).
    pub line: Vec<i64>,
}

pub fn pad_of(g: &[u16]) -> Pad {
    Pad {
        pen: None,
        pressed: g[1],
        released: g[2],
        held: g[3],
        counters: std::array::from_fn(|k| g[4 + k]),
    }
}

/// Les tours de la carte du carnet.
pub fn map_events(text: &str) -> Vec<Event> {
    let hex = |v: &str| u32::from_str_radix(v.trim(), 16).expect("hexadécimal");
    let mut out: Vec<Event> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let Some(e) = (f[0] != "T").then(|| out.last_mut()).flatten() else {
            if f[0] == "T" {
                out.push(Event {
                    image: f[1].parse().expect("image"),
                    system: false,
                    keys: 0,
                    frames: 2,
                    pad: Pad::default(),
                    line: Vec::new(),
                });
            }
            continue;
        };
        match f[0] {
            "K" => e.keys = hex(f[1]) as u16,
            "F" => e.frames = f[8].parse().expect("images"),
            "G" => e.pad = pad_of(&f[1..].iter().map(|v| hex(v) as u16).collect::<Vec<_>>()),
            "P" => e
                .line
                .extend(f[1..3].iter().map(|v| v.parse::<i64>().expect("joueur"))),
            "R" => e.line.push(i64::from(hex(f[1]))),
            _ => {}
        }
    }
    out
}

/// L'écran de System dans l'ordre des 7 premiers champs de la ligne `T`.
fn screen_line(s: &hadron_sim::options::SystemScreen) -> Vec<i64> {
    let mut v = vec![i64::from(s.line), i64::from(s.value)];
    v.extend(s.values.iter().map(|&x| i64::from(x)));
    v.push(i64::from(s.confirming));
    v.push(if s.leaving { -1 } else { 0 });
    v
}

/// Ce que nous montrons au début d'un tour, dans l'ordre de sa ligne.
pub fn our_line(flow: &Adventure) -> Vec<i64> {
    match &flow.system {
        Some(scene) => screen_line(&scene.screen),
        None => {
            let f = &flow.map.field;
            let p = &f.actors[f.player];
            vec![p.x.into(), p.y.into(), i64::from(f.rand.state())]
        }
    }
}

#[test]
fn the_whole_system_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let (Some(map_text), Some(system_text)) = (trace(MAP_FILM), trace(SYSTEM_TOURS_LOG)) else {
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let dir = repo_root().join("traces/menus/system_tours");
    let (Ok(start), Ok(end)) = (
        std::fs::read(dir.join("system_start.bin")),
        std::fs::read(dir.join("system_end.bin")),
    ) else {
        eprintln!("blocs système du relevé absents : test ignoré");
        return;
    };
    // Les tours des deux scènes, rangés par image.
    let mut events = map_events(&map_text);
    for (tours, _) in system_sessions(&system_text) {
        events.extend(tours.iter().map(|t| Event {
            image: t.image,
            system: true,
            keys: t.pad[3],
            frames: u16::try_from(t.screen[9]).expect("images"),
            pad: pad_of(&t.pad),
            line: t.screen[..7].to_vec(),
        }));
    }
    events.sort_by_key(|e| e.image);

    let block = hadron_formats::SystemBlock::from_bytes(&start).expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let assets = SystemAssets::load(rom).expect("images de System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, assets)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let (mut checked, mut passages, mut writes) = (0, Vec::new(), 0);
    let mut sound = SoundJudge::default();
    for (k, e) in events.iter().enumerate() {
        // La carte reprise : son premier dessin (`AdvDirectorInit`), avant son premier tour
        // noté ; la manette qu'il lit est celle du carnet à ce tour.
        if flow.step == Step::MapReturn {
            passages.push((flow.step, e.image));
            flow.tour(e.keys, 2);
            let before = k.checked_sub(1).map_or(e.image, |p| events[p].image);
            sound.add(before, e.image, &mut flow);
            // décision : la manette lue pendant un chargement de la console, avec des durées
            // d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
            flow.map.field.pad.counters = e.pad.counters;
        }
        if flow.step == Step::SystemStart {
            passages.push((flow.step, e.image));
        }
        let at = format!(
            "tour de l'image {} ({})",
            e.image,
            if e.system { "System" } else { "carte" }
        );
        assert_eq!(
            matches!(flow.step, Step::SystemStart | Step::System),
            e.system,
            "{at} : la scène qui joue"
        );
        let pad = &flow.map.field.pad;
        if e.system {
            // La ligne de System est notée après la logique du tour, qui ramène les compteurs
            // qu'une répétition touche : seules les touches se comparent avant.
            let keys = |p: &Pad| (p.pressed, p.released, p.held);
            assert_eq!(keys(pad), keys(&e.pad), "{at} : touches");
        } else {
            assert_eq!(*pad, e.pad, "{at} : manette");
            assert_eq!(our_line(&flow), e.line, "{at} : état");
        }
        let next_keys = events.get(k + 1).map_or(0, |n| n.keys);
        flow.tour(next_keys, e.frames);
        // La ligne de System est notée après la logique : son tour finit à cette image.
        let next = events.get(k + 1).map_or(e.image + 2, |n| n.image);
        let before = k.checked_sub(1).map_or(e.image, |p| events[p].image);
        let (from, to) = if e.system {
            (before, e.image)
        } else {
            (e.image, next)
        };
        sound.add(from, to, &mut flow);
        if e.system {
            assert_eq!(our_line(&flow), e.line, "{at} : écran");
        }
        writes += usize::from(flow.saved);
        if flow.saved {
            let mut chip = vec![0xFF; hadron_formats::SAVE_SIZE];
            let sealed = hadron_formats::write_block(
                &mut chip,
                hadron_formats::BlockKind::System,
                &flow.block.to_bytes(),
            )
            .expect("écriture");
            assert_eq!(sealed, end, "{at} : bloc système enregistré");
        }
        checked += 1;
    }
    eprintln!(
        "{checked} tours dans une seule boucle, identiques au jeu ; passages {passages:?} ; {writes} écriture"
    );
    assert_eq!(passages.len(), 4, "deux allers et deux retours");
    assert_eq!(writes, 1, "une seule séance enregistre");
    if let Some(n) = sound.check("system", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
}

/// 13.6 : System au large par la boucle du client : le tableau sur l'image élargie, la souris, les
/// réglages enregistrés, la sortie vers la carte. Témoin : le réglage éteint, les deux écrans de la
/// DS et une souris sans effet.
#[test]
fn system_has_its_wide_hud() {
    use hadron_client::garage_hud::SystemValues;
    use hadron_sim::adventure::keys;
    use hadron_sim::garage::Pick;
    use hadron_sim::options::pick_value;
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
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.step = Step::SystemStart;
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        let mut saved = false;
        for k in 0..n {
            flow.garage_pick = pick.filter(|_| k == 0);
            flow.tour(if k == 0 { key } else { 0 }, 2);
            saved |= flow.saved;
        }
        saved
    };
    let system = |flow: &Adventure| -> Option<SystemValues> { flow.garage_hud()?.system };
    let wide = |flow: &Adventure| {
        let ((top, bottom), _) = flow.screens_hd(true);
        assert_eq!(bottom.len(), 256 * 192 * 4, "l'écran du bas de la DS");
        top.len() == 342 * 192 * 4
    };
    tours(&mut flow, 0, None, 30);
    let first = system(&flow).expect("System");
    assert!(
        wide(&flow) && first.line == 0,
        "le décor sur toute la largeur"
    );
    let rear = Pick::Line(pick_value(2, 1 - first.values[2]));
    flow.enhancements.ds_screens = [WidePart::System].into();
    tours(&mut flow, 0, Some(rear), 10);
    assert!(system(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let place = |flow: &Adventure| {
        let v = system(flow).expect("System");
        (v.line, v.values[2])
    };
    assert_eq!(place(&flow), (0, first.values[2]), "la souris sans effet");
    tours(&mut flow, 0, Some(rear), 10);
    assert_eq!(place(&flow), (2, 1 - first.values[2]));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    tours(&mut flow, keys::A, None, 10);
    assert!(system(&flow).expect("System").question.is_some());
    assert!(tours(&mut flow, keys::A, None, 40), "enregistrés");
    assert_eq!(flow.block.camera_option, 7 - first.values[2] as u8);
    assert!(flow.system.is_none() && system(&flow).is_none(), "la carte");
}
