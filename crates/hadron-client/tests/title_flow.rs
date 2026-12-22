//! Les passages de l'écran-titre dans l'aiguilleur du client (EXP-068, partie e2) : le film
//! `title_passages.keys` (`traces/menus/title_passages/title.log`) rejoué par `Adventure`.
//!
//! Les séances du titre jouent avec les touches que le jeu a lues (lignes `G`) ; après chaque
//! tour, l'état du titre (état, choix, sous-choix, case du bas, luminosités, entrées, compteur
//! du bloc « appuie ») doit être celui du jeu. Entre deux séances, l'aiguilleur ouvre ce que le
//! titre a rendu (Battle Data, System, l'aventure) : ces écrans, jugés ailleurs, sont quittés
//! par B ; le titre doit se rouvrir dans le mode du jeu (2 après Battle Data, 3 après System),
//! avec les choix repris de la fiche de sortie. L'aventure (Story) doit commencer.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, BattleDataAssets, Step, SystemAssets, TitleAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;

use crate::files::{rom, trace};
use crate::sound_judge::SoundJudge;
use crate::title_replay::sessions;

const LOG: &str = "traces/menus/title_passages/title.log";

/// L'état du titre comparé : état, choix, sous-choix, case du bas, luminosités, entrées
/// permises, compteur du bloc « appuie » (colonnes 2 à 5, 11, 12, 13 et 19 de la ligne `T`).
fn ours(flow: &Adventure) -> Vec<i64> {
    let s = &flow.title.as_ref().expect("le titre joue").screen;
    vec![
        i64::from(s.choice),
        i64::from(s.sub_choice),
        i64::from(s.last_choice),
        s.state as i64,
        i64::from(s.bright[0]),
        i64::from(s.bright[1]),
        i64::from(s.input_enabled),
        i64::from(s.press.counter),
    ]
}

fn game(t: &[i64]) -> Vec<i64> {
    [0, 1, 2, 3, 9, 10, 11, 17].iter().map(|&i| t[i]).collect()
}

#[test]
fn the_title_passages_play_in_one_loop() {
    let Some(rom) = rom() else { return };
    let Some(text) = trace(LOG) else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return;
    };
    let block = save.system.clone().expect("bloc système");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let system = SystemAssets::load(rom).expect("images de System");
    let battle = BattleDataAssets::load(rom, &save).expect("Battle Data");
    let title = TitleAssets::load(rom).expect("écran-titre");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_battle_data(battle)
        .with_game(save.game.clone().expect("partie").to_bytes())
        .with_title(title)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"));
    let mut sound = SoundJudge::default();
    let sessions = sessions(&text);
    assert_eq!(sessions.len(), 4, "quatre séances du titre");
    let mut compared = 0;
    let mut opened = Vec::new();
    let mut map_tours = 0;
    for (n, session) in sessions.iter().enumerate() {
        // Les écrans entre deux séances, quittés par B (appuyé, relâché) ; la carte, par Exit
        // to Title (les touches du film, en tours de la carte depuis le départ de Story : X,
        // gauche, gauche, A, bas, A, A).
        const EXIT: [(i32, u16); 7] = [
            (207, 0x400),
            (237, 0x20),
            (257, 0x20),
            (282, 0x1),
            (342, 0x80),
            (362, 0x1),
            (422, 0x1),
        ];
        let mut tours = 0;
        let mut plain_checked = 0;
        loop {
            // Aux tours de passage, l'aiguilleur montre des écrans unis (noirs : la fin de
            // l'écran d'avant ; blancs au lancement), jamais la carte qui attend derrière.
            if matches!(
                flow.step,
                Step::BattleStart | Step::SystemStart | Step::MapReturn | Step::TitleStart(_)
            ) {
                let (top, bottom) = flow.screens();
                let plain = |img: &[u8]| img.chunks(4).all(|p| p[..3] == img[..3]);
                assert!(
                    plain(&top) && plain(&bottom),
                    "séance {n} : écrans non unis au passage {:?}",
                    flow.step
                );
                plain_checked += 1;
            }
            if matches!(flow.step, Step::TitleStart(_)) {
                break;
            }
            let keys = if n == 3 {
                EXIT.iter()
                    .find(|&&(at, _)| (at..at + 2).contains(&tours))
                    .map_or(0, |&(_, key)| key)
            } else if tours % 40 < 4 {
                0x2
            } else {
                0
            };
            flow.tour(keys, flow.frames_per_tour());
            sound.add_unplaced(&flow.sounds);
            map_tours += i32::from(flow.step == Step::Map);
            tours += 1;
            assert!(tours < 5_000, "séance {n} : le titre ne revient pas");
        }
        if n > 0 {
            assert!(
                plain_checked >= 2,
                "séance {n} : passages vus ({plain_checked})"
            );
        }
        let Step::TitleStart(mode) = flow.step else {
            unreachable!()
        };
        assert_eq!(mode, session.mode, "séance {n} : mode d'entrée");
        let tours = &session.tours;
        for k in 0..tours.len() {
            // La manette lue à la fin du tour : les touches tenues du tour suivant.
            let keys = tours.get(k + 1).map_or(0, |t| t.pad[3]);
            flow.tour(keys, 1);
            sound.add_unplaced(&flow.sounds);
            let Some(next) = tours.get(k + 1) else {
                break;
            };
            assert_eq!(
                ours(&flow),
                game(&next.t),
                "séance {n}, tour {k} (image {})",
                tours[k].image
            );
            compared += 1;
        }
        // Le titre fini : ce que l'aiguilleur ouvre.
        opened.push(flow.step);
    }
    assert_eq!(
        opened[..3],
        [Step::BattleStart, Step::SystemStart, Step::MapReturn],
        "Battle Data, System, l'aventure"
    );
    assert!(map_tours > 400, "l'aventure a joué ({map_tours} tours)");
    if let Some(n) = sound.check_passages("title_passages") {
        eprintln!("{n} demandes de passage identiques au jeu, dans l'ordre");
    }
    eprintln!(
        "{compared} tours du titre identiques au jeu dans l'aiguilleur, 4 séances ; {map_tours} tours de la carte, quittée par Exit to Title"
    );
}

