//! Le film de Notes d'un bout à l'autre dans une seule boucle (EXP-067, Notes, partie e2) :
//! l'aiguilleur du client (`Adventure`) joue la carte, Notes, la carte, Notes, la carte, avec les
//! touches que le jeu a lues. Les deux carnets du même film (la carte :
//! `traces/menus/notes_map/map_film.log`, `map_film.lua` sur `notes.keys` ; Notes :
//! `traces/menus/notes/notes.log`) disent, à chaque tour, quelle scène joue, la manette, et pour
//! la carte le joueur et le générateur, pour Notes l'écran et sa liste.
//!
//! Notes est mené image par image : son premier dessin, 8 images de fondu d'entrée, ses tours
//! (un par image : les tours lents du jeu, non imités, comptent pour un), 9 images de fondu de
//! sortie, la libération ; puis la carte reprise.
//!
//! Partie e3 : après chaque pas de Notes, ses deux écrans contre la capture du jeu (celle de
//! deux images plus tard, avec la luminosité d'une image plus tard : la règle de d1d), sauf dans
//! la fenêtre d'un tour lent (non imité). La carte autour de Notes est jugée par
//! `system_map_frames.rs`.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, NotesAssets, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_client::notes_scene::NotesArt;
use hadron_sim::adventure::Pad;
use hadron_sim::notes::AdviceState;

use crate::assets_common::{
    NOTES_LOGS, NotesTour, dumped_save, dumped_saved_game, notes_screen_line, notes_sessions,
    notes_state, notes_traced_line,
};
use crate::files::{repo_root, rom, trace};
use crate::sound_judge::SoundJudge;
use crate::system_flow::{Event, map_events, our_line, pad_of};

const MAP_FILM: &str = "traces/menus/notes_map/map_film.log";

