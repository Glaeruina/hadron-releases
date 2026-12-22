//! L'OAM du haut entière pendant le lancement contre le jeu (EXP-042, palier B, pas B2 ;
//! relevé 1 : `traces/launch_film_stage001_banner.log` et `traces/banner/banner_launch.log`).
//!
//! Image : à chaque tour où le jeu dessine ses grands textes, on recolle tout le haut comme
//! `HudDraw` : les textes (lancés aux instants relevés, lignes `N`), les deux étiquettes rangées
//! sous l'écran (place de départ (250, 200), tant que les Robos sont dans leur dé), et « YOU> »
//! au-dessus de notre Robo, projeté par la caméra du joueur 1 de ce tour. Toutes les cases
//! visibles doivent être celles du jeu.
//!
//! Le partage des rôles : ce test vérifie **où et comment** tout est collé ; l'état du jeu
//! (caméra, place de notre Robo, PV) est pris au film, et « YOU> » est allumé aux tours où le
//! jeu le montre. **Quand** les textes partent et quand « YOU> » s'allume, et que notre arbitre
//! a exactement cet état à chaque tour, est vérifié par `hadron-assets/tests/kickoff_trace.rs`.
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use crate::assets_common as common;

use std::collections::BTreeMap;

use common::{Bytes, E_WORDS, camera_from, camera_words};
use hadron_client::banner::{Banners, Cue};
use hadron_client::hud2d::{self, Label, Oam, TOP_COUNT, TOP_FIRST, TopHud};
use hadron_client::view::COMBAT_LENS;
use hadron_fx::view::{Lens, look_at, perspective_w};
use hadron_fx::{Fx32, Vec3};

use crate::files::{hex_bytes, rom, trace};

/// Les corps du vrai combat : nous (P1), l'adversaire (P2).
const BODIES: [&str; 2] = ["SP_07", "TF_01"];

/// La place d'une étiquette tant que son Robo est dans son dé (`HudInit`).
const LABEL_START: (i32, i32) = (250, 200);

const UP: Vec3 = Vec3::from_raw([0, 4096, 0]);

/// Un tour du film.
struct Turn<'a> {
    image: u32,
    phase: i32,
    /// Les deux Robos au début du tour (lignes `R…T`).
    robos: Vec<&'a [&'a str]>,
    /// La caméra du joueur 1 à la sortie de son pas (première ligne `E`).
    camera: Option<&'a [&'a str]>,
}

