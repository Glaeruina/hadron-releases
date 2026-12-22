//! 12.4, jour 1, partie c1 (EXP-073) : l'écran du nom d'une partie neuve (`RenameScreenRun`,
//! mode 1) rejoué tour par tour.
//!
//! La sonde `rename_probe.lua` note, à l'entrée de chaque pas du jeu (`RenameScreenStep`), l'état
//! de l'écran laissé par le pas d'avant : verrous, saisie, zone, onglet, colonne, ligne, choix de
//! la question, nom tapé, luminosité. Notre `NameEntry`, joué avec les touches du film
//! (`traces/story/day1.keys`), doit avoir le même état avant chaque tour, et rendre le nom tapé.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_sim::adventure::Pad;
use hadron_sim::garage::Touch;
use hadron_sim::rename::NameEntry;

use crate::common::developer_name;
use crate::common::items_view::{keys_at, read_keys};
use crate::files::{rom, trace};

const PROBE: &str = "traces/story/day1/rename/out/rename_probe.log";
const KEYS: &str = "traces/story/day1.keys";

/// Une ligne `R` : image, puis verrous, saisie, zone, onglet, colonne, ligne, oui, longueur, nom
/// (hexa), luminosité du moteur A (`MASTER_BRIGHT` : bit 15 vers le noir, 5 bits de niveau) et
/// les images écoulées depuis le tour d'avant (`FramesSinceLastTick`).
fn game_state(words: &[&str]) -> (i64, Vec<i64>, String, i32, i32) {
    let frame = words[1].parse().expect("image");
    let fields = words[2..10]
        .iter()
        .map(|w| w.parse().expect("champ"))
        .collect();
    let raw: u16 = words[11].parse().expect("luminosité");
    let level = i32::from(raw & 0x1F);
    let bright = if raw & 0x8000 != 0 { -level } else { level };
    let frames = words[13].parse().expect("images du tour");
    (frame, fields, words[10].to_owned(), bright, frames)
}

fn ours(entry: &NameEntry) -> (Vec<i64>, String, i32) {
    let s = &entry.screen;
    let fields = vec![
        i64::from(s.locks),
        i64::from(s.input_on),
        i64::from(s.zone),
        i64::from(s.tab),
        i64::from(s.col),
        i64::from(s.row),
        i64::from(s.question_yes),
        s.typed.len() as i64,
    ];
    let name = s.typed.iter().map(|b| format!("{b:02X}")).collect();
    (fields, name, entry.bright)
}

#[test]
fn the_new_game_name_entry_plays_like_the_game() {
    let Some(rom) = rom() else { return };
    let (Some(probe), Some(keys)) = (trace(PROBE), trace(KEYS)) else {
        eprintln!("relevé de l'écran du nom absent : test ignoré.");
        return;
    };
    let keys = read_keys(&keys);
    let tables = hadron_assets::rename_tables(rom).expect("touches du clavier");
    let steps: Vec<_> = probe
        .lines()
        .filter(|l| l.starts_with("R;"))
        .map(|l| game_state(&l.split(';').collect::<Vec<_>>()))
        .collect();
    assert!(steps.len() > 600, "le relevé couvre l'écran entier");
    // Une partie neuve : le nom du joueur est vide (`SaveResetAllDefaults`).
    let mut entry = NameEntry::new(b"", tables);
    let mut pad = Pad::default();
    let touch = Touch::default();
    let mut name = None;
    for (k, (frame, fields, typed, bright, frames)) in steps.iter().enumerate() {
        let (f, t, b) = ours(&entry);
        assert_eq!(
            (&f, &t, b),
            (fields, typed, *bright),
            "tour {k} (image {frame}) : état de l'écran (verrous, saisie, zone, onglet, colonne, \
             ligne, oui, longueur ; nom ; luminosité)"
        );
        // Pendant l'image i du film, la sonde lit i − 1 : ce tour lit les touches de l'image + 1.
        pad.read(keys_at(&keys, *frame + 1).0, 1);
        if let Some(done) = entry.tour(&mut pad, touch, *frames).done {
            name = done;
            assert_eq!(k + 1, steps.len(), "l'écran rend au dernier tour relevé");
        }
    }
    let Some(mine) = developer_name(rom) else {
        return;
    };
    assert_eq!(name.as_deref(), Some(mine.as_bytes()), "le nom rendu");
}
