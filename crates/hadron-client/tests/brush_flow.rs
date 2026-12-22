//! Le concours de nettoyage dans la boucle du client (12.5, B5, EXP-073) : chaque film du
//! développeur rejoué entier par `Adventure`, depuis sa photo de départ : la carte, la question
//! de MANB, `BrushBattle`, le tirage, l'établi (le stylet et la manette du carnet du concours),
//! la fin, la carte reprise ; la partie à la fin du film, puis chaque image contre la capture.
//!
//! Image : la même console, mais tout passe par notre boucle : c'est le script de MANB qui ouvre
//! le concours, notre tirage qui choisit le Robo, notre établi qui chronomètre, et le concours qui
//! rend la carte avec le rang et le gain.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::brush_contest::BrushAssets;
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_difftest::read_brush_log;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::fingerprint::fingerprint;
use crate::shop_flow::captured;

/// L'établi dans l'ordre de la ligne `U` du carnet (comme le juge de B3).
fn polish_line(p: &hadron_sim::garage::polish::Polish) -> Vec<i64> {
    let mut v = vec![
        i64::from(p.view_mode),
        i64::from(p.spot),
        i64::from(p.flags & 0x3C),
        p.cloth as i64,
        i64::from(p.wear),
    ];
    v.extend(p.counts.iter().map(|&c| i64::from(c)));
    v.extend(p.segments.values.iter().map(|&c| i64::from(c)));
    v
}

/// Ce qui est compté.
#[derive(Default, Debug)]
struct Tally {
    map_tours: usize,
    brush_tours: usize,
    map_same: usize,
    map_total: usize,
    brush_same: usize,
    brush_total: usize,
    /// Les images de la carte différentes.
    map_bads: Vec<i64>,
    /// Les octets de la partie différents de la photo de fin du jeu.
    block_bads: Vec<usize>,
    bads: Vec<i64>,
}

