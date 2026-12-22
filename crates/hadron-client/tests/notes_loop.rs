//! Notes d'un bout à l'autre dans la boucle de `--game` (M6-c0, lot d, EXP-074) : la carte, le menu,
//! Notes, puis *Movies* (deux films sautés, trois combos) ou *Mission Battle* (une
//! mission gagnée), Notes, la carte ; les demandes de son contre celles du jeu (relevés
//! `teleport_sound.sh`), la partie à la fin contre sa dernière photo.
//!
//! Image : les autres juges regardent chaque pièce de la maison ; celui-ci fait la visite entière
//! avec les mêmes touches, et vérifie que toutes les portes mènent au bon endroit. Les chargements
//! de la console ne sont pas imités : nous arrivons en avance à chaque écran et attendons la touche,
//! donnée à l'image où le joueur du film l'a donnée.
//!
//! Sans ROM ni relevé, les tests l'annoncent et s'arrêtent.

use hadron_client::adventure_flow::{Adventure, NotesAssets, Step, StoryMovies, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;
use hadron_client::notes_scene::NotesArt;

use crate::assets_common::director::{dumped_film_save, resume_map};
use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom, shared_rom, trace};
use crate::mission_flow::{MAP_STATE, last_game_photo};

/// Joue le film `name` jusqu'à l'image `end` ; `mission` : la séance de combat rejouée par le juge
/// des combats, et l'image où l'écran qui l'a lancée revient ; `tail` : des touches fabriquées
/// (image, touches tenues 4 images) à la place de la fin du film, sans rien comparer au jeu. Rend
/// les étapes traversées.
fn play(name: &str, end: i64, mission: Option<i64>, tail: &[(i64, u16)]) -> Option<Vec<Step>> {
    Some(play_in(name, end, mission, tail, false)?.0)
}

