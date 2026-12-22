//! 13.6 : les derniers écrans au large par la boucle du client : le générique, « à suivre » (puis le
//! film d'ouverture et le titre), l'effacement des données depuis *Options*. Toujours un seul écran,
//! d'un bout à l'autre ; la souris répond par la feuille que la fenêtre reçoit. Témoin : le réglage
//! éteint, les deux écrans de la DS et pas de HUD.

use hadron_client::adventure_flow::{Adventure, Step};
use hadron_client::credits_scene::CreditsArtSet;
use hadron_client::data_clear_scene::DataClearArtSet;
use hadron_client::garage_hud::{ClosingValues, GarageHudPainter};
use hadron_client::hud_wide::{HitTarget, HudArt};
use hadron_client::tobe_scene::TobeArtSet;
use hadron_sim::adventure::keys::A;

use crate::files::rom;

fn wide(mut flow: Adventure) -> Adventure {
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow
}

/// L'écran du tour : élargi, et le HUD là pour le remplir ; avec le réglage éteint, ni l'un ni
/// l'autre.
fn assert_single(flow: &mut Adventure) {
    let ((top, bottom), _) = flow.screens_hd(false);
    assert_eq!(top.len(), 342 * 192 * 4, "{:?}", flow.step);
    assert_eq!(bottom.len(), 256 * 192 * 4, "l'écran du bas de la DS");
    assert!(flow.garage_hud().is_some(), "{:?} sans HUD", flow.step);
    flow.enhancements.ds_screens = flow.part().into_iter().collect();
    let ((top, _), _) = flow.screens_hd(false);
    assert_eq!(top.len(), 256 * 192 * 4, "le témoin");
    assert!(
        flow.garage_hud().is_none() && !flow.wide_here(),
        "le témoin"
    );
    flow.enhancements.ds_screens.clear();
}

/// Un clic en (x, y) de l'image au large.
fn click(flow: &mut Adventure, art: &HudArt, (x, y): (f32, f32)) {
    let values = flow.garage_hud().expect("HUD");
    let frame = GarageHudPainter::default().frame(&flow.enhancements, &values, art, 0);
    let frame = frame.expect("feuille");
    assert!(frame.single_screen && frame.wide_touch);
    match frame.hit_at(x, y) {
        Some(HitTarget::Tap(tx, ty)) => {
            (flow.touching, flow.touch_at) = (true, (tx, ty));
            flow.tour(0, 1);
            flow.touching = false;
        }
        other => panic!("({x}, {y}) : {other:?}"),
    }
}

#[test]
fn the_credits_have_their_wide_hud() {
    let (Some(rom), Some(flow)) = (rom(), crate::day1_flow::new_game_flow()) else {
        return;
    };
    let mut flow = wide(flow.with_credits(CreditsArtSet::load(rom).expect("générique")));
    flow.step = flow.start_credits();
    let mut tours = 0;
    while flow.step == Step::Credits {
        if tours % 400 == 0 {
            assert_single(&mut flow);
        }
        let closing = flow.garage_hud().and_then(|v| v.closing);
        let end = match closing {
            Some(ClosingValues::Credits(v)) => v.end,
            other => panic!("le générique, tour {tours} : {other:?}"),
        };
        // « END » attend A.
        flow.tour(if end && tours % 2 == 0 { A } else { 0 }, 1);
        tours += 1;
        assert!(tours < 9000, "le générique finit");
    }
    assert!(tours > 7500, "le générique entier : {tours} tours");
    assert_eq!(flow.step, Step::MapReturn);
}

#[test]
fn to_be_continued_has_its_wide_hud() {
    let (Some(rom), Some(flow)) = (rom(), crate::day1_flow::new_game_flow()) else {
        return;
    };
    let art = HudArt::load(rom).expect("images");
    let mut flow = wide(flow.with_tobe(TobeArtSet::load(rom).expect("à suivre")));
    flow.step = flow.start_tobe();
    let mut saved = false;
    let mut asked = false;
    for tour in 0..2000 {
        if flow.step != Step::Tobe {
            break;
        }
        if tour % 50 == 0 {
            assert_single(&mut flow);
        }
        let closing = flow.garage_hud().and_then(|v| v.closing);
        let Some(ClosingValues::Tobe(v)) = closing else {
            panic!("à suivre, tour {tour}");
        };
        if v.yes.is_some() && v.open == 1.0 && !asked {
            asked = true;
            flow.tour(0, 1);
            click(&mut flow, &art, (219.0, 111.0));
        } else {
            flow.tour(0, 1);
        }
        saved |= flow.game_saved;
    }
    assert!(asked && saved, "*Yes* d'un clic écrit la partie");
    assert_eq!(flow.step, Step::Movie, "le film d'ouverture");
    assert_single(&mut flow);
}

