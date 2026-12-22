//! L'écran du bas de la Fusion pure, contre le jeu (EXP-045, relevés 1 et 2 :
//! `tools/bizhawk-lua/fusion_lower.lua`).
//!
//! Image : le vrai combat de `stage001` ne montre pas la Fusion pure ; le relevé y a allumé
//! les réglages du HUD (relevé 1 : `H + 0xA8` seul ; relevé 2 : les trois), rempli la jauge,
//! puis posé le stylet. À chaque dessin du bas, il note le bloc du HUD (`H + 0xA0..0xFF`), le
//! compteur de la pulsation (`H + 0x320`) et les lecteurs du bas. Le test redessine le bas à
//! partir du bloc (`BottomScreen`) et compare à chaque tour :
//! 1. le compteur de la pulsation, avant le dessin ;
//! 2. l'OAM du bas (au début du tour suivant), les palettes du bas (même moment) ;
//! 3. `BG0CNT` du bas (écrit directement pendant le dessin : vu à la fin de la même image) ;
//! 4. la capture de l'écran du bas une image plus tard, au pixel près.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::hud2d::{Blink, FusionLower, Gauge, Lower};
use hadron_client::software::BottomScreen;

use crate::files::{hex_bytes, rom, trace};

fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Un dessin du bas relevé.
struct Seen {
    image: u32,
    /// Le bloc `H + 0xA0..0xFF`.
    block: Vec<u8>,
    /// `H + 0x320` : le compteur de la pulsation.
    pulse: i32,
    /// Les lecteurs 0 et 1 du bas : (page courante, temps).
    players: [(u32, i32); 2],
}

/// Un mot du bloc, par son adresse `H + off`.
fn word(block: &[u8], off: usize) -> i32 {
    i32_at(block, off - 0xA0)
}

/// Ce que le bloc du jeu dit afficher (jauges comme `lower_action.rs`, PV pleins : l'IA de
/// l'adversaire est muette).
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
        fusion: FusionLower {
            shown: word(block, 0xA8) != 0,
            active: word(block, 0xB0) != 0,
            tap: word(block, 0xB4) != 0,
            gauge: word(block, 0xF4),
            max: word(block, 0xF0),
            boosted: word(block, 0xAC) != 0,
        },
    }
}

/// Un relevé lu : dessins, OAM, palettes, `BG0CNT`, captures (image → valeur).
struct Probe {
    seen: Vec<Seen>,
    oams: BTreeMap<u32, Vec<u8>>,
    palettes: BTreeMap<u32, Vec<u8>>,
    bg0cnt: BTreeMap<u32, u16>,
    shots: BTreeMap<u32, String>,
}

fn read_probe(text: &str) -> Probe {
    let mut probe = Probe {
        seen: Vec::new(),
        oams: BTreeMap::new(),
        palettes: BTreeMap::new(),
        bg0cnt: BTreeMap::new(),
        shots: BTreeMap::new(),
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        let image = || f[1].parse::<u32>().expect("image");
        match f[0] {
            "D" => {
                let tail = hex_bytes(f[4]);
                let players: Vec<Vec<u8>> = f[6].split(',').map(hex_bytes).collect();
                let player = |p: &[u8]| (i32_at(p, 0) as u32, i32_at(p, 0x0C));
                probe.seen.push(Seen {
                    image: image(),
                    block: hex_bytes(f[3]),
                    pulse: i32_at(&tail, 8),
                    players: [player(&players[0]), player(&players[1])],
                });
            }
            "B" => {
                probe.oams.insert(image(), hex_bytes(f[2]));
            }
            "P" => {
                probe.palettes.insert(image(), hex_bytes(f[2]));
            }
            "R" => {
                let v = u16::from_str_radix(f[3], 16).expect("BG0CNT");
                probe.bg0cnt.insert(image(), v);
            }
            "S" => {
                probe.shots.insert(image(), f[2].to_string());
            }
            _ => {}
        }
    }
    probe
}

/// L'horloge commune des lecteurs 0 (pages de 32 images) et 1 (pages de 40 images), partis
/// ensemble : la seule valeur sur un cycle de 320 images qui colle aux deux. La page 0 de
/// chacun est la plus basse adresse de page vue.
fn clock_of(probe: &Probe) -> Blink {
    let page0 = |k: usize| probe.seen.iter().map(|s| s.players[k].0).min().unwrap();
    let first = &probe.seen[0];
    let elapsed = |k: usize, each: u32| {
        let (page, time) = first.players[k];
        ((page - page0(k)) / 8) * each + (time >> 12) as u32
    };
    let (e0, e1) = (elapsed(0, 32), elapsed(1, 40));
    let frames = (0..320)
        .find(|f| f % 64 == e0 && f % 80 == e1)
        .expect("lecteurs partis ensemble");
    Blink { frames }
}