/// [`play`], avec l'écran large (13.6) allumé dès la carte si `wide` ; rend aussi, après le retour
/// de la mission, les tours de la grille de *Mission Battle* et ceux montrés au large avec son HUD.
fn play_in(
    name: &str,
    end: i64,
    mission: Option<i64>,
    tail: &[(i64, u16)],
    wide: bool,
) -> Option<(Vec<Step>, usize, usize)> {
    let (rom, shared) = (rom()?, shared_rom()?);
    let dir = format!("traces/teleport/{name}/fight");
    let save = dumped_film_save(&dir)?;
    let mut keys = read_keys(&trace(format!("traces/teleport/{name}/play/play.keys"))?);
    if let Some(&(cut, _)) = tail.first() {
        keys.split_off(&cut);
        for &(image, held) in tail {
            keys.insert(image, (held, false));
            keys.insert(image + 4, (0, false));
        }
    }
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let (map, _) = resume_map(rom, &dir, &saved.player.0)?;
    let block = std::fs::read(repo_root().join(&dir).join("game.bin")).expect("partie en mémoire");
    let mut scene = MapScene::new(map, &saved);
    scene.load_map(rom).expect("carte posée");
    scene.assume_running();
    let mut flow = Adventure::new(
        scene,
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("System"),
    )
    .with_notes(NotesAssets {
        art: NotesArt::load(rom).expect("Notes"),
        tables: hadron_assets::load_advice_tables(rom).expect("listes de Notes"),
        progress: hadron_assets::notes_progress(rom, &save),
        args: hadron_assets::hero_sheet_args(rom, &save).expect("fiche du héros"),
    })
    .with_story_movies(StoryMovies::load(rom).expect("films"))
    .with_credits(hadron_client::credits_scene::CreditsArtSet::load(rom).expect("générique"))
    .with_garage(hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage"))
    .with_free_battle(
        shared.clone(),
        saved.loadout.clone(),
        Some(std::sync::Arc::new(save.clone())),
    )
    .with_game(block)
    .with_maps(shared)
    .already_started();
    if wide {
        flow.enhancements.widescreen = true;
        flow.enhancements.resolution = 4;
    }
    let (mut returned, mut grid, mut wide_grid) = (false, 0, 0);

    crate::sound_judge::start_hearing();
    // L'image du premier tour de chaque combat rejoué (`garage.log`, ligne `M` puis `K`).
    let log = trace(format!("{dir}/garage.log"))?;
    let mut demos = log.split("\nM;").skip(1).filter_map(|fight| {
        let line = fight.lines().find(|l| l.starts_with("K;"))?;
        line.split(';').nth(1)?.parse::<i64>().ok()
    });
    let mut steps = vec![flow.step];
    let mut image = 0;
    while image < end {
        if let (Step::FreeBattleStart, Some(back)) = (flow.step, mission) {
            use crate::day1_fight_frames::{Help, StoryFight, replay};
            let fight = StoryFight {
                dir: "traces/teleport/notes_missions/fight/",
                commander: "",
                rules: "",
                help: Help::FoeOneHp,
                mission: Some((3, 0)),
            };
            let t = replay(&fight, 0, Some(&mut flow)).expect("mission");
            assert!(t.logic > 100, "la mission : logique comparée");
            returned = true;
            image = back;
            steps.push(flow.step);
            continue;
        }
        let frames = flow.frames_per_tour();
        flow.tour(keys_at(&keys, image + 1).0, frames);
        crate::sound_judge::hear(&flow.sounds);
        image += i64::from(frames);
        if returned && flow.step == Step::MissionCheck {
            grid += 1;
            let shown = (flow.garage_hud()).and_then(|v| v.missions);
            let large = flow.screens_hd(false).0.0.len() == 342 * 192 * 4;
            if large && shown.is_some() {
                if shown.is_some_and(|v| v.open) && wide_grid == 30 {
                    crate::arcade_flow::wide_photo(&flow, &format!("{name}_grille_au_retour"));
                }
                wide_grid += 1;
            }
        }
        if steps.last() != Some(&flow.step) {
            steps.push(flow.step);
            // Son chargement n'est pas imité : le combat rejoué part à l'image du film.
            if flow.step == Step::Demo {
                image = demos.next().expect("combat du relevé");
            }
        }
    }
    eprintln!("{name} : {steps:?}");
    assert_eq!(flow.step, Step::Map, "{name} : revenu sur la carte");
    let sounds = crate::sound_judge::heard();
    if !tail.is_empty() {
        return Some((steps, grid, wide_grid));
    }
    crate::arcade_flow::check_sound(name, &sounds, film_start(name));
    let mut ours = flow.game.as_ref().expect("partie").0.clone();
    hadron_assets::store_map_state(&mut ours, &flow.map.field, 0);
    let theirs = last_game_photo(&dir).expect("photo de la partie");
    let wrong: Vec<String> = (0..ours.len().min(theirs.len()))
        .filter(|i| !MAP_STATE.contains(i) && ours[*i] != theirs[*i])
        .map(|i| format!("{i:X}"))
        .collect();
    assert!(wrong.is_empty(), "{name} : la partie {wrong:?}");
    Some((steps, grid, wide_grid))
}

/// L'image de l'émulateur où le film part (`F` de `teleport.log`).
fn film_start(name: &str) -> i64 {
    trace(format!("traces/sound_screens/{name}/teleport.log"))
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("F;"))
                .and_then(|n| n.parse().ok())
        })
        .unwrap_or(0)
}

#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_notes_movies_play_in_one_loop() {
    let Some(steps) = play("notes_movies", 6887, None, &[]) else {
        return;
    };
    let count = |step| steps.iter().filter(|&&s| s == step).count();
    assert_eq!(
        (count(Step::Movie), count(Step::Demo), count(Step::Credits)),
        (2, 3, 0)
    );
}

#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_notes_missions_play_in_one_loop() {
    let Some(steps) = play("notes_missions", 4565, Some(3804), &[]) else {
        return;
    };
    let count = |step| steps.iter().filter(|&&s| s == step).count();
    assert_eq!(
        (count(Step::FreeBattleStart), count(Step::MissionCheck)),
        (1, 2)
    );
}

