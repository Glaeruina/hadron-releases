//! Le combat libre dans la boucle du client (EXP-070, 11.4) : la carte jouée avec les touches du
//! film de la défaite (`traces/npc/lose/map_film.log`) jusqu'à la demande de combat, puis la
//! page *Enemy* d'entrée (A), l'écran d'avant-combat (*Garage* aller-retour par A puis B ;
//! START : *Battle*), puis le combat libre monté par `Adventure` et joué sans touche jusqu'au
//! coup d'envoi ; puis, nos PV à 1 comme dans le relevé, la défaite, *TRY AGAIN? Yes*, START, la
//! seconde défaite, *TRY AGAIN? No* et le retour sur la carte. Le son : nos passages (pile,
//! jeu de sons, musiques, arrêts), dans l'ordre, contre ceux du jeu (`npc_lose`, intermède
//! « le son des écrans » : `screens_sound.py`).
//!
//! Image : un essai de la porte, de bout en bout, sans fenêtre : parler à `boyc`, dire *No*,
//! reparler, *Yes*, la marche, le cube, puis le combat qui part depuis le cube.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::enhancements::WidePart;
use hadron_client::map_scene::MapScene;

use crate::files::{rom, shared_rom, trace};
use crate::sound_judge::SoundJudge;
use hadron_sim::sound::SoundRequest;

const MAP_FILM: &str = "traces/npc/lose/map_film.log";

