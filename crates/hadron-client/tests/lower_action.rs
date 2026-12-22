//! L'écran du bas en action et pendant le lancement, contre le jeu (EXP-044, relevé 1 :
//! `tools/bizhawk-lua/lower_action.lua`).
//!
//! Image : à chaque dessin du bas, le jeu range ce qu'il va afficher dans un bloc du HUD
//! (`H + 0xB8..0xFC`, `0x020E5974`) ; le relevé le note, avec nos objets pistolet, bombe et
//! pods qui l'alimentent. Deux contrôles :
//! 1. notre calcul des jauges (`Gauge::gun`, `Gauge::bomb`, pods) à partir des objets relevés =
//!    ce que le bloc du jeu dit ;
//! 2. notre dessin du bas à partir du bloc (`BottomScreen`) = l'OAM du jeu au début du tour
//!    suivant, et la capture une image plus tard, au pixel près ; pendant le lancement, sous
//!    le fondu d'entrée depuis le noir (`Fade::SCENE_BACK`, un pas par tour, relevé 2).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::hud2d::{self, Gauge, Lower};
use hadron_client::software::BottomScreen;
use hadron_sim::bout::Fade;

use crate::files::{hex_bytes, rom, trace};

fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn i16_at(b: &[u8], at: usize) -> i32 {
    i32::from(i16::from_le_bytes([b[at], b[at + 1]]))
}

