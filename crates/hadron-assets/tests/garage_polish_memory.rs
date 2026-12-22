//! *Polish Robo* : la mémoire des deux écrans contre les états 2D relevés (EXP-067, Garage, G5
//! partie d1). La mémoire du menu (le haut, colonne *Polish*) et le fond du diorama (le bas)
//! d'abord, puis l'établi par-dessus (`hadron_assets::load_brush_bg`).

use crate::files::{repo_root, rom, trace};

/// Les films de G5 et le nombre d'états jugés attendu au moins.
pub const FILMS: [&str; 3] = ["polish", "polish_cloths", "polish_list"];

/// Les tours d'un carnet : (image, état du Garage, mode de l'établi ou 0, chiffon).
pub fn polish_tours(text: &str) -> Vec<(i64, i64, i64, i64)> {
    let mut out: Vec<(i64, i64, i64, i64)> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "T" => out.push((f[1].parse().unwrap(), f[6].parse().unwrap(), 0, 0)),
            "U" => {
                if let Some(t) = out.last_mut() {
                    t.2 = f[2].parse().unwrap();
                    t.3 = f[5].parse().unwrap();
                }
            }
            _ => {}
        }
    }
    out
}

/// Les états 2D relevés pendant l'établi : (image, dossier, mode et chiffon du tour montré).
pub fn polish_probes(film: &str) -> Vec<(i64, std::path::PathBuf, i64, i64)> {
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
    let tours = polish_tours(&text);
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
        // Le dessin montre le tour fini deux images plus tôt.
        let Some(t) = tours.iter().rev().find(|t| t.0 <= n - 2) else {
            continue;
        };
        if matches!(t.1, 6 | 7) && t.2 != 0 {
            out.push((n, e.path(), t.2, t.3));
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
fn the_polish_backgrounds_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let top = hadron_assets::load_garage_top(rom).expect("fonds du menu");
    let bottom = hadron_assets::load_garage_bottom(rom, "DIO_BRUSH").expect("fond du bas");
    let brush = hadron_assets::load_brush_bg(rom).expect("fonds de l'établi");
    let mut compared = 0;
    let mut wrong = 0;
    for film in FILMS {
        for (n, dir, mode, _) in polish_probes(film) {
            let read = |f: &str| std::fs::read(dir.join(f)).expect("relevé");
            let (mut bg_a, mut pal_a) = (vec![0u8; 0x10000], vec![0u8; 0x200]);
            let (mut bg_b, mut ext_b) = (vec![0u8; 0x20000], vec![0u8; 0x8000]);
            if film == "polish_list" {
                // Ouvert depuis une liste : ce que l'établi ne recouvre pas reste de la liste
                // (ses onglets, l'écran du haut d'alors) ; l'établi posé sur la mémoire du jeu.
                bg_a = read("bg_a.bin");
                pal_a = read("pal.bin")[..0x200].to_vec();
                bg_b = read("bg_b.bin");
                ext_b = read("extpal_H.bin");
            } else {
                bottom.place(&mut bg_a, &mut pal_a);
                top.place(
                    hadron_sim::garage::kinds::POLISH,
                    false,
                    &mut bg_b,
                    &mut ext_b,
                );
            }
            brush.place(mode == 2, &mut bg_a, &mut pal_a, &mut bg_b, &mut ext_b);
            // Vue d'ensemble : la fenêtre ouverte sur l'écran entier vide la carte de BG2 du bas
            // (`0x02050608`, à la fin de sa transition `0x800`).
            if mode == 1 {
                bg_a[0xF800..0x10000].fill(0);
            }
            let game = [
                read("bg_a.bin"),
                read("pal.bin")[..0x200].to_vec(),
                read("bg_b.bin"),
                read("extpal_H.bin"),
            ];
            let ours = [bg_a, pal_a, bg_b, ext_b];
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
                    "{film} {n} (mode {mode}) : {} plages, {:x?}",
                    bad.len(),
                    &bad[..bad.len().min(6)]
                );
            }
        }
    }
    eprintln!(
        "{compared} états de l'établi : fonds identiques sur {}",
        compared - wrong
    );
    assert!(compared > 20, "assez d'états jugés");
    assert_eq!(wrong, 0, "fonds de l'établi différents du jeu");
}

/// Les tuiles et palettes des sprites de l'établi (`load_brush_obj`) et la silhouette de la
/// saleté (`load_dirt_robo`), posées sur la mémoire du jeu : tout octet qu'elles changent est un
/// écart. L'image de la brosse (`0x10000` du moteur A) : l'une de celles du chiffon en cours.
#[test]
fn the_polish_sprite_banks_are_placed_like_the_game() {
    let Some(rom) = rom() else { return };
    let art = hadron_assets::load_brush_obj(rom).expect("sprites de l'établi");
    let dirt = hadron_assets::load_dirt_robo(rom).expect("silhouette");
    let (mut compared, mut wrong) = (0, 0);
    for film in FILMS {
        for (n, dir, _, cloth) in polish_probes(film) {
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
            let frames = &art.cloths[cloth as usize].1.tiles;
            let shown = &game[0][0x10000..0x10000 + hadron_assets::CLOTH_FRAME];
            let frame = (0..frames.len() / hadron_assets::CLOTH_FRAME).find(|&f| {
                &frames[f * hadron_assets::CLOTH_FRAME..][..hadron_assets::CLOTH_FRAME] == shown
            });
            let mut ours = game.clone();
            let [a, b, pa, pb, ea, eb] = &mut ours;
            art.place(cloth as usize, frame.unwrap_or(0), a, b, pa, ea, eb);
            dirt.place(b, pb);
            let bad: Vec<_> = ours
                .iter()
                .zip(&game)
                .enumerate()
                .flat_map(|(k, (o, g))| spans(o, g).into_iter().map(move |s| (k, s)))
                .collect();
            compared += 1;
            if frame.is_none() || !bad.is_empty() {
                wrong += 1;
                eprintln!(
                    "{film} {n} (chiffon {cloth}, image {frame:?}) : {:x?}",
                    &bad[..bad.len().min(6)]
                );
            }
        }
    }
    eprintln!(
        "{compared} états de l'établi : sprites identiques sur {}",
        compared - wrong
    );
    assert!(compared > 20, "assez d'états jugés");
    assert_eq!(wrong, 0, "sprites de l'établi différents du jeu");
}