/// Les tours de la carte jusqu'au départ du combat : image, touches lues à la fin du tour.
fn map_tours(text: &str) -> Vec<(i64, u16)> {
    let mut out: Vec<(i64, u16)> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => {
                let image: i64 = f[1].parse().expect("image");
                if out.last().is_some_and(|&(last, _)| image - last > 4) {
                    break;
                }
                out.push((image, 0));
            }
            "K" => {
                if let Some(t) = out.last_mut() {
                    t.1 = u16::from_str_radix(f[1], 16).expect("hexa");
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
#[ignore = "lent (≈ 31 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_free_battle_starts_from_the_map() {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(text) = trace(MAP_FILM) else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    // Le script du jour de la partie (EXP-071, 12.2 b), comme `map_app`.
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique de la carte"))
        .with_game(save.game.as_ref().expect("partie").to_bytes())
        .already_started()
        .with_sound(
            hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
            shared_rom().expect("ROM"),
        );
    let mut sound = SoundJudge::default();
    let mut tour = |flow: &mut Adventure, keys: u16| {
        flow.tour(keys, 2);
        sound.add_unplaced(&flow.sounds);
    };
    to_enemy_page(&mut flow, &text, &mut tour);
    // Nos PV à 1 pour les combats (comme `npc_one_hp.lua`).
    flow.free_battle
        .as_mut()
        .expect("combat libre")
        .set_one_hp(hadron_sim::training::OneHp {
            ours: true,
            foe: false,
        });
    let mode = |flow: &Adventure| flow.free_battle.as_ref().and_then(|s| s.garage_mode());
    let mut press = |flow: &mut Adventure, key: u16, until: &dyn Fn(&Adventure) -> bool| {
        for n in 0..3000 {
            tour(flow, if n % 2 == 0 { key } else { 0 });
            if until(flow) {
                return n;
            }
        }
        panic!("l'étape n'est pas venue");
    };
    let ready = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .is_some_and(|s| s.at_ready_screen())
    };
    let n = press(&mut flow, 1, &ready);
    eprintln!("page Enemy : fermée par A, l'écran au tour {n}");
    // *Garage* (le curseur y est au départ) : A, le Garage au mode 2 ; B le quitte.
    let n = press(&mut flow, 1, &|f: &Adventure| mode(f) == Some(2));
    eprintln!("Garage d'avant-combat ouvert au tour {n}");
    let n = press(&mut flow, 2, &ready);
    eprintln!("Garage quitté, l'écran au tour {n}");
    // START (une touche neuve un tour sur deux) valide *Battle* ; l'appel différé et le fondu
    // de sortie, puis le combat.
    let fighting = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .is_some_and(|s| !s.at_ready_screen())
    };
    let left = press(&mut flow, 8, &fighting);
    eprintln!("écran d'avant-combat : sorti vers le combat au tour {left}");
    // Sans touche : le lancement part seul ; le coup d'envoi en moins de 700 tours.
    let launched = |flow: &Adventure| flow.free_battle.as_ref().is_some_and(|s| !s.launching());
    let n = press(&mut flow, 0, &launched);
    eprintln!("combat libre : le coup d'envoi donné au tour {n}");
    assert!((400..700).contains(&n), "le lancement a duré ({n} tours)");
    // La défaite (le premier coup reçu), la scène de fin passée par A, *TRY AGAIN? Yes*
    // (le choix par défaut) : l'écran d'avant-combat.
    let n = press(&mut flow, 1, &ready);
    eprintln!("première défaite, TRY AGAIN? Yes : l'écran au tour {n}");
    let n = press(&mut flow, 8, &fighting);
    eprintln!("START : le second combat au tour {n}");
    // La seconde défaite ; la croix et A ensemble : *No* choisi et validé, la carte.
    let map = |flow: &Adventure| flow.free_battle.is_none();
    let n = press(&mut flow, 0x10 | 1, &map);
    eprintln!("seconde défaite, TRY AGAIN? No : la carte au tour {n}");
    tour(&mut flow, 0);
    assert_eq!(flow.step, Step::Map, "retour sur la carte");
    if let Some(n) = sound.check_passages("npc_lose") {
        eprintln!("{n} passages du son identiques au jeu, dans l'ordre");
    }
    // La fiche Story rendue à la carte : deux défaites de plus (`add_battle_record`, jugé contre
    // le relevé des blocs dans `battle_record`).
    let mut expected = save.game.as_ref().expect("partie").to_bytes();
    for _ in 0..2 {
        hadron_assets::add_battle_record(
            rom,
            &mut expected,
            &saved.loadout,
            "stage001",
            hadron_sim::bout::Verdict::Loss,
        );
    }
    let (block, _) = flow.game.as_ref().expect("partie en mémoire");
    let story = 0x5438..0x5438 + 0x27C;
    assert_eq!(
        block[story.clone()],
        expected[story],
        "fiche Story après deux défaites"
    );
    eprintln!("fiche Story : deux défaites de plus, comme le jeu");
    // Le résultat du combat dans la variable 0x72 : 2 (défaite), comme la dernière photo du
    // relevé des blocs (`traces/npc/blocks_lose/blocks.log`).
    let at = hadron_assets::game_var_at(0x72);
    assert_eq!(
        block[at..at + 4],
        2i32.to_le_bytes(),
        "variable 0x72 : le résultat"
    );
}

/// La carte jouée avec les touches du film jusqu'à la demande de combat, puis le départ : le
/// combat libre ouvert sur sa page *Enemy* d'entrée (mode 4).
fn to_enemy_page(flow: &mut Adventure, text: &str, tour: &mut dyn FnMut(&mut Adventure, u16)) {
    // La carte : les touches que chaque tour lit à sa fin (celles du tour suivant du carnet).
    let tours = map_tours(text);
    let mut played = 0;
    let mut states = Vec::new();
    for pair in tours.windows(2) {
        tour(flow, pair[1].1);
        played += 1;
        if states.last() != Some(&flow.map.field.state) {
            states.push(flow.map.field.state);
        }
        if flow.step != Step::Map {
            break;
        }
    }
    eprintln!("carte : {played} tours, états {states:?}");
    // La scène a eu lieu : la réplique (7), la question (0x10…), la marche, le départ.
    assert!(
        states.contains(&7) && states.contains(&0x12),
        "la scène s'est jouée"
    );
    // Le départ en fondu, puis le combat.
    for _ in 0..40 {
        if flow.free_battle.is_some() {
            break;
        }
        tour(flow, 0);
    }
    assert!(
        flow.free_battle.is_some(),
        "le combat libre a commencé (pas : {:?})",
        flow.step
    );
    // La page *Enemy* d'entrée (mode 4).
    let mode = flow.free_battle.as_ref().and_then(|s| s.garage_mode());
    assert_eq!(mode, Some(4), "la page Enemy d'abord");
}

