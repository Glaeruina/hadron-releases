//! Les relevés de l'objet en 3D de l'écran Items (`tools/bizhawk-lua/items_view.lua`, EXP-067,
//! partie b), rejoués par la simulation (`hadron_sim::item_view`) : partagé par le juge de la
//! simulation (`hadron-assets`, `items_view.rs`) et celui du dessin (`hadron-client`,
//! `items_view_draw.rs`).
//!
//! Image : on remet dans la simulation les touches du film, tour par tour, et chaque fois que
//! le relevé montre un autre objet, on le lui montre aussi. On garde l'état de chaque tour :
//! celui du dessin (après le pas de la scène) et celui de la fin du tour (après la liste).

use std::collections::BTreeMap;

use hadron_rom::Rom;
use hadron_sim::item_view::{ItemScene, ItemSetup};

use crate::files::{repo_root, trace};

/// Les trois relevés : dossier, film de touches.
pub const FILMS: [(&str, &str); 3] = [
    (
        "traces/menus/items_view/film",
        "tools/bizhawk-lua/items.keys",
    ),
    (
        "traces/menus/items_view/unlock",
        "tools/bizhawk-lua/items_unlock.keys",
    ),
    (
        "traces/menus/items_view/motion",
        "tools/bizhawk-lua/items_view.keys",
    ),
];

/// Le tour qui commence par l'appel de `HubSceneUpdate` relevé à l'image `q` (ligne `Q`)
/// lit les touches de l'image `q + 1` : le guet d'exécution voit le compteur de l'image
/// précédente `[CRA][mesuré EXP-067]` (le toucher de l'image 260 change l'objet à la fin de
/// l'image 260, au tour relevé `Q;259`).
pub const PAD_LAG: i64 = 1;

/// Un tour rejoué.
#[derive(Clone, Debug)]
pub struct Tick {
    /// L'image de la ligne `Q` (début du tour).
    pub frame: i64,
    /// La scène au moment du dessin (après `ItemScene::tour`).
    pub drawn: ItemScene,
    /// La scène à la fin du tour (après un éventuel changement d'objet).
    pub after: ItemScene,
    /// L'image dont la ligne `I` donne l'état du jeu à la fin de ce tour : celle du guet du
    /// tour suivant (qui s'exécute pendant l'image d'après) ; `None` pour le dernier tour
    /// d'une séance.
    pub end: Option<i64>,
    /// L'image de la ligne `E` du tour (`PartsViewerFrameEnd` : fin du tour, échange des
    /// tampons 3D) ; `None` si le relevé n'en a pas.
    pub swap: Option<i64>,
}

/// Un relevé rejoué : les lignes, et les tours de chaque séance (entrée dans la visionneuse).
pub struct Replay {
    pub log: String,
    pub sessions: Vec<Vec<Tick>>,
}

/// Les touches du jeu d'un nom du film (`screens.lua`).
fn bit(name: &str) -> u16 {
    match name {
        "A" => 0x1,
        "B" => 0x2,
        "Select" => 0x4,
        "Start" => 0x8,
        "Right" => 0x10,
        "Left" => 0x20,
        "Up" => 0x40,
        "Down" => 0x80,
        "R" => 0x100,
        "L" => 0x200,
        "X" => 0x400,
        "Y" => 0x800,
        _ => 0,
    }
}

/// Les changements du film : image → (touches tenues, stylet posé).
pub fn read_keys(text: &str) -> BTreeMap<i64, (u16, bool)> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (frame, list) = l.split_once(';')?;
            let names: Vec<&str> = list.split(',').map(str::trim).collect();
            let held = names.iter().map(|n| bit(n)).fold(0, |a, b| a | b);
            Some((frame.parse().ok()?, (held, names.contains(&"Touch"))))
        })
        .collect()
}

/// Les touches tenues à l'image `frame`.
pub fn keys_at(keys: &BTreeMap<i64, (u16, bool)>, frame: i64) -> (u16, bool) {
    keys.range(..=frame)
        .next_back()
        .map_or((0, false), |(_, &k)| k)
}

/// Les lignes `I` (fin d'image) : image → champs.
pub fn item_lines(log: &str) -> BTreeMap<i64, Vec<&str>> {
    lines(log, "I")
}

/// Les lignes `K` (caméra, fin d'image) : image → champs.
pub fn camera_lines(log: &str) -> BTreeMap<i64, Vec<&str>> {
    lines(log, "K")
}

