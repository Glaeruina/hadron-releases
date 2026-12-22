//! Save contre les captures du jeu (EXP-067, Save, partie d4) : le film de Save
//! (`traces/menus/save/`, `save.keys` : No, B, puis Yes, l'écriture, « Save complete. ») rejoué
//! par `hadron_client::map_scene` depuis notre table de la ville du parc, dessiné sur les deux
//! écrans (la fiche du bas avec son Robo en 3D), comparé aux 1 850 captures, pixel pour pixel.
//!
//! Image : on passe le film du jeu et le nôtre côte à côte, image par image ; la fenêtre qui se
//! déplie, la liste, le curseur, les icônes qui s'assombrissent doivent tomber pile.
//!
//! La capture de l'image i montre le dernier dessin dont le tour suivant est parti au plus tard
//! à l'image i − 2 (la règle de l'image visible, EXP-065).
//!
//! Écart connu, vérifié : `TextCurLoadCursorRes` écrit les tuiles du curseur **directement**
//! dans la mémoire des sprites (pas par la file du retour de balayage) ; quand le tour suivant
//! les recharge alors que le curseur se montre, l'écran montre l'OAM de ce tour avec les tuiles
//! déjà remplacées (fin de l'écriture : le cube, page 10, dessiné avec les tuiles de `cursor6`,
//! captures 1506 et 1507 ; relevé `save_cursor.lua`). Notre client rend une image par tour : ces
//! captures-là seules peuvent différer.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::map_scene::MapScene;

use crate::files::{repo_root, rom};

const DIR: &str = "traces/menus/save";
/// Les films jugés aux captures (EXP-067) : Save, puis Exit to Title (quatre séances, et
/// « Save and quit. »), jusqu'au départ de la carte vers l'écran-titre.
const FILMS: [&str; 3] = [DIR, "traces/menus/exit", "traces/menus/exit_save"];

/// Un tour du carnet : image de départ, touches lues, `FramesSinceLastTick` noté à son début.
struct Tour {
    image: i64,
    keys: u16,
    tick: u16,
}

fn tours(text: &str) -> Vec<Tour> {
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                keys: 0,
                tick: 2,
            }),
            "K" => {
                out.last_mut().expect("tour").keys =
                    u16::from_str_radix(f[1].trim(), 16).expect("touches");
            }
            "F" => out.last_mut().expect("tour").tick = f[8].parse().expect("images"),
            _ => {}
        }
    }
    out
}

#[test]
#[ignore = "lent (≈ 22 s dans la batterie complète) : --include-ignored à la clôture d'une étape"]
fn saving_matches_the_captures_frame_by_frame() {
    for dir in FILMS {
        captures(dir);
    }
}