/// 13.6 : le HUD au large du Garage d'avant un combat, par le vrai chemin (la carte, le combat
/// libre) : la page *Enemy*, l'écran d'avant-combat, puis notre Garage, où la souris
/// choisit une pièce. Témoin : le réglage éteint, les deux écrans de la DS.
#[test]
fn the_pre_battle_garage_has_its_wide_hud() {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(text) = trace(MAP_FILM) else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_game(day)
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .already_started();
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 2;
    let mut tour = |flow: &mut Adventure, keys: u16| flow.tour(keys, 2);
    to_enemy_page(&mut flow, &text, &mut tour);
    // L'image au large : la 3D en haut, élargie ; rien en bas.
    let wide = |flow: &Adventure| {
        let (_, [top, bottom]) = flow.screens_hd(false);
        top.is_some_and(|r| r.back_wide.is_some()) && bottom.is_none()
    };
    for _ in 0..10 {
        tour(&mut flow, 0);
    }
    let foe = flow
        .garage_hud()
        .and_then(|v| v.foe)
        .expect("la page Enemy");
    assert!(foe.shown && wide(&flow));
    flow.enhancements.ds_screens = [WidePart::Battles].into();
    tour(&mut flow, 0);
    assert!(flow.garage_hud().is_none() && !wide(&flow), "le témoin");
    flow.enhancements.ds_screens.clear();
    let press = |flow: &mut Adventure, key: u16, until: &dyn Fn(&Adventure) -> bool| {
        for n in 0..600 {
            tour(flow, if n % 2 == 0 { key } else { 0 });
            if until(flow) {
                return;
            }
        }
        panic!("l'étape n'est pas venue");
    };
    press(&mut flow, 1, &|f| {
        (f.free_battle.as_ref()).is_some_and(|s| s.at_ready_screen())
    });
    // L'écran d'avant-combat : l'arène au large et son menu ; le stylet sur *Garage* l'ouvre.
    for _ in 0..20 {
        tour(&mut flow, 0);
    }
    let ready = flow.garage_hud().and_then(|v| v.ready);
    let ready = ready.expect("l'écran d'avant-combat");
    assert!(ready.row.len() == 2 && ready.question.is_none() && wide(&flow));
    assert!(ready.name.contains("Arena") && !ready.text.is_empty());
    // *Garage* : notre Robo.
    press(&mut flow, 1, &|f| {
        (f.free_battle.as_ref()).is_some_and(|s| s.garage_mode() == Some(2))
    });
    press(&mut flow, 0, &|f| {
        f.garage_hud()
            .is_some_and(|v| v.entry.is_some() && v.light == 1.0)
    });
    let values = flow.garage_hud().expect("notre Garage");
    assert!(values.battle && values.foe.is_none() && wide(&flow));
    assert_eq!(values.entry, Some(0));
    flow.garage_pick = Some(hadron_sim::garage::Pick::Entry(3));
    flow.tour(0, 2);
    let entry = flow.garage_hud().and_then(|v| v.entry);
    assert_eq!(entry, Some(3), "le pod, à la souris");
}

