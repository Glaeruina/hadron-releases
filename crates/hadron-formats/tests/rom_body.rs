//! Tests d'intégration de `Body` sur la vraie ROM USA, et sur la version patchée Redux.
//!
//! - Les 62 fiches se lisent, et se réécrivent à l'identique (676 octets).
//! - Valeurs connues : Ray Mk III (`SF_01`), Stinger (`TF_03`)… (EXP-006).
//! - Redux : on retrouve les changements annoncés par son readme `[COMMUNAUTÉ Redux]`.
//!
//! Sans ROM (ou sans version Redux), le test l'annonce et se termine sans rien vérifier.

use std::collections::BTreeMap;
use std::path::Path;

use hadron_formats::{BODY_SIZE, Body, read_exact, write_to_vec};
use hadron_rom::Rom;

use crate::files::{repo_root, rom_path};

/// Toutes les fiches body d'une ROM, rangées par **nom de fichier** (`SF_01` → fiche).
///
/// Pas par le nom inscrit dans la fiche : `TE_01` et `TE_02` contiennent `SF_01`, `SP_12` et
/// `SP_13` contiennent `SP_11` (ils réutilisent ces modèles). Ranger par ce nom écrasait des fiches.
/// Les fiches de corps de la ROM `path` (USA, ou Redux pour comparer).
fn load_bodies(path: &Path) -> Option<BTreeMap<String, (Vec<u8>, Body)>> {
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("ROM absente ({}) : test ignoré.", path.display());
        return None;
    };
    let rom = Rom::from_bytes(bytes).expect("ROM lisible");
    let bodies = rom
        .files()
        .filter(|f| f.path.starts_with("perform/body/"))
        .map(|f| {
            let body: Body =
                read_exact(f.data, BODY_SIZE).unwrap_or_else(|e| panic!("{} : {e}", f.path));
            let file_name = f.path.rsplit('/').next().unwrap().trim_end_matches(".bin");
            (file_name.to_owned(), (f.data.to_vec(), body))
        })
        .collect();
    Some(bodies)
}

#[test]
fn every_body_reads_and_round_trips() {
    let Some(bodies) = load_bodies(&rom_path()) else {
        return;
    };
    assert_eq!(bodies.len(), 62);
    for (name, (original, body)) in &bodies {
        assert_eq!(
            &write_to_vec(body).unwrap(),
            original,
            "{name} : réécriture différente"
        );
        // Le nom du modèle commence toujours par le nom court inscrit dans la fiche.
        assert!(body.model_name().starts_with(&body.short_name()), "{name}");
    }
}

#[test]
fn known_values() {
    let Some(bodies) = load_bodies(&rom_path()) else {
        return;
    };
    let ray_mk3 = &bodies["SF_01"].1;
    assert_eq!(ray_mk3.endurance, 1000);
    assert_eq!(ray_mk3.landing_lag, [2, 8, 16]);

    let stinger = &bodies["TF_03"].1;
    assert_eq!(stinger.endurance, 1100);
    assert_eq!(stinger.stun_time, 282);
    assert_eq!(stinger.airdash_count, 3);

    // Le Robo du joueur dans la partie de test (EXP-006) : valeurs relues en mémoire.
    // Fiches qui réutilisent le modèle d'une autre (EXP-006, 2026-11-14).
    assert_eq!(bodies["TE_01"].1.short_name(), "SF_01");
    assert_eq!(bodies["SP_13"].1.short_name(), "SP_11");

    let player = &bodies["SP_07"].1;
    assert_eq!(player.airdash_count, 2);
    assert_eq!(player.endurance, 1050);

    // Son attaque chargée, relevée dans les films (EXP-031, relevé 2) : 1 + 7 + 13 pas, 1,6 ;
    // 5,8 ; 0,4 ; 0°, −20°, −20° ; 135 de dégâts (161 avec le facteur de `cmn001`) ;
    // projection 2,4 à 20° ; 1° de virage par pas ; boule de 5,0, 4,5 plus haut.
    let charge = &player.charge;
    assert_eq!(charge.phase_steps, [1, 7, 13]);
    assert_eq!(charge.phase_speed, [6554, 23757, 1638]);
    assert_eq!(charge.phase_angle, [0, 61895, 61895]);
    assert_eq!(charge.damage, 135);
    assert_eq!((charge.knock_speed, charge.knock_angle), (9830, 3641));
    assert_eq!(charge.max_turn, 182);
    assert_eq!(
        (
            charge.sphere_radius,
            charge.sphere_forward,
            charge.sphere_lift
        ),
        (20480, 0, 18432)
    );
    assert_eq!(charge.flags, 2);

    // Old Timer : DOWN à 75 ; Aerial Beauty : puissance 100 % = 256.
    assert_eq!(bodies["FO_01"].1.down_time, 75);
    assert_eq!(bodies["AB_02"].1.power, [256, 256, 256]);
}

/// Les changements du readme de Redux se retrouvent dans les champs.
#[test]
fn redux_changes_match_readme() {
    let Some(redux) = load_bodies(&repo_root().join("rom/redux/cra-usa-redux.nds")) else {
        return;
    };
    assert_eq!(redux["SF_01"].1.landing_lag, [1, 3, 5]); // Ray Mk III : 2/8/16 -> 1/3/5
    assert_eq!(redux["SF_01"].1.endurance, 1100); // Ray Mk III : endurance +10 %
    assert_eq!(redux["TF_03"].1.endurance, 1300); // Stinger : 1100 -> 1300
    assert_eq!(redux["TF_03"].1.stun_time, 256); // Stinger : 282 -> 256
    for tf in ["TF_01", "TF_02", "TF_03"] {
        assert_eq!(redux[tf].1.airdash_count, 4, "{tf}"); // Trick Flyer : 3 -> 4
    }
    for fo in ["FO_01", "FO_02", "FO_03"] {
        assert_eq!(redux[fo].1.down_time, 90, "{fo}"); // Old Timer : 75 -> 90
    }
    assert_eq!(redux["AB_02"].1.power, [230, 230, 230]); // Aerial Beauty : 100 % -> 90 %
}