fn captures(dir: &str) {
    let root = repo_root().join(dir);
    let Some(rom) = rom() else { return };
    let Ok(text) = std::fs::read_to_string(root.join("map_film.log")) else {
        eprintln!("{dir}/map_film.log absent : test ignoré.");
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

    // Les dessins : (départ du tour suivant, haut, bas, le tour suivant recharge le curseur).
    let mut drawn: Vec<(i64, Vec<u8>, Vec<u8>, bool)> = Vec::new();
    for pair in tours.windows(2) {
        assert!(
            !scene.tour_with(pair[1].keys, pair[1].tick),
            "la carte ne s'arrête pas"
        );
        if let Some(previous) = drawn.last_mut() {
            previous.3 = scene.field.dialog.draws.cursor_res.is_some();
        }
        drawn.push((pair[1].image, scene.top(), scene.bottom(), false));
    }

    // Jusqu'à la fin du carnet : ensuite, la carte est partie (Exit to Title).
    let last = tours.last().map_or(0, |t| t.image) + 1;
    let (mut same, mut differ, mut reload) = (0, Vec::new(), Vec::new());
    for i in 1..=last {
        let Ok(shot) = image::open(root.join(format!("{i:05}.png"))) else {
            continue;
        };
        let Some((_, top, bottom, reloads)) = drawn.iter().rev().find(|d| d.0 < i - 1) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let n = |ours: &[u8], game: &[u8]| {
            (0..256 * 192)
                .filter(|&k| ours[4 * k..4 * k + 3] != game[4 * k..4 * k + 3])
                .count()
        };
        let (t, b) = (
            n(top, &shot[..256 * 192 * 4]),
            n(bottom, &shot[256 * 192 * 4..]),
        );
        if t == 0 && b == 0 {
            same += 1;
        } else if *reloads && b == 0 {
            reload.push((i, t));
        } else {
            differ.push((i, t, b));
        }
    }
    eprintln!(
        "{dir} : {same} captures identiques (les deux écrans) ; écart connu du curseur rechargé (image, pixels du haut) : {reload:?} ; {} différentes (image, haut, bas) : {:?}",
        differ.len(),
        &differ[..differ.len().min(30)]
    );
    assert!(reload.len() <= 2, "l'écart du curseur ne dure qu'un tour");
    assert!(same > 1000, "{dir} : trop peu de captures comparées");
    assert!(differ.is_empty(), "captures différentes");
}

/// Save dans l'aiguilleur du client (partie e3) : le film rejoué par `Adventure`, le bloc de
/// partie relevé au départ donné (`with_game`) ; une seule écriture demandée, au tour de la
/// demande du jeu, d'un bloc identique à celui que le jeu a écrit sur la puce hors temps de
/// jeu ; puis le drapeau rangé remis à 0 en mémoire.
#[test]
fn the_client_writes_the_game_like_the_game() {
    use hadron_client::adventure_flow::{Adventure, SystemAssets};
    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let (Ok(text), Ok(game), Ok(system), Ok(chip)) = (
        std::fs::read_to_string(root.join("map_film.log")),
        std::fs::read(root.join("save_game.bin")),
        std::fs::read(root.join("save_system.bin")),
        std::fs::read(root.join("chip_end.sav")),
    ) else {
        eprintln!("{DIR} : relevé incomplet : test ignoré.");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let tours = tours(&text);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let block = hadron_formats::SystemBlock::from_bytes(&system).expect("bloc système");
    let assets = SystemAssets::load(rom).expect("System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, assets)
        .with_game(game)
        // Comme `--game` : la musique de la carte, que l'entrée retient (`D + 0x300`, rangée).
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique"));
    let mut writes = Vec::new();
    for pair in tours.windows(2) {
        flow.tour(pair[1].keys, pair[1].tick);
        if flow.game_saved {
            writes.push(pair[0].image);
            let (ours, _) = flow.game.as_ref().expect("bloc de partie");
            let theirs = &chip[0x200..0x200 + 0x56B8];
            let differ = (0x28..0x56B4).filter(|&k| ours[k] != theirs[k]).count();
            assert_eq!(differ, 0, "bloc écrit hors temps de jeu");
            assert_eq!(ours[0x3728], 1, "drapeau rangé sur la puce");
        }
    }
    let (block, _) = flow.game.as_ref().expect("bloc de partie");
    assert_eq!(block[0x3728], 0, "drapeau rangé remis à 0 en mémoire");
    eprintln!("écritures du bloc de partie aux tours {writes:?}");
    assert_eq!(writes.len(), 1, "une écriture");
}

/// La première sauvegarde d'une partie neuve (état `+0x14` à 0) : le film de Save rejoué sur le
/// bloc relevé, son état remis à 0 ; à l'écriture, l'état à 1 et les blocs E600 et système
/// demandés avec celui de la partie (`ov003 0x02138578`). Sans cela, le titre ne voyait pas la
/// partie et la puce écrite était abîmée (retour de l'essai M6-c, 2026-12-10).
#[test]
fn the_first_save_of_a_new_game_marks_it_saved() {
    use hadron_client::adventure_flow::{Adventure, SystemAssets};
    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let (Ok(text), Ok(mut game), Ok(system)) = (
        std::fs::read_to_string(root.join("map_film.log")),
        std::fs::read(root.join("save_game.bin")),
        std::fs::read(root.join("save_system.bin")),
    ) else {
        eprintln!("{DIR} : relevé incomplet : test ignoré.");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    game[0x14..0x18].fill(0);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let block = hadron_formats::SystemBlock::from_bytes(&system).expect("bloc système");
    let assets = SystemAssets::load(rom).expect("System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, assets)
        .with_game(game)
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique"));
    let mut firsts = 0;
    for pair in tours(&text).windows(2) {
        flow.tour(pair[1].keys, pair[1].tick);
        if flow.game_saved {
            assert!(
                flow.first_save && flow.saved,
                "E600 et système écrits avec la partie"
            );
            firsts += 1;
        }
    }
    let (block, _) = flow.game.as_ref().expect("bloc de partie");
    assert_eq!(
        &block[0x14..0x18],
        &1i32.to_le_bytes(),
        "partie sauvée (état 1)"
    );
    assert_eq!(firsts, 1, "une écriture");
}

/// Une écriture ratée (l'appli l'annonce par `Adventure::write_failed`) : « Unable to save. » et
/// son son à la fin de l'attente, la partie toujours jamais sauvée (la prochaine écrira encore
/// les trois blocs), et la puce relue reste celle d'avant.
#[test]
fn a_failed_write_says_so_and_loses_nothing() {
    use hadron_client::adventure_flow::{Adventure, SystemAssets};
    use hadron_sim::sound::SoundRequest;
    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let (Ok(text), Ok(mut game), Ok(system)) = (
        std::fs::read_to_string(root.join("map_film.log")),
        std::fs::read(root.join("save_game.bin")),
        std::fs::read(root.join("save_system.bin")),
    ) else {
        eprintln!("{DIR} : relevé incomplet : test ignoré.");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    game[0x14..0x18].fill(0);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let block = hadron_formats::SystemBlock::from_bytes(&system).expect("bloc système");
    let assets = SystemAssets::load(rom).expect("System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, assets).with_game(game);
    let (mut messages, mut sounds) = (Vec::new(), Vec::new());
    for pair in tours(&text).windows(2) {
        flow.tour(pair[1].keys, pair[1].tick);
        messages.extend(flow.map.field.dialog.draws.message);
        sounds.extend(flow.sounds.iter().filter_map(|s| match s {
            SoundRequest::Screen(n @ (39 | 40)) => Some(*n),
            _ => None,
        }));
        if flow.game_saved {
            flow.write_failed();
        }
    }
    assert!(
        messages.contains(&0x14D),
        "« Unable to save. » : {messages:X?}"
    );
    assert!(!messages.contains(&0x149), "« Save complete. »");
    assert_eq!(sounds, [40]);
    let (block, _) = flow.game.as_ref().expect("bloc de partie");
    assert_eq!(block[0x14..0x18], [0; 4], "toujours jamais sauvée");
}

/// Exit to Title dans l'aiguilleur du client (partie e) : « Save and quit. » rejoué par
/// `Adventure`, le bloc relevé au départ donné : une seule écriture, identique au jeu hors temps
/// de jeu, puis, au tour d'après le carnet, la carte partie vers l'écran-titre (`Step::Ended` : sans écran-titre branché).
#[test]
fn the_client_saves_and_quits_like_the_game() {
    use hadron_client::adventure_flow::{Adventure, Step, SystemAssets};
    let root = repo_root().join("traces/menus/exit_save");
    let Some(rom) = rom() else { return };
    let (Ok(text), Ok(game), Ok(system), Ok(chip)) = (
        std::fs::read_to_string(root.join("map_film.log")),
        std::fs::read(root.join("save_game.bin")),
        std::fs::read(root.join("save_system.bin")),
        std::fs::read(root.join("chip_end.sav")),
    ) else {
        eprintln!("traces/menus/exit_save : relevé incomplet : test ignoré.");
        return;
    };
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let tours = tours(&text);
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let block = hadron_formats::SystemBlock::from_bytes(&system).expect("bloc système");
    let assets = SystemAssets::load(rom).expect("System");
    let mut flow = Adventure::new(MapScene::new(town, &saved), block, assets)
        .with_game(game)
        // Comme `--game` : la musique de la carte, que l'entrée retient (`D + 0x300`, rangée).
        .with_map_music(hadron_assets::map_music(rom, 0).expect("musique"));
    let mut writes = 0;
    for pair in tours.windows(2) {
        flow.tour(pair[1].keys, pair[1].tick);
        assert_eq!(
            flow.step,
            Step::Map,
            "la carte joue jusqu'à la fin du carnet"
        );
        if flow.game_saved {
            writes += 1;
            let (ours, _) = flow.game.as_ref().expect("bloc de partie");
            let theirs = &chip[0x200..0x200 + 0x56B8];
            let differ: Vec<_> = (0x28..0x56B4)
                .filter(|&k| ours[k] != theirs[k])
                .map(|k| format!("{k:#X} {:02X} {:02X}", ours[k], theirs[k]))
                .collect();
            assert!(
                differ.is_empty(),
                "bloc écrit hors temps de jeu : {differ:?}"
            );
        }
    }
    flow.tour(0, 2);
    assert_eq!(flow.step, Step::Ended, "la carte partie vers l'écran-titre");
    assert_eq!(writes, 1, "une écriture");
}
