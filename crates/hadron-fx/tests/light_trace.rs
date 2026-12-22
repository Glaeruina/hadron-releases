//! Les directions des lampes au bit près, contre le relevé `tools/bizhawk-lua/light_probe.lua`
//! (EXP-038, palier 1 : garage, Fusion pure, vrai combat, vrai combat déployé).
//!
//! Image : le jeu tient une lampe de poche (la lampe 2) et la pointe, à chaque pas, de l'œil de
//! la caméra vers notre Robo. Le relevé a noté la flèche qu'il a reçue (lignes `Y`) et le mot
//! qu'il a rangé pour la puce juste après (lignes `V`) : notre recette doit donner le même mot.
//! Même chose pour les quatre lampes lues dans la fiche de l'arène (lignes `T`).
//!
//! Sans relevé, le test l'annonce et s'arrête.

use hadron_fx::Vec3;
use hadron_fx::light::aimed_light_vector;

fn read_trace() -> Option<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../traces/light_probe.log");
    let text = std::fs::read_to_string(path).ok();
    if text.is_none() {
        eprintln!("traces/light_probe.log absent : test ignoré.");
    }
    text
}

/// Une ligne `V` : (scène, image, lampe, mot rangé).
fn vector_lines(text: &str) -> Vec<(String, i64, u8, u32)> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(';').collect();
            (f[0] == "V" && f.len() >= 9).then(|| {
                (
                    f[1].to_string(),
                    f[2].parse().expect("image"),
                    f[3].parse().expect("lampe"),
                    u32::from_str_radix(f[7], 16).expect("mot"),
                )
            })
        })
        .collect()
}

#[test]
fn lamp_two_follows_the_eye_like_the_game() {
    let Some(text) = read_trace() else {
        return;
    };
    let vectors = vector_lines(&text);
    let mut checked = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "Y" {
            continue;
        }
        let (scene, frame) = (f[1], f[2].parse::<i64>().expect("image"));
        let lamp: u8 = f[3].parse().expect("lampe");
        let v = Vec3::from_raw([4, 5, 6].map(|i| f[i].parse().expect("composante")));
        // Le mot rangé juste après, pour cette lampe, dans la même image.
        let stored = vectors
            .iter()
            .find(|(s, fr, l, _)| s == scene && *fr == frame && *l == lamp)
            .map(|v| v.3)
            .unwrap_or_else(|| panic!("{scene} image {frame} : aucune ligne V"));
        assert_eq!(
            aimed_light_vector(lamp, v),
            stored,
            "{scene}, image {frame} : vecteur {v:?}"
        );
        checked += 1;
    }
    eprintln!("{checked} directions de la lampe 2 identiques au jeu");
    assert!(checked > 600, "trop peu de lignes Y : {checked}");
}

#[test]
fn stage_lamps_are_stored_like_the_game() {
    let Some(text) = read_trace() else {
        return;
    };
    let vectors = vector_lines(&text);
    let mut checked = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "T" {
            continue;
        }
        let (scene, frame) = (f[1], f[2].parse::<i64>().expect("image"));
        let words: Vec<i32> = f[5..29].iter().map(|w| w.parse().expect("mot")).collect();
        for lamp in 0..4u8 {
            let at = 6 * usize::from(lamp);
            let v = Vec3::from_raw([words[at], words[at + 1], words[at + 2]]);
            let stored = vectors
                .iter()
                .find(|(s, fr, l, _)| s == scene && *fr == frame && *l == lamp)
                .map(|v| v.3)
                .expect("ligne V de la lampe");
            assert_eq!(
                aimed_light_vector(lamp, v),
                stored,
                "{scene} {frame} lampe {lamp}"
            );
            checked += 1;
        }
    }
    eprintln!("{checked} lampes de fiche identiques au jeu");
    assert!(checked >= 8);
}
