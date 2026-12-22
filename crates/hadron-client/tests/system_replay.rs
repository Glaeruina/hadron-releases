//! Le rejeu des séances de l'écran System (EXP-067, partie d), commun aux juges de l'écran du
//! haut (`system_top.rs`) et du bas (`system_bottom.rs`) : la logique et la scène rejouées tour
//! par tour depuis le carnet (`traces/menus/system_tours/`), et ce que chaque tour laisse.

use hadron_client::system_scene::{BottomMemory, SystemScene, TopMemory};
use hadron_rom::Rom;
use hadron_sim::adventure::Pad;
use hadron_sim::options::SystemScreen;

use crate::assets_common::system_sessions;
use crate::files::repo_root;

/// L'image de l'émulateur au départ du film (`#;départ`).
pub const BASE: i64 = 1011;

/// Ce que nous gardons après chaque tour.
pub struct Shot {
    /// L'image du tour (début de son dessin), et celle de sa fin d'image (`FrameEnd`).
    pub image: i64,
    pub frame_end: i64,
    /// Les tuiles du texte (unités `0x221` à `0x24F`).
    pub text_tiles: Vec<u8>,
    /// L'OAM du moteur B (128 cases, trois attributs).
    pub oam: Vec<[u16; 3]>,
    /// L'OAM entière (pour le rendu).
    pub oam_full: [[u16; 4]; 128],
    /// La luminosité que ce tour écrit dans le registre (`ScreenFadeStep` : le niveau d'avant
    /// son pas ; 0 au tour qui finit une entrée) ; −16 au premier dessin (mise en place).
    pub register: i32,
    /// La palette étendue n° 0 des sprites (256 couleurs).
    pub obj_palette: Vec<u8>,
    /// L'aide : son n° et ses lettres écrites.
    pub help: (usize, usize),
    /// Les cartes de l'écran du bas (`0x0000` à `0x2000`) et son `DISPCNT`.
    pub bottom_maps: Vec<u8>,
    pub bottom_dispcnt: u32,
    /// Les tuiles du texte du bas (unités de 64 octets `0x2D0` à `0x330`) et son OAM.
    pub bottom_text_tiles: Vec<u8>,
    pub bottom_oam: [[u16; 4]; 128],
    /// La luminosité que ce tour écrit dans le registre du bas (−16 au premier dessin).
    pub bottom_register: i32,
    /// Les lignes déjà réécrites une fois : avant, le jeu ajoute ses cases de texte après
    /// celles que la carte a laissées ouvertes (`OptionsDrawMenuLines(0)` ne les referme pas :
    /// étiquettes en sprites 31 à 39, aide en 40 à 44, autres tuiles) ; jugé par les captures
    /// (d1d), pas ici.
    pub redrawn: bool,
}

/// Les tuiles du texte (unités 0x221 à 0x24F, 128 octets).
pub fn text_tiles(obj: &[u8]) -> Vec<u8> {
    obj[0x221 * 128..0x24F * 128].to_vec()
}

/// L'OAM du moteur B lue dans `oam.bin` (cases 0 à 127, trois attributs).
pub fn game_oam(oam: &[u8]) -> Vec<[u16; 3]> {
    (0..128)
        .map(|i| {
            let at = 0x400 + 8 * i;
            std::array::from_fn(|w| u16::from_le_bytes([oam[at + 2 * w], oam[at + 2 * w + 1]]))
        })
        .collect()
}

/// Les séances rejouées : un [`Shot`] par tour, nos tuiles des cellules (posées une fois), et
/// nos mémoires du haut et du bas au premier dessin (fonds et tuiles qui ne changent plus).
pub struct Replay {
    pub shots: Vec<Shot>,
    pub cell_tiles: Vec<u8>,
    pub top: TopMemory,
    pub bottom: BottomMemory,
}

