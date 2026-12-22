//! La carte autour de l'écran System contre les captures du jeu (EXP-067, System, partie e4a) :
//! les tours de la carte du film de System (`traces/menus/system_map/map_film.log`, rejoué par
//! `hadron_client::map_scene`, la sortie et le retour compris), dessinés sur les deux écrans
//! (la fiche du bas avec son Robo en 3D), comparés aux captures du film
//! (`traces/menus/system/<image>.png`) sur les morceaux où la carte se montre.
//!
//! Image : trois morceaux de film où l'on voit la carte (avant le premier System, entre les
//! deux, après le second) ; dans chacun, la carte qui s'éteint ou se rallume doit être
//! identique au jeu, image par image.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::map_scene::MapScene;
use hadron_sim::adventure::Pad;

use crate::files::{repo_root, rom};

const FILM: &str = "traces/menus/system_map/map_film.log";
const CAPTURES: &str = "traces/menus/system";

/// Un tour du carnet : image de départ, touches lues, `FramesSinceLastTick`, manette (`G`).
struct Tour {
    image: i64,
    keys: u16,
    tick: u16,
    pad: Vec<u16>,
}

fn tours(text: &str) -> Vec<Tour> {
    let hex = |v: &str| u16::from_str_radix(v.trim(), 16).expect("hexadécimal");
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                keys: 0,
                tick: 2,
                pad: Vec::new(),
            }),
            "K" => out.last_mut().expect("tour").keys = hex(f[1]),
            "F" => out.last_mut().expect("tour").tick = f[8].parse().expect("images"),
            "G" => out.last_mut().expect("tour").pad = f[1..].iter().map(|v| hex(v)).collect(),
            _ => {}
        }
    }
    out
}

/// Ce qu'un dessin montre : à partir de quelle capture (le dessin suivant parti au plus tard à
/// l'image i − 2 : la règle de l'image visible d'EXP-065), dans quel morceau, les deux écrans.
struct Drawn {
    until: i64,
    piece: usize,
    top: Vec<u8>,
    bottom: Vec<u8>,
}

#[test]
fn the_map_around_system_matches_the_captures() {
    judge_map_pieces(FILM, CAPTURES, 3, 500);
}

/// La carte autour de l'écran Notes (EXP-067, Notes, partie e3) : le carnet de la carte relevé
/// sur `notes.keys`, contre les captures du film de Notes.
#[test]
fn the_map_around_notes_matches_the_captures() {
    judge_map_pieces(
        "traces/menus/notes_map/map_film.log",
        "traces/menus/notes",
        3,
        300,
    );
}

/// Les tours de la carte du carnet `film`, dessinés, contre les captures du dossier `captures`
/// sur les `expected` morceaux où la carte se montre ; au moins `min_same` captures comparées.
fn judge_map_pieces(film: &str, captures: &str, expected: usize, min_same: usize) {
    let Some(rom) = rom() else { return };
    let Ok(text) = std::fs::read_to_string(repo_root().join(film)) else {
        eprintln!("{film} absent : test ignoré.");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let tours = tours(&text);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    let pose = hadron_assets::plain_file(rom, hadron_client::garage_robo::POSE_FILE).expect("pose");
    let mut robo =
        hadron_client::garage_robo::ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose)
            .expect("Robo");
    scene.show_robo(&mut robo);

    // Les dessins, dans l'ordre ; chacun est vu jusqu'au départ du dessin suivant.
    let mut drawn: Vec<Drawn> = Vec::new();
    // Les morceaux : (première image, dernière image) où la carte se montre.
    let mut pieces = vec![(1, i64::MAX)];
    for pair in tours.windows(2) {
        let (now, next) = (&pair[0], &pair[1]);
        let done = scene.tour_with(next.keys, now.tick);
        let piece = pieces.len() - 1;
        let shown = |scene: &MapScene, piece| (scene.top(), scene.bottom(), piece);
        let (top, bottom, piece) = shown(&scene, piece);
        if done {
            // Le tour de l'arrêt : sa fin d'image (`FrameEnd(1)`) une image plus tard ; puis
            // le noir du chargement, puis System.
            drawn.push(Drawn {
                until: now.image + 1,
                piece,
                top,
                bottom,
            });
            pieces.last_mut().expect("morceau").1 = now.image + 3;
            scene.come_back(next.keys, 2);
            let g = &next.pad;
            scene.field.pad = Pad {
                pen: None,
                pressed: g[1],
                released: g[2],
                held: g[3],
                counters: std::array::from_fn(|k| g[4 + k]),
            };
            pieces.push((next.image, i64::MAX));
            let (top, bottom, piece) = shown(&scene, pieces.len() - 1);
            drawn.push(Drawn {
                until: next.image,
                piece,
                top,
                bottom,
            });
        } else {
            drawn.push(Drawn {
                until: next.image,
                piece,
                top,
                bottom,
            });
        }
    }
    assert_eq!(pieces.len(), expected, "deux passages par l'écran");

    let dir = repo_root().join(captures);
    let (mut same, mut differ, mut dark) = (0, Vec::new(), 0);
    for (p, &(first, last)) in pieces.iter().enumerate() {
        for i in first..=last.min(tours.last().map_or(0, |t| t.image)) {
            let Ok(shot) = image::open(dir.join(format!("{i:05}.png"))) else {
                continue;
            };
            let Some(d) = drawn.iter().rev().find(|d| d.until < i - 1) else {
                continue;
            };
            // Le noir du chargement, avant que le premier dessin de la carte reprise se montre.
            if d.piece != p {
                continue;
            }
            let shot = shot.to_rgba8().into_raw();
            let n = |ours: &[u8], game: &[u8]| {
                (0..256 * 192)
                    .filter(|&k| ours[4 * k..4 * k + 3] != game[4 * k..4 * k + 3])
                    .count()
            };
            let (t, b) = (
                n(&d.top, &shot[..256 * 192 * 4]),
                n(&d.bottom, &shot[256 * 192 * 4..]),
            );
            if shot.chunks(4).all(|c| c[..3] == [0, 0, 0]) {
                dark += 1;
            }
            if t == 0 && b == 0 {
                same += 1;
            } else {
                differ.push((i, t, b));
            }
        }
    }
    eprintln!(
        "morceaux {pieces:?} : {same} captures identiques (dont {dark} noires) ; {} différentes (image, haut, bas) : {:?}",
        differ.len(),
        &differ[..differ.len().min(30)]
    );
    assert!(same > min_same, "trop peu de captures comparées");
    assert!(differ.is_empty(), "captures différentes");
}
