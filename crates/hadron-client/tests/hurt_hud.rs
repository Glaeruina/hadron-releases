//! L'écran du bas quand notre Robo est touché, contre le jeu (EXP-043 ; relevé
//! `tools/bizhawk-lua/hurt_hud.lua` : l'IA du vrai combat nous tire dessus, nos PV partent de
//! 400 sur 1 000).
//!
//! Image : à chaque tour, on donne à notre moteur du bas ce que le HUD du jeu savait juste
//! avant de se dessiner (lignes `D` : nos PV affichés et de départ, la vitesse) ; la secousse et
//! « DANGER » doivent suivre seuls. La secousse part de nos PV de départ (le HUD les a vus à sa
//! création ; l'écriture de nos PV à 400 par le relevé en lance donc une au premier tour) ;
//! seule la phase du clignotement de « DANGER » (le lecteur 0 du bas, allumé depuis la création
//! du HUD) est prise au premier tour relevé. Puis, à chaque tour :
//! 1. notre OAM du bas = celle du jeu au début du tour suivant (lignes `B`) : la copie de l'OAM
//!    se fait au VBlank qui suit la fin du tour (2 images après le dessin pour un tour de 2
//!    images, 3 pour un tour de 3) ;
//! 2. notre écran du bas = la capture du jeu une image plus tard, au pixel près ;
//! 3. en haut, notre étiquette (P1), collée d'après sa fiche relevée (`H + 0x3C` : place, PV,
//!    traînée, marque HIT / DOWN, pastilles), = les premières cases de l'OAM du haut du jeu.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_assets::Loadout;
use hadron_assets::Venue;
use hadron_assets::{OUR_BODY, load_our_params};
use hadron_client::hud2d::{self, Blink, Gauge, Label, Lower, Oam, TOP_COUNT, TOP_FIRST};
use hadron_client::software::BottomScreen;

use crate::files::{hex_bytes, rom, trace};

fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn i16_at(b: &[u8], at: usize) -> i32 {
    i32::from(i16::from_le_bytes([b[at], b[at + 1]]))
}

/// Ce que le HUD du bas savait à un tour (ligne `D`).
struct Seen {
    image: u32,
    speed: i32,
    top_speed: i32,
    hp: i32,
    max_hp: i32,
    /// Notre étiquette (fiche `H + 0x3C`).
    label: Label,
    /// Le lecteur 0 du bas (« DANGER ») : page (adresse), temps.
    page: u32,
    time: i32,
}

