//! La 3D de *Diorama* contre le jeu (EXP-067, Garage, G6 partie d3) : *View Diorama*, *Pose
//! Robo* et la liste *Change Diorama* ; à chaque relevé de la puce de `garage_cus_view.lua`
//! (`traces/menus/garage/<film>_view/`), la maquette et le Robo du Garage rejoués par la
//! simulation (comme le juge de l'OAM) et suivis par `hadron_client::garage_dio_view::DioView`,
//! nos polygones contre ceux du jeu.
//!
//! `DIO_SHOW=film:image,…` détaille les relevés nommés (blocs manquants et en trop, réglages).
//! `DIO_AT=film:image:x:y` montre nos polygones dont le cadre contient le pixel `(x, y)` aux
//! derniers tours dessinés avant cette image (pour un écart des captures, sans relevé).
//! `DIO_VIEW=film:dossier` lit les relevés de la puce de ce film dans `traces/menus/garage/<dossier>`.
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_dio_view::{DioFrame, DioView};

use crate::files::{repo_root, rom};
use crate::garage_dio_oam::{read_dio_log, replay_with};
use crate::polys::{compare, read_game};

pub const FILMS: [&str; 3] = ["diorama", "diorama_list", "diorama_pose"];

#[test]
fn the_diorama_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let Some(input) = crate::garage_dio_input::pose_input(rom) else {
        return;
    };
    let save = hadron_formats::read_save(
        &std::fs::read(repo_root().join("traces/save/sram.bin")).expect("sauvegarde"),
    )
    .expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let show = std::env::var("DIO_SHOW").unwrap_or_default();
    let (mut same, mut total, mut dumps, mut listed, mut bad_dumps) = (0, 0, 0, 0, 0);
    for film in FILMS {
        let dir = repo_root().join("traces/menus/garage");
        let (Ok(text), Ok(log)) = (
            std::fs::read_to_string(dir.join(film).join("garage.log")),
            std::fs::read_to_string(
                dir.join(
                    std::env::var("DIO_VIEW")
                        .ok()
                        .and_then(|v| v.strip_prefix(&format!("{film}:")).map(str::to_owned))
                        .unwrap_or(format!("{film}_view")),
                )
                .join("garage_cus_view.log"),
            ),
        ) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let (_, flags, sessions) = read_dio_log(&text);
        let (mut parts, _) =
            crate::garage_cus_oam::film_parts(rom, &flags[..6.min(flags.len())], false);
        crate::garage_dio_input::film_dioramas(rom, &mut parts, film);
        let entry = parts.dioramas.lines[parts.diorama].file.clone();
        let mut view =
            DioView::new(rom, &saved.loadout, &saved.dirt, &entry, input.decor.dirs).expect("Robo");
        let mut drawn: Vec<(i64, Option<DioFrame>)> = Vec::new();
        for tours in &sessions {
            replay_with(&parts, &input, tours, |garage, t| {
                let end = t.flushed.unwrap_or(t.image + i64::from(t.frames));
                drawn.push((end, view.tour(garage)));
            });
        }
        if let Ok(at) = std::env::var("DIO_AT") {
            let f: Vec<&str> = at.split(':').collect();
            if f[0] == film {
                let (image, x, y): (i64, i32, i32) = (
                    f[1].parse().unwrap(),
                    f[2].parse().unwrap(),
                    f[3].parse().unwrap(),
                );
                let last = drawn.iter().rposition(|d| d.0 <= image).expect("tour");
                for (end, frame) in &drawn[last.saturating_sub(2)..=last] {
                    let Some(frame) = frame else { continue };
                    let list = view.robo(rom, frame).expect("Robo").draw_list();
                    eprintln!("tour fini à {end} :");
                    for (k, a) in list.polygons.iter().enumerate() {
                        let v = &a.polygon.vertices;
                        let (x0, x1) = (v.iter().map(|v| v.x).min(), v.iter().map(|v| v.x).max());
                        let (y0, y1) = (v.iter().map(|v| v.y).min(), v.iter().map(|v| v.y).max());
                        if x0 <= Some(x) && x1 >= Some(x) && y0 <= Some(y) && y1 >= Some(y) {
                            let corners: Vec<_> = v.iter().map(|v| (v.x, v.y, v.z, v.w)).collect();
                            eprintln!(
                                "  {k} attr {:08X} tex {:08X} w {} : {corners:?}",
                                a.polygon.attr, a.polygon.tex_param, a.polygon.w_buffer
                            );
                        }
                    }
                }
            }
        }
        for (&g, polys) in &read_game(&log) {
            let Some(at) = drawn.iter().rposition(|d| d.0 <= g) else {
                continue;
            };
            let Some(f) = &drawn[at].1 else { continue };
            let list = view.robo(rom, f).expect("Robo").draw_list();
            let report = compare(g, polys, &list);
            dumps += 1;
            listed += usize::from(!f.robo && f.draw == [[0; 12]; 20]);
            same += report.identical;
            total += report.game;
            if report.identical != report.game || report.ours != report.game {
                bad_dumps += 1;
                eprintln!(
                    "{film} {g} ({}, mode {}) : {} identiques sur {} (nous : {})",
                    f.diorama, f.mode, report.identical, report.game, report.ours
                );
                if show.split(',').any(|x| x == format!("{film}:{g}")) {
                    eprintln!(
                        "  manquants {:?}, en trop {:?}",
                        report.missing, report.extra
                    );
                    for e in report.errors.iter().take(3) {
                        eprintln!("  {e}");
                    }
                }
            }
        }
    }
    eprintln!(
        "{dumps} relevés ({listed} dans la liste) : {same} polygones identiques sur {total} ; \
         {bad_dumps} relevés en écart"
    );
    assert!(dumps > 200, "assez de relevés");
    assert_eq!(same, total);
}
