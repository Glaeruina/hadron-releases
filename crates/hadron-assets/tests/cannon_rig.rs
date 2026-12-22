//! Le squelette du canon lu dans la ROM (EXP-034, palier 3, pas 3b2) : les valeurs que le test
//! des dés (`hadron-sim/tests/die_trace.rs`) utilise sont bien celles du modèle
//! `cannonbotDS` (et non recopiées de travers). Sans ROM, le test l'annonce et s'arrête.

use hadron_sim::launch::CannonRig;

use crate::files::rom;

#[test]
fn the_cannon_rig_comes_from_the_rom() {
    let Some(rom) = rom() else {
        return;
    };
    let rig = hadron_assets::load_cannon_rig(rom).expect("squelette du canon");
    assert_eq!(
        rig,
        CannonRig {
            arms: [[-16286, 40960, 0], [16411, 40960, 0]],
            canons: [[-28755, 0, 16465], [28630, 0, 16465]],
        }
    );
}

/// L'affichage du lancement lu dans la ROM (EXP-053) : l'animation du dé qui s'ouvre dure
/// `OPEN_DIE_FRAMES` images ; la traînée boucle sur 4 images (relevé 1 : image 3 328, 6 656,
/// 9 984, 13 312, puis 0) ; les tables des apparitions du canon commencent et finissent comme
/// relevé (pop : 0,1 puis 1,0 ; chute : chemin 0,0 et échelle y 2,0 au départ).
#[test]
fn the_launch_display_comes_from_the_rom() {
    let Some(rom) = rom() else {
        return;
    };
    let open = hadron_assets::plain_file(rom, "model_lo/effect/ROBOCUBE_01.nsbcalz")
        .expect("animation du dé");
    let frames = hadron_formats::read_animations(&open).expect("lisible")[0].frame_count;
    assert_eq!(i32::from(frames), hadron_sim::die::OPEN_DIE_FRAMES);
    assert_eq!(hadron_assets::load_trail_frames(rom), Some(4));
    let tables = hadron_assets::load_cannon_intro(rom).expect("tables");
    assert_eq!(
        (tables.pop[0], tables.pop[3], tables.pop[29]),
        (0.1, 1.25, 1.0)
    );
    assert_eq!(
        (tables.drop_path[0], tables.drop_y[0], tables.drop_xz[0]),
        (0.0, 2.0, 0.7)
    );
}
