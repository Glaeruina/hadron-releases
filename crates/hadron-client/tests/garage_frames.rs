//! Les deux écrans du menu du Garage contre les captures de BizHawk (EXP-067, Garage, G1
//! partie d) : les séances des deux films rejouées tour par tour, les écrans composés
//! (`GarageScreens` : fonds, sprites, textes, 3D, luminosité) et comparés pixel par pixel à
//! chaque capture (`traces/menus/garage/*/<image>.png`, 256 × 384 : le haut puis le bas).
//!
//! La capture de l'image N montre le dernier tour dont la fin d'image est passée au plus tard à
//! N − LAG ; les places des sprites en mouvement sont arrondies au pixel le plus proche. Les
//! captures qui montrent l'un des trois premiers tours d'une séance (un tour long, celui du
//! chargement, puis un tour d'une seule image) ne sont pas jugées : le chargement fige l'ARM9 et
//! décale l'affichage de ces tours, ce que le client n'imite pas (défaut de la console).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::garage_robo::{POSE_FILE, ShownRobo};
use hadron_client::garage_scene::{DirtLook, GarageArt, GarageScreens};
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::{Garage, Touch};

use crate::files::{repo_root, rom};
use crate::garage_replay::{FILMS, equipment, sessions};

/// Le retard de la capture sur la fin d'image du tour qu'elle montre.
const LAG: i64 = 2;

/// Les images et ce qu'elles lisent, pour l'équipement relevé.
pub fn art(rom: &Rom) -> (GarageArt, [i32; 5], hadron_client::hd::Painted) {
    let (tiers, spots, texts) = equipment(rom);
    let path = "msg/font.lz/font.NCLR";
    let colors =
        hadron_formats::read_palette(&hadron_assets::plain_file(rom, path).expect("police"))
            .expect("couleurs")
            .colors;
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).expect("puce relevée");
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let art = GarageArt {
        list: hadron_client::garage_list::ListArt::load(rom).expect("liste"),
        polish: hadron_client::garage_polish::PolishArt::load(rom).expect("établi"),
        dio: hadron_client::garage_dio_screens::DioArt::load(rom).expect("pose"),
        top: hadron_assets::load_garage_top(rom).expect("fonds du haut"),
        obj: hadron_assets::load_garage_obj(rom).expect("sprites"),
        dirt: DirtLook {
            art: hadron_assets::load_dirt_robo(rom).expect("silhouette"),
            tiers: spots,
        },
        bottom: hadron_assets::load_garage_bottom(rom, "DIO00_2").expect("fond du bas"),
        texts,
        font_colors: colors
            .iter()
            .take(32)
            .flat_map(|c| c.to_le_bytes())
            .collect(),
    };
    let pose = hadron_assets::plain_file(rom, POSE_FILE).expect("pose");
    let mut robo = ShownRobo::load_garage(rom, &saved.loadout, &saved.dirt, &pose, "DIO00_2")
        .expect("Robo du Garage");
    (art, tiers, robo.render())
}

/// Les écarts : (film, image, pixels différents en haut, en bas).
type Misses = Vec<(usize, i64, usize, usize)>;

/// Les premiers tours d'une séance, dont l'affichage est décalé par le chargement.
const LOADING_TOURS: usize = 3;