/// *Test Fire* du Garage d'avant-combat (`UpperLoopB`, état `0xF`) : R au menu lance
/// l'entraînement avec nos pièces, Start y met fin et rouvre ce Garage sur la même entrée ; depuis
/// une liste, la pièce essayée n'est pas posée, et l'on revient à la même ligne ; le combat reste
/// à jouer. Le son : une pile par essai, rendue à sa fin. Avant, *Test* ramenait à l'écran
/// d'avant-combat sans essai.
#[test]
fn test_fire_in_the_pre_battle_garage_comes_back_to_it() {
    use hadron_sim::garage::Pick;
    use hadron_sim::sound::Music;
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(text) = trace(MAP_FILM) else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_game(day)
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .already_started();
    // La liste entière à la souris : le HUD au large.
    flow.enhancements.widescreen = true;
    flow.enhancements.resolution = 2;
    let mut pile = 0i32;
    let mut tour = |flow: &mut Adventure, keys: u16| {
        flow.tour(keys, 2);
        let trial = flow
            .free_battle
            .as_ref()
            .is_some_and(|s| s.trial_session().is_some());
        for sound in &flow.sounds {
            pile += match sound {
                SoundRequest::BgmPush => 1,
                SoundRequest::Music(Music::Resume) => -1,
                _ => 0,
            };
        }
        (trial, pile)
    };
    to_enemy_page(&mut flow, &text, &mut |flow, keys| {
        tour(flow, keys);
    });
    let mut until = |flow: &mut Adventure, key: u16, done: &dyn Fn(&Adventure) -> bool| {
        for n in 0..900 {
            let (_, pile) = tour(flow, if n % 2 == 0 { key } else { 0 });
            if done(flow) {
                return pile;
            }
        }
        panic!("l'étape n'est pas venue");
    };
    let fight = |f: &Adventure| f.free_battle.as_ref().expect("combat").garage_mode();
    let trial =
        |f: &Adventure| (f.free_battle.as_ref()).is_some_and(|s| s.trial_session().is_some());
    let calm = |f: &Adventure| {
        (f.free_battle.as_ref())
            .and_then(|s| s.garage_session())
            .is_some_and(|s| s.garage.ready && s.garage.fade.brightness() == 0)
    };
    until(&mut flow, 1, &|f| {
        (f.free_battle.as_ref()).is_some_and(|s| s.at_ready_screen())
    });
    until(&mut flow, 1, &|f| fight(f) == Some(2));
    until(&mut flow, 0, &|f| {
        calm(f) && f.garage_hud().is_some_and(|v| v.entry.is_some())
    });
    // Le pod, puis R : l'essai.
    flow.garage_pick = Some(Pick::Entry(3));
    let pile = until(&mut flow, 0, &|f| {
        calm(f) && f.garage_hud().is_some_and(|v| v.entry == Some(3))
    });
    let worn = saved.loadout.clone();
    assert_eq!(
        until(&mut flow, 0x100, &trial),
        pile + 1,
        "la musique empilée"
    );
    let session = flow.free_battle.as_ref().expect("combat");
    assert_eq!(session.robos()[0].body, worn.body, "nos pièces");
    assert_ne!(session.robos()[1].body, worn.body, "le mannequin");
    assert!(flow.garage_hud().is_none());
    for _ in 0..40 {
        flow.tour(0, 2);
    }
    assert!(trial(&flow), "l'essai joue");
    // Start le quitte : le même Garage, sur le pod.
    let back = until(&mut flow, 8, &|f| fight(f) == Some(2));
    assert_eq!(back, pile, "la musique rendue");
    until(&mut flow, 0, &|f| {
        calm(f) && f.garage_hud().is_some_and(|v| v.entry.is_some())
    });
    assert_eq!(
        flow.garage_hud().and_then(|v| v.entry),
        Some(3),
        "sur le pod"
    );
    // Depuis la liste des guns : un autre gun possédé, essayé sans être posé.
    flow.garage_pick = Some(Pick::Entry(1));
    flow.tour(0, 2);
    flow.garage_pick = Some(Pick::Entry(1));
    until(&mut flow, 0, &|f| {
        calm(f) && f.garage_hud().is_some_and(|v| v.list.is_some())
    });
    let session = flow.free_battle.as_ref().and_then(|s| s.garage_session());
    let parts = &session.expect("Garage").garage.parts;
    let worn_gun = parts.equipped[1];
    let other = (0..parts.catalogs[1].lines.len())
        .find(|&k| k != worn_gun && parts.catalogs[1].lines[k].flags & 3 == 3)
        .expect("un autre gun possédé");
    let file = parts.catalogs[1].lines[other].file.clone();
    flow.garage_pick = Some(Pick::Line(other));
    flow.tour(0, 2);
    until(&mut flow, 0, &calm);
    until(&mut flow, 0x100, &trial);
    let session = flow.free_battle.as_ref().expect("combat");
    assert_eq!(session.robos()[0].gun, file, "le gun essayé");
    until(&mut flow, 8, &|f| fight(f) == Some(2));
    until(&mut flow, 0, &calm);
    let session = flow.free_battle.as_ref().and_then(|s| s.garage_session());
    let garage = &session.expect("Garage").garage;
    assert!(garage.in_list && garage.list.slot == 1, "la liste des guns");
    assert_eq!(garage.list.line(&garage.parts.catalogs[1]), Some(other));
    assert_eq!(garage.parts.equipped[1], worn_gun, "pas posé");
}

