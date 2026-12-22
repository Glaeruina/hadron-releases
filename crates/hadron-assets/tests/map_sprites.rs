//! Les chibis dessinés contre le jeu (EXP-065, partie c4b).
//!
//! 1. **Les feuilles** : pour chaque fichier chibi chargé, nos tuiles compactées
//!    (`ChibiSheet::compacted`, masque des séquences réuni sur les homonymes), passées à la
//!    variante de couleur pour les n° que le registre du jeu marque déjà, doivent être la mémoire
//!    relevée au départ (`map_dump.lua` : `chibi_<n>.bin`, lignes `M`).
//! 2. **Le film** : rejoué (`map_walk.rs`) ; à chaque tour, `ChibiSprites::draw` fabrique l'OAM
//!    des chibis et les tuiles recopiées. Pour chaque état 2D relevé (`map_<N>/`), l'un des trois
//!    derniers tours partis au plus tard à l'image N doit donner **exactement** les cases 0 à 35
//!    de l'OAM du haut et les tuiles depuis `0x10000` ; les palettes étendues des sprites doivent
//!    être celles du jeu.
//!
//! Image : le jeu a photographié sa réserve d'images (déjà en partie recolorées) et, à chaque
//! relevé, son tableau d'autocollants ; on refait les deux et on compare.
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use std::collections::HashMap;

use hadron_assets::{
    CHIBI_OAM, CHIBI_TILES_AT, ChibiFrame, ChibiSheet, ChibiSprites, HERO_CHIBIS, load_chibi_art,
    load_chibi_tracks,
};

use crate::files::{repo_root, rom};
use crate::map_walk::{DIR, setup, step};

/// Image de l'émulateur au départ du film.
const START: i64 = 1011;

/// Le nom du chibi du sprite `n` : relevé, ou celui du personnage pour un homonyme.
fn file_name(d: &[u8], own: &str, n: usize) -> String {
    if own.is_empty() {
        let a = 0x4C88 + n * 0x1F0;
        String::from_utf8_lossy(&d[a + 4..a + 20])
            .trim_end_matches('\0')
            .to_lowercase()
    } else {
        own.to_owned()
    }
}

/// Les feuilles bâties depuis la ROM, vérifiées contre la mémoire relevée au départ, puis mises
/// dans l'état relevé (registre des variantes).
fn sprites(d: &[u8], dump: &str) -> ChibiSprites {
    let rom = rom().expect("ROM");
    let root = repo_root().join(DIR);
    let lines: Vec<Vec<&str>> = dump.lines().map(|l| l.split(';').collect()).collect();
    let names: Vec<(usize, String)> = lines
        .iter()
        .filter(|f| f[0] == "S")
        .map(|f| {
            let n: usize = f[1].parse().expect("n°");
            (n, file_name(d, f[2].trim(), n))
        })
        .collect();
    // Le masque de chaque fichier : réuni sur les personnages qui le portent (`+0x1DC`).
    let mut masks: HashMap<&str, u32> = HashMap::new();
    for (n, file) in &names {
        let a = 0x4C88 + n * 0x1F0 + 0x1DC;
        *masks.entry(file).or_default() |= u32::from_le_bytes(d[a..a + 4].try_into().expect("4"));
    }
    let mut out = ChibiSprites {
        sheets: Vec::new(),
        sprite_sheet: vec![None; 60],
    };
    let mut by_file: HashMap<&str, usize> = HashMap::new();
    for (n, file) in &names {
        let code = d[0xC0C8 + n * 0x1A0 + 0x16];
        if let Some(&k) = by_file.get(file.as_str()) {
            assert_eq!(
                code, out.sheets[k].code,
                "sprite {n} : code de son homonyme"
            );
            out.sprite_sheet[*n] = Some(k);
            continue;
        }
        let rule = HERO_CHIBIS
            .iter()
            .position(|h| h == file)
            .map_or(*n as u8 + 4, |k| k as u8);
        assert_eq!(code, rule, "code du sprite {n} ({file})");
        let art = load_chibi_art(rom, file).expect("images du chibi");
        let mut sheet = if code < 4 {
            ChibiSheet::hero(&art, code)
        } else {
            let tracks = load_chibi_tracks(rom, file).expect("séquences du chibi");
            ChibiSheet::compacted(&art, &tracks, masks[file.as_str()], code)
        };
        if code >= 4 {
            // Le registre relevé : décaler les n° marqués, puis comparer à la mémoire.
            let m = lines
                .iter()
                .find(|f| f[0] == "M" && f[1] == n.to_string())
                .expect("ligne M");
            let bits: Vec<u8> = (0..0x80)
                .map(|k| u8::from_str_radix(&m[4][2 * k..2 * k + 2], 16).expect("hex"))
                .collect();
            for name in 0..1024 {
                if bits[name / 8] & (1 << (name % 8)) != 0 {
                    let count = sheet.first_count(name).unwrap_or(0);
                    sheet.shift(name, count);
                }
            }
            let game = std::fs::read(root.join(format!("chibi_{n}.bin"))).expect("chibi_<n>.bin");
            assert!(
                game.len() >= sheet.tiles.len() && game[..sheet.tiles.len()] == sheet.tiles[..],
                "sprite {n} ({file}) : tuiles compactées différentes de la mémoire du jeu"
            );
        }
        by_file.insert(file, out.sheets.len());
        out.sprite_sheet[*n] = Some(out.sheets.len());
        out.sheets.push(sheet);
    }
    out
}

