//! Les grands textes du haut contre le jeu (EXP-042, palier B, pas B1 ; relevé
//! `tools/bizhawk-lua/banner_probe.lua`) : « READY », « 3, 2, 1, LAUNCH! » au lancement (scènes
//! `rien` et `a_intro`), « KO » (scènes `parfaite` et `defaite`).
//!
//! Image : on ne donne à nos lecteurs que les instants où le jeu lance un texte (lignes `N`),
//! puis on les fait tourner un tour par dessin du jeu. À chaque tour :
//! 1. chaque objet du jeu (lignes `A`, avant son dessin) doit être notre lecteur : allumé, page,
//!    temps, vitesse, échelles, place, rotation ; et nos autres lecteurs doivent être éteints ;
//! 2. nos cases d'OAM (à partir de la case 40) et nos groupes affines doivent être ceux de
//!    l'OAM du jeu relevée (lignes `O`) deux images après ce dessin.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::banner::{Banners, Cue};
use hadron_client::cell_anim::CellAnimation;
use hadron_client::hud2d::{Oam, TOP_COUNT, TOP_FIRST};

use crate::files::{hex_bytes, rom, trace};

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn half(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// Un objet allumé à un dessin : son n° (`None` = le KO) et ses 0x54 octets.
type Drawn = (Option<usize>, Vec<u8>);

/// Une scène du relevé.
#[derive(Default)]
struct Scene {
    name: String,
    /// Les lancements : (image, n).
    starts: Vec<(u32, u32)>,
    /// Les objets allumés à chaque dessin : image → objets.
    draws: BTreeMap<u32, Vec<Drawn>>,
    /// L'OAM du haut à la fin de chaque image où elle change.
    oams: BTreeMap<u32, Vec<u8>>,
}

fn read_scenes(text: &str) -> Vec<Scene> {
    let mut scenes: Vec<Scene> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"scène") => scenes.push(Scene {
                name: f[2].to_string(),
                ..Scene::default()
            }),
            "N" => {
                let s = scenes.last_mut().expect("scène");
                s.starts
                    .push((f[1].parse().unwrap(), f[2].parse().unwrap()));
            }
            "A" => {
                let s = scenes.last_mut().expect("scène");
                let who = if f[4] == "K" {
                    None
                } else {
                    Some(f[4].parse().unwrap())
                };
                s.draws
                    .entry(f[1].parse().unwrap())
                    .or_default()
                    .push((who, hex_bytes(f[5])));
            }
            "O" => {
                let s = scenes.last_mut().expect("scène");
                s.oams.insert(f[1].parse().unwrap(), hex_bytes(f[2]));
            }
            _ => {}
        }
    }
    scenes
}

/// L'état d'un objet du jeu, champ par champ, à côté du nôtre ; `base` : l'adresse de la page 0
/// de sa séquence (déduite au premier dessin).
fn compare(who: &str, at: u32, b: &[u8], ours: &CellAnimation, base: &mut Option<u32>) {
    let page = word(b, 0x00);
    let base = *base.get_or_insert(page.wrapping_sub(8 * ours.frame as u32));
    let theirs = (
        word(b, 0x08) != 0,
        (page.wrapping_sub(base) / 8) as usize,
        word(b, 0x0C) as i32,
        word(b, 0x10) as i32,
        (word(b, 0x3C) as i32, word(b, 0x40) as i32),
        (half(b, 0x44) as i16, half(b, 0x46) as i16),
        half(b, 0x48),
    );
    let p = ours.placement;
    let mine = (
        ours.active,
        ours.frame,
        ours.time,
        ours.speed,
        (p.scale_x, p.scale_y),
        (p.x, p.y),
        p.rotation,
    );
    assert_eq!(
        mine, theirs,
        "{who}, image {at} : (allumé, page, temps, vitesse, échelles, place, rotation)"
    );
}