/// Les deux sens de la partie (EXP-070) : le combat libre part du Robo de la partie en mémoire
/// (pas de celui du lancement), et ce que le Garage d'avant-combat (mode 2) y change revient à la
/// carte avec le combat remonté sur la nouvelle pièce.
#[test]
fn the_pre_battle_garage_writes_the_game() {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(text) = trace(MAP_FILM) else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    // Le script du jour de la partie (EXP-071, 12.2 b), comme `map_app`.
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    // La partie en mémoire diffère du fichier : un autre gun (comme après un Garage de la carte
    // non sauvé).
    let mut game = save.game.clone().expect("partie");
    assert_ne!(saved.loadout.gun, "gun004", "un gun différent du fichier");
    game.set_loadout_name(0, 1, "gun004");
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_garage(garage)
        .with_game(game.to_bytes())
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .already_started();
    let mut tour = |flow: &mut Adventure, keys: u16| flow.tour(keys, 2);
    to_enemy_page(&mut flow, &text, &mut tour);
    let robos = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .map(|s| s.robos()[0].clone())
            .expect("combat libre")
    };
    assert_eq!(
        robos(&flow).gun,
        "gun004",
        "le combat part de la partie en mémoire"
    );
    let mode = |flow: &Adventure| flow.free_battle.as_ref().and_then(|s| s.garage_mode());
    let ready = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .is_some_and(|s| s.at_ready_screen())
    };
    let press = |flow: &mut Adventure, key: u16, until: &dyn Fn(&Adventure) -> bool| {
        for n in 0..3000 {
            flow.tour(if n % 2 == 0 { key } else { 0 }, 2);
            if until(flow) {
                return n;
            }
        }
        panic!("l'étape n'est pas venue");
    };
    press(&mut flow, 1, &ready);
    press(&mut flow, 1, &|f: &Adventure| mode(f) == Some(2));
    let equipped = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .and_then(|s| s.garage_session())
            .map(|s| s.garage.parts.equipped)
    };
    let wait = |flow: &mut Adventure, key: u16, n: usize| {
        flow.tour(key, 2);
        (0..n).for_each(|_| flow.tour(0, 2));
    };
    // Le fondu d'ouverture, puis *Customize* : bas (le gun), A (sa liste).
    let before = equipped(&flow).expect("Garage ouvert");
    wait(&mut flow, 0, 40);
    wait(&mut flow, 0x80, 10);
    wait(&mut flow, 1, 40);
    // Ligne par ligne vers le bas, A sur chacune : la première pièce possédée est posée.
    for _ in 0..12 {
        wait(&mut flow, 0x80, 20);
        wait(&mut flow, 1, 40);
        if equipped(&flow) != Some(before) {
            break;
        }
    }
    let after = equipped(&flow).expect("Garage ouvert");
    assert_ne!(after[1], before[1], "un autre gun posé");
    // B : la liste, puis le Garage (un B de plus ouvrirait la question de *Quit*).
    wait(&mut flow, 2, 40);
    for _ in 0..3 {
        if ready(&flow) {
            break;
        }
        wait(&mut flow, 2, 80);
    }
    assert!(ready(&flow), "retour à l'écran d'avant-combat");
    let ours = robos(&flow);
    eprintln!("Robo du combat après le Garage : {ours:?}");
    assert_ne!(ours.gun, "gun004", "le combat remonté avec le nouveau gun");
    // Le résultat d'un combat gagné avant (défaut de l'essai du jour 1 : *Quit* le gardait, et
    // la partition le prenait pour une victoire).
    let at = hadron_assets::game_var_at(0x72);
    if let Some((block, _)) = flow.game.as_mut() {
        block[at..at + 4].copy_from_slice(&1i32.to_le_bytes());
    }
    flow.map.field.scene.vars[0x72] = 1;
    // *Quit* : B (la question *Quit the battle?*, sur *Yes*), A ; la carte (comme le relevé
    // `npc_quit.keys` : B 150 tours après le retour du Garage).
    wait(&mut flow, 0, 150);
    for key in [2u16, 1] {
        wait(&mut flow, key, 80);
    }
    // Le retour : la partition finit sans réplique (la carte jamais à l'état 7).
    let mut talked = false;
    for _ in 0..200 {
        talked |= flow.step == Step::Map && flow.map.field.state == 7;
        flow.tour(0, 2);
    }
    assert!(
        !talked,
        "aucune réplique après Quit (relevé npc_quit, EXP-070)"
    );
    assert_eq!(
        flow.step,
        Step::Map,
        "retour sur la carte ; écran, Garage : {:?}",
        flow.free_battle
            .as_ref()
            .map(|s| (s.at_ready_screen(), s.garage_mode(), s.launching()))
    );
    let (block, _) = flow.game.as_ref().expect("partie en mémoire");
    let names = hadron_formats::GameBlock::from_bytes(block)
        .expect("partie")
        .loadout_names(0);
    eprintln!("partie rendue à la carte : {names:?}");
    assert_eq!(
        names[1], ours.gun,
        "le gun du Garage d'avant-combat rangé dans la partie"
    );
    // Aucun combat : la variable 0x72 vaut 0 (relevé `npc_quit`, EXP-070 ; `GameFlowLoop` l'écrit
    // même si elle valait autre chose).
    assert_eq!(block[at..at + 4], [0; 4], "variable 0x72 après Quit");
    assert_eq!(
        flow.map.field.scene.vars[0x72], 0,
        "variable 0x72 de la carte après Quit"
    );
}

