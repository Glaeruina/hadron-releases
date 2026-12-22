//! Les démos de combat dans l'aiguilleur du client (EXP-068, partie f-e) : l'attente du titre
//! expirée lance la démo suivante de la suite de `Main`, jouée avec ses touches enregistrées ;
//! une vraie touche A, B ou Start l'arrête ; le titre revient sur « appuie ».
//!
//! Le combat de chaque démo est jugé ailleurs, tour par tour (`ai_fight.rs`, `demo_frames.rs`) ;
//! ici, l'enchaînement : l'ordre des démos, leur durée jusqu'au titre, le film d'ouverture
//! après une démo allée au bout (partie g), la couleur à laquelle le titre se rouvre, l'arrêt
//! par une touche.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets, TitleAssets};
use hadron_client::demo_scene::DemoAssets;
use hadron_client::map_scene::MapScene;
use hadron_sim::Buttons;
use hadron_sim::bout::Phase;

use crate::files::rom;

/// Les tours de chaque démo de combat jusqu'au fondu de fin fini : ceux des carnets du jeu
/// (lignes `T` de `traces/demo_btl01.log` et `demo_btl02.log`), les deux tours d'ouverture et
/// les 1 271 et 1 367 du juge de l'IA (`ai_fight.rs`, `[CONFIRMÉ EXP-068]` partie f-c2).
const TOURS: [usize; 2] = [1273, 1369];

/// L'aiguilleur avec l'écran-titre et les démos ; `None` sans ROM ni sauvegarde relevée.
pub fn flow() -> Option<Adventure> {
    let rom = rom()?;
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return None;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    Some(
        Adventure::new(
            MapScene::new(town, &saved),
            save.system.clone().expect("bloc système"),
            SystemAssets::load(rom).expect("images de System"),
        )
        .with_game(save.game.clone().expect("partie").to_bytes())
        .with_title(TitleAssets::load(rom).expect("écran-titre"))
        .with_demos(DemoAssets::load_all(rom).expect("démos")),
    )
}

/// 13.6 : une démo au large a le HUD des combats : l'écran du haut seul, la pendule au coin,
/// « Touch to Start!! » qui clignote. Témoin : l'écran du bas de la DS choisi, les deux écrans.
#[test]
fn the_demo_has_its_wide_hud() {
    use hadron_client::hud_wide::{HitTarget, HudArt, HudPainter, HudStyle, Place};
    let (Some(rom), Some(mut flow)) = (rom(), flow()) else {
        return;
    };
    flow = flow.already_started();
    flow.logos = None;
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    flow.enhancements.hud = HudStyle::Plates;
    flow.step = Step::DemoStart;
    let mut lit = [0, 0];
    for k in 0..200 {
        flow.tour(0, 2);
        let v = flow.hud().expect("le HUD dès le premier tour");
        lit[usize::from(v.to_start)] += 1;
        let clocks = v.labels.iter().filter(|l| l.place == Place::Clock).count();
        assert_eq!(clocks, 1, "tour {k} : la pendule au coin");
    }
    assert!(lit.iter().all(|&n| n > 20), "l'icône clignote : {lit:?}");
    let art = HudArt::load(rom).expect("images");
    let frame = |flow: &Adventure| {
        let v = flow.hud().expect("HUD");
        HudPainter::default().frame(&flow.enhancements, &v, &art, 0)
    };
    let shown = frame(&flow).expect("feuille");
    assert!(shown.single_screen && shown.wide_touch, "un seul écran");
    flow.enhancements.widescreen = false;
    assert!(
        frame(&flow).is_none_or(|f| !f.single_screen && !f.wide_touch),
        "le témoin"
    );
    flow.enhancements.widescreen = true;
    // Un clic n'importe où la coupe, et le titre revient.
    let Some(HitTarget::Tap(x, y)) = shown.hit_at(20.0, 20.0) else {
        panic!("toute l'image se clique");
    };
    (flow.touching, flow.touch_at) = (true, (x, y));
    flow.tour(0, 2);
    flow.touching = false;
    let title = (0..60).any(|_| {
        flow.tour(0, 2);
        flow.step == Step::Title
    });
    assert!(title, "le titre après le clic");
}