/// Le relevé `log` rejoué ; rend le nombre de captures comparées.
fn replay(rom: &hadron_rom::Rom, name: &str, probe: &Probe) -> usize {
    let mut bottom = BottomScreen::load(rom, false).expect("écran du bas");
    bottom.clock = clock_of(probe);
    let (mut oams, mut palettes, mut registers, mut shots) = (0, 0, 0, 0);
    let (mut differing, mut torn) = (Vec::new(), Vec::new());
    for (k, s) in probe.seen.iter().enumerate() {
        let lower = lower_of(&s.block);
        // 1. Le compteur de la pulsation, avant le dessin.
        assert_eq!(
            bottom.pulse.counter, s.pulse,
            "{name}, image {} : pulsation",
            s.image
        );
        bottom.draw(&lower, 0);
        let next = probe.seen.get(k + 1).map_or(s.image + 2, |n| n.image);
        // 2. L'OAM (cases 4 à 66) et les palettes, au début du tour suivant.
        if let Some((_, theirs)) = probe.oams.range(..=next).next_back() {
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
                pick(&theirs[4 * 8..67 * 8]),
                "{name}, image {} : OAM du bas",
                s.image
            );
            oams += 1;
        }
        // Les palettes de sprites 0 à 11 (les 12 à 14 du jeu viennent d'ailleurs, `[INCONNU]`,
        // le HUD ne s'en sert pas : hud.md).
        if let Some((_, theirs)) = probe.palettes.range(..=next).next_back() {
            let sprites = 0x200..0x200 + 12 * 32;
            assert_eq!(
                &bottom.palette()[sprites.clone()],
                &theirs[sprites],
                "{name}, image {} : palettes des sprites du bas",
                s.image
            );
            palettes += 1;
        }
        // 3. BG0CNT, à la fin de l'image du dessin (notée `image + 1` en fin d'image : le
        //    compteur lu pendant l'image est celui de l'image précédente, comme pour les
        //    captures).
        if let Some((_, &theirs)) = probe.bg0cnt.range(..=s.image + 1).next_back() {
            assert_eq!(
                bottom.bg0cnt, theirs,
                "{name}, image {} : BG0CNT du bas",
                s.image
            );
            registers += 1;
        }
        // 4. L'écran une image après le début du tour suivant.
        if let Some(file) = probe.shots.get(&(next + 1)) {
            let capture = image::open(file).expect("capture").to_rgba8();
            let ours = bottom.image().expect("image du bas");
            let wrong = (0..256 * 192)
                .filter(|&i| {
                    let (x, y) = ((i % 256) as u32, (192 + i / 256) as u32);
                    ours[4 * i..4 * i + 3] != capture.get_pixel(x, y).0[..3]
                })
                .count();
            if wrong != 0 {
                // La déchirure : le dessin suivant écrit BG0CNT pendant que cette image est
                // balayée. Au-dessus d'une ligne L, notre image ; à partir de L, la même avec
                // le BG0CNT que le jeu a écrit au tour suivant.
                let written = *probe
                    .bg0cnt
                    .range(..=next + 1)
                    .next_back()
                    .expect("BG0CNT")
                    .1;
                let after = bottom.image_with_bg0cnt(written);
                let row_is = |y: usize, image: &[u8]| {
                    (0..256).all(|x| {
                        let i = y * 256 + x;
                        image[4 * i..4 * i + 3]
                            == capture.get_pixel(x as u32, (192 + y) as u32).0[..3]
                    })
                };
                let split = (0..=192).find(|&l| {
                    (0..l).all(|y| row_is(y, ours)) && (l..192).all(|y| row_is(y, &after))
                });
                match split {
                    Some(line) => torn.push((s.image, line)),
                    None => differing.push((s.image, wrong)),
                }
            }
            shots += 1;
        }
    }
    eprintln!(
        "{name} : {} dessins ; pulsation, OAM ({oams}), palettes ({palettes}), BG0CNT ({registers}) identiques ; {shots} captures : {} déchirées par l'écriture de BG0CNT (dessin, ligne) {torn:?}, {} différentes {:?}",
        probe.seen.len(),
        torn.len(),
        differing.len(),
        &differing[..differing.len().min(20)]
    );
    assert!(differing.is_empty(), "{name} : écrans différents");
    shots
}

#[test]
#[ignore = "lent (≈ 24 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn the_fusion_lower_screen_is_the_game_one() {
    let Some(rom) = rom() else {
        return;
    };
    for (name, file) in [
        ("jauge éteinte (A8 seul)", "fusion_lower_a8.log"),
        ("jauge vivante (A8, B0, B4)", "fusion_lower.log"),
    ] {
        let Some(text) = trace(format!("traces/fusion_lower/{file}")) else {
            continue;
        };
        let shots = replay(rom, name, &read_probe(&text));
        assert!(shots > 1000, "{name} : {shots} captures seulement");
    }
}
