//! Le lancement dessiné par la puce imitée (EXP-042, palier B, pas B3), sans fenêtre : une
//! partie sans touche dans le vrai combat de `stage001`, une image par tour, du premier tour
//! de l'intro au coup d'envoi.
//!
//! Le collage des textes est vérifié au bit près ailleurs (`banner_launch.rs`) ; ici, on vérifie
//! le branchement : READY part au 90ᵉ tour (l'horloge de l'intro à 120 − 30), le compte au
//! passage au canon, « YOU> » s'allume pendant la visée, « LAUNCH! » s'affiche, et aucune image
//! ne fait tomber le dessin. Quelques images sont enregistrées dans `out/hadron/launch_frames/`
//! (à regarder ; rien n'entre dans le dépôt).
//!
//! Sans ROM, le test l'annonce et s'arrête.

use std::sync::Arc;

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::load_launch;
use hadron_assets::{OUR_BODY, load_our_params, load_poser, load_terrain};
use hadron_client::software::SoftwareScene;
use hadron_sim::Buttons;
use hadron_sim::kickoff::{Announce, Phase};
use hadron_sim::training::launch::Launch;

use crate::files::{repo_root, rom};

/// Une case visible de l'OAM du haut dont la tuile est `tile`.
fn shows(oam: &hadron_client::hud2d::Oam, tile: u16) -> bool {
    oam.entries[40..126]
        .iter()
        .any(|e| e[0] != 0x00C0 && e[2] & 0x3FF == tile)
}

#[test]
fn the_launch_is_drawn_with_its_banners() {
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::real();
    let loadout = Loadout::new(OUR_BODY);
    let params = load_our_params(rom, &venue, &loadout).expect("réglages");
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let data = Arc::new(load_launch(rom, &venue, OUR_BODY).expect("lancement"));
    let mut scene = SoftwareScene::load(rom, &venue, &loadout).expect("scène");
    let mut training = params.duel().with_terrain(terrain).with_poser(poser);
    let mut launch = Launch::start(data, &mut training);

    let dir = root.join("out/hadron/launch_frames");
    std::fs::create_dir_all(&dir).expect("dossier des images");
    let (mut ready, mut countdown) = (None, None);
    let (mut you, mut launch_word) = (0, 0);
    while !launch.done() {
        assert!(launch.turns < 3000, "pas de coup d'envoi");
        launch.tick(&mut training);
        let turn = launch.turns;
        match launch.kickoff.announce {
            Some(Announce::Ready) => ready = Some(turn),
            Some(Announce::Countdown) => countdown = Some(turn),
            None => {}
        }
        let top = scene.frame_with(&training, (!launch.done()).then_some(&launch));
        let oam = scene.top_oam().expect("OAM du haut");
        // « YOU> » : cellule 87, tuile 0x184 ; « LAUNCH! » : cellule 79, tuile 0xEC.
        you += usize::from(shows(oam, 0x184));
        launch_word += usize::from(shows(oam, 0x0EC));
        if launch.kickoff.you.is_some() {
            assert!(
                shows(oam, 0x184),
                "tour {turn} : « YOU> » allumé mais pas collé"
            );
        }
        let keep = [91, 110, 125, 140, 150, 170, 190, 200, 230, 300, 360];
        if keep.contains(&turn) {
            let bottom = scene.bottom_image().expect("écran du bas").to_vec();
            let both: Vec<u8> = top.iter().chain(&bottom).copied().collect();
            image::save_buffer(
                dir.join(format!("tour_{turn:03}.png")),
                &both,
                256,
                384,
                image::ExtendedColorType::Rgba8,
            )
            .expect("image");
        }
        training.read_input(Buttons::NONE, false);
    }
    eprintln!(
        "READY au tour {ready:?}, compte au tour {countdown:?}, « YOU> » sur {you} tours, « LAUNCH! » sur {launch_word} ; coup d'envoi au tour {}",
        launch.turns
    );
    // Le tour n est le n-ième appel (le premier tour de l'intro est le tour 1 ici, le tour 0
    // du jeu) : READY au tour 89 du jeu, le compte au tour 119.
    assert_eq!(ready, Some(90));
    assert_eq!(countdown, Some(120));
    assert!(you > 60, "« YOU> » trop peu affiché");
    assert!(launch_word > 10, "« LAUNCH! » jamais affiché");
    assert_eq!(launch.kickoff.phase, Phase::Fight);
}

