//! L'écran des rangs et l'annonce du gain (13.6, [`hadron_client::rank_screen`]). Photos agrandies
//! dans `out/rangs/`. Sans ROM ni sauvegarde, tests ignorés.

use hadron_client::adventure_flow::{Adventure, SystemAssets};
use hadron_client::enhancements::Enhancements;
use hadron_client::hud_wide::HudArt;
use hadron_client::map_hud::{MapHud, MapHudPainter};
use hadron_client::map_scene::MapScene;
use hadron_client::rank_screen::{GAIN_SECONDS, Picture, RankArt, panel_layer};
use hadron_sim::Buttons;

use crate::files::{repo_root, rom};

fn save(picture: &Picture, name: &str) {
    let out =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rank_{name}.png"));
    image::save_buffer(
        &out,
        &picture.rgba,
        picture.w as u32,
        picture.h as u32,
        image::ColorType::Rgba8,
    )
    .expect("planche");
}

/// Les images du jeu reprises par l'écran : la plaque « CLASS », un insigne par rang (le dernier,
/// avec ses ailes, plus large), l'étoile. Planches `rank_*.png` dans `CARGO_TARGET_TMPDIR`.
#[test]
fn the_rank_art_comes_from_the_commander_panel() {
    let Some(rom) = rom() else {
        eprintln!("ROM absente : test ignoré.");
        return;
    };
    let panel = hadron_assets::load_commander_panel(rom).expect("fiche");
    save(&panel_layer(&panel, &panel.bg3_map), "bg3");
    let art = RankArt::new(&panel);
    save(&art.plate, "plate");
    save(&art.star, "star");
    for (class, badge) in art.badges.iter().enumerate() {
        save(badge, &format!("badge_{class:02}"));
    }
    assert!(
        art.plate.w > 100 && art.plate.h >= 8,
        "la plaque ({} × {})",
        art.plate.w,
        art.plate.h
    );
    assert_eq!(art.badges.len(), 16);
    assert!(
        art.badges.iter().all(|b| b.h == 16),
        "des insignes de 16 de haut"
    );
    assert!(
        art.badges[15].w > art.badges[0].w,
        "le dernier insigne a des ailes"
    );
    // Le turquoise du cadre, entre les rayures de la plaque, est parti.
    let teal = (art.plate.rgba.as_chunks::<4>().0.iter())
        .filter(|p| p[3] != 0 && p[1] >= 130 && p[2] >= 130 && p[0] < 160)
        .count();
    assert_eq!(teal, 0, "du turquoise reste dans la plaque");
}

/// La carte de la sauvegarde au large (×4), l'écran du bas de la DS (sans liseré) ; 60 tours.
fn flow(rom: &hadron_rom::Rom, wide: bool) -> Option<Adventure> {
    let Ok(bytes) = std::fs::read(repo_root().join("rom/cra-usa.sav")) else {
        eprintln!("sauvegarde absente : test ignoré.");
        return None;
    };
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes())
    .already_started();
    flow.enhancements = Enhancements {
        widescreen: wide,
        resolution: 4,
        ..Default::default()
    };
    for _ in 0..60 {
        tour(&mut flow, Buttons::NONE);
    }
    Some(flow)
}

fn tour(flow: &mut Adventure, keys: Buttons) {
    let frames = flow.frames_per_tour();
    flow.tour(keys.bits(), frames);
}

/// La place du personnage du joueur sur la carte.
fn hero(flow: &Adventure) -> (i32, i32) {
    let field = &flow.map.field;
    let actor = &field.actors[field.player];
    (actor.x, actor.y)
}

