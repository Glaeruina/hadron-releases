//! Les deux écrans de notre scène contre ceux du jeu (EXP-040, palier C) : en haut, la 3D, le
//! fond de l'arène et les sprites du HUD composés par le moteur 2D ; en bas, le HUD du bas
//! (vitesse, armes, pods). Film des jambes Standard dans l'arène de test, les 5 images du
//! relevé `probe2d.lua` (capture de 256 × 384 : le haut, puis le bas).
//!
//! Image : notre scène dessine la 3D ; le moteur 2D pose le fond de l'arène derrière, défilé
//! selon l'angle de notre caméra, et les étiquettes « P1 / P2 + PV » devant, collées dans
//! l'OAM comme le fait le jeu (`hadron_client::hud2d`). Deux comparaisons :
//! 1. **l'OAM** : nos 86 cases du HUD contre celles relevées dans le jeu, bit à bit (les cases
//!    vides : leur attribut 0 seulement, le jeu ne réécrit que lui) ;
//! 2. **l'écran entier** : nos 49 152 pixels contre la capture ;
//!
//! puis de même en bas (63 cases de l'OAM du moteur B à partir de la case 4, écran entier).
//!
//! Le clignotement de « START Back » part d'un tour que l'on ne connaît pas `[INCONNU]` : on
//! cale son horloge sur les relevés (allumé à 4466, éteint à 4440, 4524, 4604, 4734 : départ
//! entre les images 42 et 52, modulo 80 ; resserré à 45 par le relevé `fusion_top.lua`, EXP-051).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hadron_assets::Venue;
use hadron_client::film::film_training;
use hadron_client::setup::{Setup, load_fight};
use hadron_client::software::SoftwareScene;
use hadron_difftest::Film;

use crate::files::{repo_root, rom};

const FILM: &str = "traces/shots/leg_leg001.log";
const FRAMES: [i64; 5] = [4440, 4466, 4524, 4604, 4734];
/// Le départ de l'horloge de « START Back » (image, modulo 80), calé sur les relevés.
const START_BACK_ORIGIN: i64 = 45;
/// Capture 4735 : le jeu n'a réécrit ni le défilement du fond ni l'OAM à l'image 4734
/// (dernières écritures : 4732) alors que la 3D a avancé : un raté de cadence du jeu (un tour
/// en retard), que notre simulation, qui ignore le temps réel, ne reproduit pas. Le HUD et le
/// fond affichés sont ceux du pas 4730 ; la 3D, celle du pas 4732.
const LATE: (i64, i64) = (4734, 4730);

/// Les 128 cases de l'OAM du moteur du haut relevée (les 1 024 premiers octets de `oam.bin`).
fn game_oam(bytes: &[u8]) -> Vec<[u16; 4]> {
    (0..128)
        .map(|i| {
            std::array::from_fn(|k| {
                let at = 8 * i + 2 * k;
                u16::from_le_bytes([bytes[at], bytes[at + 1]])
            })
        })
        .collect()
}