#[test]
fn the_data_erasure_has_its_wide_hud() {
    use hadron_client::garage_hud::OpeningValues;
    let (Some(rom), Some(flow)) = (rom(), crate::demo_flow::flow()) else {
        return;
    };
    let art = HudArt::load(rom).expect("images");
    let mut flow = wide(flow.with_data_clear(DataClearArtSet::load(rom).expect("effacement")));
    // Le titre sur son menu.
    flow.logos = None;
    flow.step = Step::TitleStart(2);
    // Joue `n` tours ; rend si l'un a effacé (un drapeau d'un seul tour).
    let play = |flow: &mut Adventure, n: usize| -> bool {
        let mut erased = flow.erased;
        for _ in 0..n {
            flow.tour(0, 1);
            erased |= flow.erased;
            assert!(flow.garage_hud().is_some(), "{:?} sans HUD", flow.step);
        }
        erased
    };
    play(&mut flow, 60);
    click(&mut flow, &art, (215.0, 154.0));
    play(&mut flow, 60);
    let opening = flow.garage_hud().and_then(|v| v.opening);
    assert!(matches!(opening, Some(OpeningValues::Title(t)) if t.options));
    // *Erase Data*, le troisième bouton.
    click(&mut flow, &art, (171.0, 156.0));
    play(&mut flow, 100);
    assert_eq!(flow.step, Step::DataClear);
    assert_single(&mut flow);
    // *No* : le titre revient, rien d'effacé.
    click(&mut flow, &art, (130.0, 136.0));
    assert!(!play(&mut flow, 100), "rien d'effacé");
    assert!(flow.data_clear.is_none() && flow.title.is_some());
    // *Yes* deux fois : tout l'est.
    click(&mut flow, &art, (171.0, 156.0));
    play(&mut flow, 100);
    for erases in [false, true] {
        click(&mut flow, &art, (212.0, 136.0));
        assert_eq!(play(&mut flow, 40), erases, "au second *Yes* seulement");
    }
    assert_single(&mut flow);
    play(&mut flow, 520);
    click(&mut flow, &art, (171.0, 136.0));
    play(&mut flow, 100);
    assert!(
        flow.data_clear.is_none() && flow.title.is_some(),
        "le titre"
    );
}

/// Le joueur mélange les deux comme il veut : chaque écran du titre à la carte suit son propre
/// interrupteur, dans les deux sens, et les réglages donnés au dessin le suivent.
#[test]
fn each_screen_follows_its_own_switch() {
    use hadron_client::enhancements::WidePart;
    let Some(flow) = crate::demo_flow::flow() else {
        return;
    };
    let mut flow = wide(flow);
    let tops = |flow: &Adventure| flow.screens_hd(false).0.0.len() / 4 / 192;
    let mut seen = Vec::new();
    let mut look = |flow: &mut Adventure| {
        let part = flow.part().expect("un écran connu");
        let others = WidePart::ALL.into_iter().filter(|p| *p != part);
        // Lui seul à la DS, puis lui seul au large.
        flow.enhancements.ds_screens = [part].into();
        flow.tour(0, flow.frames_per_tour());
        if flow.part() == Some(part) {
            assert!(!flow.wide_here() && tops(flow) == 256, "{part:?} à la DS");
            assert!(!flow.shown_enhancements().wide() && flow.enhancements.wide());
        }
        flow.enhancements.ds_screens = others.collect();
        flow.tour(0, flow.frames_per_tour());
        if flow.part() == Some(part) {
            assert!(flow.wide_here() && tops(flow) == 342, "{part:?} au large");
            assert!(flow.shown_enhancements().wide());
        }
        flow.enhancements.ds_screens.clear();
        seen.push(part);
    };
    look(&mut flow);
    flow.logos = None;
    flow.step = Step::TitleStart(2);
    flow.tour(0, 1);
    look(&mut flow);
    flow.title = None;
    flow.step = Step::MapReturn;
    for _ in 0..4 {
        flow.tour(0, 2);
    }
    look(&mut flow);
    assert_eq!(seen, [WidePart::Title, WidePart::Title, WidePart::Map]);
}
