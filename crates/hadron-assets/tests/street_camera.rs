//! La caméra des arènes sans lancement contre le jeu (EXP-036, relevé 3 :
//! `tools/bizhawk-lua/street_camera.lua`, `traces/street_camera.log`).
//!
//! Chaque caméra part de sa fiche à la première ligne `C` (mode 1), puis notre code joue
//! **chaque pas** : mode 1 (l'intro, trajet nommé par la fiche de l'arène), puis le mode du
//! combat : 4 au garage, 6 dans les combats de rue. Le mode 6 fait le même calcul que le
//! mode 4 (code lu : seule une écriture morte de (0 ; 1 ; 0) sur la pile les distingue) :
//! [`Camera::step`]. Les bornes du lacet sont celles de la fiche de l'arène (+ 0x168, + 0x16A).
//! La vitesse du lacet est écrite hors d'`UpdateCamera`, avant le 3ᵉ pas de l'intro : on la
//! prend au relevé quand elle apparaît. Sortie de chaque pas comparée au jeu.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use crate::common;

use std::collections::BTreeMap;

use common::{
    C_WORDS, E_WORDS, camera_from as from_record, camera_observed as observed, camera_params,
    camera_words as words, subject,
};
use hadron_sim::camera::{Camera, CameraView};

use crate::files::{rom, trace};

#[test]
fn the_street_cameras_follow_the_game() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/street_camera.log") else {
        return;
    };

    // (scène, fiche) → caméra ; (scène, mode) → pas comparés.
    let mut cameras: BTreeMap<(String, String), Camera> = BTreeMap::new();
    let mut steps: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut pending = None;
    let mut errors = Vec::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        match f[0] {
            "C" => {
                let key = (f[1].to_owned(), f[4].to_owned());
                let mode = f[5];
                // La scène s'appelle <arène>_<nom>.
                let arena = f[1].split('_').next().expect("arène");
                let layout = hadron_assets::load_stage(rom, arena).expect("fiche");
                let params = camera_params(&f);
                // Les bornes que voit le jeu sont celles de la fiche.
                assert_eq!(
                    (params.yaw_max, params.yaw_min),
                    layout.yaw_bounds,
                    "{arena} : bornes du lacet"
                );
                // Le mode du combat : 6 dans les combats de rue, 4 ailleurs (H-050).
                let fight_mode = if layout.street { "6" } else { "4" };
                // Mode 5 (vue REAR, après Select) : jamais dans un combat de rue.
                let rear = mode == "5" && !layout.street;
                assert!(
                    mode == "1" || mode == fight_mode || rear,
                    "{arena} : mode {mode}"
                );
                let record = from_record(&words(&f, C_WORDS));
                let camera = cameras.entry(key.clone()).or_insert(record);
                let (own, other) = (subject(&f, 11), subject(&f, 15));
                // La vitesse du lacet, écrite hors d'`UpdateCamera` au début du combat (avant
                // le 3ᵉ pas de l'intro) : prise au relevé quand elle apparaît.
                if camera.yaw_speed == 0 {
                    camera.yaw_speed = record.yaw_speed;
                }
                if mode == "1" {
                    let intro = layout.intro.as_deref().expect("intro");
                    let path = hadron_assets::load_intro_path(rom, intro).expect("intro");
                    camera.intro(&params, &path);
                } else {
                    // Select (hors d'`UpdateCamera`, après le pas d'avant) : la bascule.
                    let rear_now = matches!(camera.view, CameraView::Rear);
                    if rear != rear_now {
                        camera.toggle_view();
                    }
                    camera.step(&params, own, other);
                }
                pending = Some((key, mode.to_owned()));
            }
            "E" => {
                let Some((key, mode)) = pending.take() else {
                    continue;
                };
                assert_eq!(key.1, f[3], "sortie d'une autre fiche");
                let ours = observed(&cameras[&key]);
                let game = observed(&from_record(&words(&f, E_WORDS)));
                *steps.entry((key.0.clone(), mode.clone())).or_default() += 1;
                if ours != game && errors.len() < 5 {
                    errors.push(format!(
                        "{} {} mode {mode} image {} : nous {ours:?}, jeu {game:?}",
                        key.0, key.1, f[2]
                    ));
                }
            }
            _ => {}
        }
    }
    eprintln!("pas comparés, par (scène, mode), deux caméras : {steps:?}");
    assert!(errors.is_empty(), "écarts :\n{}", errors.join("\n"));
    assert!(
        steps.keys().any(|(_, mode)| mode == "6"),
        "aucun pas en mode 6"
    );
}
