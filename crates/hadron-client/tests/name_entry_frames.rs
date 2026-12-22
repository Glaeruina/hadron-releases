//! 12.4, jour 1, partie d2 (EXP-073) : l'écran du nom de la partie neuve dessiné contre le jeu.
//!
//! Relevés : le carnet des tours de c1 (`traces/story/day1/rename/out/rename_probe.log`, lignes
//! `R` : l'image et les images du tour), le film des touches, les états 2D et les captures de
//! quatre images (`traces/story/day1/name2d/c1/out/map_<image + 1>/`), les empreintes du jour 1.
//!
//! Image : on rejoue la saisie tour par tour avec notre scène (`NameEntryScene`), et on compare
//! ce qu'elle montre aux photos et aux empreintes du jeu.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::name_entry_scene::{NameEntryArt, NameEntryScene};
use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;

use crate::assets_common::items_view::{keys_at, read_keys};
use crate::files::{repo_root, rom, trace};
use crate::fingerprint;

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const KEYS: &str = "traces/story/day1.keys";
const STATES: &str = "traces/story/day1/name2d/c1/out";
/// Les captures relevées avec les états 2D (`HADRON_PROBE` 1394, 1420, 1700, 2030) : celle du
/// dossier `map_N` est l'image N du film (son empreinte est celle de la ligne `F;N + 1`).
const SHOTS: [i64; 4] = [1395, 1421, 1701, 2031];

/// Un tour rejoué : son image de départ, nos deux écrans à sa fin.
pub struct Drawn {
    pub image: i64,
    pub screens: (Vec<u8>, Vec<u8>),
}

/// La saisie rejouée tour par tour ; `None` sans ROM ni relevé.
pub fn replay() -> Option<Vec<Drawn>> {
    let rom = rom()?;
    let (Some(probe), Some(keys)) = (trace(PROBE), trace(KEYS)) else {
        eprintln!("relevé de l'écran du nom absent : test ignoré.");
        return None;
    };
    let keys = read_keys(&keys);
    let art = NameEntryArt::load(rom).expect("écran du nom");
    let mut scene = NameEntryScene::new(&art, b"");
    let mut pad = Pad::default();
    let mut out = Vec::new();
    for line in probe.lines().filter(|l| l.starts_with("R;")) {
        let f: Vec<&str> = line.split(';').collect();
        let image: i64 = f[1].parse().expect("image");
        let frames: i32 = f[13].parse().expect("images du tour");
        // Comme le juge de c1 : ce tour lit les touches de l'image + 1.
        pad.read(keys_at(&keys, image + 1).0, 1);
        scene.tour(&art, &mut pad, Touch::default(), frames);
        out.push(Drawn {
            image,
            screens: scene.images(),
        });
    }
    Some(out)
}

/// Le tour visible à l'image `g` du jeu : un tour se voit 3 images après sa dernière image,
/// donc dès le départ du suivant + 2 (un tour lent, de deux images, se voit une image plus tard)
/// `[CRA][hypothèse vérifiée EXP-073]` (les 646 images de la saisie). `naive` : dès son départ + 3
/// (le témoin).
fn visible_at(drawn: &[Drawn], g: i64, naive: bool) -> Option<usize> {
    let from = |k: usize| match drawn.get(k + 1) {
        Some(next) if !naive => next.image + 2,
        _ => drawn[k].image + 3,
    };
    (0..drawn.len()).rev().find(|&k| from(k) <= g)
}

/// Les deux écrans d'une capture relevée (image `shot` du film).
fn shot_screens(shot: i64) -> Option<(Vec<u8>, Vec<u8>)> {
    let path = repo_root().join(format!("{STATES}/map_{shot}/shot.png"));
    let mut rgba = image::open(path).ok()?.to_rgba8().into_raw();
    let bottom = rgba.split_off(256 * 192 * 4);
    Some((rgba, bottom))
}

/// Aux trois images relevées pendant la saisie (la quatrième, 1 395, est avant le premier
/// tour visible), nos deux écrans sont la capture du jeu.
#[test]
fn the_name_entry_screens_match_the_captures() {
    let Some(drawn) = replay() else { return };
    let mut checked = 0;
    for shot in SHOTS {
        let (Some(k), Some(screens)) = (visible_at(&drawn, shot, false), shot_screens(shot)) else {
            continue;
        };
        assert!(
            drawn[k].screens == screens,
            "image {shot} (tour {k}) : écrans"
        );
        checked += 1;
    }
    eprintln!("écran du nom : {checked} captures identiques");
    assert_eq!(checked, 3, "trois captures jugées");
}

/// Compare chaque image de la saisie (du premier tour visible au dernier) à l'empreinte du jeu ;
/// rend (identiques, total, premier écart).
fn judge(drawn: &[Drawn], naive: bool) -> Option<(usize, usize, Option<i64>)> {
    let game = fingerprint::game_fingerprints(fingerprint::DAY1_FRAMES)?;
    let ours: Vec<u64> = drawn
        .iter()
        .map(|d| fingerprint::fingerprint(&d.screens.0, &d.screens.1))
        .collect();
    let (first, last) = (drawn[0].image + 3, drawn.last()?.image + 3);
    let (mut same, mut total, mut bad) = (0, 0, None);
    for g in first..=last {
        let k = visible_at(drawn, g, naive)?;
        total += 1;
        if ours[k] == game[g as usize] {
            same += 1;
        } else {
            bad.get_or_insert(g);
        }
    }
    Some((same, total, bad))
}

/// Toutes les images de la saisie ont l'empreinte du jeu.
#[test]
fn every_name_entry_image_has_the_game_fingerprint() {
    let Some(drawn) = replay() else { return };
    let Some((same, total, bad)) = judge(&drawn, false) else {
        return;
    };
    eprintln!("écran du nom : {same} images sur {total} identiques au jeu");
    assert_eq!(bad, None, "premier écart");
    assert_eq!(same, total);
}

/// Témoin : la règle naïve (le départ du tour + 3) se trompe sur le tour lent de la première
/// lettre tapée (image 1 579).
#[test]
fn the_slow_tour_rule_is_needed() {
    let Some(drawn) = replay() else { return };
    let Some((_, _, bad)) = judge(&drawn, true) else {
        return;
    };
    assert_eq!(bad, Some(1579));
}