/// L'écran du haut au premier tour d'un titre, qui sort du blanc ou du noir : son premier
/// pixel, clair ou sombre.
fn corner(flow: &Adventure) -> &'static str {
    let (top, _) = flow.screens();
    match top[..3].iter().map(|&c| u32::from(c)).sum::<u32>() {
        600.. => WHITE,
        ..=96 => BLACK,
        _ => "ni blanc ni noir",
    }
}

/// Joue sans rien toucher jusqu'à la prochaine démo installée ; rend les ouvertures du titre
/// passées, chacune avec la couleur de sa première image.
fn wait_for_demo(flow: &mut Adventure) -> Vec<&'static str> {
    let mut openings = Vec::new();
    for _ in 0..20_000 {
        let opening = matches!(flow.step, Step::TitleStart(0));
        flow.tour(0, flow.frames_per_tour());
        if opening {
            openings.push(corner(flow));
        }
        if flow.step == Step::Demo {
            return openings;
        }
    }
    panic!("aucune démo en 20 000 tours");
}

/// Joue la démo installée jusqu'au titre, avec la touche de `press` lue à la fin de son tour ;
/// rend ses tours, si un film (l'ouverture) a joué entre elle et le titre, et la couleur de la
/// première image du titre.
fn play_demo(flow: &mut Adventure, press: Option<(usize, Buttons)>) -> (usize, bool, &'static str) {
    let mut tours = 1;
    while flow.step == Step::Demo {
        let keys = match press {
            Some((at, keys)) if at == tours => keys.bits(),
            _ => 0,
        };
        flow.tour(keys, 2);
        tours += 1;
        if let Some((at, Buttons::A)) = press
            && tours == at + 2
        {
            // Lue à la fin du tour `at`, la touche coupe la démo au tour suivant.
            let phase = flow.demo.as_ref().expect("démo").training.bout.phase;
            assert_eq!(phase, Phase::Leaving { result: 0xB }, "la démo coupée");
        }
        assert!(tours < 5_000, "la démo ne finit pas");
    }
    // Allée au bout, `Main` rejoue le film d'ouverture avant le titre.
    let film = flow.step == Step::Movie;
    while flow.step == Step::Movie {
        flow.tour(0, flow.frames_per_tour());
    }
    assert_eq!(flow.step, Step::TitleStart(0), "le titre sur « appuie »");
    // Le tour du titre installé.
    flow.tour(0, 1);
    (tours, film, corner(flow))
}

const WHITE: &str = "blanc";
const BLACK: &str = "noir";

/// Amélioration PC `skip_intro` sur une partie neuve, dont le menu n'a que *Story* : dès le premier
/// tour, l'écran-titre sur « appuie », comme à la fin du film d'ouverture (jeu de sons des écrans,
/// musique du titre, sortie du blanc).
#[test]
fn skip_intro_opens_the_title_of_a_new_game() {
    let Some(mut flow) = flow_from_scratch() else {
        return;
    };
    flow.enhancements.skip_intro = true;
    assert_eq!(flow.step, Step::Logos);
    flow.tour(0, flow.frames_per_tour());
    assert_eq!(
        flow.step,
        Step::TitleStart(0),
        "le titre, sans logos ni film"
    );
    use hadron_sim::sound::SoundRequest;
    assert!(flow.sounds.contains(&SoundRequest::SetLoad(2)));
    assert!(
        flow.sounds.contains(&SoundRequest::Bgm(0x34)),
        "la musique du titre"
    );
    flow.tour(0, 1);
    assert_eq!(corner(&flow), WHITE);
}