#[test]
fn the_chibis_match_the_game() {
    let Some((mut field, tours)) = setup() else {
        return;
    };
    let root = repo_root().join(DIR);
    let (Ok(d), Ok(dump)) = (
        std::fs::read(root.join("director.bin")),
        std::fs::read_to_string(root.join("map_dump.log")),
    ) else {
        return;
    };
    if !root.join("chibi_5.bin").exists() {
        eprintln!("{DIR}/chibi_<n>.bin absents : test ignoré.");
        return;
    }
    let mut chibis = sprites(&d, &dump);
    // Le drapeau n° 1 de l'animation de mosaïque du directeur (`D + 0x954 + 0x2C + 4`).
    let mosaic = d[0x954 + 0x2C + 4] != 0;
    let mut ext = vec![0u8; 0x2000];
    chibis.place_palettes(&mut ext);

    // Chaque tour : son image de départ et ce que les chibis écrivent.
    let mut frames: Vec<(i64, ChibiFrame)> = Vec::new();
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
        frames.push((pair[0].image, chibis.draw(&field.shown, mosaic)));
    }

    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .expect("dossier du film")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("oam.bin").exists())
        .collect();
    dirs.sort();
    for dir in &dirs {
        let n: i64 = dir
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("map_"))
            .and_then(|s| s.parse().ok())
            .expect("map_<N>");
        let frame = n - START;
        let oam = std::fs::read(dir.join("oam.bin")).expect("oam.bin");
        let obj = std::fs::read(dir.join("obj_b.bin")).expect("obj_b.bin");
        let game_ext = std::fs::read(dir.join("extpal_I.bin")).expect("extpal_I.bin");
        assert!(
            ext[..] == game_ext[..0x2000],
            "{} : palettes des sprites",
            dir.display()
        );
        let game_oam: Vec<[u16; 3]> = (0..CHIBI_OAM)
            .map(|i| {
                let at = 0x400 + 8 * i;
                std::array::from_fn(|k| u16::from_le_bytes([oam[at + 2 * k], oam[at + 2 * k + 1]]))
            })
            .collect();
        // L'image visible à la fin de l'image N : celle du dernier tour dont le suivant est
        // parti au plus tard à l'image N − 1 (hypothèse vérifiée sur les 63 relevés).
        let k = (0..frames.len())
            .rev()
            .find(|&k| tours[k + 1].image < frame)
            .expect("un tour avant le relevé");
        let f = &frames[k].1;
        let first = (0..CHIBI_OAM).find(|&i| f.oam[i] != game_oam[i]);
        let blocks: Vec<(usize, usize)> = f
            .tiles
            .chunks(1024)
            .enumerate()
            .map(|(b, c)| {
                let at = CHIBI_TILES_AT + b * 1024;
                (b, (0..c.len()).filter(|&j| obj[at + j] != c[j]).count())
            })
            .filter(|&(_, d)| d > 0)
            .collect();
        assert!(
            first.is_none() && blocks.is_empty(),
            "image {frame} (tour parti à {}) : première case différente {first:?} {:?} contre \
             {:?} ; OBJ aux tuiles différentes (n°, octets) {blocks:?}",
            frames[k].0,
            first.map(|i| f.oam[i]),
            first.map(|i| game_oam[i])
        );
    }
    assert!(!dirs.is_empty(), "aucun relevé");
    eprintln!(
        "{} états 2D : OAM des chibis, tuiles et palettes identiques au jeu",
        dirs.len()
    );
}

/// Les relevés pris pendant la marche (images du film), hors menu.
const WALK: [i64; 11] = [20, 60, 140, 200, 520, 580, 1480, 1800, 1980, 2120, 2578];

