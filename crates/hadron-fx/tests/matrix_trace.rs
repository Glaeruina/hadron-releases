//! Les matrices 3×3 contre le jeu (EXP-034, palier 3, pas 3a).
//!
//! La rotation d'un dé (`0x020EF4C4`) finit, à chaque tour, par :
//! `matrice (+0x7C) = RotAxis(axe +0xC4, angle u16 +0xD0) × base (+0xA0)`
//! (`0x02069028` puis `0x02068B94`). Le relevé `tools/bizhawk-lua/cube_flight.lua` donne le dé
//! entier à l'entrée de chaque mise à jour : à ce moment, les quatre champs viennent du tour
//! d'avant, et doivent vérifier l'égalité. Écartés (et comptés) : les dés posés (modes 6 à 9,
//! l'atterrissage écrit la matrice) et les tours de rebond (le compteur `u8 +0x75` a changé :
//! le rebond réécrit base et axe après la rotation), pas 3c et 3d.
//!
//! Journal local (hors dépôt) : `traces/cube_flight.log` ; sans lui, le test l'annonce et
//! s'arrête.

use std::path::PathBuf;

use hadron_fx::{Angle, Matrix33, Vec3};

fn hex(s: &str) -> i32 {
    u32::from_str_radix(s, 16).expect("hexadécimal") as i32
}

#[test]
fn die_matrices_follow_the_game() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../traces/cube_flight.log");
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("{} absent : test ignoré.", path.display());
        return;
    };
    let (mut same, mut different, mut idle) = (0, 0, 0);
    let mut by_mode = std::collections::BTreeMap::<i32, usize>::new();
    let (mut landed, mut bounced) = (0, 0);
    // Compteur de rebonds de chaque dé à sa mise à jour précédente, par scène.
    let mut last_bounces = std::collections::BTreeMap::<(String, String), i32>::new();
    let mut examples = Vec::new();
    for f in text.lines().map(|l| l.split(';').collect::<Vec<_>>()) {
        if f[0] != "D" {
            continue;
        }
        // Mot du dé au décalage `off` (les mots commencent au champ 5).
        let w = |off: usize| hex(f[5 + off / 4]);
        let words = |off: usize| -> [i32; 9] { std::array::from_fn(|i| w(off + 4 * i)) };
        let game = Matrix33(words(0x7C));
        let base = Matrix33(words(0xA0));
        let axis = Vec3::from_raw([w(0xC4), w(0xC8), w(0xCC)]);
        let angle = Angle::from_raw(w(0xD0) as u16);
        // Dé pas encore animé (tout à zéro au début du combat) : rien à comparer.
        if game.0 == [0; 9] {
            idle += 1;
            continue;
        }
        let bounces = (w(0x74) >> 8) & 0xFF;
        let previous = last_bounces.insert((f[1].to_owned(), f[3].to_owned()), bounces);
        if w(0xD8) >= 6 {
            landed += 1;
            continue;
        }
        if previous.is_some_and(|p| p != bounces) {
            bounced += 1;
            continue;
        }
        // `0x02068B94(base, rotation, sortie)` : la base à gauche (`r0 = dé + 0xA0`).
        let ours = base.concat(Matrix33::rot_axis(axis, angle.sin(), angle.cos()));
        if ours == game {
            same += 1;
        } else {
            different += 1;
            *by_mode.entry(w(0xD8)).or_default() += 1;
            if examples.len() < 5 {
                examples.push(format!(
                    "{} image {} dé {} : jeu {:?}, nous {:?}",
                    f[1], f[2], f[3], game.0, ours.0
                ));
            }
        }
    }
    eprintln!("{same} matrices identiques au jeu, {different} différentes, {idle} dés au repos");
    eprintln!("différentes, par mode du dé (+0xD8) : {by_mode:?}");
    eprintln!("écartées : {landed} dés posés, {bounced} tours de rebond");
    for e in &examples {
        eprintln!("    {e}");
    }
    assert!(same > 1000, "trop peu de matrices comparées : {same}");
    assert_eq!(different, 0, "matrices différentes du jeu");
}