/// Les captures jugées avec le retard `lag` : (comparées, écarts, non jugées).
/// `enough` : `None` pour le juge (jusqu'au bout, les écarts affichés) ; `Some(n)` pour un
/// témoin, muet, qui s'arrête dès qu'il a plus de `n` écarts (sa preuve est faite).
fn judge(rom: &Rom, lag: i64, enough: Option<usize>) -> (usize, Misses, usize) {
    let (art, tiers, scene3d) = art(rom);
    let count = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let (mut compared, mut bad, mut skipped) = (0, Vec::new(), 0);
    for (film, dir) in FILMS.iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(repo_root().join(dir).join("garage.log")) else {
            continue;
        };
        for tours in sessions(&text) {
            let mut garage = Garage::from_map(-16, tiers);
            let mut screens = GarageScreens::new(&art, &garage, scene3d.clone());
            let mut pad = Pad::default();
            // Le dessin montré : (fin d'image du tour, images) ; avant le premier, rien.
            let mut shown: Option<(Vec<u8>, Vec<u8>)> = None;
            let mut next = 0;
            let (start, end) = (tours[0].image, tours[tours.len() - 1].image);
            for frame in start + 2..=end {
                // Les tours dont la fin d'image est passée à `frame − lag`.
                let mut changed = false;
                while next < tours.len() {
                    let frame_end = tours[next].flushed.unwrap_or(i64::MAX);
                    if frame_end > frame - lag {
                        break;
                    }
                    let tour = &tours[next];
                    let before = if next == 0 {
                        tour.frames
                    } else {
                        tours[next - 1].frames
                    };
                    pad.read(tour.held, before as u16);
                    let p = tour.touch;
                    let touch = Touch {
                        was_down: p[2] == 1,
                        down: p[6] == 1,
                        x: p[4] as i32,
                        y: p[5] as i32,
                    };
                    let out = garage.tour(&mut pad, touch, tour.frames);
                    if !out.done {
                        screens.after_tour(&art, &garage, &out, tour.frames);
                    }
                    next += 1;
                    changed = true;
                }
                if changed || shown.is_none() {
                    let b = garage.fade.brightness();
                    shown = Some((screens.top_image(b), screens.bottom_image(b)));
                }
                let path = repo_root().join(dir).join(format!("{frame:05}.png"));
                if next <= LOADING_TOURS {
                    skipped += 1;
                    continue;
                }
                let Ok(capture) = image::open(path) else {
                    continue;
                };
                let capture = capture.to_rgba8().into_raw();
                let (top, bottom) = capture.split_at(256 * 192 * 4);
                let (ours_top, ours_bottom) = shown.as_ref().expect("dessin");
                compared += 1;
                let (t, b) = (count(ours_top, top), count(ours_bottom, bottom));
                if t + b > 0 {
                    if enough.is_none() && bad.len() < 30 {
                        eprintln!("film {film}, image {frame} : haut {t}, bas {b}");
                    }
                    bad.push((film, frame, t, b));
                    if enough.is_some_and(|n| bad.len() > n) {
                        return (compared, bad, skipped);
                    }
                }
            }
        }
    }
    (compared, bad, skipped)
}

#[test]
#[ignore = "lent (≈ 74 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_garage_screens_match_the_captures() {
    let Some(rom) = rom() else { return };
    let (compared, bad, skipped) = judge(rom, LAG, None);
    if compared == 0 {
        eprintln!("traces/menus/garage absent : test ignoré.");
        return;
    }
    let (top, bottom) = (
        bad.iter().filter(|m| m.2 > 0).count(),
        bad.iter().filter(|m| m.3 > 0).count(),
    );
    eprintln!(
        "{compared} captures ; différentes : {} (haut {top}, bas {bottom}) ; {skipped} non jugées (chargement)",
        bad.len()
    );
    assert!(bad.is_empty(), "écrans différents des captures");
}

/// Le témoin : un retard d'une image de trop ou de moins fait échouer des centaines de
/// captures. Arrêté dès plus de 100 écarts (≈ 7 s) ; dans la batterie complète
/// (`--include-ignored`).
#[test]
#[ignore]
fn a_shifted_lag_fails_the_garage_captures() {
    let Some(rom) = rom() else { return };
    for lag in [LAG - 1, LAG + 1] {
        let (compared, bad, _) = judge(rom, lag, Some(100));
        if compared == 0 {
            return;
        }
        eprintln!(
            "témoin, retard {lag} : {} captures sur {compared} différentes",
            bad.len()
        );
        assert!(bad.len() > 100, "le retard {lag} aurait dû échouer");
    }
}

/// 13.5 : sa 3D peinte avec sa notice, l'écran du bas du menu du Garage (le Robo en 3D sur la
/// maquette) porte sa recette : la photo est celle de la recette, la 3D y est reconnue
/// comme la couche visible, et ailleurs la 2D de derrière est la photo (luminosité pleine).
#[test]
fn the_garage_screen_carries_its_hd_recipe() {
    let Some(rom) = rom() else {
        return;
    };
    // La 3D avec une notice (la recette ne lit que le moteur 2D : une notice vide suffit ; et
    // sans l'interrupteur global, que les tests de l'aventure reposent en même temps).
    let (art, tiers, scene3d) = art(rom);
    let scene3d = hadron_client::hd::Painted {
        hd: Some(std::sync::Arc::new(hadron_client::hd::Hd3d {
            list: Default::default(),
            vram: std::sync::Arc::new(hadron_assets::VideoMemory::new()),
            disp3dcnt: 0,
        })),
        ..scene3d
    };
    let garage = Garage::from_map(-16, tiers);
    let screens = GarageScreens::new(&art, &garage, scene3d);
    let (photo, recipe) = screens.bottom_image_shot(0);
    let recipe = recipe.expect("une recette");
    assert_eq!(photo, recipe.composite);
    let shown = recipe.behind.chunks(4).filter(|p| p[3] == 255).count();
    let outside_differs = (recipe.behind.chunks(4).zip(photo.chunks(4)))
        .filter(|(b, p)| b[3] == 0 && b[..3] != p[..3])
        .count();
    eprintln!("3D visible sur {shown} pixels ; hors 3D, {outside_differs} pixels différents");
    assert!(shown > 256 * 192 / 4, "la 3D n'est pas reconnue : {shown}");
    assert_eq!(outside_differs, 0);
}
