//! Le dessin du présentoir de Battle Data contre le jeu (EXP-067, Battle Data, partie d2e1) :
//! la simulation `hadron_sim::part_view` menée par l'écran (rejoué avec la manette du carnet
//! `traces/menus/battle_unlock/battle.log`), et `hadron_client::part_view` qui dessine le
//! socle et le Robo d'exposition de chaque tour ; à chaque relevé de la puce du même film
//! (`traces/menus/battle_view/unlock/battle_view.log`), nos polygones contre ceux du jeu.
//!
//! Le cadrage du gun, de la bombe et du pod vise un os du corps posé : calculé, et comparé au
//! point que la caméra du jeu atteint.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_assets::PartKind;
use hadron_client::part_view::{PartViewLook, TableLook, robo_names};
use hadron_rom::Rom;
use hadron_sim::part_view::{Part, PartView, Turntable, body_framing, legs_framing, part_framing};
use hadron_sim::parts_viewer::{BattleDataScreen, TAB_GENRES};

use crate::files::{repo_root, rom};
use crate::items_replay::sessions;
use crate::polys::{compare, read_game};

/// Le tour dont la puce montre le dessin au relevé de l'image `g` : le dernier dont l'échange
/// des tampons 3D (l'entrée de `PartsViewerFrameEnd`, ligne `E`) est passé au plus tard à
/// `g − SWAP_LAG`, ou le tour d'avant : deux échanges dans la même image (un tour allongé par
/// un chargement) ne prennent effet qu'un par retour de balayage, selon la ligne où ils
/// tombent, que le relevé ne note pas. Le minutage à l'image près est jugé par les captures.
const SWAP_LAG: i64 = 1;

/// Les relevés de la puce : le Robo d'exposition (`unlock`) et les arènes (`arena`), le même
/// film.
const LOGS: [&str; 2] = [
    "traces/menus/battle_view/unlock/battle_view.log",
    "traces/menus/battle_view/arena/battle_view.log",
];

/// La taille compressée du modèle « hi » de la fiche `sheet` de la pièce `part`.
fn model_size(rom: &Rom, part: Part, sheet: &str) -> u32 {
    let kind = match part {
        Part::Body => None,
        Part::Gun => Some(PartKind::Gun),
        Part::Bomb => Some(PartKind::Bomb),
        Part::Pod => Some(PartKind::Pod),
        Part::Legs => Some(PartKind::Legs),
    };
    let path = match kind {
        None => hadron_assets::hi_body_model_path(rom, sheet),
        Some(k) => hadron_assets::hi_part_model_path(rom, k, sheet),
    }
    .expect("chemin");
    rom.file(&path).map_or(0, |f| f.data.len() as u32)
}

/// La taille du corps `body` (`perform/body +0x24`).
fn body_size(rom: &Rom, body: &str) -> i32 {
    let sheet = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin")).expect("fiche");
    i32::from_le_bytes([sheet[0x24], sheet[0x25], sheet[0x26], sheet[0x27]])
}

/// Un tour rejoué : l'image de son échange des tampons (`E`), l'état du présentoir après lui,
/// les fiches du Robo, l'arène montrée.
struct Drawn {
    swap: i64,
    view: PartView,
    names: [String; 5],
    stage: String,
}