/// L'écran du haut entier, **tout à nous** : la carte (`load_map_picture`), les registres
/// (`map_top`, défilement = notre caméra), les chibis (OAM, tuiles, palettes) du tour visible
/// selon la règle ci-dessus, BG0 et BG3 éteints (invisibles pendant la marche, `map_frames.rs`
/// du client), contre la capture (`shot.png`, image N + 1), pixel pour pixel.
#[test]
fn the_top_screen_is_ours_while_walking() {
    use hadron_assets::{load_map_picture, map_top};
    use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

    let Some((mut field, tours)) = setup() else {
        return;
    };
    let root = repo_root().join(DIR);
    let (Ok(d), Ok(dump)) = (
        std::fs::read(root.join("director.bin")),
        std::fs::read_to_string(root.join("map_dump.log")),
    ) else {
        return;
    };
    if !root.join("chibi_5.bin").exists() {
        return;
    }
    let rom = rom().expect("ROM");
    let mut chibis = sprites(&d, &dump);
    let mosaic = d[0x954 + 0x2C + 4] != 0;
    let mut obj_ext = vec![0u8; 0x2000];
    chibis.place_palettes(&mut obj_ext);
    let picture = load_map_picture(rom, "all_map000").expect("image de all_map000");
    let mut bg = vec![0u8; 0x20000];
    let mut bg_ext = vec![0u8; 0x8000];
    picture.place(&mut bg, &mut bg_ext);

    // Chaque tour : ses chibis et sa caméra.
    let mut frames: Vec<(ChibiFrame, (i32, i32))> = Vec::new();
    for pair in tours.windows(2) {
        step(&mut field, &pair[0], &pair[1]);
        frames.push((
            chibis.draw(&field.shown, mosaic),
            (field.camera.x, field.camera.y),
        ));
    }
    for frame in WALK {
        let dir = root.join(format!("map_{}", START + frame));
        let Ok(shot) = image::open(dir.join("shot.png")) else {
            continue;
        };
        let shot = shot.to_rgba8().into_raw();
        let k = (0..frames.len())
            .rev()
            .find(|&k| tours[k + 1].image < frame)
            .expect("un tour avant le relevé");
        let (chibi, (cx, cy)) = &frames[k];
        let mut oam = vec![0u8; 0x400];
        for (i, e) in chibi.oam.iter().enumerate() {
            for (w, v) in e.iter().enumerate() {
                oam[8 * i + 2 * w..8 * i + 2 * w + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        for i in chibi.oam.len()..128 {
            oam[8 * i..8 * i + 2].copy_from_slice(&0x00C0u16.to_le_bytes());
        }
        let mut obj = vec![0u8; 0x20000];
        obj[CHIBI_TILES_AT..CHIBI_TILES_AT + chibi.tiles.len()].copy_from_slice(&chibi.tiles);
        let scroll = |c: &i32| (*c as u16) & 0x1FF;
        let registers = Registers {
            dispcnt: map_top::DISPCNT & 0xC0B1_FFF7 & !(0x0100 | 0x0800),
            bgcnt: [
                map_top::BG0_CONTROL,
                map_top::BG1_CONTROL,
                map_top::BG2_CONTROL,
                map_top::BG3_CONTROL,
            ],
            hofs: [0, scroll(cx), scroll(cx), scroll(cx)],
            vofs: [0, scroll(cy), scroll(cy), scroll(cy)],
            win_h: [map_top::WIN0H, 0],
            win_v: [map_top::WIN0V, 0],
            winin: map_top::WININ,
            winout: map_top::WINOUT,
            bldalpha: map_top::BLDALPHA,
            ..Registers::default()
        };
        let palette = vec![0u8; 0x400];
        let engine = Engine {
            unit: Unit::B,
            enabled: true,
            registers,
            memory: Memory {
                palette: &palette,
                oam: &oam,
                bg_vram: &bg,
                obj_vram: &obj,
                bg_ext_palettes: &bg_ext,
                obj_ext_palettes: &obj_ext,
            },
            layer3d: None,
        };
        let drawn = engine.draw().to_rgba8();
        let differ = (0..256 * 192)
            .filter(|&i| drawn[4 * i..4 * i + 3] != shot[4 * i..4 * i + 3])
            .count();
        assert_eq!(
            differ, 0,
            "image {frame} : {differ} pixels du haut diffèrent de la capture"
        );
    }
    eprintln!(
        "{} écrans du haut, tout à nous, identiques aux captures",
        WALK.len()
    );
}

/// Les feuilles de notre table de départ (`load_explo_map`) : mêmes codes, même partage entre
/// homonymes, mêmes cellules et palettes que celles bâties d'après le relevé (les tuiles, elles,
/// sont jugées contre la mémoire du jeu ci-dessus).
#[test]
fn the_park_town_sheets_are_the_relevé() {
    let root = repo_root().join(DIR);
    let (Ok(d), Ok(dump)) = (
        std::fs::read(root.join("director.bin")),
        std::fs::read_to_string(root.join("map_dump.log")),
    ) else {
        return;
    };
    if rom().is_none() || !root.join("chibi_5.bin").exists() {
        return;
    }
    let relevé = sprites(&d, &dump);
    let town = hadron_assets::load_explo_map(rom().expect("ROM")).expect("ville du parc");
    assert_eq!(
        town.chibis.sprite_sheet, relevé.sprite_sheet,
        "feuille de chaque sprite"
    );
    for (ours, game) in town.chibis.sheets.iter().zip(&relevé.sheets) {
        assert_eq!(ours.code, game.code, "code");
        assert_eq!(ours.cells, game.cells, "cellules (code {})", ours.code);
        assert_eq!(ours.palette, game.palette, "palette (code {})", ours.code);
    }
    assert_eq!(
        hadron_assets::CHIBI_MOSAIC,
        d[0x954 + 0x2C + 4] != 0,
        "mosaïque"
    );
}