fn u16_at(b: &[u8], at: usize) -> i32 {
    i32::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

/// Un dessin du bas relevé.
struct Seen {
    image: u32,
    /// Le bloc `H + 0xB0..0xFF`.
    block: Vec<u8>,
    /// Nos objets : pistolet (`S + 0xD08`), bombe (`S + 0x2E2C`), `S + 0x3420..0x342F`.
    gun: Vec<u8>,
    bomb: Vec<u8>,
    pods: Vec<u8>,
}

/// Une scène du relevé : nom, dessins, OAM du bas (image → octets), captures (image → fichier).
type Scene = (
    String,
    Vec<Seen>,
    BTreeMap<u32, Vec<u8>>,
    BTreeMap<u32, String>,
);

/// Un mot du bloc, par son adresse `H + off`.
fn word(block: &[u8], off: usize) -> i32 {
    i32_at(block, off - 0xB0)
}

/// Ce que le bloc du jeu dit afficher : vitesse, jauges, pods. Une jauge en attente (sa durée
/// ≠ 0) montre la part écoulée de l'attente (`H + 0xD4`, `+0xDC` : `+0x14 − +0x0A` du pistolet,
/// `+0x1C − +0x12` de la bombe), qui la fait remonter.
fn lower_of(block: &[u8]) -> Lower {
    let gauge = |total: usize, left: usize, wait: usize, elapsed: usize| {
        let w = word(block, wait);
        if w != 0 {
            Gauge {
                total: w,
                left: word(block, elapsed),
                waiting: true,
            }
        } else {
            Gauge {
                total: word(block, total),
                left: word(block, left),
                waiting: false,
            }
        }
    };
    Lower {
        speed: word(block, 0xEC),
        top_speed: word(block, 0xE8),
        gun: gauge(0xB8, 0xBC, 0xD0, 0xD4),
        bomb: gauge(0xC0, 0xC4, 0xD8, 0xDC),
        pods: (word(block, 0xC8), word(block, 0xCC)),
        hp: 1000,
        max_hp: 1000,
        fusion: Default::default(),
    }
}

#[test]
fn the_lower_screen_in_action_is_the_game_one() {
    let (Some(rom), Some(probe)) = (rom(), trace("traces/lower_action/lower_action.log")) else {
        return;
    };

    let mut scenes: Vec<Scene> = Vec::new();
    for line in probe.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" => scenes.push((
                f[2].to_string(),
                Vec::new(),
                BTreeMap::new(),
                BTreeMap::new(),
            )),
            "D" => scenes.last_mut().expect("scène").1.push(Seen {
                image: f[1].parse().unwrap(),
                block: hex_bytes(f[3]),
                gun: hex_bytes(f[4]),
                bomb: hex_bytes(f[5]),
                pods: hex_bytes(f[6]),
            }),
            "B" => {
                scenes
                    .last_mut()
                    .expect("scène")
                    .2
                    .insert(f[1].parse().unwrap(), hex_bytes(f[2]));
            }
            "S" => {
                scenes
                    .last_mut()
                    .expect("scène")
                    .3
                    .insert(f[1].parse().unwrap(), f[2].to_string());
            }
            _ => {}
        }
    }

    for (name, seen, oams, shots) in &scenes {
        let mut bottom = BottomScreen::load(rom, false).expect("écran du bas");
        // Le fondu d'entrée du vrai combat (le lancement) ; au combat déployé, fini depuis
        // longtemps.
        let mut fade = if name == "lancement" {
            Fade::FIGHT_START
        } else {
            Fade::IDLE
        };
        let (mut gauges, mut waits, mut compared_oam, mut compared_shots) = (0, 0, 0, 0);
        let mut pods_used = 0;
        for (k, s) in seen.iter().enumerate() {
            let lower = lower_of(&s.block);
            // 1. Nos jauges, calculées comme le client depuis nos objets (au combat seulement :
            //    pendant le lancement, notre Robo n'est pas encore là).
            if name == "action" {
                let gun = Gauge::gun(
                    word(&s.block, 0xB8),
                    i32_at(&s.gun, 0x18),
                    i32_at(&s.gun, 0x14),
                    i16_at(&s.gun, 0x0A),
                );
                let bomb = Gauge::bomb(
                    word(&s.block, 0xC0),
                    i16_at(&s.bomb, 0x08),
                    i32_at(&s.bomb, 0x1C),
                    u16_at(&s.bomb, 0x12),
                );
                assert_eq!(
                    (gun, bomb),
                    (lower.gun, lower.bomb),
                    "{name}, image {} : jauges",
                    s.image
                );
                let in_flight = i32::from(s.pods[8]);
                assert_eq!(
                    lower.pods.0 - in_flight,
                    lower.pods.1,
                    "{name}, image {} : pods",
                    s.image
                );
                gauges += 1;
                waits += usize::from(gun.waiting || bomb.waiting);
                pods_used += usize::from(in_flight > 0);
            }
            // 2. Notre dessin du bas, sous le fondu du tour.
            fade.advance();
            bottom.draw(&lower, hud2d::master_brightness(fade.value.raw()));
            let next = seen.get(k + 1).map_or(s.image + 2, |n| n.image);
            if let Some((_, theirs)) = oams.range(..=next).next_back() {
                let pick = |b: &[u8]| -> Vec<[u8; 6]> {
                    b.chunks(8)
                        .map(|e| {
                            let hidden = e[0] == 0xC0 && e[1] == 0;
                            std::array::from_fn(|k| if hidden && k >= 2 { 0 } else { e[k] })
                        })
                        .collect()
                };
                let ours = bottom.oam().to_bytes()[4 * 8..67 * 8].to_vec();
                assert_eq!(
                    pick(&ours),
                    pick(theirs),
                    "{name}, image {} : OAM du bas",
                    s.image
                );
                compared_oam += 1;
            }
            if let Some(file) = shots.get(&(next + 1)) {
                let capture = image::open(file).expect("capture").to_rgba8();
                let ours = bottom.image().expect("image du bas");
                let wrong = (0..256 * 192)
                    .filter(|&i| {
                        let (x, y) = ((i % 256) as u32, (192 + i / 256) as u32);
                        ours[4 * i..4 * i + 3] != capture.get_pixel(x, y).0[..3]
                    })
                    .count();
                assert_eq!(
                    wrong, 0,
                    "{name}, image {} : écran du bas, {wrong} pixels",
                    s.image
                );
                compared_shots += 1;
            }
        }
        eprintln!(
            "{name} : {} dessins ; jauges calculées identiques sur {gauges} (en attente sur {waits}, pods en vol sur {pods_used}) ; OAM du bas identique sur {compared_oam}, écran sur {compared_shots} captures",
            seen.len()
        );
        assert!(compared_shots > 100);
    }
}
