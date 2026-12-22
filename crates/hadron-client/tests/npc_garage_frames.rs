//! Les pages *Enemy* et le Garage d'avant-combat contre les captures (EXP-070, 11.4) : les trois
//! passages du film de la défaite (`traces/npc/lose/garage.log` : mode 4, la page *Enemy*
//! d'entrée ; mode 3, le bouton *Enemy* ; mode 2, le bouton *Garage*) rejoués par
//! `GarageSession::before_battle`. Chaque capture est comparée comme dans `garage_cus_flow` : sa
//! 2D est celle du dernier tour fini (`R`) au plus tard deux images avant, sa 3D celle du dernier
//! tour dont l'échange des tampons (`W`) a pris effet au plus tard deux images avant (d'ordinaire
//! une image plus tôt que la 2D : la première image du tour). Les trois premiers tours d'un
//! passage (le chargement) ne sont pas jugés.
//!
//! Le bas des modes 3 et 4 (le Robo de l'adversaire en vue seule, sa pose `COM_D0002` levée du
//! bassin, la caméra du modèle `model_hi/camera/CAM_TEST.lz`) est jugé partout, fondus et fiches
//! du mode 3 compris (le Robo caché jusqu'à la tâche VRAM, puis sa respiration), sans aucun
//! reste depuis EXP-073 (le Robo de fin, la caméra au pas de 2 des déplacements 16 bits). Dater la 3D comme
//! la 2D cachait deux décalages qui se compensaient (2026-12-02) : la caméra du modèle avait un
//! pas d'avance (le dessin de la création de la séance comptait pour un tour) et la respiration
//! d'une fiche aussi ; d'où les « retards », la « fin du glissement » et l'image de fin de tour
//! jamais jugée d'avant. La manette d'un tour est celle de sa ligne `G` (lue avant le tour, comme
//! `garage_frames`) : lue un tour trop tard, la séance suivait le jeu avec un tour de retard, ce
//! qui avait fait croire à une marque de coin décalée, à un dépliage tardif de la colonne, à deux
//! pas d'avance de la caméra et à une avance de la luminosité aux sorties (EXP-070, 2026-12-01).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_scene::{GarageAssets, GarageSession};
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;

use crate::files::{repo_root, rom, shared_rom};
use crate::garage_replay::sessions;

/// Le retard de la capture sur la fin d'image (2D) ou l'échange (3D) du tour qu'elle montre.
const LAG: i64 = 2;
const LOADING_TOURS: usize = 3;

#[test]
fn the_pre_battle_garage_pages_match_the_captures() {
    judge("traces/npc/lose", &[4, 3, 2]);
}

/// Les fiches des quatre autres pièces de la page *Enemy* (mode 3) : l'animation propre de
/// chaque pièce (`npc_fiches.keys`).
#[test]
#[ignore = "lent (≈ 20 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_part_sheets_of_the_enemy_page_match_the_captures() {
    judge("traces/npc/fiches", &[4, 3]);
}