#[test]
fn the_lower_screen_shakes_and_warns_like_the_game() {
    let (Some(rom), Some(probe)) = (rom(), trace("traces/hurt_hud/hurt_hud.log")) else {
        return;
    };
    // Nos pods : le nombre de la fiche de notre équipement (aucun lancé).
    let params = load_our_params(rom, &Venue::real(), &Loadout::new(OUR_BODY)).expect("réglages");
    let training = params.duel();
    let pods = training
        .armament
        .as_ref()
        .and_then(|a| a.pod.as_ref())
        .map_or(0, |p| i32::from(p.params.max_in_flight));

    let mut seen: Vec<Seen> = Vec::new();
    let mut oams: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut tops: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut shots: BTreeMap<u32, String> = BTreeMap::new();
    let mut fade_from = u32::MAX;
    for line in probe.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "D" => {
                let h = hex_bytes(f[3]);
                let rec = hex_bytes(f[4]);
                let obj = hex_bytes(f[6]);
                seen.push(Seen {
                    image: f[1].parse().unwrap(),
                    speed: i32_at(&h, 0xC),
                    top_speed: i32_at(&h, 0x8),
                    hp: i16_at(&rec, 6),
                    max_hp: i16_at(&rec, 4),
                    label: Label {
                        x: i16_at(&rec, 0x14),
                        y: i16_at(&rec, 0x16),
                        hp: i16_at(&rec, 6),
                        max_hp: i16_at(&rec, 4),
                        trail: i32_at(&rec, 8),
                        mark: i32_at(&rec, 0),
                        steadiness: i32_at(&rec, 0x1C),
                        endurance: i32_at(&rec, 0x18),
                    },
                    page: i32_at(&obj, 0) as u32,
                    time: i32_at(&obj, 0xC),
                });
            }
            "B" => {
                oams.insert(f[1].parse().unwrap(), hex_bytes(f[2]));
            }
            "O" => {
                tops.insert(f[1].parse().unwrap(), hex_bytes(f[2]));
            }
            "S" => {
                shots.insert(f[1].parse().unwrap(), f[2].to_string());
            }
            "G" if f[2] != "0000" || f[3] != "0000" => {
                fade_from = fade_from.min(f[1].parse().unwrap())
            }
            _ => {}
        }
    }
    let first = &seen[0];
    // La page 0 de « DANGER » est la plus basse des adresses vues.
    let page0 = seen.iter().map(|s| s.page).min().expect("pages");
    let mut bottom = BottomScreen::load(rom, false).expect("écran du bas");
    bottom.clock = Blink {
        frames: ((first.page - page0) / 8) * 32 + (first.time >> 12) as u32,
    };
    let full = Gauge {
        total: 1,
        left: 1,
        waiting: false,
    };
    let top = hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP).expect("HUD du haut");
    let (mut compared_oam, mut compared_shots, mut shaken, mut warned) = (0, 0, 0, 0);
    let (mut compared_labels, mut marked) = (0, 0);
    for (k, s) in seen.iter().enumerate() {
        // Le début du tour suivant (le dessin suivant) ; au dernier, 2 images.
        let next = seen.get(k + 1).map_or(s.image + 2, |n| n.image);
        if next + 1 >= fade_from {
            break;
        }
        let lower = Lower {
            speed: s.speed,
            top_speed: s.top_speed,
            gun: full,
            bomb: full,
            pods: (pods, pods),
            hp: s.hp,
            max_hp: s.max_hp,
            fusion: Default::default(),
        };
        bottom.draw(&lower, 0);
        // 1. L'OAM, cases 4 à 66.
        if let Some((_, theirs)) = oams.range(..=next).next_back() {
            let ours: Vec<u8> = bottom.oam().to_bytes()[4 * 8..67 * 8].to_vec();
            // Une case cachée (attribut 0 = `0x00C0`) : seul son attribut 0 est réécrit.
            let pick = |b: &[u8]| -> Vec<[u8; 6]> {
                b.chunks(8)
                    .map(|e| {
                        let hidden = e[0] == 0xC0 && e[1] == 0;
                        std::array::from_fn(|k| if hidden && k >= 2 { 0 } else { e[k] })
                    })
                    .collect()
            };
            assert_eq!(pick(&ours), pick(theirs), "image {} : OAM du bas", s.image);
            compared_oam += 1;
        }
        // 3. Notre étiquette, en tête de l'OAM du haut (cases 40 et suivantes).
        if let Some((_, theirs)) = tops.range(..=next).next_back() {
            let mut oam = Oam::default();
            oam.begin(TOP_FIRST, TOP_COUNT);
            hud2d::draw_label(&mut oam, &top.cells, 0, &s.label);
            let ours: Vec<[u16; 3]> = oam.entries[TOP_FIRST..]
                .iter()
                .take_while(|e| e[0] != 0x00C0)
                .map(|e| [e[0], e[1], e[2]])
                .collect();
            // Au KO, ses cases (OBJ tournés) sont collées avant les étiquettes : on les saute.
            let entry = |k: usize| -> [u16; 3] {
                std::array::from_fn(|w| {
                    u16::from_le_bytes([theirs[8 * k + 2 * w], theirs[8 * k + 2 * w + 1]])
                })
            };
            let skip = (0..TOP_COUNT)
                .take_while(|&k| entry(k)[0] & 0x300 == 0x300)
                .count();
            let theirs: Vec<[u16; 3]> = (skip..skip + ours.len()).map(entry).collect();
            assert_eq!(ours, theirs, "image {} : notre étiquette (P1)", s.image);
            compared_labels += 1;
            marked += usize::from(s.label.mark != 0 || s.label.trail != 0);
        }
        // 2. L'écran, quand le jeu l'a photographié.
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
                "image {} : écran du bas, {wrong} pixels différents",
                s.image
            );
            compared_shots += 1;
        }
        shaken += usize::from(bottom.shake.as_ref().is_some_and(|k| k.step.is_some()));
        warned += usize::from(s.hp <= s.max_hp / 4);
    }
    eprintln!(
        "{} tours : OAM du bas identique sur {compared_oam}, écran identique sur {compared_shots} captures ; secousse sur {shaken} tours, « DANGER » sur {warned} ; étiquette P1 identique sur {compared_labels} (marque ou traînée sur {marked})",
        seen.len()
    );
    assert!(compared_shots > 50 && shaken > 10 && warned > 100 && marked > 50);
}