/// Le présentoir rejoué tour par tour (première séance du film tout débloqué).
fn replay(rom: &Rom, path: &str) -> Option<(Vec<Drawn>, String)> {
    let pads =
        std::fs::read_to_string(repo_root().join("traces/menus/battle_unlock/battle.log")).ok()?;
    let log = std::fs::read_to_string(repo_root().join(path)).ok()?;
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).ok()?;
    let game = hadron_formats::read_save(&bytes).ok()?.game?;
    let rows: Vec<Vec<String>> = TAB_GENRES
        .iter()
        .map(|&g| {
            let mut flags = hadron_assets::part_flags(&game, g).to_vec();
            flags
                .iter_mut()
                .filter(|f| **f != 0)
                .for_each(|f| *f |= 0x0F);
            hadron_assets::catalog_rows(rom, g, &flags)
                .expect("liste")
                .into_iter()
                .map(|r| r.file)
                .collect()
        })
        .collect();
    // Les images des tours (`Q`) et les points visés atteints à la fin de chaque transition.
    let mut images = Vec::new();
    let mut reached: Vec<(i64, [i32; 3])> = Vec::new();
    let mut moving = false;
    for line in log.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "V" if f.len() == 3 && !images.is_empty() => break,
            "Q" => images.push((f[1].parse::<i64>().unwrap(), 0)),
            "E" => {
                if let Some(last) = images.last_mut() {
                    last.1 = f[1].parse::<i64>().unwrap();
                }
            }
            "K" => {
                let now = f[2] != "0";
                if moving && !now {
                    let n = |i: usize| f[i].parse::<i32>().unwrap();
                    reached.push((f[1].parse().unwrap(), [n(6), n(7), n(8)]));
                }
                moving = now;
            }
            _ => {}
        }
    }
    let (_, sessions) = sessions(&pads);
    let tours = &sessions.first()?.tours;
    let counts: [i32; 6] = std::array::from_fn(|k| rows[k].len() as i32);
    let mut screen = BattleDataScreen::new(counts, 0, false);
    let robo_size = body_size(rom, "SP_05");
    let framing = |tab: usize, entry: usize, image: i64, opened: bool| {
        let part = Part::of_screen(TAB_GENRES[tab]).expect("pièce");
        match part {
            Part::Body => body_framing(body_size(rom, &rows[tab][entry])),
            Part::Legs => legs_framing(robo_size),
            _ => {
                // Le point visé calculé (l'os du corps posé), contre celui que la caméra du jeu
                // atteint à la fin de sa transition.
                let names = robo_names(part, &rows[tab][entry]);
                let look = PartViewLook::load(
                    rom,
                    [&names[0], &names[1], &names[2], &names[3], &names[4]],
                )
                .expect("Robo");
                let target = look.joint_target(part, part.pose()).expect("os visé");
                // Seule l'ouverture d'un écran cadre (une autre pièce du même écran garde la
                // caméra).
                if opened {
                    let theirs = reached.iter().find(|(at, _)| *at > image).map(|(_, t)| *t);
                    assert_eq!(
                        Some(target),
                        theirs,
                        "point visé de {part:?} (image {image})"
                    );
                }
                part_framing(part, target)
            }
        }
    };
    let sizes = |names: &[String; 5]| Part::ALL.map(|p| model_size(rom, p, &names[p as usize]));
    let bounds = |entry: usize| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/stage/{}.bin", rows[5][entry]))
                .expect("fiche");
        Turntable::bounds_of(
            u16::from_le_bytes([sheet[0x168], sheet[0x169]]),
            i16::from_le_bytes([sheet[0x16A], sheet[0x16B]]),
        )
    };
    let mut stage = rows[5][0].clone();
    let mut view = PartView::default();
    let mut names = robo_names(Part::Body, &rows[0][0]);
    view.open(Part::Body, sizes(&names), framing(0, 0, 0, true));
    let mut out = Vec::new();
    for ((image, swap), tour) in images.iter().zip(tours) {
        view.tour(tour.t[9] as i32);
        out.push(Drawn {
            swap: *swap,
            view: view.clone(),
            names: names.clone(),
            stage: stage.clone(),
        });
        let t = screen.tour(tour.pad[3], tour.pad[1]);
        if let (Some(row), true) = (t.shown, screen.tab == 5) {
            stage = rows[5][row as usize].clone();
            if t.stepped {
                view.open_arena(bounds(row as usize));
            } else {
                view.swap_arena(bounds(row as usize));
            }
        } else if let Some(row) = t.shown {
            let part = Part::of_screen(screen.genre()).expect("pièce");
            let entry = row as usize;
            if t.stepped {
                names = robo_names(part, &rows[screen.tab][entry]);
                view.open(
                    part,
                    sizes(&names),
                    framing(screen.tab, entry, *image, true),
                );
            } else {
                names[part as usize] = rows[screen.tab][entry].clone();
                let size = model_size(rom, part, &names[part as usize]);
                view.swap(part, size, framing(screen.tab, entry, *image, false));
            }
        }
    }
    Some((out, log))
}

