//! Le rejeu des séances de l'écran Battle Data (EXP-067, Battle Data, partie d), commun aux
//! juges du dessin : la scène rejouée tour par tour depuis les carnets des films
//! (`traces/menus/battle*/battle.log`), et ce que chaque tour laisse. Le contenu (listes,
//! fiches) vient de la puce relevée par EXP-066 (`traces/save/sram.bin`, la mémoire du jeu au
//! départ des films).

use std::path::PathBuf;

use hadron_client::battle_data_scene::{BattleDataArt, BattleDataContent, BattleDataScene};
use hadron_client::items_scene::top_text;
use hadron_rom::Rom;

use crate::files::repo_root;
use crate::items_replay::{BASE, LoggedSession, sessions};

/// Les dossiers des films : la sauvegarde du développeur ; toutes les pièces.
// `battle_icons` (M6-c0, lot g) : toutes les pièces, les « Illegal » comprises : les icônes des
// noms.
pub const FILMS: [&str; 3] = [
    "traces/menus/battle",
    "traces/menus/battle_unlock",
    "traces/menus/battle_icons",
];

/// Ce que nous gardons après chaque tour (et après la mise en place).
pub struct Shot {
    pub film: usize,
    /// L'image de la fin d'image qui envoie ce dessin (`FrameEnd`).
    pub frame_end: i64,
    /// L'image du tour (0 pour la mise en place).
    pub image: i64,
    /// Les tuiles des cases de texte du haut et l'OAM du haut ; les tuiles des cellules et les
    /// palettes étendues des sprites.
    pub top_text_tiles: Vec<u8>,
    pub top_oam: [[u16; 4]; 128],
    pub top_cell_tiles: Vec<u8>,
    pub top_obj_ext: Vec<u8>,
    /// La mémoire des sprites du bas (128 Kio) et l'OAM du bas.
    pub bottom_obj: Vec<u8>,
    pub bottom_oam: [[u16; 4]; 128],
    /// Les palettes standard du bas (fonds puis sprites) et ses palettes étendues des sprites.
    pub bottom_palette: Vec<u8>,
    pub bottom_obj_ext: Vec<u8>,
}

/// Le contenu d'un film : la partie relevée, débloquée comme le film l'a fait.
pub fn content(rom: &Rom, dir: &str) -> Option<(BattleDataContent, Vec<LoggedSession>)> {
    let text = std::fs::read_to_string(repo_root().join(dir).join("battle.log")).ok()?;
    // Le déblocage du film : 0 rien, 1 les pièces que la partie connaît, 2 toutes.
    let unlock = text.lines().next().and_then(|l| l.split(';').nth(4));
    let unlocked = |f: u8| unlock == Some("2") || unlock == Some("1") && f != 0;
    let (_, sessions) = sessions(&text);
    let bytes = std::fs::read(repo_root().join("traces/save/sram.bin")).ok()?;
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let game = save.game.expect("bloc de partie");
    let content = BattleDataContent::read(rom, &game, save.records.as_deref(), |flags| {
        flags
            .iter()
            .map(|&f| if unlocked(f) { f | 0x0F } else { f })
            .collect()
    })
    .expect("contenu");
    Some((content, sessions))
}

/// Les séances des deux films rejouées par la scène : un [`Shot`] par tour.
pub fn replay(rom: &Rom) -> Vec<Shot> {
    let art = BattleDataArt::load(rom).expect("images");
    let mut shots = Vec::new();
    for (n, dir) in FILMS.iter().enumerate() {
        let Some((content, sessions)) = content(rom, dir) else {
            continue;
        };
        for session in &sessions {
            let mut scene = BattleDataScene::new(content.clone(), &art, false);
            let snapshot = |scene: &BattleDataScene, image, frame_end| Shot {
                film: n,
                frame_end,
                image,
                // (Les icônes en ligne comprises, juste avant les cases.)
                top_text_tiles: scene.top.memory.obj[top_text::ICON_TILE * 128..].to_vec(),
                top_oam: scene.top.memory.oam.entries,
                top_cell_tiles: scene.top.memory.obj[..top_text::FIRST_TILE * 128].to_vec(),
                top_obj_ext: scene.top.memory.obj_ext.clone(),
                bottom_obj: scene.bottom.obj.clone(),
                bottom_oam: scene.bottom.oam.entries,
                bottom_palette: scene.bottom.palette.clone(),
                bottom_obj_ext: scene.bottom.obj_ext.clone(),
            };
            shots.push(snapshot(&scene, 0, session.setup_end));
            for tour in &session.tours {
                scene.tour(tour.pad[3], tour.pad[1], tour.t[9] as i32);
                assert_eq!(
                    (scene.screen.tab as i64, scene.screen.sheet as i64),
                    (tour.t[10], tour.t[11]),
                    "onglet et fiche au tour de l'image {}",
                    tour.image
                );
                shots.push(snapshot(&scene, tour.image, tour.frame_end));
            }
        }
    }
    shots
}

/// Le dernier dessin du film `film` envoyé au plus tard à l'image `limit`.
pub fn flushed(shots: &[Shot], film: usize, limit: i64) -> Option<&Shot> {
    shots
        .iter()
        .rfind(|s| s.film == film && s.frame_end <= limit)
}

/// Les états 2D relevés pendant les séances (après la mise en place, avant la sortie), avec
/// leur film et leur image.
pub fn states() -> Vec<(usize, i64, PathBuf)> {
    let mut out = Vec::new();
    for (film, dir) in FILMS.iter().enumerate() {
        let dir = repo_root().join(dir);
        let Ok(text) = std::fs::read_to_string(dir.join("battle.log")) else {
            continue;
        };
        let (_, sessions) = sessions(&text);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: Vec<(usize, i64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let image = name.strip_prefix("battle_")?.parse::<i64>().ok()? - BASE;
                sessions
                    .iter()
                    .any(|s| image >= s.setup_end && image < s.exit)
                    .then_some((film, image, e.path()))
            })
            .collect();
        found.sort_by_key(|(_, image, _)| *image);
        out.extend(found);
    }
    out
}
