//! Les démos du Garage dans une seule boucle du client (EXP-067, Garage, G7 parties d et e) :
//! l'aiguilleur (`Adventure`) ouvre la démo comme l'attente de l'écran-titre (`GarageDemoStart`)
//! et la joue **sans aucune touche** : le Garage lit celles de l'enregistrement (`grg01`,
//! `grg02`), sur la partie du mode de jeu 9. Chaque tour contre le carnet du jeu (la scène),
//! puis chaque capture contre l'image du client qu'elle montre, datée comme pour *Customize*
//! ([`crate::garage_cus_flow::Captures`]) ; l'icône « Touch to Start!! » comprise.
//!
//! Les images de chaque tour sont celles du carnet (`FramesSinceLastTick`), sauf au premier,
//! où le client compte 2 comme en jeu (le chargement du Garage, 11 images à la console, n'est
//! pas imité ; l'icône part avec les 9 de plus).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
use hadron_client::garage_scene::{GarageAssets, GarageDemoAssets};
use hadron_client::map_scene::MapScene;

use crate::files::{rom, trace};
use crate::garage_cus_flow::{Captures, swap_effects};
use crate::garage_flow::{garage_line, garage_tours};
use crate::sound_judge::SoundJudge;

fn check(rank: usize, dir: &'static str) {
    let Some(rom) = rom() else { return };
    let Some(text) = trace(format!("{dir}/garage.log")) else {
        return;
    };
    let (Some(saved), Some(save), Some(shared)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
        crate::files::shared_rom(),
    ) else {
        return;
    };
    let tours = garage_tours(&text);
    let swaps = swap_effects(&text);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("images de System"),
    )
    .with_garage(GarageAssets::load(&shared, &save).expect("Garage"))
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_garage_demos(GarageDemoAssets::load(rom).expect("démos du Garage"))
    .already_started()
    .with_sound(
        hadron_assets::BattleSound::screens(rom).expect("son du jeu"),
        crate::files::shared_rom().expect("ROM"),
    );
    flow.step = Step::GarageDemoStart(rank);
    let mut captures = Captures::new(dir, tours[0].image);
    // Le son : le relevé `demos` (allumage, aucune touche) ; le carnet compte ses images depuis
    // sa sauvegarde d'état, prise dans la même course (`#;départ;<image>`).
    let start: i64 = text
        .lines()
        .find_map(|l| l.strip_prefix("#;départ;"))
        .and_then(|l| l.split(';').next()?.parse().ok())
        .expect("ligne de départ");
    let images: Vec<i64> = tours.iter().map(|t| t.image).collect();
    let mut sound = SoundJudge::default();
    for (i, t) in tours.iter().enumerate() {
        let at = format!("{dir}, tour {i} (image {})", t.image);
        assert!(
            matches!(flow.step, Step::GarageDemoStart(_) | Step::GarageDemo),
            "{at} : la démo joue encore"
        );
        if flow.garage.is_some() {
            assert_eq!(garage_line(&flow), t.t[..10], "{at} : scène du Garage");
        }
        let frames = if i == 0 { 2 } else { t.t[10] as u16 };
        flow.tour(0, frames);
        if i == 0 {
            // La mise en place, pendant le chargement du Garage (une cinquantaine d'images
            // avant son premier tour noté).
            sound.add(
                t.image - 50,
                images.get(1).copied().unwrap_or(t.image),
                &mut flow,
            );
        } else {
            sound.add_at(&images, i, false, &mut flow);
        }
        if let Some(session) = flow.garage.as_ref() {
            captures.after_tour(i, session, &tours, &swaps);
            // `DEMO_2D=<image>:<dossier>` : l'OAM et les palettes du bas (moteur A) de ce tour.
            if let Ok(v) = std::env::var("DEMO_2D")
                && let Some((img, out)) = v.split_once(':')
                && t.image == img.parse::<i64>().unwrap()
            {
                let m = &session.screens.bottom;
                std::fs::write(format!("{out}/oam_nous.bin"), m.oam.to_bytes()).unwrap();
                std::fs::write(format!("{out}/pal_nous.bin"), &m.palette).unwrap();
            }
        }
    }
    assert!(
        flow.garage.is_none(),
        "{dir} : la démo finie avec le dernier tour"
    );
    eprintln!(
        "{dir} : {} tours dans la boucle, identiques au jeu",
        tours.len()
    );
    if let Some(n) = sound.check("demos", start) {
        eprintln!("{dir} : {n} demandes de son identiques au jeu");
    }
    captures.report();
    assert!(captures.same > 1000, "trop peu de captures comparées");
    assert!(captures.differ.is_empty(), "captures différentes");
}