/// 13.6 : les logos et le titre au large par la boucle du client, un seul écran du premier logo au
/// menu : les logos sur toute la largeur, l'appui et les boutons à la souris, la croix deux par
/// deux, *Options* et son retour. Témoin : le réglage éteint, les deux écrans de la DS et son ordre.
#[test]
fn the_title_has_its_wide_hud() {
    use hadron_client::garage_hud::{GarageHudPainter, OpeningValues, TitleValues};
    use hadron_client::hud_wide::{HitTarget, HudArt};
    use hadron_sim::adventure::keys;
    use hadron_sim::title::State;
    let (Some(rom), Some(mut flow)) = (rom(), crate::demo_flow::flow()) else {
        return;
    };
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    let wide = |flow: &Adventure| {
        let ((top, bottom), _) = flow.screens_hd(false);
        assert_eq!(bottom.len(), 256 * 192 * 4, "l'écran du bas de la DS");
        (top.len() == 342 * 192 * 4).then_some(top)
    };
    // Les logos : aucun ne touche les bords, son blanc les prolonge.
    while flow.step == Step::Logos {
        let logos = flow.garage_hud().and_then(|v| v.opening);
        assert!(matches!(logos, Some(OpeningValues::Logos { .. })));
        let top = wide(&flow).expect("le logo au large");
        for row in top.chunks(342 * 4) {
            let edge = row[..45 * 4].chunks(4).chain(row[297 * 4..].chunks(4));
            assert!(edge.into_iter().all(|p| p == &top[..4]), "un bord uni");
        }
        flow.tour(0, 1);
    }
    // Le film d'ouverture : le même écran, lissé ; le logo reste au milieu, aucun de ses morceaux
    // noirs sur les côtés (le témoin : il est bien là, au milieu).
    let art = HudArt::load(rom).expect("images");
    let mut tours_played = 0;
    while flow.step == Step::Movie {
        let values = flow.garage_hud().expect("HUD du film");
        let frame = GarageHudPainter::default().frame(&flow.enhancements, &values, &art, 0);
        assert!(frame.is_some_and(|f| f.single_screen && f.smooth));
        let top = wide(&flow).expect("le film au large");
        if (17..=21).contains(&tours_played) {
            let black = |columns: std::ops::Range<usize>| {
                let rows = top.chunks(342 * 4);
                let points = rows.flat_map(|row| row[columns.start * 4..columns.end * 4].chunks(4));
                points.filter(|p| p[..3].iter().all(|&c| c < 0x20)).count()
            };
            assert_eq!(black(0..43) + black(299..342), 0, "tour {tours_played}");
            assert!(black(43..299) > 500, "tour {tours_played}");
        }
        flow.tour(0, 4);
        tours_played += 1;
    }
    assert!(tours_played > 30, "le film entier : {tours_played} tours");
    let opening = |flow: &Adventure| flow.garage_hud().and_then(|v| v.opening);
    // (Fini, sa dernière image, blanche, reste jusqu'au titre.)
    assert!(matches!(opening(&flow), Some(OpeningValues::Film)));
    flow.movie = None;
    assert!(
        matches!(opening(&flow), Some(OpeningValues::Blank)),
        "un seul écran dès avant"
    );
    let title = |flow: &Adventure| -> TitleValues {
        match opening(flow) {
            Some(OpeningValues::Title(title)) => title,
            other => panic!("le titre : {other:?}"),
        }
    };
    let tours = |flow: &mut Adventure, key: u16, n: usize| {
        for k in 0..n {
            flow.tour(if k == 0 { key } else { 0 }, 1);
        }
    };
    // Un clic en (x, y) de l'image au large, par la feuille que la fenêtre reçoit.
    let click = |flow: &mut Adventure, x: f32, y: f32, n: usize| {
        let values = flow.garage_hud().expect("HUD");
        let mut painter = GarageHudPainter::default();
        let frame = painter.frame(&flow.enhancements, &values, &art, 0);
        let frame = frame.expect("feuille");
        assert!(frame.single_screen && frame.wide_touch);
        match frame.hit_at(x, y) {
            Some(HitTarget::Tap(tx, ty)) => {
                (flow.touching, flow.touch_at) = (true, (tx, ty));
                flow.tour(0, 1);
                flow.touching = false;
            }
            Some(HitTarget::Key(key)) => flow.tour(key, 1),
            Some(HitTarget::Block) => {}
            other => panic!("({x}, {y}) : {other:?}"),
        }
        tours(flow, 0, n);
    };
    tours(&mut flow, 0, 40);
    let shown = title(&flow);
    assert!(shown.waiting && shown.choice.is_none() && shown.seen.is_none());
    assert!(wide(&flow).is_some(), "les portes sur toute la largeur");
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    click(&mut flow, 20.0, 100.0, 55);
    let opened = title(&flow);
    assert!(opened.waiting && opened.seen.is_some(), "elles s'ouvrent");
    tours(&mut flow, 0, 30);
    let menu = title(&flow);
    assert!(!menu.waiting && menu.seen.is_none() && menu.choice == Some(0));
    let cross = |flow: &mut Adventure| {
        [keys::DOWN, keys::RIGHT, keys::DOWN, keys::LEFT, keys::UP].map(|key| {
            tours(flow, key, 3);
            title(flow).choice
        })
    };
    assert_eq!(cross(&mut flow), [1, 2, 4, 3, 1].map(Some));
    // À côté des boutons, rien ; *Options*, puis son retour par l'aide du bas.
    click(&mut flow, 20.0, 154.0, 40);
    assert_eq!(title(&flow).choice, Some(1));
    click(&mut flow, 215.0, 154.0, 60);
    assert!(title(&flow).options, "le sous-menu");
    tours(&mut flow, keys::B, 60);
    let back = title(&flow);
    assert!(!back.options && back.choice == Some(4), "le menu");
    // Le témoin.
    flow.enhancements.ds_screens = [WidePart::Title].into();
    tours(&mut flow, keys::DOWN, 3);
    assert!(flow.garage_hud().is_none() && wide(&flow).is_none());
    let choice = |flow: &Adventure| flow.title.as_ref().expect("titre").screen.choice;
    assert_eq!(choice(&flow), 0);
    let ds = [keys::DOWN, keys::RIGHT, keys::DOWN].map(|key| {
        tours(&mut flow, key, 3);
        choice(&flow)
    });
    assert_eq!(ds, [1, 1, 2], "l'ordre de la DS");
    flow.enhancements.ds_screens.clear();
    // Battle Data (ici sans ses images : le titre se rouvre sur son menu).
    click(&mut flow, 126.0, 154.0, 1);
    for _ in 0..120 {
        assert!(opening(&flow).is_some(), "toujours un seul écran");
        flow.tour(0, 1);
    }
    let state = flow.title.as_ref().expect("titre").screen.state;
    assert_eq!(state, State::Menu);
}