/// 13.6 : le retour d'une vraie mission sur la grille de *Mission Battle* au large : `notes_missions`
/// rejoué avec l'écran large allumé dès la carte ; après le combat, chaque tour de *Mission Battle*
/// (la grille rouverte, puis la liste des groupes) est montré au large avec son HUD. Photo :
/// `out/garage_hud/notes_missions_grille_au_retour.png`. Témoin : le même relevé avec les écrans
/// de la DS, aucun tour au large.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_grid_is_wide_when_the_mission_comes_back() {
    let Some((steps, grid, wide_grid)) = play_in("notes_missions", 4565, Some(3804), &[], true)
    else {
        return;
    };
    let count = |step| steps.iter().filter(|&&s| s == step).count();
    assert_eq!(count(Step::FreeBattleStart), 1, "la mission jouée");
    assert!(grid > 30, "{grid} tours de la grille au retour");
    assert_eq!(wide_grid, grid, "chaque tour de la grille au large");
    let (_, grid, wide_grid) = play_in("notes_missions", 4565, Some(3804), &[], false).unwrap();
    assert!(grid > 30 && wide_grid == 0, "le témoin");
}

/// Le générique choisi dans *Movies* (la 7e ligne) se saute et rend Notes : touches fabriquées, le
/// film du relevé choisit un autre film à cette place.
#[test]
#[ignore = "lent : --include-ignored à la clôture d'une étape"]
fn the_credits_come_back_to_notes() {
    use hadron_sim::adventure::keys::{A, B};
    let tail = [(1541, A), (2200, A), (2700, B), (2800, B)];
    let Some(steps) = play("notes_movies", 3100, None, &tail) else {
        return;
    };
    let at = steps.iter().position(|&s| s == Step::Credits);
    let at = at.expect("le générique");
    assert_eq!(
        steps[at..],
        [
            Step::Credits,
            Step::NotesStart,
            Step::Notes,
            Step::MapReturn,
            Step::Map
        ]
    );
}