/// Un pas de l'aiguilleur.
enum Item<'a> {
    /// Un tour de la carte.
    Map(&'a Event),
    /// Notes : le premier dessin, une image de fondu, un tour, la libération (10 images après
    /// le tour de la sortie : une sortie trop tôt ou trop tard rate l'étape attendue).
    First(&'a NotesTour),
    Fade(i64),
    Tour(&'a NotesTour),
    Free,
}

impl Item<'_> {
    /// Les touches et le stylet que lit ce pas, s'il lit la manette : celles qu'a lues la fin
    /// du pas d'avant.
    fn reads(&self) -> Option<(u16, bool)> {
        match self {
            Item::Map(e) => Some((e.keys, false)),
            Item::Tour(t) => Some((t.pad[3], t.t[20] != 0)),
            _ => None,
        }
    }
}

#[test]
#[ignore = "lent (≈ 26 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_whole_notes_film_plays_in_one_loop() {
    let Some(rom) = rom() else { return };
    let (Some(map_text), Some(notes_text)) = (trace(MAP_FILM), trace(NOTES_LOGS[0])) else {
        return;
    };
    let (Some(saved), Some(save)) = (dumped_saved_game(rom), dumped_save()) else {
        return;
    };
    let map = map_events(&map_text);
    let (sessions, _) = notes_sessions(&notes_text);

    // Les pas des deux scènes, dans l'ordre du film.
    let mut items: Vec<(i64, Item)> = map.iter().map(|e| (e.image, Item::Map(e))).collect();
    for s in &sessions {
        // Venue de la carte : un état de l'écran neuf, mis à zéro.
        assert_eq!(
            notes_state(&s.start),
            AdviceState::default(),
            "état de départ"
        );
        let first = s.tours[0].image;
        let exit_tour = s.tours.last().expect("tours").image;
        items.push((first, Item::First(&s.tours[0])));
        items.extend((1..=8).map(|k| (first, Item::Fade(first + k))));
        items.extend(s.tours[1..].iter().map(|t| (first, Item::Tour(t))));
        items.extend((1..=9).map(|k| (first, Item::Fade(exit_tour + k))));
        items.push((first, Item::Free));
    }
    // Rangés par image de départ (les pas d'une séance gardent leur ordre).
    items.sort_by_key(|(image, _)| *image);

    let block = save.system.clone().expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let notes = NotesAssets {
        art: NotesArt::load(rom).expect("images de Notes"),
        tables: hadron_assets::load_advice_tables(rom).expect("listes"),
        progress: hadron_assets::notes_progress(rom, &save),
        args: hadron_assets::hero_sheet_args(rom, &save).expect("fiche du héros"),
    };
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_notes(notes)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    // Le son : la fenêtre de chaque pas va de l'élément d'avant à celui d'après (les lignes de
    // Notes sont notées à des moments différents selon l'élément).
    // L'image de chaque élément (celle de la liste est le début de sa séance de Notes).
    let mut images: Vec<i64> = Vec::new();
    for (image, item) in &items {
        let last = images.last().copied().unwrap_or(*image);
        images.push(match item {
            Item::Map(e) => e.image,
            Item::First(t) | Item::Tour(t) => t.image,
            Item::Fade(frame) => *frame,
            Item::Free => last + 1,
        });
    }
    let mut sound = SoundJudge::default();
    let window = |k: usize| {
        let before = k.checked_sub(1).map_or(images[k], |p| images[p]);
        (before, images.get(k + 1).copied().unwrap_or(images[k] + 2))
    };
    // Les fenêtres des tours lents (leur calcul a débordé sur l'image suivante, ou ils ont duré
    // deux images ou plus) : de la fin d'image du tour d'avant à deux images après la sienne.
    let slow: Vec<(i64, i64)> = sessions
        .iter()
        .flat_map(|s| s.tours.windows(2))
        .filter(|w| w[1].image > w[0].frame_end || w[1].frame_end - w[1].image >= 2)
        .map(|w| (w[0].frame_end, w[1].frame_end + 2))
        .collect();
    let exits: Vec<i64> = sessions.iter().map(|s| s.exit_image).collect();
    let captures = repo_root().join("traces/menus/notes");
    let (mut same, mut slow_differ, mut differ) = (0, 0, Vec::new());
    // Après un pas de Notes à l'image `frame` du film : ses deux écrans contre la capture.
    let mut judge = |flow: &Adventure, frame: i64| {
        let shot_at = frame + 2;
        if !exits.iter().any(|&e| shot_at <= e && shot_at > e - 4000) {
            return;
        }
        let Ok(shot) = image::open(captures.join(format!("{shot_at:05}.png"))) else {
            return;
        };
        let session = flow.notes.as_ref().expect("Notes ouvert");
        let (top, bottom) = session.images_at(session.frame + 1);
        let shot = shot.to_rgba8().into_raw();
        if top[..] == shot[..256 * 192 * 4] && bottom[..] == shot[256 * 192 * 4..] {
            same += 1;
        } else if slow.iter().any(|&(a, b)| shot_at > a && shot_at <= b) {
            slow_differ += 1;
        } else {
            differ.push(shot_at);
        }
    };
    let (mut map_tours, mut notes_tours, mut passages) = (0, 0, Vec::new());
    for (k, (image, item)) in items.iter().enumerate() {
        // Les touches lues à la fin de ce pas : celles du prochain pas qui lit la manette.
        let (keys, touch) = items[k + 1..]
            .iter()
            .find_map(|(_, i)| i.reads())
            .unwrap_or((0, false));
        flow.touching = touch;
        match item {
            Item::Map(e) => {
                if flow.step == Step::MapReturn {
                    passages.push((flow.step, e.image));
                    flow.tour(e.keys, 2);
                    sound.add_before(&images, k, &mut flow);
                    // décision : la manette lue pendant un chargement de la console, avec des
                    // durées d'image que nous n'imitons pas ; ses compteurs sont repris du carnet.
                    flow.map.field.pad.counters = e.pad.counters;
                }
                let at = format!("tour de la carte de l'image {}", e.image);
                assert_eq!(flow.step, Step::Map, "{at} : la scène qui joue");
                assert_eq!(flow.map.field.pad, e.pad, "{at} : manette");
                assert_eq!(our_line(&flow), e.line, "{at} : état");
                flow.tour(keys, e.frames);
                let (from, to) = window(k);
                sound.add(from, to, &mut flow);
                map_tours += 1;
            }
            Item::First(t) => {
                passages.push((flow.step, t.image));
                assert_eq!(flow.step, Step::NotesStart, "image {image} : Notes demandé");
                flow.tour(keys, 1);
                let (from, to) = window(k);
                sound.add(from, to, &mut flow);
                let screen = &flow.notes.as_ref().expect("Notes ouvert").scene.screen;
                let at = format!("premier dessin de Notes (image {})", t.image);
                assert_eq!(notes_screen_line(screen), notes_traced_line(&t.t), "{at}");
                judge(&flow, t.image);
            }
            Item::Fade(frame) => {
                assert_eq!(flow.step, Step::Notes, "fondu de Notes");
                flow.tour(keys, 1);
                let (from, to) = window(k);
                sound.add(from, to, &mut flow);
                judge(&flow, *frame);
            }
            Item::Tour(t) => {
                let at = format!("tour de Notes de l'image {}", t.image);
                assert_eq!(flow.step, Step::Notes, "{at} : la scène qui joue");
                let ours = |p: &Pad| (p.pressed, p.released, p.held);
                assert_eq!(
                    ours(&flow.map.field.pad),
                    ours(&pad_of(&t.pad)),
                    "{at} : touches"
                );
                // `FramesSinceLastTick` du jeu : ses tours lents comptent leurs images.
                flow.tour(keys, t.t[27] as u16);
                let (from, to) = window(k);
                sound.add(from, to, &mut flow);
                // La ligne `T` est notée au début du dessin : les onglets d'avant leur pas.
                let scene = &flow.notes.as_ref().expect("Notes ouvert").scene;
                let mut screen = scene.screen.clone();
                screen.state.tabs = scene.drawn_tabs;
                assert_eq!(
                    notes_screen_line(&screen),
                    notes_traced_line(&t.t),
                    "{at} : écran"
                );
                judge(&flow, t.image);
                notes_tours += 1;
            }
            Item::Free => {
                flow.tour(keys, 1);
                let (from, to) = window(k);
                sound.add(from, to, &mut flow);
                assert_eq!(flow.step, Step::MapReturn, "image {image} : Notes libéré");
            }
        }
    }
    eprintln!(
        "{map_tours} tours de la carte et {notes_tours} de Notes dans une seule boucle, identiques au jeu ; passages {passages:?}"
    );
    assert_eq!(passages.len(), 4, "deux allers et deux retours");
    if let Some(n) = sound.check("notes", 1011) {
        eprintln!("{n} demandes de son identiques au jeu");
    }
    eprintln!(
        "captures de Notes : {same} identiques, {slow_differ} différentes dans la fenêtre d'un \
         tour lent, {} ailleurs {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(same > 3000, "trop peu de captures comparées");
    assert!(
        differ.is_empty(),
        "captures de Notes différentes hors des tours lents"
    );
}

/// 13.6 : Notes au large par la boucle du client : les rubriques sur l'image élargie, la souris
/// (choisir, ouvrir, remonter par l'intercalaire), la sortie vers la carte. Témoin : le réglage
/// éteint, les deux écrans de la DS et une souris sans effet.
#[test]
fn notes_have_their_wide_hud() {
    use hadron_client::garage_hud::NotesValues;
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
    .with_notes(NotesAssets {
        art: NotesArt::load(rom).expect("Notes"),
        tables: hadron_assets::load_advice_tables(rom).expect("tables"),
        progress: hadron_assets::notes_progress(rom, &save),
        args: hadron_assets::hero_sheet_args(rom, &save).expect("fiche du héros"),
    })
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.step = Step::NotesStart;
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        for k in 0..n {
            flow.garage_pick = pick.filter(|_| k == 0);
            flow.tour(if k == 0 { key } else { 0 }, 1);
        }
    };
    let notes = |flow: &Adventure| -> Option<NotesValues> { flow.garage_hud()?.notes };
    let wide = |flow: &Adventure| {
        let ((top, bottom), _) = flow.screens_hd(true);
        assert_eq!(bottom.len(), 256 * 192 * 4, "l'écran du bas de la DS");
        top.len() == 342 * 192 * 4
    };
    tours(&mut flow, 0, None, 60);
    let shown = notes(&flow).expect("les rubriques");
    assert!(shown.level == 0 && shown.rows.len() >= 2 && !shown.text.is_empty());
    assert!(wide(&flow), "le décor sur toute la largeur");
    flow.enhancements.ds_screens = [WidePart::Notes].into();
    tours(&mut flow, 0, Some(Pick::Line(1)), 40);
    assert!(notes(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let place = |flow: &Adventure| {
        let v = notes(flow).expect("Notes");
        (v.level, v.line)
    };
    assert_eq!(place(&flow), (0, 0), "la souris sans effet, réglage éteint");
    tours(&mut flow, 0, Some(Pick::Line(1)), 40);
    assert_eq!(place(&flow), (0, 1));
    tours(&mut flow, 0, Some(Pick::Line(1)), 40);
    assert_eq!(place(&flow), (1, 0), "ouverte par un second clic");
    show_on_the_gpu(&mut flow, 4);
    tours(&mut flow, 0, Some(Pick::Entry(0)), 40);
    assert_eq!(place(&flow), (0, 1), "remontée par l'intercalaire");
    tours(&mut flow, keys::B, None, 60);
    assert!(flow.notes.is_none() && notes(&flow).is_none(), "la carte");
}

/// Les `tours` prochains tours de `flow` envoyés à la carte graphique comme le fait la fenêtre : les
/// deux écrans et la feuille du HUD. Une image d'une mauvaise taille y arrête le programme (essai du
/// développeur, 2026-12-15 : Notes au large rendait un écran du bas vide).
pub fn show_on_the_gpu(flow: &mut Adventure, tours: usize) {
    use hadron_client::screen::DsScreen;
    let Some(rom) = rom() else { return };
    // Sans OpenGL : plusieurs tests qui ouvrent la carte en même temps s'y bloquent (le pilote
    // NVIDIA, expliqué dans `tests/gpu.rs`).
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("aucune carte graphique : envoi non jugé.");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("carte");
    let mut screen = DsScreen::new(&device, wgpu::TextureFormat::Bgra8UnormSrgb);
    let art = hadron_client::hud_wide::HudArt::load(rom).expect("images");
    let mut painter = hadron_client::garage_hud::GarageHudPainter::default();
    for k in 0..tours {
        flow.tour(0, flow.frames_per_tour());
        for first in [true, false] {
            let ((top, bottom), _) = flow.screens_hd(first);
            screen.upload_top(&queue, &top);
            screen.upload_bottom(&queue, &bottom);
        }
        let values = flow.garage_hud().expect("HUD");
        let frame = painter.frame(&flow.enhancements, &values, &art, k as u64);
        let frame = frame.expect("feuille");
        assert!(frame.painted.is_some(), "la feuille reste montrée");
        screen.upload_hud(&device, &queue, &frame);
        queue.submit([]);
    }
}