/// Amélioration PC `skip_intro` sur une partie commencée : dès le premier tour, le menu principal
/// (pas même « appuie »), au noir, avec la musique du titre. Témoin : `quick_start` seul, qui ne
/// saute que le choix de la sauvegarde, garde les logos.
#[test]
fn skip_intro_opens_the_main_menu() {
    use hadron_sim::sound::SoundRequest;
    use hadron_sim::title::State;
    let Some(mut flow) = flow() else { return };
    flow.enhancements.skip_intro = true;
    flow.tour(0, flow.frames_per_tour());
    assert_eq!(flow.step, Step::TitleStart(2));
    assert!(flow.sounds.contains(&SoundRequest::Bgm(0x34)), "la musique");
    flow.tour(0, 1);
    assert_eq!(corner(&flow), BLACK);
    for _ in 0..60 {
        flow.tour(0, 1);
    }
    let screen = &flow.title.as_ref().expect("titre").screen;
    assert_eq!((screen.state, screen.choice), (State::Menu, 0), "sur Story");

    let Some(mut quick) = self::flow() else {
        return;
    };
    quick.enhancements.quick_start = true;
    quick.tour(0, quick.frames_per_tour());
    assert_eq!(quick.step, Step::Logos, "Quick start garde les logos");
}

/// Une partie jamais commencée (état 0), avec l'écran-titre.
fn flow_from_scratch() -> Option<Adventure> {
    crate::day1_flow::new_game_flow()
}

#[test]
#[ignore = "lent : trois démos entières ; --include-ignored à la clôture"]
fn the_title_wait_plays_the_demos_in_the_order_of_main() {
    let Some(mut flow) = flow() else { return };
    // Le lancement (logos, film d'ouverture), au blanc ; place 0 : la démo 1, au bout ; le
    // film d'ouverture, le titre au blanc.
    assert_eq!(wait_for_demo(&mut flow), vec![WHITE], "au lancement");
    assert_eq!(
        play_demo(&mut flow, None),
        (TOURS[0], true, WHITE),
        "démo 1"
    );
    // Place 1 (le Garage, sauté : le film d'ouverture) : le titre au blanc ; place 2 : la démo 2.
    assert_eq!(wait_for_demo(&mut flow), vec![WHITE], "après la démo 1");
    assert_eq!(
        play_demo(&mut flow, None),
        (TOURS[1], true, WHITE),
        "démo 2"
    );
    // Place 3 (le film n° 3, puis l'ouverture), place 4 (le Garage, sauté : l'ouverture) ;
    // place 0 : la démo 1 de nouveau.
    assert_eq!(
        wait_for_demo(&mut flow),
        vec![WHITE, WHITE],
        "après la démo 2"
    );
    assert_eq!(
        play_demo(&mut flow, None),
        (TOURS[0], true, WHITE),
        "démo 1, encore"
    );
}

#[test]
#[ignore = "lent (≈ 36 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn a_real_key_stops_the_demo() {
    let Some(mut flow) = flow() else { return };
    wait_for_demo(&mut flow);
    // A au tour 300 : le fondu de la phase `0xC`, 16 tours, puis le titre au noir, sans film.
    let (tours, film, color) = play_demo(&mut flow, Some((300, Buttons::A)));
    assert_eq!(
        (tours, film, color),
        (300 + 1 + 16, false, BLACK),
        "A coupe la démo"
    );
    // Témoin : X n'est pas dans le masque (`0xB`) : la démo 2 va au bout, puis l'ouverture.
    wait_for_demo(&mut flow);
    let (tours, film, _) = play_demo(&mut flow, Some((300, Buttons::X)));
    assert_eq!((tours, film), (TOURS[1], true), "X ne coupe rien");
}

/// La touche lue avant le premier tour du combat (celle du tour qui ouvre la démo) le coupe
/// déjà : la phase `0xC` dès le tour 1 `[CRA][CONFIRMÉ M6-c0 : relevé demo_cut, A à l'image du
/// tour 1 : coupée au tour 1]`. Témoin : sans touche, la démo continue.
#[test]
fn a_key_read_before_the_first_tour_stops_the_demo_at_once() {
    for (keys, cut) in [(Buttons::A, true), (Buttons::NONE, false)] {
        let Some(mut flow) = flow() else { return };
        for _ in 0..20_000 {
            if flow.step == Step::DemoStart {
                break;
            }
            flow.tour(0, flow.frames_per_tour());
        }
        assert_eq!(flow.step, Step::DemoStart, "la démo s'ouvre");
        flow.tour(keys.bits(), 2);
        let phase = flow.demo.as_ref().expect("démo").training.bout.phase;
        assert_eq!(
            phase == Phase::Leaving { result: 0xB },
            cut,
            "{keys:?} : {phase:?}"
        );
    }
}

