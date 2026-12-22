//! Le dessin de la vitrine de *Customize* contre le jeu (EXP-067, Garage, G2 partie d5d) : les
//! séances de `garage_customize.keys` (carnets `garage.log`) rejouées par
//! `hadron_sim::garage::Garage`, et `hadron_client::part_view::PartViewLook::load_garage` qui
//! dessine le socle du diorama porté et le Robo montré (la pièce essayée salie à son rang) ; à
//! chaque relevé de la puce de `garage_cus_view.lua` pendant une liste, nos polygones contre
//! ceux du jeu.
//!
//! Les points visés du gun, de la bombe et du pod sont calculés sur le corps porté
//! (`PartViewLook::joint_target`) : une erreur déplacerait la caméra, donc tous les polygones.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::part_view::PartViewLook;
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Parts, Touch};
use hadron_sim::part_view::{Part, PartView};

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::polys::{compare, read_game};

/// (carnet de la logique, relevé de la puce) du même film.
const FILMS: [(&str, &str); 2] = [
    (
        "traces/menus/garage/customize/garage.log",
        "traces/menus/garage/cus_view/garage_cus_view.log",
    ),
    (
        "traces/menus/garage/customize_unlock/garage.log",
        "traces/menus/garage/cus_view_unlock/garage_cus_view.log",
    ),
];

/// Un tour rejoué : l'image de sa fin d'image (l'échange des tampons 3D part juste avant
/// `FrameEnd`), dans une liste ou non, la vitrine après lui, les lignes montrées.
struct Drawn {
    flushed: i64,
    in_list: bool,
    view: PartView,
    lines: [usize; 5],
}

/// Les fiches du Robo pour les lignes `lines` : chaque pièce possédée sous son nom, une pièce
/// « ??? » sous celui du modèle de remplacement du genre.
fn names_of(parts: &Parts, lines: [usize; 5]) -> [String; 5] {
    std::array::from_fn(|k| {
        let line = &parts.catalogs[k].lines[lines[k]];
        if line.flags & 2 != 0 {
            line.file.clone()
        } else {
            hadron_assets::PLACEHOLDERS[k].to_owned()
        }
    })
}

/// Les lignes `lines` dessinées : leur Robo, sali à leur rang, sur le diorama porté.
fn look_of(
    rom: &Rom,
    parts: &Parts,
    game: &hadron_formats::GameBlock,
    lines: [usize; 5],
) -> PartViewLook {
    let names = names_of(parts, lines);
    let dirt = hadron_assets::dirt_of_lines(game, lines);
    let dummy = std::array::from_fn(|k| parts.catalogs[k].lines[lines[k]].flags & 2 == 0);
    let diorama = crate::garage_replay::diorama(game);
    PartViewLook::load_garage(
        rom,
        [&names[0], &names[1], &names[2], &names[3], &names[4]],
        &dirt,
        dummy,
        &diorama,
    )
    .expect("Robo de la vitrine")
}

/// Le film rejoué : ses tours, et ses pièces (points visés compris).
fn replay(rom: &Rom, log_path: &str) -> Option<(Vec<Drawn>, Parts, hadron_formats::GameBlock)> {
    let text = std::fs::read_to_string(repo_root().join(log_path)).ok()?;
    let (_, unlock, flags, sessions) = read_log(&text);
    let (mut parts, game) = film_parts(rom, &flags, unlock);
    // Les points visés du cadrage du gun, de la bombe et du pod : un os du corps porté, posé.
    let equipped = look_of(rom, &parts, &game, parts.equipped);
    for (k, part) in [Part::Gun, Part::Bomb, Part::Pod].into_iter().enumerate() {
        parts.aims[k] = equipped.joint_targets(part, part.pose()).expect("os visé");
    }
    let mut out = Vec::new();
    let tours = sessions.first()?;
    let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
    let mut pad = Pad::default();
    for (k, t) in tours.iter().enumerate() {
        let before = if k == 0 {
            t.frames
        } else {
            tours[k - 1].frames
        };
        pad.read(t.held, before as u16);
        let p = &t.touch;
        let touch = Touch {
            was_down: p[2] == 1,
            down: p[6] == 1,
            x: p[4] as i32,
            y: p[5] as i32,
        };
        garage.tour(&mut pad, touch, t.frames);
        out.push(Drawn {
            flushed: t.flushed.unwrap_or(t.image + i64::from(t.frames)),
            in_list: garage.in_list,
            view: garage.view.clone(),
            lines: garage.shown_lines(),
        });
    }
    Some((out, parts, game))
}

/// Les relevés de la puce pendant une liste, le dessin pris `shift` tours avant le tour
/// attendu : (polygones identiques, du jeu, relevés, relevés qui montrent le tour d'avant).
fn judge(rom: &Rom, shift: usize, quiet: bool) -> Option<(usize, usize, usize, usize)> {
    let mut sum = (0, 0, 0, 0);
    for (log_path, view_path) in FILMS {
        let (drawn, parts, game_block) = replay(rom, log_path)?;
        let log = std::fs::read_to_string(repo_root().join(view_path)).ok()?;
        let mut looks: BTreeMap<[usize; 5], PartViewLook> = BTreeMap::new();
        for (&g, polys) in &read_game(&log) {
            // Le dernier tour dont la fin d'image est passée ; un relevé pris hors d'une liste
            // (le Robo du menu, juge de G1) n'est pas jugé ici.
            let Some(at) = drawn.iter().rposition(|d| d.flushed <= g) else {
                continue;
            };
            let Some(k) = at.checked_sub(shift).filter(|_| drawn[at].in_list) else {
                continue;
            };
            let mut judge = |d: &Drawn| {
                let look = looks
                    .entry(d.lines)
                    .or_insert_with(|| look_of(rom, &parts, &game_block, d.lines));
                compare(g, polys, &look.draw_list(&d.view))
            };
            let mut report = judge(&drawn[k]);
            if report.identical != report.game && k > 0 {
                let earlier = judge(&drawn[k - 1]);
                if earlier.identical == earlier.game && earlier.ours == earlier.game {
                    report = earlier;
                    sum.3 += 1;
                }
            }
            sum.2 += 1;
            if !quiet && (report.identical != report.game || report.ours != report.game) {
                eprintln!(
                    "{view_path}, relevé {g} ({:?}) : {} identiques sur {} (nous : {}) ; manquants {:?}, en trop {:?}",
                    names_of(&parts, drawn[k].lines),
                    report.identical,
                    report.game,
                    report.ours,
                    report.missing,
                    report.extra
                );
                for e in report.errors.iter().take(3) {
                    eprintln!("  {e}");
                }
            }
            sum.0 += report.identical;
            sum.1 += report.game;
        }
    }
    Some(sum)
}

#[test]
fn the_showcase_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let Some((same, total, dumps, one_back)) = judge(rom, 0, false) else {
        eprintln!("relevé absent : test ignoré.");
        return;
    };
    eprintln!(
        "{dumps} relevés : {same} polygones identiques sur {total} ({one_back} montrent le tour d'avant)"
    );
    assert!(dumps > 100, "trop peu de relevés jugés");
    assert_eq!(same, total, "polygones différents du jeu");
}

/// Le témoin : le dessin pris deux tours trop tôt doit différer.
#[test]
fn a_shifted_tour_is_seen_by_the_showcase_judge() {
    let Some(rom) = rom() else { return };
    let Some((same, total, _, _)) = judge(rom, 2, true) else {
        return;
    };
    eprintln!("décalé de deux tours : {same} identiques sur {total}");
    assert!(same < total, "le décalage ne change rien");
}