#[test]
fn the_banners_play_like_the_game() {
    let (Some(rom), Some(launch), Some(ko)) = (
        rom(),
        trace("traces/banner/banner_launch.log"),
        trace("traces/banner/banner_ko.log"),
    ) else {
        return;
    };
    let top = hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP).expect("HUD");
    let ko_sprites = hadron_assets::load_ko_sprites(rom).expect("KO");

    let mut checked = 0;
    for scene in read_scenes(&launch).into_iter().chain(read_scenes(&ko)) {
        let Some(&(first, _)) = scene.starts.first() else {
            panic!("{} : aucun lancement", scene.name);
        };
        let mut banners = Banners::new(&top.animations, &ko_sprites.animations);
        let mut oam = Oam::default();
        let mut bases: BTreeMap<Option<usize>, Option<u32>> = BTreeMap::new();
        let mut pending = scene.starts.iter().peekable();
        // Les dessins du jeu à partir du premier lancement (avant : un autre programme à cette
        // adresse, voir EXP-042).
        for (&at, objects) in scene.draws.range(first..) {
            while let Some(&&(when, n)) = pending.peek() {
                if when > at {
                    break;
                }
                banners.start(match n {
                    0 => Cue::Ready,
                    2 => Cue::Countdown,
                    4 => Cue::Ko,
                    other => panic!("n = {other} inattendu"),
                });
                pending.next();
            }
            // 1. Les objets.
            for (who, b) in objects {
                let (name, ours) = match who {
                    Some(i) => (format!("{} objet {i}", scene.name), &banners.objects[*i]),
                    None => (format!("{} KO", scene.name), &banners.ko),
                };
                compare(&name, at, b, ours, bases.entry(*who).or_default());
            }
            for (i, o) in banners.objects.iter().enumerate().skip(1) {
                let lit = objects.iter().any(|(who, _)| *who == Some(i));
                assert_eq!(
                    o.active, lit,
                    "{} objet {i}, image {at} : allumé",
                    scene.name
                );
            }
            // 2. Le collage, contre l'OAM relevée juste après ce dessin.
            oam.begin(TOP_FIRST, TOP_COUNT);
            banners.draw(&mut oam, &top.cells, &ko_sprites.cells);
            oam.finish();
            let ours: Vec<[u16; 3]> = oam.entries[TOP_FIRST..]
                .iter()
                .take_while(|e| e[0] & 0x300 == 0x300)
                .map(|e| [e[0], e[1], e[2]])
                .collect();
            let groups: Vec<[u16; 4]> = (0..4)
                .map(|g| std::array::from_fn(|k| oam.entries[4 * g + k][3]))
                .collect();
            // Le collage d'un dessin à l'image N est vu dans l'OAM relevée à la fin de N + 2.
            let (_, theirs) = scene
                .oams
                .range(..=at + 2)
                .next_back()
                .expect("une OAM relevée");
            // De leur côté aussi, toutes les cases tournées qui se suivent depuis la case 40 (les
            // étiquettes, après, sont des OBJ ordinaires).
            let their_entries: Vec<[u16; 3]> = (TOP_FIRST..128)
                .map(|k| std::array::from_fn(|w| half(theirs, k * 8 + 2 * w)))
                .take_while(|e: &[u16; 3]| e[0] & 0x300 == 0x300)
                .collect();
            assert_eq!(
                ours, their_entries,
                "{}, image {at} : cases des textes",
                scene.name
            );
            // Les groupes que ce tour a remplis.
            let used = objects.len()
                + objects
                    .iter()
                    .filter(|(w, _)| matches!(w, Some(1) | None))
                    .count();
            for (g, mine) in groups.iter().enumerate().take(used) {
                let theirs: [u16; 4] = std::array::from_fn(|k| half(theirs, (4 * g + k) * 8 + 6));
                assert_eq!(*mine, theirs, "{}, image {at} : groupe {g}", scene.name);
            }
            banners.tick();
            checked += 1;
        }
        eprintln!(
            "{} : {} tours identiques",
            scene.name,
            scene.draws.range(first..).count()
        );
    }
    assert!(checked > 0);
}
