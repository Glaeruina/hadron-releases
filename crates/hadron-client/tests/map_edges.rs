//! Les côtés de carte prolongés au large (13.6, réglage `map_edges`, `hadron_assets::edge_rule`) :
//! le plan de chaque carte retouchée n'écrit jamais dans une case que la DS montre ; au large, les
//! bandes de côté changent, l'écran du jeu au milieu reste le même. Sans ROM ni sauvegarde, tests
//! ignorés.

use std::collections::BTreeSet;

use hadron_assets::{
    EdgePlan, Warp, edge_rule, enter_map, load_explo_map, load_map_grid, load_map_top, map_table,
    seen_rows,
};
use hadron_client::map_scene::MapScene;
use hadron_sim::{Buttons, Rand};

use crate::files::{repo_root, rom};

/// La largeur de la vue au large.
const WIDE: usize = 342;

#[test]
fn the_extended_edges_change_only_the_side_bands() {
    let (Some(rom), Ok(bytes)) = (rom(), std::fs::read(repo_root().join("rom/cra-usa.sav"))) else {
        eprintln!("ROM ou sauvegarde absente : test ignoré.");
        return;
    };
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let block = save.game.as_ref().expect("partie").to_bytes();
    let table = map_table(rom).expect("table des cartes");
    for name in ["park_S", "s_hall_B3", "special_2F"] {
        let id = (table.iter().position(|e| e.picture() == name)).expect("carte dans la table");
        let field =
            enter_map(rom, &table, id, &block, "", None, Rand::from_seed(1)).expect("carte montée");
        let mut scene = MapScene::new(load_explo_map(rom).expect("ville du parc"), &saved);
        scene.field = field;
        scene.load_map(rom).expect("carte posée");
        scene.wide = true;
        for _ in 0..8 {
            scene.tour(Buttons::NONE);
        }
        let shown = |scene: &mut MapScene, on: bool| {
            scene.extend_edges = on;
            scene.top_shown()
        };
        let (plain, extended) = (shown(&mut scene, false), shown(&mut scene, true));
        let game = scene.top();
        let pixel = |image: &[u8], x: usize, y: usize| {
            let at = 4 * (y * WIDE + x);
            image[at..at + 4].to_vec()
        };
        let changed: Vec<usize> = (0..WIDE)
            .filter(|&x| (0..192).any(|y| pixel(&plain, x, y) != pixel(&extended, x, y)))
            .collect();
        assert!(!changed.is_empty(), "{name} : rien de prolongé");
        // L'écran du jeu (ses colonnes 0 à 254 ; la 255 est noire) se retrouve tel quel dans
        // l'image prolongée, et rien n'a changé dedans.
        let off = (0..=WIDE - 255)
            .find(|&off| {
                (0..192).all(|y| {
                    extended[4 * (y * WIDE + off)..][..4 * 255] == game[4 * y * 256..][..4 * 255]
                })
            })
            .unwrap_or_else(|| panic!("{name} : l'écran du jeu n'est plus au milieu"));
        assert!(
            changed.iter().all(|&x| x < off || x >= off + 255),
            "{name} : une colonne de l'écran du jeu a changé ({changed:?}, écran à {off})"
        );
        eprintln!(
            "{name} : {} colonnes prolongées, l'écran du jeu à {off}",
            changed.len()
        );
    }
}

/// La colonne et la ligne d'une case (index dans une feuille de quatre blocs de 32 × 32).
fn cell(i: usize) -> (i32, i32) {
    let (block, rest) = (i / 0x400, i % 0x400);
    (
        (block % 2 * 32 + rest % 32) as i32,
        (block / 2 * 32 + rest / 32) as i32,
    )
}

/// Pour chaque carte retouchée : aucune case visée n'est vue par la DS (elle se verrait, changée,
/// dans une bande de côté quand la caméra bouge), aucune case recopiée n'est visée (l'ordre des
/// recopies ne compte pas), et le plan remplit quelque chose.
#[test]
fn no_plan_writes_where_the_ds_looks() {
    let Some(rom) = rom() else {
        eprintln!("ROM absente : test ignoré.");
        return;
    };
    let table = map_table(rom).expect("table des cartes");
    let mut ruled = 0;
    let pictures: BTreeSet<&str> = table.iter().map(|e| e.picture()).collect();
    for name in pictures {
        let Some(rule) = edge_rule(name) else {
            continue;
        };
        ruled += 1;
        let grid = load_map_grid(rom, name).expect("grille");
        let top = load_map_top(rom, name, 0).expect("image");
        let warps: Vec<Warp> = (table.iter())
            .filter(|e| e.picture() == name)
            .flat_map(|e| e.warps.iter().cloned())
            .collect();
        let seen = seen_rows(&grid, &warps);
        let plan = EdgePlan::new(
            &top.picture.high,
            &top.picture.low,
            &seen,
            grid.camera_bounds(),
            rule,
        );
        assert!(!plan.moves.is_empty(), "{name} : rien à remplir");
        let targets: BTreeSet<usize> = plan.moves.iter().map(|m| m.0).collect();
        for &(to, from, _) in &plan.moves {
            let (x, y) = cell(to);
            if let Some((a, b)) = seen[y as usize] {
                // La feuille boucle : la colonne x se voit si elle tombe dans [a, b) modulo 64.
                let inside = (a..b).any(|c| c.rem_euclid(64) == x);
                assert!(
                    !inside,
                    "{name} : case ({x}, {y}) visée, mais vue par la DS"
                );
            }
            assert!(
                !targets.contains(&from),
                "{name} : case {:?} recopiée après avoir été visée",
                cell(from)
            );
        }
    }
    assert!(ruled >= 15, "les cartes retouchées : {ruled}");
}

