//! La pose de notre Robo contre le jeu (EXP-019, relevé 10, `tools/bizhawk-lua/pose_probe.lua`).
//!
//! À chaque pas du relevé, la ligne `A` donne l'objet d'animation des os (image en `fx32`,
//! poids, ressource) et les 8 premiers mots de la ressource (`J\0AC`, nombre d'images…) ; les
//! lignes `J` donnent, os par os, le résultat d'animation calculé par le jeu (`[rs + 0xB4]`,
//! 22 mots), relevé au début du rappel du second passage (`0x020FA320`), avant que le jeu ne
//! le retouche.
//!
//! 1. On retrouve chaque ressource dans la table des animations de `SP_07` (ses 8 premiers
//!    mots) : quatre cases jouées.
//! 2. On compare chaque résultat d'os à [`Clip::joint`] (`hadron_sim::pose`), avec les
//!    animations préparées par [`load_body_clips`].
//!
//! Les essais qui ont mené aux règles (et les variantes écartées) sont dans EXP-019,
//! « Poste 1 ». Sans ROM ou sans `traces/pose_probe.log`, le test l'annonce et se termine.

use std::collections::BTreeMap;

use hadron_assets::{body_motion_names, load_body_clips, plain_file};
use hadron_formats::read_animations;
use hadron_rom::Rom;
use hadron_sim::pose::{JointResult, ROTATION_ZERO, SCALE_ONE, TRANSLATION_ZERO};

use crate::files::{rom, trace};

fn n(f: &str) -> i32 {
    f.parse::<i64>().expect("nombre") as i32
}

/// Ce qui se compare : les drapeaux 0 à 2 et les champs qu'ils déclarent présents (les autres
/// gardent, dans le jeu, la valeur de l'os précédent).
fn comparable(mut r: JointResult) -> JointResult {
    r.flags &= SCALE_ONE | ROTATION_ZERO | TRANSLATION_ZERO;
    // L'inverse de l'échelle n'est pas dans le tampon du jeu (EXP-053).
    r.inverse_scale = [0; 3];
    if r.flags & SCALE_ONE != 0 {
        r.scale = [0; 3];
    }
    if r.flags & ROTATION_ZERO != 0 {
        r.rotation = [0; 9];
    }
    if r.flags & TRANSLATION_ZERO != 0 {
        r.translation = [0; 3];
    }
    r
}

/// Le relevé et la ROM, ou `None` (annoncé) s'il en manque un.
fn inputs() -> Option<(&'static Rom, String)> {
    Some((rom()?, trace("traces/pose_probe.log")?))
}

/// Les 8 premiers mots de l'animation de chaque case de la table de `SP_07`.
fn table_heads(rom: &Rom) -> Vec<(usize, String, [i32; 8])> {
    let table = body_motion_names(rom, "SP_07").expect("table des animations");
    let mut heads = Vec::new();
    for (slot, name) in table.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
        let file = plain_file(rom, &format!("model_lo/body_motion/{name}.nsbcalz")).unwrap();
        let animation = read_animations(&file).expect("BCA0").remove(0);
        let head = std::array::from_fn(|k| {
            let p = animation.start + 4 * k;
            i32::from_le_bytes(file[p..p + 4].try_into().unwrap())
        });
        heads.push((slot, name.clone(), head));
    }
    heads
}

#[test]
fn relevé_animations_are_found_in_the_table() {
    let Some((rom, text)) = inputs() else { return };
    let heads = table_heads(rom);
    // Pour chaque case jouée : premier et dernier pas, nombre de pas.
    let mut played: BTreeMap<usize, (u32, u32, usize)> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        if f[0] != "A" || f[2] != "2" {
            continue;
        }
        let frame: u32 = f[1].parse().unwrap();
        let head: [i32; 8] = std::array::from_fn(|k| n(f[10 + k]));
        let (slot, _, _) = heads
            .iter()
            .find(|(_, _, h)| *h == head)
            .unwrap_or_else(|| panic!("ressource introuvable : {head:?}"));
        let entry = played.entry(*slot).or_insert((frame, frame, 0));
        entry.1 = frame;
        entry.2 += 1;
    }
    eprintln!("cases jouées (premier pas, dernier pas, nombre de pas) : {played:?}");
    // 11 NRM_STANCE, 12 NRM_WALK, 5 WPN_STANCE, 19 WPN_STIFF.
    assert_eq!(played.keys().copied().collect::<Vec<_>>(), [5, 11, 12, 19]);
    assert_eq!(played.values().map(|p| p.2).sum::<usize>(), 98);
}

#[test]
fn joint_results_match_the_game() {
    let Some((rom, text)) = inputs() else { return };
    let heads = table_heads(rom);
    let clips = load_body_clips(rom, "SP_07").expect("animations du corps");

    // Pas par pas : l'animation et l'image (ligne `A`), puis les os (lignes `J`, passage 2).
    let mut current: Option<(usize, i32)> = None;
    let mut compared = 0;
    let mut fractional = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "A" if f[2] == "2" => {
                let head: [i32; 8] = std::array::from_fn(|k| n(f[10 + k]));
                let slot = heads.iter().find(|(_, _, h)| *h == head).expect("connue").0;
                current = Some((slot, n(f[5])));
            }
            "J" if f[2] == "2" => {
                let (slot, frame) = current.expect("ligne A avant les os");
                let clip = clips[slot].as_ref().expect("case pleine");
                let joint: usize = f[3].parse().unwrap();
                let w: Vec<i32> = f[5..27].iter().map(|s| n(s)).collect();
                let game = comparable(JointResult {
                    flags: w[0] as u32,
                    scale: [w[1], w[2], w[3]],
                    rotation: std::array::from_fn(|k| w[10 + k]),
                    translation: [w[19], w[20], w[21]],
                    inverse_scale: [0; 3],
                });
                let ours = comparable(clip.joint(joint, frame));
                assert_eq!(
                    ours, game,
                    "image {} (case {slot}, image d'animation {frame}), os {joint}",
                    f[1]
                );
                compared += 1;
                if frame & 0xFFF != 0 {
                    fractional += 1;
                }
            }
            _ => {}
        }
    }
    eprintln!("{compared} résultats d'os identiques, dont {fractional} entre deux images");
    assert_eq!(compared, 1960);
}