/// 13.6 : *Mission Battle* au large par la boucle du client : l'image élargie et son HUD, la souris,
/// la mission lancée (son combat n'a plus ce HUD), la sortie vers Notes. Témoin : le réglage éteint,
/// les deux écrans de la DS et une souris sans effet.
#[test]
fn mission_battle_has_its_wide_hud() {
    use hadron_client::garage_hud::MissionsValues;
    use hadron_sim::adventure::keys;
    use hadron_sim::garage::Pick;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(save) = dumped_film_save("traces/teleport/notes_missions/fight") else {
        return;
    };
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let open = || {
        let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
        let mut flow = Adventure::new(
            MapScene::new(town, &saved),
            save.system.clone().expect("bloc système"),
            SystemAssets::load(rom).expect("System"),
        )
        .with_notes(NotesAssets {
            art: NotesArt::load(rom).expect("Notes"),
            tables: hadron_assets::load_advice_tables(rom).expect("listes de Notes"),
            progress: hadron_assets::notes_progress(rom, &save),
            args: hadron_assets::hero_sheet_args(rom, &save).expect("fiche du héros"),
        })
        .with_free_battle(shared.clone(), saved.loadout.clone(), None)
        .with_game(save.game.clone().expect("partie").to_bytes())
        .already_started();
        flow.enhancements.widescreen = true;
        flow.enhancements.resolution = 4;
        flow.step = Step::MissionCheckStart;
        flow
    };
    let tours = |flow: &mut Adventure, key: u16, pick: Option<Pick>, n: usize| {
        for k in 0..n {
            flow.garage_pick = pick.filter(|_| k == 0);
            flow.tour(if k == 0 { key } else { 0 }, 1);
        }
    };
    let missions = |flow: &Adventure| -> Option<MissionsValues> { flow.garage_hud()?.missions };
    let wide = |flow: &Adventure| {
        let ((top, bottom), _) = flow.screens_hd(true);
        assert_eq!(bottom.len(), 256 * 192 * 4, "l'écran du bas de la DS");
        top.len() == 342 * 192 * 4
    };
    let mut flow = open();
    tours(&mut flow, 0, None, 80);
    let v = missions(&flow).expect("les groupes");
    assert!(wide(&flow) && !v.open && v.group == 0);
    crate::notes_flow::show_on_the_gpu(&mut flow, 4);
    flow.enhancements.ds_screens = [WidePart::Notes].into();
    tours(&mut flow, 0, Some(Pick::Entry(2)), 4);
    assert!(missions(&flow).is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    assert_eq!(missions(&flow).expect("groupes").group, 0, "sans effet");
    tours(&mut flow, keys::B, None, 60);
    assert!(missions(&flow).is_none(), "Notes");
    assert!(flow.notes.is_some() && flow.garage_hud().expect("Notes").notes.is_some());
    // Une mission réussie de cette partie (celle du relevé : le groupe 3, la première), relancée à la
    // souris.
    let mut flow = open();
    tours(&mut flow, 0, None, 80);
    tours(&mut flow, 0, Some(Pick::Entry(3)), 4);
    tours(&mut flow, 0, Some(Pick::Line(0)), 40);
    let v = missions(&flow).expect("la grille");
    assert!(v.open && v.playable && (v.group, v.rank) == (3, 0));
    for _ in 0..200 {
        if flow.step != Step::MissionCheck {
            break;
        }
        tours(&mut flow, 0, Some(Pick::Line(0)), 60);
    }
    assert!(!matches!(flow.step, Step::MissionCheck | Step::NotesStart));
    tours(&mut flow, 0, None, 60);
    assert!(missions(&flow).is_none(), "le combat n'a plus ce HUD");
}

/// La sauvegarde d'essai de *Mission Battle* : `out/essai-items.sav` (toutes les pièces), où deux
/// missions sur trois sont réussies et une sur six tentée seulement → `out/essai-missions.sav`.
#[test]
#[ignore = "fabrique out/essai-missions.sav"]
fn make_the_missions_trial_save() {
    let Some(rom) = rom() else { return };
    let Ok(mut chip) = std::fs::read(repo_root().join("out/essai-items.sav")) else {
        eprintln!("out/essai-items.sav absent : rien de fabriqué.");
        return;
    };
    let read = hadron_formats::read_save(&chip).expect("sauvegarde");
    let mut block = read.game.expect("bloc de partie").to_bytes();
    let groups = hadron_assets::mission_check::GROUPS;
    for (k, (group, rank)) in (0..groups)
        .flat_map(|g| (0..16).map(move |r| (g, r)))
        .enumerate()
    {
        let mission = hadron_assets::mission(rom, group, rank).expect("mission");
        // Son octet d'état (`SUBJECT_FLAGS`) : 3 réussie, 1 tentée, 0 jamais.
        block[0x2E88 + mission.row] = [3, 3, 1, 3, 3, 0][k % 6];
    }
    hadron_formats::write_block(&mut chip, hadron_formats::BlockKind::Game, &block)
        .expect("bloc de partie");
    std::fs::write(repo_root().join("out/essai-missions.sav"), &chip).expect("écriture");
    // Relue : *Mission Battle* est dans Notes, et ses missions réussies se relancent.
    let save = hadron_formats::read_save(&chip).expect("relue");
    let block = save.game.as_ref().expect("partie").to_bytes();
    let set = hadron_client::mission_check_scene::MissionCheckArtSet::load(rom).expect("écran");
    let cards = hadron_assets::mission_check::mission_cards(rom, &block, &set.system);
    let ready = cards
        .iter()
        .flatten()
        .filter(|c| c.state & 2 != 0 && c.owned);
    assert_eq!(ready.count(), 54);
    let notes = hadron_sim::notes::NotesScreen::new(
        Default::default(),
        hadron_assets::load_advice_tables(rom).expect("listes"),
        hadron_assets::notes_progress(rom, &save),
    );
    assert_eq!(notes.rows.len(), 5, "les cinq rubriques");
}