/// Les images du jeu dans le relevé du son `npc_garage_start` (M6-a, `screens_sound.py`) : le son
/// 7 de Start au Garage (appelant `0x020E7E6C`), la musique empilée (`push`), le jeu de sons
/// du combat (`L3`). `None` sans relevé.
fn garage_start_images() -> Option<(i64, i64, i64)> {
    let text = trace("traces/sound_screens/npc_garage_start/sound.log")?;
    let image = |kind: &str, value: &str, caller: Option<&str>| {
        text.lines().find_map(|line| {
            let f: Vec<&str> = line.split(';').collect();
            (f.len() > 3
                && f[0] == kind
                && f[3] == value
                && caller.is_none_or(|c| f.last() == Some(&c)))
            .then(|| f[2].parse::<i64>().expect("image"))
        })
    };
    let start = image("sC", "7", Some("020E7E6C"))?;
    let push = text.lines().find_map(|line| {
        let f: Vec<&str> = line.split(';').collect();
        let i = f.get(2)?.parse::<i64>().ok()?;
        (f[0] == "sK" && f[3] == "push" && i > start).then_some(i)
    })?;
    let load = image("sL", "3", None)?;
    Some((start, push, load))
}

/// Start dans le Garage d'avant-combat (mode 2, drapeau `0x20` : `GarageTopInputStartBattle`)
/// lance le combat sans repasser par l'écran d'avant-combat (résultat 8, état `0xD`) `[CRA][code
/// lu]`, comme le relevé `npc_garage_start` : son 7, puis la musique empilée et le jeu de sons
/// du combat.
#[test]
#[ignore = "lent (la carte jouée jusqu'au combat) : --include-ignored à la clôture d'une étape"]
fn start_in_the_pre_battle_garage_fights() {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Some(text) = trace(MAP_FILM) else { return };
    let Some((start, push, load)) = garage_start_images() else {
        return;
    };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        return;
    };
    let mut town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let day = save.game.as_ref().expect("partie").to_bytes();
    hadron_assets::install_day_script(rom, &mut town.field, &day, &saved.player.0)
        .expect("script du jour");
    town.field.scene.token = 60;
    let block = save.system.clone().expect("bloc système");
    let system = SystemAssets::load(rom).expect("images de System");
    let garage = hadron_client::garage_scene::GarageAssets::load(&shared, &save).expect("Garage");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, system)
        .with_garage(garage)
        .with_game(day)
        .with_free_battle(
            shared,
            saved.loadout.clone(),
            Some(std::sync::Arc::new(save.clone())),
        )
        .already_started();
    let mut tour = |flow: &mut Adventure, keys: u16| flow.tour(keys, 2);
    to_enemy_page(&mut flow, &text, &mut tour);
    let mode = |flow: &Adventure| flow.free_battle.as_ref().and_then(|s| s.garage_mode());
    let ready = |flow: &Adventure| {
        flow.free_battle
            .as_ref()
            .is_some_and(|s| s.at_ready_screen())
    };
    let press = |flow: &mut Adventure, key: u16, until: &dyn Fn(&Adventure) -> bool| {
        for n in 0..3000 {
            flow.tour(if n % 2 == 0 { key } else { 0 }, 2);
            if until(flow) {
                return n;
            }
        }
        panic!("l'étape n'est pas venue");
    };
    press(&mut flow, 1, &ready);
    press(&mut flow, 1, &|f: &Adventure| mode(f) == Some(2));
    // Le fondu d'ouverture fini, Start (0x8) : les tours jusqu'au combat, avec leurs sons.
    (0..40).for_each(|_| flow.tour(0, 2));
    flow.tour(0x8, 2);
    let mut heard = vec![(0, flow.sounds.clone())];
    let mut fighting = None;
    for n in 1..200 {
        flow.tour(0, 2);
        heard.push((n, flow.sounds.clone()));
        let session = flow.free_battle.as_ref().expect("combat libre");
        assert!(
            !session.at_ready_screen(),
            "l'écran d'avant-combat revenu (tour {n})"
        );
        if session.garage_mode().is_none() && session.launching() {
            fighting = Some(n);
            break;
        }
    }
    let fighting = fighting.expect("le combat n'est pas parti");
    let at = |want: &dyn Fn(&SoundRequest) -> bool| {
        heard
            .iter()
            .find(|(_, s)| s.iter().any(want))
            .map(|&(n, _)| n)
    };
    // L'origine : le tour du son 7 (la manette est lue au tour d'après la touche).
    let ok = at(&|s| *s == SoundRequest::Screen(7)).expect("le son 7 de Start");
    assert!(ok <= 1, "le son 7 au tour de Start ou au suivant ({ok})");
    let pushed = at(&|s| *s == SoundRequest::BgmPush).expect("musique empilée") - ok;
    let loaded = at(&|s| *s == SoundRequest::SetLoad(3)).expect("jeu de sons du combat") - ok;
    eprintln!(
        "Start : combat au tour {fighting} ; musique empilée à + {} images (jeu : + {}), jeu de \
         sons 3 à + {} (jeu : + {})",
        pushed * 2,
        push - start,
        loaded * 2,
        load - start
    );
    // Reste borné : un tour de moins que le jeu (le passage à l'état `0xD` d'`UpperLoopB`, que
    // notre boucle fait dans le tour de sortie du Garage) ; le jeu de sons 3 part 17 images après
    // la pile chez le jeu (le chargement du combat), avec elle chez nous, comme après *Battle*.
    assert!(
        (push - start) - pushed * 2 <= 2 && pushed * 2 <= push - start,
        "la musique empilée, à un tour près"
    );
    assert_eq!(loaded, pushed, "le jeu de sons du combat, avec la pile");
}
