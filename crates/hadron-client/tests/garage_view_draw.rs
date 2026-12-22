//! La 3D du menu du Garage contre le jeu (EXP-067, Garage, G1 partie d) : le socle du diorama
//! porté et le Robo de l'équipement (`hadron_client::garage_robo::ShownRobo::load_garage`), sous
//! la caméra fixe des menus ; à chaque relevé de la puce de `tools/bizhawk-lua/garage_view.lua`
//! (`traces/menus/garage/view/garage_view.log`, film `garage_menu.keys`), nos polygones contre
//! ceux du jeu. La scène est immobile dans le menu (mêmes polygones à chaque relevé).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_robo::{POSE_FILE, ShownRobo};

use crate::files::{repo_root, rom};
use crate::polys::{compare, read_game};

const LOG: &str = "traces/menus/garage/view/garage_view.log";

#[test]
fn the_garage_scene_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let Ok(log) = std::fs::read_to_string(repo_root().join(LOG)) else {
        eprintln!("{LOG} absent : test ignoré.");
        return;
    };
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let pose = hadron_assets::plain_file(rom, POSE_FILE).expect("pose");
    let robo = ShownRobo::load_garage(rom, &saved.loadout, &saved.dirt, &pose, "DIO00_2")
        .expect("Robo du Garage");
    let ours = robo.draw_list();
    let game = read_game(&log);
    let (mut same, mut total, mut dumps) = (0, 0, 0);
    for (&g, polys) in &game {
        if polys.is_empty() {
            continue;
        }
        let report = compare(g, polys, &ours);
        dumps += 1;
        if report.identical != report.game || report.ours != report.game {
            eprintln!(
                "relevé {g} : {} identiques sur {} (nous : {}) ; manquants {:?}, en trop {:?}",
                report.identical, report.game, report.ours, report.missing, report.extra
            );
            for e in report.errors.iter().take(3) {
                eprintln!("  {e}");
            }
        }
        same += report.identical;
        total += report.game;
    }
    eprintln!("{dumps} relevés : {same} polygones identiques sur {total}");
    assert!(total > 0, "aucun polygone relevé");
    assert_eq!(same, total, "polygones différents du jeu");
}

/// Le témoin : le Robo de la fiche de la carte (sa caméra, sans socle) doit différer à chaque
/// relevé.
#[test]
fn the_map_robo_is_seen_by_the_garage_judge() {
    let Some(rom) = rom() else { return };
    let Ok(log) = std::fs::read_to_string(repo_root().join(LOG)) else {
        return;
    };
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let pose = hadron_assets::plain_file(rom, POSE_FILE).expect("pose");
    let map = ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose).expect("Robo de la carte");
    let ours = map.draw_list();
    for (&g, polys) in read_game(&log).iter().filter(|(_, p)| !p.is_empty()) {
        let report = compare(g, polys, &ours);
        assert!(
            report.identical < report.game,
            "relevé {g} : le témoin passe"
        );
    }
}
