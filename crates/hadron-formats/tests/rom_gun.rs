//! Tests d'intégration de `Gun` sur la vraie ROM USA.
//!
//! - Les 74 fiches se lisent, et se réécrivent à l'identique (500 octets).
//! - Valeurs connues de la Basic Gun (EXP-012) : 26 puis 18 de dégâts, au sol comme en l'air ;
//!   rafale et première tranche (EXP-019).
//!
//! Sans ROM, le test l'annonce et se termine sans rien vérifier.

use hadron_formats::{GUN_SIZE, Gun, read_exact, write_to_vec};

use crate::files::rom;

#[test]
fn every_gun_reads_and_round_trips() {
    let Some(rom) = rom() else {
        return;
    };

    let mut count = 0;
    let mut basic = None;
    for file in rom.files().filter(|f| f.path.starts_with("perform/gun/")) {
        let gun: Gun =
            read_exact(file.data, GUN_SIZE).unwrap_or_else(|e| panic!("{} : {e}", file.path));
        assert_eq!(
            write_to_vec(&gun).unwrap(),
            file.data,
            "{} : réécriture différente",
            file.path
        );
        if gun.name() == "GU_BASIC" {
            basic = Some(gun);
        }
        count += 1;
    }
    assert_eq!(count, 74);

    let basic = basic.expect("la fiche GU_BASIC existe");
    // `iter()` prête les tranches une par une (sans les déplacer), `map` garde les dégâts.
    let damage = |shot: &hadron_formats::Shot| -> Vec<u16> {
        shot.ranges.iter().map(|r| r.damage).collect()
    };
    assert_eq!(damage(&basic.ground), [26, 18, 0]);
    assert_eq!(damage(&basic.air), [26, 18, 0]);

    // La rafale relevée dans le jeu (EXP-019, relevé 4) : délai 3, 3 salves d'une balle,
    // 5 + 1 pas entre deux salves, attente 5, vulnérabilité 20.
    let ground = &basic.ground;
    assert_eq!(
        (
            ground.startup,
            ground.volleys,
            ground.per_volley,
            ground.interval
        ),
        (3, 3, 1, 5)
    );
    assert_eq!((basic.last_volley_wait, ground.recovery), (5, 20));
    // Première tranche : nez 3,0, vitesse 4,4 (0x4666), virage 182 ≈ 1° par pas.
    let first = &ground.ranges[0];
    assert_eq!((first.nose, first.speed), (0x3000, 0x4666));
    assert_eq!((first.yaw_rate, first.pitch_rate), (182, 182));
}