/// Les séances du carnet rejouées par la logique et la scène.
pub fn replay(rom: &Rom, log: &str) -> Replay {
    let art = hadron_assets::load_system_top(rom).expect("fonds");
    let obj = hadron_assets::load_system_obj(rom).expect("sprites");
    let texts = hadron_assets::load_system_texts(rom).expect("textes");
    let bottom_art = hadron_assets::load_system_bottom(rom).expect("fonds du bas");
    let obj_down = hadron_assets::load_system_obj_down(rom).expect("sprites du bas");
    let mut shots = Vec::new();
    let mut bottom_template = None;
    let mut cell_tiles = Vec::new();
    let mut template = None;
    for (tours, _) in system_sessions(log) {
        let first = &tours[0];
        let v = &first.screen[2..5];
        let screen = SystemScreen::new(
            v[0] as u8,
            if v[1] != 0 { 5 } else { 0 },
            if v[2] != 0 { 7 } else { 6 },
            false,
        );
        let mut scene = SystemScene::new(
            screen,
            &art,
            obj.clone(),
            texts.clone(),
            bottom_art.clone(),
            obj_down.clone(),
        );
        scene.first_draw();
        cell_tiles = scene.top.obj[..0x8000].to_vec();
        template.get_or_insert_with(|| scene.top.clone());
        bottom_template.get_or_insert_with(|| scene.bottom.clone());
        let mut pad = Pad {
            pen: None,
            pressed: first.pad[1],
            released: first.pad[2],
            held: first.pad[3],
            counters: std::array::from_fn(|k| first.pad[4 + k]),
        };
        let shot = |scene: &SystemScene,
                    image: i64,
                    frame_end: i64,
                    redrawn: bool,
                    register: (i32, i32)| Shot {
            image,
            frame_end,
            text_tiles: text_tiles(&scene.top.obj),
            oam: scene
                .top
                .oam
                .entries
                .iter()
                .map(|e| [e[0], e[1], e[2]])
                .collect(),
            oam_full: scene.top.oam.entries,
            register: register.0,
            bottom_register: register.1,
            obj_palette: scene.top.obj_ext[..0x200].to_vec(),
            help: scene.help(),
            bottom_maps: scene.bottom.bg[..0x2000].to_vec(),
            bottom_dispcnt: scene.bottom.dispcnt,
            bottom_text_tiles: scene.bottom.obj[0x2D0 * 64..0x330 * 64].to_vec(),
            bottom_oam: scene.bottom.oam.entries,
            redrawn,
        };
        let mut redrawn = false;
        shots.push(shot(
            &scene,
            first.image,
            first.frame_end,
            redrawn,
            (-16, -16),
        ));
        for k in 1..tours.len() {
            let before = tours[k - 1].screen[9];
            pad.read(tours[k].pad[3], u16::try_from(before).expect("images"));
            // Les images de ce tour-ci (`FramesSinceLastTick`, posé à son début).
            let tour = scene.tour(&mut pad, tours[k].screen[9] as i32);
            let register = (scene.brightness(), scene.bottom_brightness());
            redrawn |= tour.redraw;
            shots.push(shot(
                &scene,
                tours[k].image,
                tours[k].frame_end,
                redrawn,
                register,
            ));
        }
    }
    Replay {
        shots,
        cell_tiles,
        top: template.expect("une séance"),
        bottom: bottom_template.expect("une séance"),
    }
}

/// Les états relevés de l'écran installé : (image du film, dossier).
pub fn states() -> Vec<(i64, std::path::PathBuf)> {
    let dir = repo_root().join("traces/menus/system");
    (280..=1400)
        .chain(1600..=2100)
        .map(|frame| (frame, dir.join(format!("system_{}", BASE + frame))))
        .filter(|(_, state)| state.join("etat.txt").exists())
        .collect()
}

/// Notre tour visible dans la mémoire relevée à la fin de l'image `frame` : le dernier dont le
/// dessin a commencé au plus tard à `frame − lag`.
pub fn visible(shots: &[Shot], frame: i64, lag: i64) -> &Shot {
    shots
        .iter()
        .rev()
        .find(|s| s.image <= frame - lag)
        .expect("un tour avant")
}
