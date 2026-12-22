//! L'écran du haut de l'écran-titre contre le jeu (EXP-068, partie d1) : la mémoire 2D du
//! moteur A aux états relevés par `title_film.lua`.
//!
//! d1b : la ligne du bas en lettres-sprites : toute la mémoire des sprites du moteur A, les
//! cases d'OAM (les 32 du système de texte entières, les autres par leur attribut 0 : cachées)
//! et les palettes 10 et 11 des sprites (celles de la police).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::title_scene::TopMemory;

use crate::assets_common::title_states;
use crate::files::rom;

/// L'OAM du moteur A lue dans `oam.bin` (128 cases, trois attributs).
fn game_oam(oam: &[u8]) -> Vec<[u16; 3]> {
    (0..128)
        .map(|i| {
            std::array::from_fn(|w| {
                u16::from_le_bytes([oam[8 * i + 2 * w], oam[8 * i + 2 * w + 1]])
            })
        })
        .collect()
}

#[test]
fn the_top_footer_is_written_like_the_game() {
    let Some(rom) = rom() else { return };
    let states = title_states();
    if states.is_empty() {
        eprintln!("traces/menus/title absent : test ignoré.");
        return;
    }
    let art = hadron_assets::load_title_top(rom).expect("fond du haut");
    let texts = hadron_assets::load_title_texts(rom).expect("textes");
    let top = TopMemory::new(&art, &texts);
    let mut differing = 0;
    for state in &states {
        let obj = std::fs::read(state.join("obj_a.bin")).expect("obj_a");
        let pal = std::fs::read(state.join("pal.bin")).expect("pal");
        let oam = game_oam(&std::fs::read(state.join("oam.bin")).expect("oam"));
        let tiles_ok = top.obj == obj;
        let palettes_ok = top.palette[0x340..0x380] == pal[0x340..0x380];
        let bad_oam: Vec<usize> = (0..128)
            .filter(|&i| {
                let ours = top.oam.entries[i];
                if (0x60..0x80).contains(&i) {
                    ours[..3] != oam[i][..]
                } else {
                    ours[0] != oam[i][0]
                }
            })
            .collect();
        if !(tiles_ok && palettes_ok && bad_oam.is_empty()) {
            differing += 1;
            let first_tile = top.obj.iter().zip(&obj).position(|(a, b)| a != b);
            let first = bad_oam.first().copied();
            eprintln!(
                "{} : tuiles {:?}, palettes {palettes_ok}, sprites {bad_oam:?} (nous {:04X?}, jeu {:04X?})",
                state.display(),
                first_tile.map(|t| format!("{t:#x}")),
                first.map(|i| top.oam.entries[i]),
                first.map(|i| oam[i]),
            );
        }
    }
    eprintln!(
        "{} états : ligne du haut identique sur {}",
        states.len(),
        states.len() - differing
    );
    assert_eq!(differing, 0, "ligne du haut différente du jeu");
}

/// La luminosité du haut et du bas de chaque photo d'un film : la photo de l'image k montre
/// celle que la scène a laissée au tour k − 3, notée à l'entrée du tour k − 2 (ligne `T`, la
/// dernière de cette image) ; avant, celle de l'entrée de l'écran (le premier tour). Rend aussi
/// les séances (première ligne `T`, ligne `E` ou fin du film) et le registre `MASTER_BRIGHT`
/// relevé à la fin de chaque image (lignes `B`).
pub struct Brightness {
    pub sessions: Vec<(i64, i64)>,
    tours: Vec<(i64, i32, i32)>,
    pub register: std::collections::HashMap<i64, (i32, i32)>,
}

impl Brightness {
    pub fn read(text: &str) -> Self {
        let level = |r: i32| match (r >> 14) & 3 {
            1 => r & 0x1F,
            2 => -(r & 0x1F),
            _ => 0,
        };
        let mut out = Self {
            sessions: Vec::new(),
            tours: Vec::new(),
            register: std::collections::HashMap::new(),
        };
        let mut open = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split(';').collect();
            let n = || f[1].parse::<i64>().expect("image");
            let num = |i: usize| f[i].parse::<i32>().expect("nombre");
            match f[0] {
                "V" => open = true,
                "T" => {
                    if open {
                        out.sessions.push((n(), i64::MAX));
                        // Avant son premier pas : la luminosité lue à l'entrée de l'écran.
                        out.tours.push((n() - 1, num(11), num(12)));
                        open = false;
                    }
                    out.tours.push((n(), num(11), num(12)));
                }
                "E" => out.sessions.last_mut().expect("séance").1 = n(),
                "B" => {
                    out.register.insert(n(), (level(num(2)), level(num(3))));
                }
                _ => {}
            }
        }
        out
    }

    /// La luminosité (haut, bas) de la photo de l'image `frame`.
    pub fn of_capture(&self, frame: i64) -> (i32, i32) {
        let i = self.tours.partition_point(|t| t.0 <= frame - 2);
        let t = self.tours[i.max(1) - 1];
        (t.1, t.2)
    }
}

/// Les films photographiés et leur carnet complet (tics compris), du même allumage.
pub const TITLE_FILMS: [(&str, &str); 3] = [
    ("traces/menus/title", "traces/menus/title_tours"),
    ("traces/menus/title_new", "traces/menus/title_new_tours"),
    // L'appui pendant que « Touch to Start!! » se montre (`title_press.keys`, partie d2c).
    ("traces/menus/title_press", "traces/menus/title_press"),
];

#[test]
fn the_top_screen_matches_the_captures() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_title_top(rom).expect("fond du haut");
    let texts = hadron_assets::load_title_texts(rom).expect("textes");
    let top = TopMemory::new(&art, &texts);
    let images: std::collections::HashMap<i32, Vec<u8>> =
        (-16..=16).map(|b| (b, top.image(b))).collect();
    let (mut compared, mut same) = (0, 0);
    for (photos, tours) in TITLE_FILMS {
        let root = crate::files::repo_root();
        let Ok(text) = std::fs::read_to_string(root.join(tours).join("title.log")) else {
            eprintln!("{tours} absent : film ignoré.");
            continue;
        };
        let bright = Brightness::read(&text);
        for &(first, end) in &bright.sessions {
            for frame in first..end {
                let Ok(capture) = image::open(root.join(photos).join(format!("{frame:05}.png")))
                else {
                    break;
                };
                let (b, _) = bright.of_capture(frame);
                // La règle redit le registre relevé à la fin de l'image d'avant.
                if let Some(&(r, _)) = bright.register.get(&(frame - 1)) {
                    assert_eq!(b, r, "{photos} : luminosité de l'image {frame}");
                }
                compared += 1;
                if images[&b][..] == capture.to_rgba8().into_raw()[..256 * 192 * 4] {
                    same += 1;
                } else {
                    eprintln!("{photos}, image {frame} : différente (luminosité {b})");
                }
            }
        }
    }
    eprintln!("{compared} photos : écran du haut identique sur {same}");
    assert_eq!(same, compared, "écran du haut différent des photos");
}