/// Les relevés jugés avec le dessin pris `shift` tours avant le tour attendu : (polygones
/// identiques, du jeu, relevés, relevés qui montrent le tour d'avant).
fn judge(rom: &Rom, shift: usize, quiet: bool) -> Option<(usize, usize, usize, usize)> {
    let mut sum = (0, 0, 0, 0);
    for path in LOGS {
        let (s, t, d, o) = judge_log(rom, path, shift, quiet)?;
        sum = (sum.0 + s, sum.1 + t, sum.2 + d, sum.3 + o);
    }
    Some(sum)
}

/// [`judge`] sur un relevé.
fn judge_log(
    rom: &Rom,
    path: &str,
    shift: usize,
    quiet: bool,
) -> Option<(usize, usize, usize, usize)> {
    let (drawn, log) = replay(rom, path)?;
    let mut tables: BTreeMap<String, TableLook> = BTreeMap::new();
    let game = read_game(&log);
    let mut looks: BTreeMap<[String; 5], PartViewLook> = BTreeMap::new();
    let (mut same, mut total, mut dumps, mut one_back) = (0, 0, 0, 0);
    for (&g, polys) in &game {
        let Some(k) = drawn
            .iter()
            .rposition(|d| d.swap > 0 && d.swap <= g - SWAP_LAG)
            .and_then(|k| k.checked_sub(shift))
        else {
            continue;
        };
        let mut judge = |d: &Drawn| {
            let list = if d.view.table.flags & 4 != 0 {
                let table = tables
                    .entry(d.stage.clone())
                    .or_insert_with(|| TableLook::load(rom, &d.stage).expect("arène"));
                table.draw_list(&d.view)
            } else {
                let look = looks.entry(d.names.clone()).or_insert_with(|| {
                    let n = &d.names;
                    PartViewLook::load(rom, [&n[0], &n[1], &n[2], &n[3], &n[4]]).expect("Robo")
                });
                look.draw_list(&d.view)
            };
            compare(g, polys, &list)
        };
        let mut report = judge(&drawn[k]);
        if report.identical != report.game && k > 0 {
            let earlier = judge(&drawn[k - 1]);
            if earlier.identical == earlier.game && earlier.ours == earlier.game {
                report = earlier;
                one_back += 1;
            }
        }
        dumps += 1;
        if !quiet && (report.identical != report.game || report.ours != report.game) {
            eprintln!(
                "{path}, relevé {g} ({:?}, {}) : {} identiques sur {} (nous : {}) ; manquants {:?}, en trop {:?}",
                drawn[k].names,
                drawn[k].stage,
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
        same += report.identical;
        total += report.game;
    }
    Some((same, total, dumps, one_back))
}

#[test]
fn the_part_view_polygons_match_the_game() {
    let Some(rom) = rom() else { return };
    let Some((same, total, dumps, one_back)) = judge(rom, 0, false) else {
        eprintln!("relevé absent : test ignoré.");
        return;
    };
    eprintln!(
        "{dumps} relevés : {same} polygones identiques sur {total} ({one_back} montrent le tour d'avant)"
    );
    assert!(total > 0, "aucun polygone relevé");
    assert_eq!(same, total, "polygones différents du jeu");
}

/// Le témoin : le dessin pris deux tours trop tôt doit différer (le juge voit le minutage et
/// les animations).
#[test]
fn a_shifted_tour_is_seen_by_the_polygon_judge() {
    let Some(rom) = rom() else { return };
    let Some((same, total, _, _)) = judge(rom, 2, true) else {
        return;
    };
    eprintln!("décalé de deux tours : {same} identiques sur {total}");
    assert!(same < total, "le décalage ne change rien");
}