fn lines<'a>(log: &'a str, tag: &str) -> BTreeMap<i64, Vec<&'a str>> {
    log.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(';').collect();
            (f[0] == tag).then(|| Some((f.get(1)?.parse().ok()?, f)))?
        })
        .collect()
}

/// Le nom de la fiche d'une ligne `I` (champ 17).
pub fn sheet_of<'a>(line: &[&'a str]) -> &'a str {
    line[17]
}

/// Les réglages de l'objet `name` (nom de fiche, qui est aussi celui de son fichier pour les
/// 29 objets du catalogue).
pub fn setup(rom: &Rom, name: &str) -> ItemSetup {
    hadron_assets::load_item(rom, name)
        .unwrap_or_else(|e| panic!("{name} : {e}"))
        .setup()
}

/// Rejoue le relevé du dossier `dir` avec le film `keys`. `None` sans ROM ni relevé.
pub fn replay(dir: &str, keys: &str) -> Option<Replay> {
    replay_with(dir, keys, PAD_LAG)
}

/// Comme [`replay`], les touches lues à l'image `q + lag` (témoin : un autre décalage doit
/// faire différer la simulation).
pub fn replay_with(dir: &str, keys: &str, lag: i64) -> Option<Replay> {
    let rom = crate::files::rom()?;
    let log = trace(format!("{dir}/items_view.log"))?;
    let keys = read_keys(&std::fs::read_to_string(repo_root().join(keys)).ok()?);
    let items = item_lines(&log);
    // La fin de chaque tour : la première ligne `E` qui suit sa ligne `Q` dans le journal
    // (dans une même image, la fin d'un tour vient avant le début du suivant).
    let mut swaps: BTreeMap<i64, i64> = BTreeMap::new();
    let mut open_tick = None;
    for l in log.lines() {
        if let Some(q) = l.strip_prefix("Q;").and_then(|r| r.split(';').next()) {
            open_tick = q.parse::<i64>().ok();
        } else if let (Some(e), Some(q)) =
            (l.strip_prefix("E;").and_then(|e| e.parse().ok()), open_tick)
        {
            swaps.insert(q, e);
            open_tick = None;
        }
    }
    let mut setups: BTreeMap<String, ItemSetup> = BTreeMap::new();
    let mut get = |name: &str| {
        setups
            .entry(name.to_owned())
            .or_insert_with(|| setup(rom, name))
            .clone()
    };

    // Les séances : chaque ligne `V` ouvre la visionneuse ; ses tours sont les lignes `Q`
    // qui suivent, de la même scène que la première (après la sortie, le guet voit aussi la
    // scène de la carte, à une autre adresse).
    let mut starts: Vec<(Option<String>, Vec<i64>)> = Vec::new();
    for l in log.lines() {
        let f: Vec<&str> = l.split(';').collect();
        match f[0] {
            "V" if f.len() == 3 => starts.push((None, Vec::new())),
            "Q" => {
                if let Some((scene, s)) = starts.last_mut()
                    && scene.get_or_insert_with(|| f[2].to_owned()) == f[2]
                {
                    s.push(f[1].parse().ok()?);
                }
            }
            _ => {}
        }
    }
    let starts = starts.into_iter().map(|(_, s)| s);

    let mut sessions = Vec::new();
    for frames in starts {
        let Some(&first) = frames.first() else {
            continue;
        };
        // La fiche ouverte : celle de la première ligne `I` du tour.
        let opened = items.range(first..).next().map(|(_, l)| sheet_of(l))?;
        let mut scene = ItemScene::default();
        scene.open(get(opened));
        let (mut before, mut touching) = (0u16, false);
        let mut ticks = Vec::new();
        for (k, &q) in frames.iter().enumerate() {
            let (held, touch) = keys_at(&keys, q + lag);
            let pressed = held & !before;
            scene.tour(held, pressed, touch && !touching, touch);
            (before, touching) = (held, touch);
            let drawn = scene.clone();
            let end = frames.get(k + 1).copied();
            // Un autre objet à la fin du tour : la liste l'a choisi (`PartsViewerShowSelected`).
            if let Some(line) = end.and_then(|e| items.get(&e)) {
                let name = sheet_of(line);
                if name != "-" && scene.sheet().map(|s| s.name.as_str()) != Some(name) {
                    scene.show(get(name));
                }
            }
            let swap = swaps.get(&q).copied();
            ticks.push(Tick {
                swap,
                frame: q,
                drawn,
                after: scene.clone(),
                end,
            });
        }
        sessions.push(ticks);
    }
    Some(Replay { log, sessions })
}
