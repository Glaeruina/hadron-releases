//! Le film de la carte contre le jeu, image par image (EXP-065, partie c4c) : la ville du parc
//! part de notre table (`hadron_assets::load_explo_map`), le client rejoue chaque tour du
//! carnet (`traces/map/film/map_film.log` : touches lues, état du directeur pour le menu) par
//! `hadron_client::map_scene`, et chacune des captures du film (`<image>.png`, l'écran du haut)
//! est comparée à notre écran du haut, pixel pour pixel.
//!
//! La capture de l'image i montre l'état de la fin de l'image i − 1 ; on y voit le dernier tour
//! dont le suivant est parti au plus tard à l'image i − 2 (règle de l'image visible, EXP-065,
//! partie c4b). Toutes les captures, menu compris (parties d1 à d3), doivent être identiques.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_client::map_scene::MapScene;

use crate::files::{repo_root, rom};

const DIR: &str = "traces/map/film";

/// Un tour du carnet : image de départ, état du directeur, touches lues.
struct Tour {
    image: i64,
    state: i32,
    keys: u16,
}

fn tours(text: &str) -> Vec<Tour> {
    let mut out: Vec<Tour> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push(Tour {
                image: f[1].parse().expect("image"),
                state: f[2].parse().expect("état"),
                keys: 0,
            }),
            "K" => {
                out.last_mut().expect("tour").keys =
                    u16::from_str_radix(f[1].trim(), 16).expect("touches");
            }
            _ => {}
        }
    }
    out
}

#[test]
fn the_map_film_matches_the_game_frame_by_frame() {
    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let Ok(film) = std::fs::read_to_string(root.join("map_film.log")) else {
        eprintln!("{DIR}/map_film.log absent : test ignoré.");
        return;
    };
    let tours = tours(&film);
    // Les images que compte la manette à la fin d'un tour : la durée du tour d'avant.
    let since: Vec<u16> = (0..tours.len())
        .map(|k| {
            if k == 0 {
                2
            } else {
                u16::try_from(tours[k].image - tours[k - 1].image).expect("images")
            }
        })
        .collect();
    // La fiche du bas et les icônes permises : la sauvegarde du relevé (EXP-066).
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);

    // L'écran du haut de chaque tour, et s'il touche au menu.
    let mut screens: Vec<(Vec<u8>, bool)> = Vec::new();
    for (k, pair) in tours.windows(2).enumerate() {
        let (now, next) = (&pair[0], &pair[1]);
        scene.tour_with(next.keys, since[k]);
        assert_eq!(
            scene.field.state, next.state,
            "état du directeur après le tour parti à {}",
            now.image
        );
        screens.push((scene.top(), now.state != 0 || next.state != 0));
    }

    let last = tours.last().map_or(0, |t| t.image);
    let (mut same, mut differ) = (0, Vec::new());
    for i in 1..=last {
        let Ok(shot) = image::open(root.join(format!("{i:05}.png"))) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let Some(k) = (0..screens.len())
            .rev()
            .find(|&k| tours[k + 1].image < i - 1)
        else {
            continue;
        };
        let (ours, in_menu) = &screens[k];
        let n = (0..256 * 192)
            .filter(|&p| ours[4 * p..4 * p + 3] != shot[4 * p..4 * p + 3])
            .count();
        if n == 0 {
            same += 1;
        } else {
            differ.push((i, n, *in_menu));
        }
    }
    eprintln!(
        "{same} captures identiques ; {} différentes (image, pixels, menu) : {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(same > 0, "aucune capture comparée");
    assert!(differ.is_empty(), "captures différentes");
}