/// L'écran du haut au large et la feuille du HUD de la carte par-dessus, à la finesse de la
/// feuille : une photo `out/rangs/<name>.png`.
fn photo(flow: &Adventure, art: &HudArt, name: &str) {
    let values = flow.map_hud().expect("HUD de la carte");
    let mut painter = MapHudPainter::default();
    let frame = (painter.frame(&flow.enhancements, &values, art, 0)).expect("feuille");
    let top = flow.screens_at(true).0;
    assert_eq!(top.len(), 342 * 192 * 4, "l'écran du haut au large");
    let (w, h) = (frame.width as usize, frame.height as usize);
    let [rx, ry, rw, rh] = frame.region.map(|v| v as usize);
    let mut out = vec![255u8; 4 * w * h];
    for (k, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (k % w, k / w);
        px[..3].copy_from_slice(&top[4 * ((y * 192 / h) * 342 + x * 342 / w)..][..3]);
        if (rx..rx + rw).contains(&x) && (ry..ry + rh).contains(&y) {
            let over = &frame.rgba[4 * ((y - ry) * rw + x - rx)..][..4];
            let a = u32::from(over[3]);
            for c in 0..3 {
                px[c] = ((u32::from(over[c]) * a + u32::from(px[c]) * (255 - a)) / 255) as u8;
            }
        }
    }
    let dir = repo_root().join("out/rangs");
    std::fs::create_dir_all(&dir).expect("dossier");
    image::save_buffer(
        dir.join(format!("{name}.png")),
        &out,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .expect("photo");
}

/// L, sur la carte libre au large, ouvre l'écran des rangs (les informations cachées ou non) :
/// la carte s'arrête (la croix tenue ne fait plus marcher) ; B le ferme et le personnage repart.
/// Témoin : sans le large, L ne fait rien.
#[test]
fn the_class_screen_opens_with_l_and_holds_the_map() {
    let Some(rom) = rom() else { return };
    let Some(mut flow) = flow(rom, true) else {
        return;
    };
    let art = HudArt::load(rom).expect("images du HUD");
    let screen = |flow: &Adventure| flow.map_hud().and_then(|v| v.rank).map(|r| r.screen);
    assert_eq!(screen(&flow), Some(0.0), "fermé au départ");
    tour(&mut flow, Buttons::L);
    for _ in 0..6 {
        tour(&mut flow, Buttons::NONE);
    }
    let shown = flow.map_hud().expect("l'écran des rangs");
    assert_eq!(shown.rank.as_ref().map(|r| r.screen), Some(1.0), "ouvert");
    photo(&flow, &art, "ecran_jeu");
    flow.enhancements.class_badges_game = false;
    photo(&flow, &art, "ecran_redessine");
    flow.enhancements.class_badges_game = true;
    let before = hero(&flow);
    for _ in 0..20 {
        tour(&mut flow, Buttons::RIGHT);
    }
    assert_eq!(hero(&flow), before, "la carte bouge sous l'écran des rangs");
    // Le curseur part du rang du joueur ; haut le monte d'un rang (la liste les range du dernier
    // au premier), bas le redescend ; B ferme.
    let cursor = |flow: &Adventure| flow.map_hud().and_then(|v| v.rank).map(|r| r.cursor);
    let mine = cursor(&flow).expect("le curseur");
    tour(&mut flow, Buttons::NONE);
    tour(&mut flow, Buttons::UP);
    tour(&mut flow, Buttons::NONE);
    assert_eq!(cursor(&flow), Some(mine + 1), "haut : le rang au-dessus");
    photo(&flow, &art, "ecran_curseur");
    tour(&mut flow, Buttons::DOWN);
    tour(&mut flow, Buttons::NONE);
    assert_eq!(cursor(&flow), Some(mine), "bas : de retour");
    tour(&mut flow, Buttons::B);
    for _ in 0..8 {
        tour(&mut flow, Buttons::NONE);
    }
    assert_eq!(screen(&flow), Some(0.0), "l'écran fermé");
    for _ in 0..20 {
        tour(&mut flow, Buttons::RIGHT);
    }
    assert_ne!(hero(&flow), before, "le personnage ne repart pas");

    // Le témoin : en 4:3, L n'ouvre rien et la carte marche.
    let Some(mut narrow) = self::flow(rom, false) else {
        return;
    };
    tour(&mut narrow, Buttons::L);
    let before = hero(&narrow);
    for _ in 0..20 {
        tour(&mut narrow, Buttons::RIGHT);
    }
    assert!(narrow.map_hud().is_none(), "rien en 4:3");
    assert_ne!(hero(&narrow), before, "la carte arrêtée en 4:3");
}

/// Un gain d'étoiles (comme au retour d'un combat) s'annonce une fois sur la carte libre, puis
/// s'efface ; réglage éteint, ou déjà au plafond de 9 999 : rien.
#[test]
fn a_star_gain_is_announced_once_on_the_free_map() {
    let Some(rom) = rom() else { return };
    let Some(mut flow) = flow(rom, true) else {
        return;
    };
    let art = HudArt::load(rom).expect("images du HUD");
    let stars = flow.map.stars();
    flow.map.add_gains(0, 30);
    tour(&mut flow, Buttons::NONE);
    let gain = |flow: &Adventure| flow.map_hud().and_then(|v| v.rank?.gain);
    let (from, to, _) = gain(&flow).expect("le gain annoncé");
    assert_eq!((from, to), (stars, stars + 30));
    // Le compte au milieu (≈ 1,2 s), puis la boîte remontée.
    let tours = |s: f32| (s * 29.9) as usize;
    for _ in 0..tours(1.0) {
        tour(&mut flow, Buttons::NONE);
    }
    photo(&flow, &art, "gain_milieu");
    for _ in 0..tours(GAIN_SECONDS) {
        tour(&mut flow, Buttons::NONE);
    }
    assert!(gain(&flow).is_none(), "l'annonce reste");
    assert!(flow.map.gain_pending.is_none(), "le gain pris une fois");

    // Le réglage éteint : rien.
    flow.enhancements.gain_notice = false;
    flow.map.add_gains(0, 5);
    tour(&mut flow, Buttons::NONE);
    assert!(gain(&flow).is_none(), "annoncé, réglage éteint");
    flow.enhancements.gain_notice = true;

    // Au plafond : plus d'étoiles à gagner, plus d'annonce.
    flow.map.set_stats(0, 9_999);
    flow.map.add_gains(0, 5);
    tour(&mut flow, Buttons::NONE);
    assert!(gain(&flow).is_none(), "annoncé au plafond");
    // Un gain qui atteint le plafond s'annonce encore (le joueur n'y était pas).
    flow.map.set_stats(0, 9_990);
    flow.map.add_gains(0, 30);
    tour(&mut flow, Buttons::NONE);
    assert_eq!(gain(&flow).map(|g| (g.0, g.1)), Some((9_990, 9_999)));

    // Avec le liseré du haut et les insignes du jeu : la photo de la carte au repos.
    let Some(mut top) = self::flow(rom, true) else {
        return;
    };
    top.enhancements.map_hud = MapHud::Top;
    tour(&mut top, Buttons::Y);
    for _ in 0..8 {
        tour(&mut top, Buttons::NONE);
    }
    photo(&top, &art, "liseré_jeu");
}

/// L'écran des rangs et l'annonce dans chaque langue (13.4) : la fiche de la ROM Europe (la plaque
/// « CLASSE », les noms des rangs), nos mots traduits ; photos `out/rangs/<langue>_*.png`. Sans ROM
/// Europe, le test l'annonce et s'arrête.
#[test]
fn the_class_screen_in_each_language() {
    use hadron_client::enhancements::Language;
    let root = repo_root();
    let (Some(rom), Ok(europe)) = (rom(), std::fs::read(root.join("rom/cra-europe.nds"))) else {
        eprintln!("ROM USA ou Europe absente : test ignoré.");
        return;
    };
    let europe = hadron_rom::Rom::from_bytes(europe).expect("ROM Europe");
    for lang in Language::ALL {
        let mut rom = rom.clone();
        if let Some(code) = lang.suffix() {
            hadron_assets::use_europe_language(&mut rom, &europe, code).expect("langue");
        }
        let Some(mut flow) = flow(&rom, true) else {
            return;
        };
        flow.enhancements.language = lang;
        flow.enhancements.europe = Some(root.join("rom/cra-europe.nds"));
        let art = HudArt::load(&rom).expect("images du HUD");
        flow.map.add_gains(0, 30);
        tour(&mut flow, Buttons::NONE);
        for _ in 0..36 {
            tour(&mut flow, Buttons::NONE);
        }
        photo(&flow, &art, &format!("{lang:?}_gain"));
        for _ in 0..(GAIN_SECONDS * 29.9) as usize {
            tour(&mut flow, Buttons::NONE);
        }
        tour(&mut flow, Buttons::L);
        for _ in 0..6 {
            tour(&mut flow, Buttons::NONE);
        }
        photo(&flow, &art, &format!("{lang:?}_ecran"));
    }
}

/// Les sauvegardes d'essai de l'écran des rangs (jamais versionnées) : celle de la Fusion
/// (`out/essai-fusion.sav`, `arcade_flow::make_the_fusion_trial_save`) à 9 990 étoiles (Prince
/// Lv9 : un combat gagné mène au dernier rang, l'annonce le montre) et à 9 999 (le dernier rang :
/// les 16 rangs visibles, plus d'annonce) : `out/jeu/essai-rangs-prince.sav` et
/// `out/jeu/essai-rangs-king.sav`. Chacune relue : la carte libre, L ouvre l'écran des rangs.
#[test]
#[ignore = "fabrique les sauvegardes d'essai de l'écran des rangs"]
fn make_the_rank_trial_saves() {
    let Some(rom) = rom() else { return };
    let Ok(base) = std::fs::read(repo_root().join("out/essai-fusion.sav")) else {
        eprintln!(
            "out/essai-fusion.sav absente : la fabriquer d'abord (make_the_fusion_trial_save)."
        );
        return;
    };
    for (name, stars, class) in [("prince", 9_990i32, 14), ("king", 9_999, 15)] {
        let mut chip = base.clone();
        let read = hadron_formats::read_save(&chip).expect("sauvegarde");
        let mut block = read.game.expect("bloc de partie").to_bytes();
        block[0x1C..0x20].copy_from_slice(&stars.to_le_bytes());
        hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
            .expect("bloc de partie");
        let out = repo_root().join(format!("out/jeu/essai-rangs-{name}.sav"));
        std::fs::write(&out, &chip).expect("écriture");
        // Relue comme le jeu la lit : la fiche à ces étoiles, la carte libre, L ouvre l'écran.
        let save = hadron_formats::read_save(&chip).expect("relue");
        let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
        assert_eq!(saved.player.2, stars, "{name} : les étoiles");
        let mut scene = MapScene::new(hadron_assets::load_explo_map(rom).expect("ville"), &saved);
        scene.load_map(rom).expect("carte posée");
        scene.assume_running();
        let mut flow = Adventure::new(
            scene,
            save.system.clone().expect("bloc système"),
            SystemAssets::load(rom).expect("System"),
        )
        .with_game(save.game.clone().expect("partie").to_bytes())
        .already_started();
        flow.enhancements = Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        for _ in 0..60 {
            tour(&mut flow, Buttons::NONE);
        }
        tour(&mut flow, Buttons::L);
        let rank = flow
            .map_hud()
            .and_then(|v| v.rank)
            .expect("l'écran des rangs ouvert");
        let p = hadron_client::rank_screen::progress(rank.stars, &rank.thresholds);
        assert_eq!(p.class, class, "{name} : le rang");
        eprintln!(
            "{} : fabriquée ({stars} étoiles, rang {class})",
            out.display()
        );
    }
}

/// Les photos de l'écran des rangs depuis les sauvegardes d'essai du développeur (lues, jamais
/// écrites), insignes du jeu et redessinés : `out/rangs/essai_<nom>_<insignes>.png`.
#[test]
#[ignore = "photos depuis les sauvegardes d'essai du développeur"]
fn photos_from_the_trial_saves() {
    let Some(rom) = rom() else { return };
    let art = HudArt::load(rom).expect("images du HUD");
    for name in ["prince", "king"] {
        let Ok(chip) = std::fs::read(repo_root().join(format!("out/jeu/essai-rangs-{name}.sav")))
        else {
            continue;
        };
        let save = hadron_formats::read_save(&chip).expect("sauvegarde");
        let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
        let mut scene = MapScene::new(hadron_assets::load_explo_map(rom).expect("ville"), &saved);
        scene.load_map(rom).expect("carte posée");
        scene.assume_running();
        let mut flow = Adventure::new(
            scene,
            save.system.clone().expect("bloc système"),
            SystemAssets::load(rom).expect("System"),
        )
        .with_game(save.game.clone().expect("partie").to_bytes())
        .already_started();
        flow.enhancements = Enhancements {
            widescreen: true,
            resolution: 4,
            ..Default::default()
        };
        for _ in 0..60 {
            tour(&mut flow, Buttons::NONE);
        }
        tour(&mut flow, Buttons::L);
        for _ in 0..6 {
            tour(&mut flow, Buttons::NONE);
        }
        for game in [true, false] {
            flow.enhancements.class_badges_game = game;
            let kind = if game { "jeu" } else { "redessine" };
            photo(&flow, &art, &format!("essai_{name}_{kind}"));
        }
    }
}