/// Les points (gauche, droite) d'un WAV 16 bits stéréo (`None` sans le fichier).
fn read_wav(path: &str) -> Option<Vec<[i16; 2]>> {
    let bytes = std::fs::read(crate::files::repo_root().join(path)).ok()?;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        if &bytes[at..at + 4] == b"data" {
            let data = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
            let (pairs, _) = data.as_chunks::<4>();
            let side = |a: u8, b: u8| i16::from_le_bytes([a, b]);
            return Some(
                pairs
                    .iter()
                    .map(|p| [side(p[0], p[1]), side(p[2], p[3])])
                    .collect(),
            );
        }
        at += 8 + size + size % 2;
    }
    None
}

/// Le son produit des démos (intermède « le son des écrans », partie d) : `--game` depuis le
/// lancement sans aucune touche, le son du jeu branché, jusqu'au titre qui suit la démo 1 ; nos
/// points passés à 44 100 Hz (`hadron_audio::resample`) contre le WAV du relevé
/// `demos` (même parcours) : leur enveloppe, seconde par seconde (voir le corps).
#[test]
#[ignore = "lent : une démo entière ; --include-ignored à la clôture"]
fn the_demo_sound_points_match_the_wav() {
    let Some(flow) = flow() else { return };
    let Some(wav) = read_wav("traces/sound_screens/demos/film.wav") else {
        eprintln!("WAV du relevé demos absent : test ignoré.");
        return;
    };
    let rom = rom().expect("ROM");
    let mut flow = flow
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique"))
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            crate::files::shared_rom().expect("ROM"),
        );
    let mut resampler = hadron_audio::resample::Resampler::new(44_100);
    let mut ours: Vec<[i16; 2]> = Vec::new();
    let mut seen_demo = false;
    // La seconde de notre son où commence le combat de la démo.
    let mut combat_at = None;
    for _ in 0..20_000 {
        flow.tour(0, flow.frames_per_tour());
        for chunk in flow.points.chunks(4096) {
            ours.extend(resampler.push(chunk));
        }
        if flow.step == Step::Demo && combat_at.is_none() {
            combat_at = Some(ours.len() / 44_100);
        }
        seen_demo |= flow.step == Step::Demo;
        if seen_demo && flow.title.is_some() {
            break;
        }
    }
    assert!(seen_demo, "la démo 1 a joué");
    // `DEMO_WAV=<fichier>` : nos points à 44 100 Hz, en brut (gauche, droite), pour les regarder.
    if let Ok(path) = std::env::var("DEMO_WAV") {
        let raw: Vec<u8> = ours
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        std::fs::write(path, raw).expect("écriture");
    }

    // Bit pour bit, rien ne se retrouve : notre envoi des commandes au pilote tombe à un instant
    // fixe du tour (Phase 9 : 83,7 % de points identiques en combat), une note qui part une
    // fraction d'image plus tôt décale toute sa forme d'onde. On juge donc l'enveloppe :
    // l'énergie de chaque image (735 points), seconde par seconde, placée dans celle du WAV par
    // la meilleure corrélation près de la place de la seconde d'avant ; le jeu perd des images à
    // ses chargements, pas nous : le décalage ne recule pas (à 4 images près).
    const FRAME: usize = 735;
    const SPAN: usize = 60;
    const SEARCH: isize = 240;
    let envelope = |points: &[[i16; 2]]| -> Vec<f64> {
        points
            .chunks(FRAME)
            .map(|c| {
                let sum: f64 = c
                    .iter()
                    .map(|p| f64::from(p[0]).powi(2) + f64::from(p[1]).powi(2))
                    .sum();
                (sum / (2.0 * c.len() as f64)).sqrt()
            })
            .collect()
    };
    let (ours_env, game_env) = (envelope(&ours), envelope(&wav));
    let correlation = |a: &[f64], b: &[f64]| -> f64 {
        let n = a.len() as f64;
        let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
        let cov: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
        let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
        let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
        if va == 0.0 || vb == 0.0 {
            0.0
        } else {
            cov / (va * vb).sqrt()
        }
    };
    let mut lag: isize = 0;
    let (mut judged, mut sum_corr, mut worst) = (0, 0.0, (1.0f64, 0usize));
    let (mut ours_level, mut game_level) = (0.0, 0.0);
    let mut lags = Vec::new();
    // Jugé jusqu'à 10 s après le début du combat : ensuite, les tours lents du combat du jeu (non
    // imités : nos tours de démo durent 2 images) décalent les bruitages par rapport à la
    // musique, que ce juge sans carnet ne peut pas suivre (le juge des appels de départ, lui,
    // suit les tours du jeu).
    let last = combat_at.expect("combat de la démo") + 10;
    for (n, span) in ours_env.chunks(SPAN).enumerate().take(last) {
        // Une seconde presque muette, ou trop plate pour se placer : non jugée.
        let mean = span.iter().sum::<f64>() / span.len() as f64;
        if mean < 200.0 || span.len() < SPAN {
            continue;
        }
        let at = (n * SPAN) as isize;
        let best = (lag - 4..=lag + SEARCH)
            .filter(|&l| at + l >= 0 && (at + l) as usize + SPAN <= game_env.len())
            .map(|l| {
                let start = (at + l) as usize;
                (l, correlation(span, &game_env[start..start + SPAN]))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((l, c)) = best else { continue };
        lag = l;
        lags.push(l);
        let start = (at + l) as usize;
        ours_level += span.iter().sum::<f64>();
        game_level += game_env[start..start + SPAN].iter().sum::<f64>();
        if c < worst.0 {
            worst = (c, n);
        }
        sum_corr += c;
        judged += 1;
    }
    let mean_corr = sum_corr / f64::from(judged.max(1));
    let level = ours_level / game_level.max(1.0);
    lags.dedup();
    eprintln!(
        "{} s de notre son ; {judged} secondes jugées : enveloppe corrélée à {mean_corr:.3} en \
         moyenne (pire : {:.3}, seconde {}) ; niveau nous / jeu : {level:.3} ; décalages (images) : \
         {lags:?}",
        ours.len() / 44_100,
        worst.0,
        worst.1
    );
    assert!(judged > 15, "trop peu de secondes jugées");
    assert!(mean_corr > 0.9, "enveloppe trop différente du WAV");
    assert!(
        (0.95..1.05).contains(&level),
        "niveau trop différent du WAV"
    );
}

/// Le son des démos (intermède « le son des écrans ») : depuis le lancement sans aucune touche,
/// jusqu'au titre qui suit la démo 1 allée au bout (le film d'ouverture rejoué), les demandes de
/// passage dans l'ordre du relevé `demos` (allumage, aucune touche).
#[test]
#[ignore = "lent : une démo entière ; --include-ignored à la clôture"]
fn the_demo_sounds_follow_the_game() {
    let Some(flow) = flow() else { return };
    let rom = rom().expect("ROM");
    let mut flow = flow.with_map_music(hadron_assets::map_music(rom, 0).expect("musique"));
    let mut sound = crate::sound_judge::SoundJudge::default();
    let mut seen_demo = false;
    for _ in 0..20_000 {
        flow.tour(0, flow.frames_per_tour());
        sound.add_unplaced(&flow.sounds);
        seen_demo |= flow.step == Step::Demo;
        // Le titre rouvert après la démo : son tour d'installation fait, on s'arrête.
        if seen_demo && flow.title.is_some() {
            break;
        }
    }
    assert!(seen_demo, "la démo 1 a joué");
    if let Some(n) = sound.check_passages_from("demos", true) {
        eprintln!("{n} demandes de passage identiques au jeu, dans l'ordre");
    }
}

/// L'aiguilleur reste petit : `--game` le déplace plusieurs fois sur la pile du fil principal
/// (1 Mo sous Windows) avant sa boucle. Avec la séance de démo dedans (49 Ko de plus), le
/// client débordait de sa pile ; elle est rangée dans une boîte.
#[test]
fn the_adventure_stays_small() {
    let size = std::mem::size_of::<Adventure>();
    assert!(size < 64 * 1024, "Adventure : {size} octets");
}