/// La roue du menu au large : toujours au milieu de l'image de 342 pixels, même quand l'écran du
/// jeu a glissé vers un bord de la carte (sur DS, elle est au milieu de l'écran). Les pixels de la
/// roue et de son étiquette (ce qui change dans l'écran du jeu quand X l'ouvre : la carte est
/// arrêtée) se retrouvent tels quels à 43 pixels du bord gauche de l'image large.
#[test]
fn the_wheel_sits_in_the_middle_of_the_wide_screen() {
    let (Some(rom), Ok(bytes)) = (rom(), std::fs::read(repo_root().join("rom/cra-usa.sav"))) else {
        eprintln!("ROM ou sauvegarde absente : test ignoré.");
        return;
    };
    let save = hadron_formats::read_save(&bytes).expect("sauvegarde");
    let saved = hadron_assets::read_saved_game(rom, &save).expect("partie");
    let block = save.game.as_ref().expect("partie").to_bytes();
    let table = map_table(rom).expect("table des cartes");
    let mut slid = 0;
    for name in ["park_S", "s_hall_B3", "special_2F", "player_house"] {
        let id = (table.iter().position(|e| e.picture() == name)).expect("carte dans la table");
        let field =
            enter_map(rom, &table, id, &block, "", None, Rand::from_seed(1)).expect("carte montée");
        let mut scene = MapScene::new(load_explo_map(rom).expect("ville du parc"), &saved);
        scene.field = field;
        scene.load_map(rom).expect("carte posée");
        scene.wide = true;
        for _ in 0..20 {
            scene.tour(Buttons::NONE);
        }
        let (game, wide) = (scene.top(), scene.top_shown());
        // La place de l'écran du jeu dans l'image large, roue fermée.
        let off = (0..=WIDE - 255)
            .find(|&off| {
                (0..192).all(|y| {
                    wide[4 * (y * WIDE + off)..][..4 * 255] == game[4 * y * 256..][..4 * 255]
                })
            })
            .unwrap_or_else(|| panic!("{name} : l'écran du jeu introuvable"));
        scene.tour(Buttons::X);
        for _ in 0..20 {
            scene.tour(Buttons::NONE);
        }
        assert!(
            scene.field.wheel.is_some(),
            "{name} : la roue ne s'est pas ouverte"
        );
        let (opened, wide_opened) = (scene.top(), scene.top_shown());
        fn px(image: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
            &image[4 * (y * width + x)..][..4]
        }
        let (mut wheel, mut astray, mut span) = (0, 0, (255, 0));
        for y in 0..192 {
            for x in 0..255 {
                if px(&opened, 256, x, y) == px(&game, 256, x, y) {
                    continue;
                }
                wheel += 1;
                span = (span.0.min(x), span.1.max(x));
                if px(&wide_opened, WIDE, x + 43, y) != px(&opened, 256, x, y) {
                    astray += 1;
                }
            }
        }
        eprintln!(
            "{name} : l'écran du jeu à {off}, {wheel} pixels de roue (colonnes {} à {}), {astray} pas au milieu",
            span.0, span.1
        );
        assert!(
            wheel > 1000,
            "{name} : la roue ne se voit pas ({wheel} pixels)"
        );
        assert_eq!(
            astray, 0,
            "{name} : la roue n'est pas au milieu (écran du jeu à {off})"
        );
        // Poussée de 43 au plus (l'écran du jeu collé à un bord), la roue reste dans l'écran du
        // jeu (colonnes 0 à 254) : rien n'en est coupé.
        assert!(
            span.0 >= 43 && span.1 + 43 <= 254,
            "{name} : la roue trop large ({span:?})"
        );
        slid += usize::from(off != 43);
    }
    assert!(
        slid > 0,
        "aucune carte où l'écran du jeu a glissé : le test ne prouve rien"
    );
}
