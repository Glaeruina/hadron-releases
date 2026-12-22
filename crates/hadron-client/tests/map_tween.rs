//! Les images intermédiaires de la carte (13.5, la 2D glissée) : le héros marche dans la ville
//! du parc ; entre deux tours, l'écran du haut est redessiné avec la caméra et les personnages
//! glissés (`Adventure::map_top_between`).
//!
//! À t = 1, c'est l'écran du tour au pixel près ; au milieu, il est plus proche de chacun des
//! deux tours qu'ils ne le sont l'un de l'autre (en pixels différents, sur toute la marche), et
//! la caméra a bien bougé (sinon le test ne prouverait rien).
//!
//! Sans ROM ni sauvegarde relevée, le test l'annonce et s'arrête.

use hadron_client::adventure_flow::{Adventure, SystemAssets};
use hadron_client::map_scene::MapScene;

use crate::files::rom;

#[test]
fn the_map_slides_between_two_tours() {
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("images de System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes());
    let differ = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let (mut apart, mut to_before, mut to_after, mut moved) = (0, 0, 0, 0);
    // Une marche : à droite, puis en bas (les touches de la croix, `hadron_sim::Buttons`).
    for keys in [0x10u16, 0x80] {
        for _ in 0..40 {
            let from = flow.map_pose().expect("la carte est montrée");
            let before = flow.screens_at(true).0;
            flow.tour(keys, flow.frames_per_tour());
            let after = flow.screens_at(true).0;
            let end = flow.map_top_between(&from, 1.0).expect("même carte");
            assert_eq!(end, after, "t = 1 : l'écran du tour");
            let middle = flow.map_top_between(&from, 0.5).expect("même carte");
            moved += usize::from(flow.map_pose() != Some(from));
            apart += differ(&before, &after);
            to_before += differ(&middle, &before);
            to_after += differ(&middle, &after);
        }
    }
    eprintln!(
        "carte : {moved} tours sur 80 où elle bouge ; pixels différents : entre deux tours \
         {apart}, du milieu au tour d'avant {to_before}, au suivant {to_after}"
    );
    assert!(moved > 40, "la marche n'a pas bougé la carte");
    assert!(
        to_before < apart && to_after < apart,
        "le milieu est entre les deux"
    );
}

/// La roue du menu de la carte : ouverte (X), puis tournée (gauche, droite) ; entre deux tours,
/// son angle, son rayon et son échelle glissent. Mêmes exigences que la carte.
#[test]
fn the_map_wheel_turns_between_two_tours() {
    use hadron_sim::Buttons;
    let Some(rom) = rom() else { return };
    let (Some(saved), Some(save)) = (
        crate::assets_common::dumped_saved_game(rom),
        crate::assets_common::dumped_save(),
    ) else {
        eprintln!("sauvegarde relevée absente : test ignoré.");
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut flow = Adventure::new(
        MapScene::new(town, &saved),
        save.system.clone().expect("bloc système"),
        SystemAssets::load(rom).expect("images de System"),
    )
    .with_game(save.game.clone().expect("partie").to_bytes());
    for _ in 0..10 {
        flow.tour(0, flow.frames_per_tour());
    }
    let differ = |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let (mut apart, mut to_before, mut to_after, mut turning) = (0, 0, 0, 0);
    // X (ouvre), rien (la roue arrive), puis gauche et droite, chacun tenu puis relâché.
    let script: Vec<Buttons> = [Buttons::X]
        .into_iter()
        .chain([Buttons::NONE; 20])
        .chain([Buttons::LEFT; 2])
        .chain([Buttons::NONE; 12])
        .chain([Buttons::RIGHT; 2])
        .chain([Buttons::NONE; 12])
        .collect();
    for keys in script {
        let from = flow.map_pose().expect("la carte est montrée");
        let before = flow.screens_at(true).0;
        flow.tour(keys.bits(), flow.frames_per_tour());
        let after = flow.screens_at(true).0;
        assert_eq!(
            flow.map_top_between(&from, 1.0).as_ref(),
            Some(&after),
            "t = 1"
        );
        let middle = flow.map_top_between(&from, 0.5).expect("même carte");
        if flow.map.field.wheel.is_some() && before != after {
            turning += 1;
            apart += differ(&before, &after);
            to_before += differ(&middle, &before);
            to_after += differ(&middle, &after);
        }
    }
    eprintln!(
        "roue : {turning} tours où elle bouge ; pixels différents : entre deux tours {apart}, \
         du milieu au tour d'avant {to_before}, au suivant {to_after}"
    );
    assert!(turning > 10, "la roue n'a pas bougé");
    assert!(
        to_before < apart && to_after < apart,
        "le milieu est entre les deux"
    );
}