#[test]
fn our_two_screens_match_the_game() {
    let root = repo_root();
    let (Some(rom), Ok(film_text)) = (rom(), std::fs::read_to_string(root.join(FILM))) else {
        return;
    };
    let setup = Setup::default();
    let fight = load_fight(rom, &setup).expect("combat");
    let venue = Venue::load(rom, &setup.arena).expect("lieu");
    let mut scene = SoftwareScene::load(rom, &venue, &setup.loadout).expect("scène");
    let film = Film::parse(&film_text).expect("film");

    // Notre écran du haut et notre OAM à chaque pas.
    let mut ours: BTreeMap<i64, (Vec<u8>, [[u16; 4]; 128])> = BTreeMap::new();
    let mut bottoms: BTreeMap<i64, (Vec<u8>, [[u16; 4]; 128])> = BTreeMap::new();
    let hadron_client::setup::Fight {
        mut actors,
        arena,
        params,
        ..
    } = fight;
    let mut training = film_training(&film, &params)
        .with_terrain(arena.terrain.clone())
        .with_arena(arena.motion.clone())
        .with_poser(arena.poser.clone());
    let first = i64::from(film.steps[0].frame);
    scene.set_start_back_clock((first - START_BACK_ORIGIN).rem_euclid(80) as u32);
    let mut next = 0;
    while next < film.steps.len() {
        let enemy_before = training.target;
        let played = film.play_tick(next, &mut training);
        hadron_client::animation::puppets_step(&mut actors, &training, enemy_before);
        if played {
            let image = scene.frame(&training);
            let oam = scene.top_oam().expect("moteur 2D du haut").entries;
            let frame = i64::from(film.steps[next].frame);
            ours.insert(frame, (image, oam));
            let bottom = scene.bottom_image().expect("moteur 2D du bas").to_vec();
            let bottom_oam = scene.bottom_oam().expect("moteur 2D du bas").entries;
            bottoms.insert(frame, (bottom, bottom_oam));
            next += 1;
        }
    }

    let mut compared = 0;
    for n in FRAMES {
        let dir = root.join(format!("traces/probe2d/leg_leg001_{n}"));
        let (Ok(oam_bytes), Ok(shot)) = (
            std::fs::read(dir.join("oam.bin")),
            image::open(dir.join("shot.png")),
        ) else {
            eprintln!("relevé {n} absent : sauté.");
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let game = game_oam(&oam_bytes);
        let game_bottom = game_oam(&oam_bytes[1024..]);
        // Le pas dessiné sur la capture N + 1 : le meilleur parmi ceux qui ont commencé un peu
        // avant.
        let (best_step, same) = ours
            .range(n - 5..=n)
            .map(|(&step, (image, _))| {
                let same = (0..256 * 192)
                    .filter(|&i| image[4 * i..4 * i + 3] == shot[4 * i..4 * i + 3])
                    .count();
                (step, same)
            })
            .max_by_key(|&(_, same)| same)
            .expect("un pas");
        let image = &ours[&best_step].0;

        // 1. L'OAM du HUD, case par case : celle du pas dessiné (ou du pas en retard).
        let hud_step = if n == LATE.0 { LATE.1 } else { best_step };
        let oam = &ours[&hud_step].1;
        let wrong: Vec<usize> = (40..126)
            .filter(|&i| {
                let (a, b) = (oam[i], game[i]);
                if b[0] == 0x00C0 {
                    a[0] != 0x00C0
                } else {
                    a[..3] != b[..3]
                }
            })
            .collect();
        let served = (40..126).filter(|&i| game[i][0] != 0x00C0).count();
        eprintln!(
            "capture {} : 3D du pas {best_step}, HUD du pas {hud_step} ; OAM : {} cases sur 86 identiques ({served} servies) ; écran : {same} / 49152 pixels identiques",
            n + 1,
            86 - wrong.len()
        );
        for &i in wrong.iter().take(4) {
            eprintln!("  case {i} : nous {:04X?}, jeu {:04X?}", oam[i], game[i]);
        }
        assert!(wrong.is_empty(), "capture {} : OAM différente", n + 1);

        // 3. L'écran du bas : son OAM, puis ses pixels (le HUD seul : celui du pas du HUD).
        let (bottom, bottom_oam) = &bottoms[&hud_step];
        let wrong_bottom: Vec<usize> = (4..67)
            .filter(|&i| {
                let (a, b) = (bottom_oam[i], game_bottom[i]);
                if b[0] == 0x00C0 {
                    a[0] != 0x00C0
                } else {
                    a[..3] != b[..3]
                }
            })
            .collect();
        let bottom_shot = &shot[256 * 192 * 4..];
        let same_bottom = (0..256 * 192)
            .filter(|&i| bottom[4 * i..4 * i + 3] == bottom_shot[4 * i..4 * i + 3])
            .count();
        eprintln!(
            "  bas : OAM {} cases sur 63 identiques ; écran : {same_bottom} / 49152 pixels identiques",
            63 - wrong_bottom.len()
        );
        for &i in wrong_bottom.iter().take(4) {
            eprintln!(
                "  case {i} : nous {:04X?}, jeu {:04X?}",
                bottom_oam[i], game_bottom[i]
            );
        }
        if same_bottom != 256 * 192 {
            let out =
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("bottom-{}.png", n + 1));
            image::save_buffer(&out, bottom, 256, 192, image::ExtendedColorType::Rgba8).unwrap();
            eprintln!("  notre écran du bas : {}", out.display());
        }
        assert!(wrong_bottom.is_empty(), "capture {} : OAM du bas", n + 1);
        assert_eq!(same_bottom, 256 * 192, "capture {} : écran du bas", n + 1);

        // 2. L'écran entier (sauf la capture en retard : 3D et HUD de deux pas différents).
        if n == LATE.0 {
            compared += 1;
            continue;
        }
        if same != 256 * 192 {
            let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("top-{}.png", n + 1));
            image::save_buffer(&out, image, 256, 192, image::ExtendedColorType::Rgba8).unwrap();
            let diffs: Vec<(usize, usize)> = (0..256 * 192)
                .filter(|&i| image[4 * i..4 * i + 3] != shot[4 * i..4 * i + 3])
                .map(|i| (i % 256, i / 256))
                .collect();
            eprintln!(
                "  écarts : x {:?}..{:?}, y {:?}..{:?} ; notre image : {}",
                diffs.iter().map(|d| d.0).min(),
                diffs.iter().map(|d| d.0).max(),
                diffs.iter().map(|d| d.1).min(),
                diffs.iter().map(|d| d.1).max(),
                out.display()
            );
        }
        assert_eq!(same, 256 * 192, "capture {} : écran différent", n + 1);
        compared += 1;
    }
    assert!(compared > 0 || !root.join("traces/probe2d").exists());

    // Le blanc de la fin du combat (fondu à 16,0) passe par la luminosité maître des deux
    // moteurs : les deux écrans entiers deviennent blancs (`hud2d::master_brightness`).
    training.bout.fade.value = hadron_fx::Fx32::from_int(16);
    let top = scene.frame(&training);
    let bottom = scene.bottom_image().expect("écran du bas");
    for (name, screen) in [("haut", &top[..]), ("bas", bottom)] {
        let white = screen.as_chunks::<4>().0.iter().all(|p| p[..3] == [255; 3]);
        assert!(
            white,
            "fondu au blanc : écran du {name} pas entièrement blanc"
        );
    }
}