/// Un vrai combat à 1 PV chacun (option d'essai `--one-hp both`) : le premier coup finit le
/// combat. Le « KO » part au tour du coup fatal (phase 6, compteur nul), reste caché 45 tours,
/// puis se montre : quatre OBJ 64 × 64 de la palette 7, aux tuiles du KO (0x11C et suivantes,
/// copiées par-dessus celles de READY). Une image dans `out/hadron/launch_frames/ko.png`.
#[test]
fn the_ko_shows_up_after_the_fatal_blow() {
    use hadron_sim::bout::Phase as BoutPhase;
    use hadron_sim::training::OneHp;
    let root = repo_root();
    let Some(rom) = rom() else {
        return;
    };
    let venue = Venue::real();
    let loadout = Loadout::new(OUR_BODY);
    let mut params = load_our_params(rom, &venue, &loadout).expect("réglages");
    params.one_hp = OneHp {
        ours: true,
        foe: true,
    };
    let terrain = Arc::new(load_terrain(rom, &venue, OUR_BODY).expect("arène"));
    let poser = Arc::new(load_poser(rom, OUR_BODY).expect("pose"));
    let data = Arc::new(load_launch(rom, &venue, OUR_BODY).expect("lancement"));
    let mut scene = SoftwareScene::load(rom, &venue, &loadout).expect("scène");
    let mut training = params.duel().with_terrain(terrain).with_poser(poser);
    let mut launch = Some(Launch::start(data, &mut training));
    let dir = root.join("out/hadron/launch_frames");
    std::fs::create_dir_all(&dir).expect("dossier des images");

    let (mut ko_at, mut shown_at) = (None, None);
    for turn in 0..4000u32 {
        match &mut launch {
            Some(l) => l.tick(&mut training),
            None => {
                training.tick();
            }
        }
        if launch.as_ref().is_some_and(Launch::done) {
            launch = None;
        }
        if matches!(training.bout.phase, BoutPhase::Over(_)) {
            break;
        }
        if matches!(training.bout.phase, BoutPhase::Ko { ticks: 0 }) && ko_at.is_none() {
            ko_at = Some(turn);
        }
        let top = scene.frame_with(&training, launch.as_ref());
        let oam = scene.top_oam().expect("OAM du haut");
        // Une case du KO (palette 7, ses tuiles) dont le cadre (64 × 64 en double taille :
        // 128 pixels) touche l'écran ; sa première page est collée hors de l'écran (x = 300).
        let ko_shown = oam.entries[40..126].iter().any(|e| {
            let x = i32::from(e[1] & 0x1FF);
            let x = if x >= 256 { x - 512 } else { x };
            e[0] != 0x00C0
                && e[2] >> 12 == 7
                && (0x11C..0x21C).contains(&(e[2] & 0x3FF))
                && x > -128
                && x < 256
        });
        if ko_shown && shown_at.is_none() {
            shown_at = Some(turn);
        }
        if ko_at.is_some_and(|k| turn == k + 70) {
            let bottom = scene.bottom_image().expect("bas").to_vec();
            let both: Vec<u8> = top.iter().chain(&bottom).copied().collect();
            image::save_buffer(
                dir.join("ko.png"),
                &both,
                256,
                384,
                image::ExtendedColorType::Rgba8,
            )
            .expect("image");
        }
        // Nous tirons sans cesse (B une image sur deux).
        let pad = if turn % 2 == 0 {
            Buttons::B
        } else {
            Buttons::NONE
        };
        training.read_input(pad, false);
    }
    eprintln!("KO au tour {ko_at:?}, montré au tour {shown_at:?}");
    let ko_at = ko_at.expect("pas de KO");
    // Caché 45 tours (sa première page, hors de l'écran), montré au 46ᵉ.
    assert_eq!(shown_at, Some(ko_at + 45));
}