/// Le film `name` (`traces/brush/<name>/shots`, carnet du concours dans `<name>-brush`) ;
/// `contests` : le nombre de concours joués (0 : la question refusée) ; `talked` : la photo prise
/// après une réplique.
fn judge(name: &str, contests: usize, talked: bool) -> Option<Tally> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/brush/{name}/shots");
    let (Some(save), Some(film)) = (dumped_film_save(&dir), trace(format!("{dir}/map_film.log")))
    else {
        eprintln!("{dir} absent : test ignoré.");
        return None;
    };
    let log = trace(format!("traces/brush/{name}-brush/shots/brush_film.log")).unwrap_or_default();
    let (brush, _) = read_brush_log(&log);
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (start, full) = resume_map(rom, &dir, &saved.player.0)?;
    let mut scene = MapScene::new(start, &saved);
    scene.load_map(rom).expect("carte posée");
    // Les films enchaînés partent après une réplique de MANB : ses fenêtres posées (la dernière
    // colonne se voit, comme `shop_flow`), sans assombrissement.
    scene.field.dialog.talk_windows = talked;
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo de la fiche");
    scene.show_robo(&mut robo);
    let block = save.game.as_ref().expect("partie").to_bytes();
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(block)
    .with_maps(shared.clone())
    .with_brush(BrushAssets::load(shared).expect("concours"))
    .already_started();

    let ts = crate::day1_map_frames::tours(&film[film.find("\nT;").expect("premier tour") + 1..]);
    let mut tally = Tally::default();
    let mut drawn: Vec<(usize, u64, Option<u64>)> = Vec::new();
    // (image du tour, première image, seconde).
    let mut brush_drawn: Vec<(i64, u64, u64)> = Vec::new();
    let mut opened = 0;
    let mut n = 0;
    while n + 1 < ts.len() {
        let (now, next) = (&ts[n], &ts[n + 1]);
        flow.tour(next.keys, next.tick.unwrap_or(now.since));
        match flow.step {
            Step::Map => {
                let (top, bottom) = flow.screens_at(false);
                let at = crate::day1_map_frames::start(&ts, n + 1) + 2;
                if std::env::var("HADRON_FILM").is_ok_and(|f| f == name) {
                    crate::shop_flow::save_pair(&dir, at - 2, at + 3, |_| {
                        (top.clone(), bottom.clone())
                    });
                }
                let first = flow.has_first_image().then(|| {
                    let (t, b) = flow.screens_at(true);
                    fingerprint(&t, &b)
                });
                drawn.push((n + 1, fingerprint(&top, &bottom), first));
            }
            Step::BrushStart => {
                opened += 1;
                assert!(!brush.is_empty(), "{name} : un concours sans carnet");
                for (k, t) in brush.iter().enumerate() {
                    let after = brush.get(k + 1);
                    assert_eq!(
                        flow.brush.as_ref().map(|s| polish_line(&s.scene.polish)),
                        (k > 0)
                            .then(|| {
                                let mut g = t.polish.clone();
                                g[2] &= 0x3C;
                                g
                            })
                            .or_else(|| flow.brush.as_ref().map(|s| polish_line(&s.scene.polish))),
                        "{name}, tour {k} du concours : l'établi (nous, le jeu)"
                    );
                    if let Some(s) = flow.brush.as_ref() {
                        assert_eq!(
                            (i64::from(s.scene.polish.busy), flow.map.field.rand.state()),
                            (t.busy, t.rand),
                            "{name}, tour {k} du concours : occupation, générateur"
                        );
                    }
                    let (was_down, down, x, y, delta) = t.stylus();
                    flow.touch_was_down = was_down;
                    flow.touching = down;
                    flow.touch_at = (x, y);
                    flow.touch_delta = Some(delta);
                    // Les touches que lit la fin du tour : celles du tour suivant (la carte
                    // après le dernier).
                    flow.tour(after.map_or(next.keys, |a| a.pad[3]), t.frames as u16);
                    tally.brush_tours += 1;
                    if after.is_some() {
                        let (t1, b1) = flow.screens_at(true);
                        let (t2, b2) = flow.screens_at(false);
                        brush_drawn.push((t.image, fingerprint(&t1, &b1), fingerprint(&t2, &b2)));
                    }
                }
                flow.touching = false;
                flow.touch_was_down = false;
                flow.touch_delta = None;
                assert_eq!(
                    flow.step,
                    Step::MapReturn,
                    "{name} : la carte après le concours"
                );
                // La carte reprise, son premier tour.
                flow.tour(next.keys, 2);
                eprintln!(
                    "{name} : concours de {} tours, la carte reprise",
                    brush.len()
                );
            }
            other => panic!(
                "{name}, tour {n} (image {}) : étape inattendue {other:?}",
                now.image
            ),
        }
        if let Some(t) = full.iter().find(|t| t.image == next.image) {
            assert_eq!(
                crate::assets_common::director::anim_lines(&flow.map.field),
                t.anims,
                "{name}, après le tour {n} (image {}) : les chibis",
                now.image
            );
        }
        assert_eq!(
            (flow.map.field.state, flow.map.field.rand.state()),
            (next.state, next.rand),
            "{name}, après le tour {n} (image {}) : l'état et le générateur de la carte",
            now.image
        );
        tally.map_tours += 1;
        n += 1;
    }
    assert_eq!(opened, contests, "{name} : concours joués");
    // La partie à la fin du film : l'argent, les variables (rang, gain), les chiffons, le dernier
    // tiré.
    // Les variables de la carte rendues au bloc comme quand elle est rangée ; l'état rangé
    // lui-même et les variables d'origine des scripts ne sont pas comparés (comme `mission_flow`).
    let mut ours = flow.game.as_ref().expect("partie").0.clone();
    hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
    let end = std::fs::read(repo_root().join(&dir).join("game_end.bin")).expect("partie du jeu");
    let differ: Vec<usize> = (0..ours.len().min(end.len()))
        .filter(|i| !crate::mission_flow::MAP_STATE.contains(i))
        .filter(|&i| ours[i] != end[i])
        .collect();
    tally.block_bads = differ;
    // La carte, comme `shop_flow`.
    let start = |k: usize| crate::day1_map_frames::start(&ts, k);
    for w in drawn.windows(2) {
        let (from, to) = (start(w[0].0) + 2, start(w[1].0) + 2);
        if to - from > 100 {
            continue;
        }
        for g in from..to {
            let Some(game) = captured(&dir, g) else {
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
    // Le concours (B4) : la première image d'un tour à son image + 3 (sa 3D, la 2D d'avant), la
    // seconde ensuite.
    for w in brush_drawn.windows(2) {
        let (from, to) = (w[0].0 + 3, w[1].0 + 3);
        for g in from..to {
            let Some(game) = captured(&dir, g) else {
                continue;
            };
            tally.brush_total += 1;
            let ours = if g == from { w[0].1 } else { w[0].2 };
            if game == ours {
                tally.brush_same += 1;
            } else if tally.bads.len() < 60 {
                tally.bads.push(g);
            }
        }
    }
    eprintln!("{name} : {tally:?}");
    Some(tally)
}

#[test]
#[ignore = "lent (≈ 50 s) : --include-ignored à la clôture d'une étape"]
fn the_brush_contest_films_play_in_one_loop() {
    let (mut brush_bad, mut brush_tours) = (0, 0);
    for (name, contests, talked) in [
        ("brush-refus", 0, false),
        ("brush-rapide", 1, true),
        ("brush-lent", 1, true),
        ("brush-abandon", 1, true),
    ] {
        let Some(t) = judge(name, contests, talked) else {
            return;
        };
        assert_eq!(
            t.block_bads,
            Vec::<usize>::new(),
            "{name}, la partie : {t:?}"
        );
        assert_eq!(t.map_same, t.map_total, "{name}, la carte : {t:?}");
        brush_bad += t.brush_total - t.brush_same;
        brush_tours += t.brush_tours;
    }
    assert_eq!(brush_tours, 807 + 1679 + 189, "tours du concours joués");
    // décision : 46 images du concours restent différentes : les 43 restes bornés de B4
    // (`brush_contest_frames`, chargement et balayage de la console) et la première image de chaque
    // concours (dans le chargement de l'écran, non imité).
    assert!(
        brush_bad <= 46,
        "images du concours : {brush_bad} différentes"
    );
}

/// La partie au départ du film `name` (devant MANB), reprise dans la boucle, au large.
fn wide_flow(name: &str) -> Option<Adventure> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/brush/{name}/shots");
    let save = dumped_film_save(&dir)?;
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (start, _) = resume_map(rom, &dir, &saved.player.0)?;
    let mut scene = MapScene::new(start, &saved);
    scene.load_map(rom).expect("carte posée");
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(save.game.as_ref().expect("partie").to_bytes())
    .with_maps(shared.clone())
    .with_brush(BrushAssets::load(shared).expect("concours"))
    .with_name_entry(
        hadron_client::name_entry_scene::NameEntryArt::load(rom).expect("écran du nom"),
    )
    .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 4;
    Some(flow)
}

/// Le concours de nettoyage au large (13.6, P3), dans la boucle : MANB interrogé (A), l'établi sous
/// son HUD, le Robo propre, le bandeau, un clic ; la carte revient avec le rang et la prime du jeu
/// dans ses variables. Témoin : le HUD des menus éteint, les écrans de la DS.
#[test]
fn the_brush_contest_has_its_wide_hud() {
    use hadron_sim::adventure::keys::A;
    let Some(mut flow) = wide_flow("brush-rapide") else {
        eprintln!("relevé absent : test ignoré.");
        return;
    };
    let tour = |flow: &mut Adventure, key: u16| flow.tour(key, flow.frames_per_tour());
    let wide = |flow: &Adventure| flow.screens_hd(false).1[0].is_some();
    let polish = |flow: &Adventure| flow.garage_hud().and_then(|v| v.polish);
    let opened = (0..1500).any(|k| {
        tour(&mut flow, if k % 10 == 0 { A } else { 0 });
        flow.step == Step::Brush
    });
    assert!(opened, "MANB ouvre le concours");
    let request = flow.map.field.scene.brush.clone().expect("la demande");
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    assert!(wide(&flow) && polish(&flow).is_some_and(|p| p.contest));
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::Contest].into();
    tour(&mut flow, 0);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    // Propre, sauf la poitrine, presque.
    {
        let session = flow.brush.as_mut().expect("le concours");
        let seg = &mut session.scene.polish.segments;
        let chest = seg.table.bones[2];
        let edge = (0..256).rfind(|&v| seg.level(v) == 1).expect("le seuil");
        for (k, v) in seg.values.iter_mut().enumerate() {
            *v = if chest.contains(&(k as u16)) {
                edge + 1
            } else {
                0
            };
        }
    }
    tour(&mut flow, A);
    for _ in 0..40 {
        tour(&mut flow, 0);
    }
    flow.touching = true;
    for k in 0..12 {
        flow.touch_at = (118 + 6 * (k % 4), 90 + 4 * (k % 3));
        tour(&mut flow, 0);
    }
    flow.touching = false;
    let result = (0..200).find_map(|_| {
        tour(&mut flow, 0);
        polish(&flow)?.result.filter(|r| r.open >= 1.0)
    });
    let result = result.expect("le bandeau");
    for _ in 0..60 {
        tour(&mut flow, 0);
    }
    assert_eq!(flow.step, Step::Brush, "le bandeau attend");
    tour(&mut flow, A);
    let back = (0..60).any(|_| {
        tour(&mut flow, 0);
        flow.step == Step::Map
    });
    assert!(back, "la carte");
    let vars = &flow.map.field.scene.vars;
    let var = |n: i32| vars[n as usize];
    assert_eq!(var(request.rank_var), 3 - result.won as i32);
    assert_eq!(var(request.gain_var), result.gains[result.won]);
}