fn turns<'a>(scene: &str, lines: &'a [Vec<&'a str>]) -> Vec<Turn<'a>> {
    let mut out: Vec<Turn> = Vec::new();
    for f in lines.iter().filter(|f| f.len() > 2 && f[1] == scene) {
        match f[0] {
            "T" => out.push(Turn {
                image: f[2].parse().expect("image"),
                phase: f[4].parse().expect("phase"),
                robos: Vec::new(),
                camera: None,
            }),
            "R" if f[3] == "T" => {
                if let Some(t) = out.last_mut() {
                    t.robos.push(&f[5..]);
                }
            }
            "E" => {
                if let Some(t) = out.last_mut()
                    && t.camera.is_none()
                {
                    t.camera = Some(f);
                }
            }
            _ => {}
        }
    }
    out
}

/// Les cases visibles (attribut 0 ≠ `0x00C0`) de la part du HUD : (case, attributs).
fn visible(entry: impl Fn(usize) -> [u16; 3]) -> Vec<(usize, [u16; 3])> {
    (TOP_FIRST..TOP_FIRST + TOP_COUNT)
        .map(|k| (k, entry(k)))
        .filter(|(_, e)| e[0] != 0x00C0)
        .collect()
}

#[test]
fn the_launch_top_screen_sprites_are_the_game_ones() {
    let (Some(rom), Some(film), Some(probe)) = (
        rom(),
        trace("traces/launch_film_stage001_banner.log"),
        trace("traces/banner/banner_launch.log"),
    ) else {
        return;
    };
    let top = hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP).expect("HUD");
    let ko = hadron_assets::load_ko_sprites(rom).expect("KO");
    // Le seuil du DOWN de chaque corps (`body + 0x184`) : la taille du seau des étiquettes.
    let endurance = BODIES.map(|b| {
        let sheet =
            hadron_assets::plain_file(rom, &format!("perform/body/{b}.bin")).expect("fiche");
        i32::from(i16::from_le_bytes([sheet[0x184], sheet[0x185]]))
    });
    let projection = perspective_w(
        &Lens {
            sin: COMBAT_LENS.fov_sin,
            cos: COMBAT_LENS.fov_cos,
            aspect: COMBAT_LENS.aspect,
            near: COMBAT_LENS.near,
            far: COMBAT_LENS.far,
        },
        Fx32::ONE,
    );
    let lines: Vec<Vec<&str>> = film.lines().map(|l| l.split(';').collect()).collect();

    // Le relevé des textes, par scène : lancements, images des dessins, OAM.
    let mut scene = String::new();
    let mut starts: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
    let mut draws: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut oams: BTreeMap<String, BTreeMap<u32, Vec<u8>>> = BTreeMap::new();
    for line in probe.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"scène") => scene = f[2].to_string(),
            "N" => starts
                .entry(scene.clone())
                .or_default()
                .push((f[1].parse().unwrap(), f[2].parse().unwrap())),
            "A" => {
                let at: u32 = f[1].parse().unwrap();
                let list = draws.entry(scene.clone()).or_default();
                if list.last() != Some(&at) {
                    list.push(at);
                }
            }
            "O" => {
                oams.entry(scene.clone())
                    .or_default()
                    .insert(f[1].parse().unwrap(), hex_bytes(f[2]));
            }
            _ => {}
        }
    }

    for name in ["rien", "a_intro"] {
        let turns = turns(name, &lines);
        let starts = &starts[name];
        let first = starts[0].0;
        let oams = &oams[name];
        let mut banners = Banners::new(&top.animations, &ko.animations);
        let mut oam = Oam::default();
        let mut pending = starts.iter().peekable();
        let (mut checked, mut lit) = (0, 0);
        // Un dessin par tour, dans l'ordre, à partir du tour du premier lancement. (Un tour d'une
        // seule image peut avoir son dessin à l'image où commence le suivant : 3706 → 3707 dans
        // `rien`. Les ranger par intervalle d'images se tromperait.)
        let from = turns
            .iter()
            .rposition(|t| t.image <= first)
            .expect("tour du premier lancement");
        let ours_draws = draws[name].iter().filter(|&&d| d >= first);
        for (k, &at) in (from..).zip(ours_draws) {
            let (Some(turn), Some(next)) = (turns.get(k), turns.get(k + 1)) else {
                break;
            };
            assert!(
                (turn.image..=next.image).contains(&at),
                "{name} : dessin {at} hors du tour {k} ({} à {})",
                turn.image,
                next.image
            );
            while let Some(&&(when, n)) = pending.peek() {
                if when > at {
                    break;
                }
                banners.start(if n == 0 { Cue::Ready } else { Cue::Countdown });
                pending.next();
            }
            // Les étiquettes : place de départ, PV relevés.
            let labels: [Option<Label>; 2] = std::array::from_fn(|n| {
                let hp = Bytes::robo(turn.robos[n]).i32(0x34);
                Some(Label {
                    x: LABEL_START.0,
                    y: LABEL_START.1,
                    hp,
                    max_hp: hp,
                    trail: 0,
                    mark: 0,
                    steadiness: 0,
                    endurance: endurance[n],
                })
            });
            let (_, theirs) = oams.range(..=at + 2).next_back().expect("OAM relevée");
            // « YOU> » : allumé aux tours où le jeu le montre (que notre arbitre l'allume aux
            // mêmes tours est vérifié par `kickoff_trace`) ; ici, on vérifie sa place : notre
            // Robo sur son dé (sa place au début du tour suivant), projeté.
            let shown = (TOP_FIRST..TOP_FIRST + TOP_COUNT).any(|k| {
                let a0 = u16::from_le_bytes([theirs[8 * k], theirs[8 * k + 1]]);
                let a2 = u16::from_le_bytes([theirs[8 * k + 4], theirs[8 * k + 5]]);
                a0 != 0x00C0 && a2 & 0x3FF == 0x184
            });
            assert!(
                !shown || turn.phase == 1,
                "{name}, image {at} : « YOU> » hors du canon"
            );
            let you = shown.then(|| {
                let camera = camera_from(&camera_words(turn.camera.expect("caméra"), E_WORDS));
                let matrix = look_at(camera.eye, UP, camera.target);
                let feet = Bytes::robo(next.robos[0]).vec(0x70);
                hud2d::you_place(feet, &matrix, &projection)
            });
            lit += usize::from(you.is_some());
            let hud = TopHud {
                banners: Some((&banners, &ko.cells)),
                labels,
                you,
                ..TopHud::default()
            };
            hud2d::top_oam(&mut oam, &top.cells, &hud);
            let ours = visible(|k| [oam.entries[k][0], oam.entries[k][1], oam.entries[k][2]]);
            let theirs = visible(|k| {
                std::array::from_fn(|w| {
                    u16::from_le_bytes([theirs[8 * k + 2 * w], theirs[8 * k + 2 * w + 1]])
                })
            });
            assert_eq!(ours, theirs, "{name}, image {at} (tour {k}) : OAM du haut");
            banners.tick();
            checked += 1;
        }
        eprintln!("{name} : {checked} tours, OAM du haut identique ; « YOU> » sur {lit}");
        assert!(checked > 100);
    }
}
