//! *View Diorama* et *Pose Robo* : la mémoire des fonds contre les états 2D relevés (EXP-067,
//! Garage, G6 partie d1). Les fonds de l'écran de la pose (`hadron_assets::load_pose_bg`), avec
//! la page d'aide du tour montré, posés sur la mémoire du jeu : tout octet qu'ils changent est un
//! écart.

use crate::files::{repo_root, rom, trace};

/// Les films de G6.
pub const FILMS: [&str; 3] = ["diorama", "diorama_list", "diorama_pose"];

/// Les tours d'un carnet : (image, état du Garage, page d'aide `+0x104`).
pub fn dio_tours(text: &str) -> Vec<(i64, i64, u8)> {
    let mut out: Vec<(i64, i64, u8)> = Vec::new();
    let mut page = 0u8;
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push((f[1].parse().unwrap(), f[6].parse().unwrap(), page)),
            "DW" if f[2] == "pose" => {
                page = u8::from_str_radix(&f[3][16..18], 16).unwrap();
                if let Some(t) = out.last_mut() {
                    t.2 = page;
                }
            }
            _ => {}
        }
    }
    out
}

/// Les états 2D relevés pendant un écran de *Diorama* : (image, dossier, page du tour montré).
pub fn dio_probes(film: &str) -> Vec<(i64, std::path::PathBuf, u8)> {
    let Some(text) = trace(format!("traces/menus/garage/{film}/garage.log")) else {
        return Vec::new();
    };
    let base: i64 = text
        .lines()
        .next()
        .unwrap()
        .split(';')
        .nth(2)
        .unwrap()
        .parse()
        .unwrap();
    let tours = dio_tours(&text);
    let dir = repo_root().join("traces/menus/garage").join(film);
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name().into_string().unwrap_or_default();
        let Some(n) = name
            .strip_prefix("garage_")
            .and_then(|n| n.parse::<i64>().ok())
        else {
            continue;
        };
        let n = n - base;
        // Le dessin montre le tour fini deux images plus tôt ; l'écran ouvert depuis au moins
        // un tour (la mémoire arrive au VBlank suivant).
        let Some(k) = tours.iter().rposition(|t| t.0 <= n - 2) else {
            continue;
        };
        let t = tours[k];
        let open = k > 0 && matches!(tours[k - 1].1, 1..=4 | 14 | 15);
        if matches!(t.1, 1..=4 | 14 | 15) && open && t.2 != 0 {
            out.push((n, e.path(), t.2));
        }
    }
    out.sort();
    out
}

/// Les plages d'octets qui diffèrent.
fn spans(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for k in (0..a.len().min(b.len())).filter(|&k| a[k] != b[k]) {
        match out.last_mut() {
            Some(s) if s.1 + 1 == k => s.1 = k,
            _ => out.push((k, k)),
        }
    }
    out
}

#[test]
fn the_diorama_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_pose_bg(rom).expect("fonds de la pose");
    let mut compared = 0;
    let mut wrong = 0;
    for film in FILMS {
        for (n, dir, page) in dio_probes(film) {
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let game = [
                read("bg_a.bin"),
                read("pal.bin")[..0x200].to_vec(),
                read("bg_b.bin"),
                read("extpal_H.bin"),
            ];
            let mut ours = game.clone();
            let [bg_a, pal_a, bg_b, ext_b] = &mut ours;
            let map = hadron_assets::pose_screen::page_map(page);
            art.place(map, bg_a, pal_a, bg_b, ext_b);
            let bad: Vec<_> = ours
                .iter()
                .zip(&game)
                .enumerate()
                .flat_map(|(k, (o, g))| spans(o, g).into_iter().map(move |s| (k, s)))
                .collect();
            compared += 1;
            if !bad.is_empty() {
                wrong += 1;
                eprintln!(
                    "{film} {n} (page {page}) : {} plages, {:x?}",
                    bad.len(),
                    &bad[..bad.len().min(6)]
                );
            }
        }
    }
    eprintln!(
        "{compared} états de Diorama : fonds identiques sur {}",
        compared - wrong
    );
    assert!(compared > 20, "assez d'états jugés");
    assert_eq!(wrong, 0, "fonds de Diorama différents du jeu");
}

/// Les tuiles et palettes des sprites des écrans de *Diorama* (`load_pose_obj`), posées sur la
/// mémoire du jeu : tout octet qu'elles changent est un écart.
#[test]
fn the_diorama_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_pose_obj(rom).expect("sprites de la pose");
    let (mut compared, mut wrong) = (0, 0);
    for film in FILMS {
        for (n, dir, _) in dio_probes(film) {
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let pal = read("pal.bin");
            let game = [
                read("obj_a.bin"),
                read("obj_b.bin"),
                pal[0x200..0x400].to_vec(),
                pal[0x600..0x800].to_vec(),
                read("extpal_G.bin"),
                read("extpal_I.bin"),
            ];
            let mut ours = game.clone();
            let [a, b, pa, pb, ea, eb] = &mut ours;
            art.place(a, b, pa, pb, ea, eb);
            let bad: Vec<_> = ours
                .iter()
                .zip(&game)
                .enumerate()
                .flat_map(|(k, (o, g))| spans(o, g).into_iter().map(move |s| (k, s)))
                .collect();
            compared += 1;
            if !bad.is_empty() {
                wrong += 1;
                eprintln!("{film} {n} : {:x?}", &bad[..bad.len().min(6)]);
            }
        }
    }
    eprintln!(
        "{compared} états de Diorama : sprites identiques sur {}",
        compared - wrong
    );
    assert!(compared > 20, "assez d'états jugés");
    assert_eq!(wrong, 0, "sprites de Diorama différents du jeu");
}