/// `grg01` : *Customize*. Lent : dans la batterie complète (`--include-ignored`).
#[test]
#[ignore]
fn garage_demo_1_plays_in_one_loop() {
    check(0, "traces/menus/garage/demo1");
}

/// `grg02` : *Pose Robo*. Lent.
#[test]
#[ignore]
fn garage_demo_2_plays_in_one_loop() {
    check(1, "traces/menus/garage/demo2");
}

/// La 3D de la démo `grg01` contre les relevés de la puce (`garage_cus_view.lua`,
/// `traces/menus/garage/demo1_gpu/`) : au menu d'entrée, dans les listes, et au menu après
/// chaque retour d'une liste, où la réserve des numéros de polygone a mêlé ceux du décor et des
/// pièces (`hadron_client::poly_ids`). À chaque relevé, la liste du dernier tour dont l'échange
/// 3D a pris effet. Lent.
#[test]
#[ignore]
fn garage_demo_1_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let dir = "traces/menus/garage/demo1";
    let (Some(text), Some(gpu)) = (
        trace(format!("{dir}/garage.log")),
        trace("traces/menus/garage/demo1_gpu/garage_cus_view.log"),
    ) else {
        return;
    };
    let (Some(saved), Some(save), Some(shared)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
        crate::files::shared_rom(),
    ) else {
        return;
    };
    let tours = garage_tours(&text);
    let swaps = swap_effects(&text);
    let mut garage = GarageAssets::load(&shared, &save).expect("Garage");
    garage.painter.keep_list = true;
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("images de System"),
    )
    .with_garage(garage)
    .with_game(save.game.clone().expect("partie").to_bytes())
    .with_garage_demos(GarageDemoAssets::load(rom).expect("démos du Garage"));
    flow.step = Step::GarageDemoStart(0);
    let mut lists = Vec::new();
    for (i, t) in tours.iter().enumerate() {
        let frames = if i == 0 { 2 } else { t.t[10] as u16 };
        flow.tour(0, frames);
        let list = flow
            .garage_assets()
            .and_then(|a| a.painter.last_list.clone());
        lists.push((swaps.get(i).copied(), list));
    }
    let (mut same, mut total, mut ids, mut bad, mut off) = (0, 0, 0, 0, 0);
    for (&g, polys) in &crate::polys::read_game(&gpu) {
        // La puce est relevée à la fin de l'image `g` (`onframeend`) : un échange daté de `g`
        // n'y a pas encore pris effet.
        let Some(k) = lists.iter().rposition(|(s, _)| s.is_some_and(|s| s < g)) else {
            continue;
        };
        let Some(list) = &lists[k].1 else { continue };
        // Les numéros de polygone (bits 24 à 29) : le même ensemble ; et polygone par polygone
        // dans l'ordre d'envoi quand chaque numéro a autant de polygones des deux côtés.
        let hist = |v: Vec<u32>| {
            let mut h = std::collections::BTreeMap::new();
            for i in v {
                *h.entry(i).or_insert(0) += 1;
            }
            h
        };
        let id = |attr: u32| (attr >> 24) & 0x3F;
        let (hg, ho) = (
            hist(polys.iter().map(|p| id(p.attr)).collect()),
            hist(list.polygons.iter().map(|a| id(a.polygon.attr)).collect()),
        );
        assert!(
            hg.keys().eq(ho.keys()),
            "image {g} : numéros {hg:?} contre {ho:?}"
        );
        if hg == ho {
            for (n, (p, a)) in polys.iter().zip(&list.polygons).enumerate() {
                assert_eq!(
                    id(p.attr),
                    id(a.polygon.attr),
                    "image {g}, polygone {n} : numéro"
                );
                ids += 1;
            }
        }
        let report = crate::polys::compare(g, polys, list);
        // Le témoin : la liste du tour suivant (un tour de décalage) doit se voir.
        if let Some((_, Some(next))) = lists.get(k + 1) {
            let r = crate::polys::compare(g, polys, next);
            off += usize::from(r.identical != r.game);
        }
        same += report.identical;
        total += report.game;
        if report.identical != report.game {
            bad += 1;
            eprintln!(
                "image {g} (tour {k}) : {} identiques sur {}",
                report.identical, report.game
            );
        }
    }
    eprintln!(
        "{ids} numéros de polygone identiques au jeu ; {same} polygones identiques sur {total}, {bad} relevés en écart"
    );
    assert!(ids > 5000, "assez de polygones");
    assert_eq!((bad, same), (0, total), "relevés de la puce en écart");
    eprintln!("témoin (un tour plus tard) : {off} relevés en écart");
    assert!(off > 0, "le juge ne voit pas un tour de décalage");
}