/// L'écran du nom au large (13.6, N1), dans la boucle. Témoin : le HUD des menus éteint.
#[test]
fn the_name_entry_has_its_wide_hud() {
    let Some(mut flow) = wide_flow("brush-rapide") else {
        eprintln!("relevé absent : test ignoré.");
        return;
    };
    flow.step = Step::NameEntryStart;
    let wide = |flow: &Adventure| flow.screens_hd(false).0.0.len() == 342 * 192 * 4;
    for _ in 0..60 {
        flow.tour(0, 1);
    }
    assert_eq!(flow.frames_per_tour(), 1);
    let keyboard = flow.garage_hud().and_then(|v| v.data).expect("le clavier");
    assert!(wide(&flow) && keyboard.player);
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::Name].into();
    flow.tour(0, 1);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
}

/// Fabrique la sauvegarde d'essai du concours, `out/essai-concours.sav` (jamais versionnée) : la
/// sauvegarde du développeur (`rom/cra-usa.sav`, intouchée) avec la partie du départ de
/// `brush-rapide` : `--game --no-title` y reprend devant MANB (A lui parle).
#[test]
#[ignore = "fabrique out/essai-concours.sav pour l'essai du développeur"]
fn make_the_contest_trial_save() {
    use crate::files::repo_root;
    let Some(flow) = wide_flow("brush-rapide") else {
        eprintln!("relevé absent : rien de fabriqué.");
        return;
    };
    let dir = repo_root().join("traces/brush/brush-rapide/shots");
    let mut block = std::fs::read(dir.join("save_game.bin")).expect("partie");
    hadron_assets::store_map_state(&mut block, &flow.map.field, 0);
    // (Une partie en cours : la photo, prise en mémoire, peut porter 0, une partie neuve.)
    block[0x14..0x18].copy_from_slice(&1i32.to_le_bytes());
    let mut chip = std::fs::read(repo_root().join("rom/cra-usa.sav")).expect("sauvegarde");
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    let out = repo_root().join("out/essai-concours.sav");
    std::fs::write(&out, &chip).expect("écriture");
    // Relue comme au lancement, puis A : MANB ouvre le concours.
    let rom = rom().expect("ROM");
    let save = hadron_formats::read_save(&chip).expect("sauvegarde relue");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie relue");
    let block = save.game.as_ref().expect("partie").to_bytes();
    let scene = hadron_client::adventure_flow::resumed_map(rom, &block, &saved).expect("carte");
    let shared = shared_rom().expect("ROM");
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_game(block)
    .with_maps(shared.clone())
    .with_brush(BrushAssets::load(shared).expect("concours"))
    .already_started();
    let opened = (0..1500).any(|k| {
        flow.tour(
            if k % 10 == 0 && k > 40 {
                hadron_sim::adventure::keys::A
            } else {
                0
            },
            2,
        );
        flow.step == Step::Brush
    });
    assert!(opened, "A, depuis la sauvegarde, mène au concours");
    eprintln!("{} : fabriquée et vérifiée", out.display());
}
