//! `motion::integrate` contre les appels réels de `0x020F9D18` (EXP-017) relevés par
//! `tools/bizhawk-lua/movement_probe.lua` : chaque ligne `I` doit être reproduite au bit près.
//!
//! Journal local (hors dépôt) : `traces/movement_probe.log`. Absent : test sauté.
//! Ligne : `I;image;drapeau;lim;k;g;P;V;W;N;A;=;drapeau;P;V` (vecteurs = 3 mots hexadécimaux).

use std::path::PathBuf;

use hadron_fx::{Fx32, Vec3};
use hadron_sim::motion::{MotionParams, integrate};

#[test]
fn every_call_matches() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/movement_probe.log");
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("traces/movement_probe.log absent : test sauté (voir EXP-017)");
        return;
    };
    let mut checked = 0;
    for line in text.lines().filter(|l| l.starts_with("I;")) {
        let f: Vec<&str> = line.split(';').collect();
        let n = |i: usize| u32::from_str_radix(f[i], 16).expect("hexadécimal") as i32;
        let v = |i: usize| Vec3::from_raw([n(i), n(i + 1), n(i + 2)]);
        let fx = |i: usize| Fx32::from_raw(n(i));
        assert_eq!(f[21], "=", "format de ligne : {line}");

        let mut flag = n(2) as u8;
        let params = MotionParams {
            limit: fx(3),
            blend: fx(4),
            slope_gravity: fx(5),
            push: v(18),
        };
        let (mut position, mut velocity) = (v(6), v(9));
        integrate(
            &mut position,
            &mut velocity,
            &mut flag,
            v(12),
            v(15),
            params,
        );

        let frame = f[1];
        assert_eq!(flag, n(22) as u8, "drapeau, image {frame}");
        assert_eq!(position, v(23), "position, image {frame}");
        assert_eq!(velocity, v(26), "vitesse, image {frame}");
        checked += 1;
    }
    assert!(checked > 0, "aucune ligne I");
    eprintln!("{checked} appels reproduits");
}
