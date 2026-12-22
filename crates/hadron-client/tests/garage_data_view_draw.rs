//! Le Robo de l'aperçu des tiroirs contre le jeu (EXP-067, Garage, G4 partie d5) : les films
//! de *Load / Save Garage Data* rejoués par `hadron_sim::garage::Garage`, et
//! `PartViewLook::load_garage` qui dessine le socle du diorama et le Robo de l'équipement (le
//! tiroir de la ligne pendant une liste : **le modèle de chaque pièce, même non possédée**) ; à
//! chaque relevé de la puce de `garage_cus_view.lua` pendant une liste ou le clavier, nos
//! polygones contre ceux du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::part_view::PartViewLook;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Parts};
use hadron_sim::part_view::PartView;

use crate::files::{repo_root, rom};
use crate::garage_data_oam::{film_start, input};
use crate::polys::{compare, read_game};

/// (film, relevé de la puce) des deux films.
const FILMS: [(&str, &str); 2] = [("data", "data_view"), ("data_locked", "data_locked_view")];

struct Drawn {
    flushed: i64,
    shown: bool,
    view: PartView,
    lines: [usize; 5],
}

/// Les lignes `lines` dessinées : leurs modèles sous leur propre nom, salis à leur rang, sur
/// le diorama porté.
fn look_of(
    rom: &Rom,
    parts: &Parts,
    game: &hadron_formats::GameBlock,
    lines: [usize; 5],
) -> PartViewLook {
    let names: [String; 5] =
        std::array::from_fn(|k| parts.catalogs[k].lines[lines[k]].file.clone());
    let dirt = hadron_assets::dirt_of_lines(game, lines);
    let diorama = crate::garage_replay::diorama(game);
    PartViewLook::load_garage(
        rom,
        [&names[0], &names[1], &names[2], &names[3], &names[4]],
        &dirt,
        [false; 5],
        &diorama,
    )
    .expect("Robo de l'aperçu")
}

fn replay(rom: &Rom, film: &str) -> Option<(Vec<Drawn>, Parts, hadron_formats::GameBlock)> {
    let text = std::fs::read_to_string(
        repo_root()
            .join("traces/menus/garage")
            .join(film)
            .join("garage.log"),
    )
    .ok()?;
    let (_, parts, sessions) = film_start(rom, &text);
    let game =
        hadron_formats::read_save(&std::fs::read(repo_root().join("traces/save/sram.bin")).ok()?)
            .ok()?
            .game?;
    let tours = sessions.first()?;
    let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
    let mut pad = Pad::default();
    let mut out = Vec::new();
    for k in 0..tours.len() {
        let touch = input(&mut pad, tours, k);
        garage.tour(&mut pad, touch, tours[k].frames);
        let t = &tours[k];
        out.push(Drawn {
            flushed: t.flushed.unwrap_or(t.image + i64::from(t.frames)),
            shown: garage.in_list && garage.list.slot >= 6,
            view: garage.view.clone(),
            lines: garage.parts.equipped,
        });
    }
    Some((out, parts, game))
}

#[test]
fn the_drawer_preview_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let (mut same, mut total, mut dumps, mut extra) = (0, 0, 0, 0);
    for (film, view) in FILMS {
        let Some((drawn, parts, game)) = replay(rom, film) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let Ok(log) = std::fs::read_to_string(
            repo_root()
                .join("traces/menus/garage")
                .join(view)
                .join("garage_cus_view.log"),
        ) else {
            eprintln!("{view} absent : test ignoré.");
            return;
        };
        let mut looks: BTreeMap<[usize; 5], PartViewLook> = BTreeMap::new();
        let mut menus: BTreeMap<[usize; 5], hadron_client::garage_robo::ShownRobo> =
            BTreeMap::new();
        let pose =
            hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
        let diorama = crate::garage_replay::diorama(&game);
        for (&g, polys) in &read_game(&log) {
            let Some(at) = drawn.iter().rposition(|d| d.flushed <= g) else {
                continue;
            };
            let d = &drawn[at];
            if !d.shown {
                continue;
            }
            // Le Robo rechargé et revenu à sa pose (`PoseReturn`, toutes ses pièces prêtes) : la
            // figurine du menu (`garage/pose000.bin`) ; pendant le rechargement, la vitrine.
            let settled = d.view.states.iter().all(|&st| st & 4 != 0) && d.view.menu_pose;
            let list = if settled {
                let robo = menus.entry(d.lines).or_insert_with(|| {
                    let n: [String; 5] =
                        std::array::from_fn(|k| parts.catalogs[k].lines[d.lines[k]].file.clone());
                    let loadout = hadron_assets::Loadout {
                        body: n[0].clone(),
                        gun: n[1].clone(),
                        bomb: n[2].clone(),
                        pod: n[3].clone(),
                        legs: n[4].clone(),
                    };
                    let dirt = hadron_assets::dirt_of_lines(&game, d.lines);
                    hadron_client::garage_robo::ShownRobo::load_garage(
                        rom, &loadout, &dirt, &pose, &diorama,
                    )
                    .expect("Robo du menu")
                });
                robo.draw_list()
            } else {
                let look = looks
                    .entry(d.lines)
                    .or_insert_with(|| look_of(rom, &parts, &game, d.lines));
                look.draw_list(&d.view)
            };
            let report = compare(g, polys, &list);
            dumps += 1;
            if report.identical != report.game || report.ours != report.game {
                eprintln!(
                    "{view}, relevé {g} : {} identiques sur {} (nous : {}) ; manquants {:?}, en trop {:?}",
                    report.identical, report.game, report.ours, report.missing, report.extra
                );
                for e in report.errors.iter().take(3) {
                    eprintln!("  {e}");
                }
            }
            same += report.identical;
            total += report.game;
            extra += report.ours.saturating_sub(report.game);
        }
    }
    eprintln!("{dumps} relevés : {same} polygones identiques sur {total}");
    assert!(dumps >= 10, "trop peu de relevés jugés");
    assert_eq!(same, total, "polygones différents du jeu");
    assert_eq!(extra, 0, "polygones en trop");
}
