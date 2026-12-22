//! *Polish Robo* : le rayon du stylet contre le jeu (EXP-067, Garage, G5 partie d4) : les films
//! de l'établi rejoués ; à chaque toucher lancé en rayon (vue d'ensemble), la tache que donne
//! notre rayon (`ShownRobo::pick` par `RayPicker` : modèles de touche posés, triangles,
//! forme la plus proche) contre celle où le film est allé (le gros plan du tour suivant ; rien
//! s'il n'y est pas allé).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{DirtLevels, Loadout};
use hadron_client::garage_polish_view::{
    FramingSheet, PolishCamera, PolishFramings, PolishSkeleton, RayPicker, hit_boxes,
    polish_joints, polish_offset,
};
use hadron_client::garage_robo::ShownRobo;
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Garage;
use hadron_sim::garage::polish::{NONE, Picker, Polish};

use crate::files::{repo_root, rom};
use crate::garage_cus_oam::{film_parts, read_log};
use crate::garage_data_oam::input;
use crate::garage_polish_oam::{FILMS, film_target, polish_lines};

/// Le juge : notre rayon, comparé au film, qui décide (la suite du film reste la sienne).
struct Judge<'a> {
    ray: RayPicker<'a>,
    film: Option<u16>,
    seen: &'a mut Vec<(Option<u16>, Option<u16>, i32, i32)>,
}

impl Picker for Judge<'_> {
    fn pick(&mut self, polish: &Polish, x: i32, y: i32) -> Option<u16> {
        let ours = self.ray.pick(polish, x, y);
        self.seen.push((ours, self.film, x, y));
        self.film
    }
}

#[test]
fn the_stylus_ray_picks_the_spot_of_the_game() {
    let Some(rom) = rom() else { return };
    let (mut judged, mut bad) = (0, 0);
    for (film, cloths) in FILMS {
        let Ok(text) = std::fs::read_to_string(
            repo_root()
                .join("traces/menus/garage")
                .join(film)
                .join("garage.log"),
        ) else {
            eprintln!("{film} absent : test ignoré.");
            return;
        };
        let (_, unlock, flags, sessions) = read_log(&text);
        let (mut parts, _) = film_parts(rom, &flags, unlock);
        if cloths {
            parts.cloths = [parts.cloths[0], 1, 2];
            parts.wear = 340;
        }
        let lines = polish_lines(&text);
        let mut at = 0;
        for tours in &sessions {
            let mut garage = Garage::from_map(-16, [0; 5]).with_parts(parts.clone(), tours[0].rand);
            let mut pad = Pad::default();
            let mut state: Option<(ShownRobo, PolishCamera, PolishFramings, PolishSkeleton)> = None;
            for k in 0..tours.len() {
                let touch = input(&mut pad, tours, k);
                let p = &tours[k].touch;
                let delta = ((p[4] - p[0]) as i32, (p[5] - p[1]) as i32);
                let target = film_target(&lines, at + k);
                let mut seen = Vec::new();
                if let Some((robo, camera, framings, skeleton)) = state.as_mut() {
                    let mut judge = Judge {
                        ray: RayPicker {
                            robo,
                            camera,
                            framings,
                            skeleton,
                            frames: tours[k].frames,
                        },
                        film: target,
                        seen: &mut seen,
                    };
                    garage.tour_picking(&mut pad, touch, delta, tours[k].frames, &mut judge);
                } else {
                    let mut film = crate::garage_polish_oam::FilmPicker(target);
                    garage.tour_picking(&mut pad, touch, delta, tours[k].frames, &mut film);
                }
                for (ours, game, x, y) in seen {
                    judged += 1;
                    // Le film n'est pas allé en gros plan : notre rayon ne doit rien viser.
                    let game = game.filter(|&s| s != NONE);
                    let ours = ours.filter(|&s| s != NONE);
                    if ours != game {
                        bad += 1;
                        eprintln!(
                            "{film} tour {} ({x}, {y}) : nous {ours:?}, jeu {game:?}",
                            tours[k].image
                        );
                    }
                }
                let Some(polish) = &garage.polish else {
                    state = None;
                    continue;
                };
                let (_, camera, framings, skeleton) = state.get_or_insert_with(|| {
                    let n: [String; 5] = std::array::from_fn(|s| {
                        garage.parts.catalogs[s].lines[garage.polish_lines[s]]
                            .file
                            .clone()
                    });
                    let loadout = Loadout {
                        body: n[0].clone(),
                        gun: n[1].clone(),
                        bomb: n[2].clone(),
                        pod: n[3].clone(),
                        legs: n[4].clone(),
                    };
                    let sheet = FramingSheet::load(rom, &loadout.body).unwrap();
                    let boxes = hit_boxes(rom, &loadout).unwrap();
                    let joints = polish_joints(rom, &loadout.body).unwrap();
                    let offset = polish_offset(rom, &loadout.body, &joints).unwrap();
                    let framings = PolishFramings::new(&loadout, &sheet, &boxes, offset);
                    let skeleton = PolishSkeleton::load(rom, &loadout.body).unwrap();
                    let robo = ShownRobo::load_polish(
                        rom,
                        &loadout,
                        &DirtLevels::CLEAN,
                        Some("DIO00_2"),
                        offset,
                    )
                    .unwrap();
                    (robo, PolishCamera::open(&framings), framings, skeleton)
                });
                let joints = skeleton.matrices(&polish.wiggle);
                camera.tour(polish, framings, &joints, tours[k].frames);
            }
            at += tours.len();
        }
    }
    eprintln!(
        "{judged} touchers lancés en rayon : {} identiques au jeu",
        judged - bad
    );
    assert!(judged >= 5, "trop peu de touchers jugés");
    assert_eq!(bad, 0, "rayon différent du jeu");
}
