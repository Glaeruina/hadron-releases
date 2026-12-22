//! Les caméras du lancement contre le jeu (EXP-034, palier 5) : relevé 8
//! (`tools/bizhawk-lua/cube_camera.lua`).
//!
//! Pour chaque scène et chaque caméra, notre caméra est créée depuis la fiche relevée à
//! l'entrée de son premier pas en mode 1, puis avance **seule**, mode après mode : l'intro
//! (mode 1, `Camera::intro`, pas 5b), le canon et le vol (mode 2, `Camera::cannon`, pas 5c),
//! les dés posés (mode 3, `Camera::frame_both`, pas 5c), le dé ouvert (mode 7,
//! `Camera::frame_own`) et la vue de dessus (mode 4, `Camera::step`), avec la vitesse du
//! lacet donnée au passage à la phase 5 (`Camera::start_fight`, pas 5d),
//! trajet lu dans `stage/stage001_BEG.lz`. À la sortie de chaque pas, on compare l'œil, le
//! point visé, l'angle de la croix, le lacet, l'horloge et `cam + 0x6C` à ceux du jeu. Au
//! premier mode pas encore écrit, la caméra de cette fiche s'arrête.
//!
//! Sans ROM ou sans `traces/cube_camera.log`, le test l'annonce et s'arrête.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    C_WORDS, E_WORDS, camera_from as from_record, camera_observed as observed, camera_params,
    camera_words as words, subject,
};
use hadron_fx::Vec3;
use hadron_sim::camera::Camera;
use hadron_sim::launch::CANNON_BASE;

use crate::files::{rom, trace};

/// Une caméra : (scène, adresse de la fiche).
type Key = (String, String);

#[test]
fn the_launch_cameras_follow_the_game() {
    let Some(rom) = rom() else {
        return;
    };
    let Some(text) = trace("traces/cube_camera.log") else {
        return;
    };
    let path = hadron_assets::load_intro_path(rom, "stage001_BEG").expect("trajet de l'intro");
    assert_eq!(
        path.clip.frame_count, 120,
        "longueur relevée de l'animation"
    );
    let cannon_base = Vec3::from_raw(CANNON_BASE);

    let mut cameras: BTreeMap<Key, Camera> = BTreeMap::new();
    // Les caméras arrêtées par un mode pas encore écrit.
    let mut stopped: BTreeSet<Key> = BTreeSet::new();
    // Les caméras dont le combat a commencé (vitesse du lacet donnée).
    let mut fighting: BTreeSet<Key> = BTreeSet::new();
    // L'appel en cours : sa caméra et son mode.
    let mut pending: Option<(Key, String)> = None;
    // Pas comparés, par (scène, mode).
    let mut steps: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut errors = Vec::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        match f[0] {
            "C" => {
                pending = None;
                let key: Key = (f[1].to_owned(), f[4].to_owned());
                let mode = f[5];
                if stopped.contains(&key) || (mode != "1" && !cameras.contains_key(&key)) {
                    continue;
                }
                let w = words(&f, C_WORDS);
                let params = camera_params(&f);
                let camera = cameras
                    .entry(key.clone())
                    .or_insert_with(|| from_record(&w));
                // Le passage à la phase 5 a eu lieu à la fin du tour d'avant, après son pas
                // de caméra : le lacet a sa vitesse dès ce pas-ci.
                if f[3] == "5" && fighting.insert(key.clone()) {
                    camera.start_fight();
                }
                let (own, other) = (subject(&f, 11), subject(&f, 15));
                match mode {
                    "1" => camera.intro(&params, &path),
                    "2" => camera.cannon(&params, &path, cannon_base),
                    "3" => camera.frame_both(&params, own, other),
                    "7" => camera.frame_own(&params, own),
                    "4" => camera.step(&params, own, other),
                    _ => {
                        cameras.remove(&key);
                        stopped.insert(key);
                        continue;
                    }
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
    let count = |scene: &str, mode: &str| steps.get(&(scene.to_owned(), mode.to_owned())).copied();
    assert_eq!(
        count("rien", "1"),
        Some(240),
        "120 pas d'intro par caméra dans rien"
    );
    assert_eq!(
        count("a_intro", "1"),
        Some(10),
        "5 pas d'intro par caméra dans a_intro"
    );
    assert_eq!(
        count("rien", "2"),
        Some(158),
        "79 pas de canon par caméra dans rien"
    );
    assert_eq!(
        count("rien", "7"),
        Some(291),
        "dé ouvert : 117 + 174 pas dans rien"
    );
    assert_eq!(
        count("rien", "4"),
        Some(253),
        "vue de dessus : 154 + 99 pas dans rien"
    );
    assert_eq!(
        fighting.len(),
        8,
        "combat commencé pour les deux caméras des 4 scènes"
    );
}