/// Le film du dossier `film` (`garage.log` et captures), le mode de chaque passage dans son
/// ordre (`V;image;…;mode`).
fn judge(film: &str, modes: &[u8]) {
    let (Some(rom), Some(shared)) = (rom(), shared_rom()) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(repo_root().join(film).join("garage.log")) else {
        eprintln!("relevé absent : test sauté");
        return;
    };
    let Some(save) = crate::assets_common::dumped_save() else {
        return;
    };
    let (foe, _) = hadron_assets::load_commander_robo(rom, "cmd001").expect("Pike");
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let (mut compared, mut bad) = (0, Vec::new());
    let mut unjudged = 0;
    for (tours, &mode) in sessions(&text).iter().zip(modes) {
        let loadout = (mode != 2).then_some(&foe);
        let dio = hadron_client::garage_list::ViewOnlySheet::read(rom, "cmd001")
            .expect("fiche")
            .diorama;
        let mut assets = GarageAssets::load_for(&shared, &save, loadout.map(|l| (l, dio.as_str())))
            .expect("Garage");
        let sheet = hadron_client::garage_list::ViewOnlySheet::read(rom, "cmd001").ok();
        let mut session =
            GarageSession::before_battle(&mut assets, 0, mode, true, sheet).expect("séance");
        let mut pad = Pad::default();
        // Les photos des tours joués (fin d'image, seconde et première image) : la première est
        // le tour que montre la 2D, la dernière celui que montre la 3D.
        let snap = |s: &GarageSession, flushed: i64| (flushed, s.images(false), s.images(true));
        let mut photos = std::collections::VecDeque::from([snap(&session, i64::MIN)]);
        let swaps = swap_effects(&text, tours);
        let (mut next, mut shown_2d) = (0, 0);
        let (start, end) = (tours[0].image, tours[tours.len() - 1].image);
        let mut misses = 0;
        for frame in start + 2..=end {
            // La 3D : le dernier tour dont l'échange a pris effet au plus tard à N − LAG.
            while next < tours.len() && swaps[next] <= frame - LAG {
                let tour = &tours[next];
                let before = if next == 0 {
                    tour.frames
                } else {
                    tours[next - 1].frames
                };
                let p = tour.touch;
                let touch = Touch {
                    was_down: p[2] == 1,
                    down: p[6] == 1,
                    x: p[4] as i32,
                    y: p[5] as i32,
                };
                // La manette de ce tour (ligne `G` : celle que le tour lit), comme `garage_frames`.
                pad.read(tour.held, before as u16);
                session
                    .tour(&mut assets, &mut pad, touch, None, tour.frames)
                    .expect("tour");
                photos.push_back(snap(&session, tour.flushed.unwrap_or(i64::MAX)));
                next += 1;
            }
            // La 2D : le dernier tour dont la fin d'image est passée au plus tard à N − LAG.
            while photos.get(1).is_some_and(|p| p.0 <= frame - LAG) {
                photos.pop_front();
                shown_2d += 1;
            }
            if shown_2d <= LOADING_TOURS {
                continue;
            }
            let path = repo_root().join(film).join(format!("{frame:05}.png"));
            let Ok(capture) = image::open(path) else {
                continue;
            };
            let capture = capture.to_rgba8().into_raw();
            let (top, bottom) = capture.split_at(256 * 192 * 4);
            // Le même tour : sa seconde image ; la 3D d'un tour de plus : la première image de
            // ce tour (la 2D d'avant, la nouvelle 3D) ; autrement, un échange en retard (défaut
            // de la console) : non jugée.
            let (ours_top, ours_bottom) = match photos.len() {
                1 => (&photos[0].1.0, &photos[0].1.1),
                2 => (&photos[1].2.0, &photos[1].2.1),
                _ => {
                    unjudged += 1;
                    continue;
                }
            };
            compared += 1;
            if std::env::var("HADRON_DEBUG_FRAME").is_ok_and(|v| v == frame.to_string()) {
                let dir = std::path::PathBuf::from(std::env::var("TEMP").unwrap_or_default());
                let mut ours = ours_top.to_vec();
                ours.extend_from_slice(ours_bottom);
                image::save_buffer(
                    dir.join("g_ours.png"),
                    &ours,
                    256,
                    384,
                    image::ColorType::Rgba8,
                )
                .ok();
            }
            let (t, b) = (count(ours_top, top), count(ours_bottom, bottom));
            if t + b > 0 {
                if misses < 6 || std::env::var("HADRON_ALL").is_ok() {
                    eprintln!("mode {mode}, image {frame} : haut {t}, bas {b}");
                }
                misses += 1;
                bad.push((mode, frame, t, b));
            }
        }
        eprintln!("mode {mode} : {misses} images différentes");
    }
    eprintln!(
        "{} identiques sur {compared} ; non jugées : {unjudged}",
        compared - bad.len()
    );
    assert!(compared > 0, "aucune image comparée");
    assert!(bad.is_empty(), "{} images différentes : {bad:?}", bad.len());
}

/// L'image où prend effet l'échange 3D de chaque tour : la ligne `W;image;VCOUNT` d'après la fin
/// d'image du tour d'avant (écrit après la ligne 192, il prend effet à l'image suivante), comme
/// `garage_cus_flow::swap_effects` ; sans échange relevé, la fin d'image du tour.
fn swap_effects(text: &str, tours: &[crate::garage_replay::LoggedTour]) -> Vec<i64> {
    let writes: Vec<(i64, i64)> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            let (image, line) = (f.get(1)?.parse().ok()?, f.get(2)?.parse::<i64>().ok()?);
            (f[0] == "W").then_some((image, image + i64::from(line >= 192)))
        })
        .collect();
    let mut before = i64::MIN;
    tours
        .iter()
        .map(|t| {
            let flushed = t.flushed.unwrap_or(i64::MAX);
            let effect = writes
                .iter()
                .rev()
                .find(|(image, _)| (before + 1..=flushed).contains(image))
                .map_or(flushed, |w| w.1);
            before = flushed;
            effect
        })
        .collect()
}