/// Le menu dessiné contre le jeu (EXP-065, partie d2) : aux états 2D relevés
/// (`traces/map/film/map_<N>/`), sur le tour visible (règle de l'image visible), les palettes des
/// icônes (palette standard des sprites, 0 à 6), les tuiles du menu (`0x1BC80`) et, quand la
/// roue se montre, les cases 77 à 96 de l'OAM du haut (attribut 0 des cases cachées, les trois
/// attributs des autres) et ses groupes affines 4 à 10.
#[test]
fn the_menu_matches_the_game() {
    use hadron_assets::{load_main_menu, menu_top};

    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let Ok(film) = std::fs::read_to_string(root.join("map_film.log")) else {
        return;
    };
    let tours = tours(&film);
    let since: Vec<u16> = (0..tours.len())
        .map(|k| {
            if k == 0 {
                2
            } else {
                u16::try_from(tours[k].image - tours[k - 1].image).expect("images")
            }
        })
        .collect();

    // Les icônes permises : la combinaison (0, 3, 4 ensemble ; 2 à part) dont les palettes
    // sont celles du relevé.
    let art = load_main_menu(rom).expect("menu");
    let pal = std::fs::read(root.join("map_1031").join("pal.bin")).expect("pal.bin");
    let game_icons: Vec<u16> = (0..112)
        .map(|k| u16::from_le_bytes([pal[0x600 + 2 * k], pal[0x601 + 2 * k]]))
        .collect();
    let found: Vec<[bool; 7]> = [(true, true), (true, false), (false, true), (false, false)]
        .iter()
        .map(|&(var, items)| [var, true, items, var, var, true, true])
        .filter(|e| art.icon_palettes(*e)[..] == game_icons[..])
        .collect();
    assert_eq!(
        found,
        vec![crate::assets_common::dumped_saved_game(rom).map_or([true; 7], |s| s.menu_enabled)],
        "icônes permises d'après les palettes : celles de la sauvegarde"
    );

    // La fiche du bas et les icônes permises : la sauvegarde du relevé (EXP-066).
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    let mut frames = Vec::new();
    for (k, pair) in tours.windows(2).enumerate() {
        scene.tour_with(pair[1].keys, since[k]);
        let obj = scene.obj_vram();
        let tiles = obj[menu_top::TILES_AT..menu_top::TILES_AT + art.tiles.len()].to_vec();
        frames.push((
            scene.oam_bytes(),
            tiles,
            scene.field.wheel.is_some(),
            scene.palette().to_vec(),
        ));
    }
    let word =
        |b: &[u8], i: usize, w: usize| u16::from_le_bytes([b[8 * i + 2 * w], b[8 * i + 2 * w + 1]]);
    let (mut checked, mut wheels) = (0, 0);
    for entry in std::fs::read_dir(&root)
        .expect("dossier")
        .filter_map(Result::ok)
    {
        let dir = entry.path();
        let Some(n) = dir
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("map_"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let frame = n - 1011;
        let k = (0..frames.len())
            .rev()
            .find(|&k| tours[k + 1].image < frame)
            .expect("tour");
        let (oam, tiles, shown, palette) = &frames[k];
        let game_oam = std::fs::read(dir.join("oam.bin")).expect("oam.bin");
        // La seconde moitié : l'OAM du moteur B (l'écran du haut).
        let game_oam = &game_oam[0x400..0x800];
        let game_obj = std::fs::read(dir.join("obj_b.bin")).expect("obj_b.bin");
        let game_pal = std::fs::read(dir.join("pal.bin")).expect("pal.bin");
        assert!(
            palette[0x200..0x2E0] == game_pal[0x600..0x6E0],
            "image {frame} : palettes des icônes"
        );
        assert!(
            tiles[..] == game_obj[menu_top::TILES_AT..menu_top::TILES_AT + tiles.len()],
            "image {frame} : tuiles du menu"
        );
        if *shown {
            wheels += 1;
            for i in menu_top::OAM_FIRST..menu_top::OAM_FIRST + menu_top::OAM_COUNT {
                let game: Vec<u16> = (0..3).map(|w| word(game_oam, i, w)).collect();
                let ours: Vec<u16> = (0..3).map(|w| word(oam, i, w)).collect();
                if game[0] == 0x00C0 {
                    assert_eq!(ours[0], 0x00C0, "image {frame} : case {i} cachée");
                } else {
                    assert_eq!(
                        ours, game,
                        "image {frame} : case {i} (tour parti à {})",
                        tours[k].image
                    );
                }
            }
            for g in menu_top::FIRST_GROUP..menu_top::FIRST_GROUP + 7 {
                let ours: Vec<u16> = (0..4).map(|j| word(oam, 4 * g + j, 3)).collect();
                let game: Vec<u16> = (0..4).map(|j| word(game_oam, 4 * g + j, 3)).collect();
                assert_eq!(ours, game, "image {frame} : groupe affine {g}");
            }
        }
        checked += 1;
    }
    assert!(wheels > 0, "aucun relevé avec la roue");
    eprintln!(
        "{checked} états 2D : palettes et tuiles du menu identiques ; {wheels} avec la roue : OAM et groupes identiques"
    );
}

/// La fiche du bas posée contre le jeu (EXP-065, partie e1) : à chaque état 2D relevé
/// (`traces/map/film/map_<N>/`), la mémoire du moteur A : fonds (`bg_a.bin`), palettes
/// étendues des fonds (emplacements 2 et 3 : `extpal_G.bin`), sprites (`obj_a.bin`, textes
/// compris), palette standard (fonds et sprites), registres ; et, rejouée tour par tour (règle
/// de l'image visible), toute l'OAM du bas : le bouton « Open/Close Menu » (cases 0 et 1,
/// groupe affine 0) et les textes (48 à 65).
#[test]
fn the_lower_panel_memory_matches_the_game() {
    use hadron_assets::panel_bottom;

    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let Ok(film) = std::fs::read_to_string(root.join("map_film.log")) else {
        return;
    };
    let tours = tours(&film);
    // La fiche du bas et les icônes permises : la sauvegarde du relevé (EXP-066).
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    let mut oams = Vec::new();
    for (k, pair) in tours.windows(2).enumerate() {
        let since = if k == 0 {
            2
        } else {
            u16::try_from(tours[k].image - tours[k - 1].image).expect("images")
        };
        scene.tour_with(pair[1].keys, since);
        oams.push(scene.lower.oam.to_bytes());
    }
    let lower = &scene.lower;
    let (mut checked, mut pressed) = (0, 0);
    for entry in std::fs::read_dir(&root)
        .expect("dossier")
        .filter_map(Result::ok)
    {
        let dir = entry.path();
        if !dir.join("bg_a.bin").is_file() {
            continue;
        }
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let read = |f: &str| std::fs::read(dir.join(f)).expect(f);
        let first_diff = |ours: &[u8], game: &[u8]| {
            (0..ours.len().min(game.len()))
                .find(|&i| ours[i] != game[i])
                .map(|i| format!("{i:#X}"))
        };
        assert_eq!(
            first_diff(&lower.bg, &read("bg_a.bin")),
            None,
            "{name} : fonds"
        );
        assert_eq!(
            first_diff(&lower.bg_ext[0x4000..], &read("extpal_G.bin")),
            None,
            "{name} : palettes étendues"
        );
        assert_eq!(
            first_diff(&lower.obj, &read("obj_a.bin")),
            None,
            "{name} : sprites"
        );
        let pal = read("pal.bin");
        assert_eq!(
            first_diff(&lower.palette, &pal[..0x400]),
            None,
            "{name} : palette"
        );
        // L'OAM du moteur A (la première moitié d'`oam.bin`) au tour visible.
        let frame = name
            .strip_prefix("map_")
            .and_then(|n| n.parse::<i64>().ok())
            .expect("n° d'image")
            - 1011;
        let k = (0..oams.len())
            .rev()
            .find(|&k| tours[k + 1].image < frame)
            .expect("tour");
        let (ours, oam) = (&oams[k], read("oam.bin"));
        let word = |b: &[u8], i: usize, w: usize| {
            u16::from_le_bytes([b[8 * i + 2 * w], b[8 * i + 2 * w + 1]])
        };
        for case in 0..128 {
            let attrs = if word(&oam, case, 0) == 0x00C0 { 1 } else { 3 };
            for w in 0..attrs {
                assert_eq!(
                    word(ours, case, w),
                    word(&oam, case, w),
                    "{name} : case {case}, attribut {w} (tour parti à {})",
                    tours[k].image
                );
            }
        }
        let group: Vec<u16> = (0..4).map(|j| word(ours, j, 3)).collect();
        let game: Vec<u16> = (0..4).map(|j| word(&oam, j, 3)).collect();
        assert_eq!(group, game, "{name} : groupe affine 0");
        if word(&oam, 0, 2) >> 12 == 4 || game[0] != 0x100 {
            pressed += 1;
        }
        let regs = read("regs_A.bin");
        let word = |at: usize| u16::from_le_bytes([regs[at], regs[at + 1]]);
        let dispcnt = u32::from(word(0)) | u32::from(word(2)) << 16;
        assert_eq!(dispcnt, panel_bottom::DISPCNT, "{name} : DISPCNT");
        let bgcnt: Vec<u16> = (0..4).map(|k| word(8 + 2 * k)).collect();
        assert_eq!(bgcnt, panel_bottom::BG_CONTROL, "{name} : BGxCNT");
        checked += 1;
    }
    assert!(
        checked > 0 && pressed > 0,
        "aucun état 2D, ou bouton jamais animé"
    );
    eprintln!(
        "{checked} états 2D : mémoire et OAM du moteur A identiques au jeu ({pressed} pendant l'animation du bouton)"
    );
}

/// L'écran du bas contre les captures du film (EXP-065, parties e1c et e2c), rejoué depuis
/// notre table et les touches, le Robo de la fiche en 3D compris (celui de la sauvegarde, posé par
/// `garage/pose000.bin`) : chaque pixel identique au jeu.
#[test]
fn the_lower_screen_matches_the_game() {
    use hadron_client::garage_robo::{POSE_FILE, ShownRobo};

    let root = repo_root().join(DIR);
    let Some(rom) = rom() else { return };
    let Ok(film) = std::fs::read_to_string(root.join("map_film.log")) else {
        return;
    };
    let tours = tours(&film);
    // La fiche du bas et les icônes permises : la sauvegarde du relevé (EXP-066).
    let Some(saved) = crate::assets_common::dumped_saved_game(rom) else {
        return;
    };
    let town = hadron_assets::load_explo_map(rom).expect("ville du parc");
    let mut scene = MapScene::new(town, &saved);
    let pose = hadron_assets::plain_file(rom, POSE_FILE).expect("pose");
    let mut robo = ShownRobo::load(rom, &saved.loadout, &saved.dirt, &pose).expect("Robo");
    scene.show_robo(&mut robo);
    let mut screens = Vec::new();
    for (k, pair) in tours.windows(2).enumerate() {
        let since = if k == 0 {
            2
        } else {
            u16::try_from(tours[k].image - tours[k - 1].image).expect("images")
        };
        scene.tour_with(pair[1].keys, since);
        screens.push(scene.bottom());
    }
    let last = tours.last().map_or(0, |t| t.image);
    let (mut compared, mut differ) = (0, Vec::new());
    for i in 1..=last {
        let Ok(shot) = image::open(root.join(format!("{i:05}.png"))) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let Some(k) = (0..screens.len())
            .rev()
            .find(|&k| tours[k + 1].image < i - 1)
        else {
            continue;
        };
        // La moitié basse de la capture : l'écran du bas.
        let (ours, game) = (&screens[k], &shot[4 * 256 * 192..]);
        let n = (0..256 * 192)
            .filter(|&p| ours[4 * p..4 * p + 3] != game[4 * p..4 * p + 3])
            .count();
        if n > 0 {
            differ.push((i, n));
        }
        compared += 1;
    }
    eprintln!(
        "{compared} captures de l'écran du bas ; {} différentes (image, pixels) : {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    assert!(compared > 0, "aucune capture");
    assert!(differ.is_empty(), "écrans du bas différents du jeu");
}
