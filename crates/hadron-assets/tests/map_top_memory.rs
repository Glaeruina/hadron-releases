//! La mémoire des fonds de l'écran du haut de chaque carte contre le jeu (EXP-072, étape 12.3
//! d1) : à l'état 2D relevé à l'image 120 de chaque visite (`traces/maps/visit/probe/m<id>_1131`),
//! notre écran du haut (`hadron_assets::load_map_top` : l'image et sa variante de palette, les
//! cellules dans les fonds avec leur page en cours, la mer et son écran en cours), la visite
//! étant rejouée jusque-là (`map_visit::replay`), comparé région par région à la mémoire du
//! jeu : les tuiles, les feuilles `high` et `low`, la mer (tuiles, écran), les palettes
//! étendues de BG1, BG2 et BG3. Puis l'écran dessiné : notre mémoire et nos registres (le
//! défilement : la caméra d'un des derniers tours rejoués), par le moteur 2D, contre la
//! capture (`shot.png`, image 1132).
//!
//! Les chibis (d2) : leurs images montées par `map_chibis`, dessinées à chaque tour rejoué ;
//! l'OAM 0 à 35, leurs tuiles et leurs palettes comparées à la mémoire relevée, puis posées
//! pour le dessin. Pris au relevé : le reste de l'OAM (le menu, rangé hors écran) et BG0 (le
//! menu, vide à l'arrivée).
//!
//! Sans ROM ni relevé, le test l'annonce et s'arrête.

use hadron_assets::{
    CHIBI_MOSAIC, CHIBI_OAM, CHIBI_TILES_AT, ChibiSprites, MAP_COUNT, load_explo_map, load_map_top,
    map_chibis, map_sea, map_table, map_top,
};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

use crate::files::{repo_root, rom, trace};
use crate::map_visit::{VISITS, replay, visit_tours};

/// Le dossier des états 2D et l'image relevée (`#;départ` 1011 + 120).
const PROBE: &str = "traces/maps/visit/probe";
const SHOT: i64 = 120;
/// Le compteur de la mer de la photo de départ (`traces/map/film/director.bin`, `+0x2F8`).
const SEA_START: i32 = 46;

#[test]
fn every_map_top_memory_matches_the_game() {
    let (Some(rom), Some(film)) = (rom(), trace(format!("{VISITS}/map_film.log"))) else {
        eprintln!("ROM ou relevé absents : test ignoré");
        return;
    };
    let root = repo_root();
    let block = std::fs::read(root.join(VISITS).join("save_game.bin")).expect("bloc de partie");
    let table = map_table(rom).expect("table des cartes");
    let visits = visit_tours(&film);
    let mut tally: std::collections::BTreeMap<&str, (usize, Vec<usize>)> = Default::default();
    let mut judged = 0;
    // L'OAM des chibis à la photo de départ, d'où part chaque visite : notre ville du parc.
    let start_oam = {
        let mut town = load_explo_map(rom).expect("ville du parc");
        let shown = town.field.compute_shown();
        town.chibis.draw(&shown, CHIBI_MOSAIC).oam
    };
    let (mut drawn_same, mut drawn_wrong) = (0, Vec::new());
    for id in 0..MAP_COUNT {
        let dir = root.join(PROBE).join(format!("m{id}_1131"));
        let read = |name: &str| std::fs::read(dir.join(name));
        let (Ok(bg), Ok(ext), Ok(regs), Ok(pal), Ok(oam), Ok(obj), Ok(obj_ext), Some(ts)) = (
            read("bg_b.bin"),
            read("extpal_H.bin"),
            read("regs_B.bin"),
            read("pal.bin"),
            read("oam.bin"),
            read("obj_b.bin"),
            read("extpal_I.bin"),
            visits.get(&id),
        ) else {
            continue;
        };
        // La visite rejouée jusqu'à l'image relevée. Ce qu'un tour envoie en mémoire vidéo n'y
        // est qu'au retour de balayage suivant : la photo montre l'envoi du tour d'avant le
        // dernier parti au plus tard à cette image (mesuré sur la mer, envoyée après la fin
        // d'image) ; les tuiles des cellules partent avant la fin d'image, avec les pages
        // d'avant l'avance du tour : celles d'un tour plus tôt encore (EXP-072 d1).
        let mut states = Vec::new();
        let mut chibis: Option<ChibiSprites> = None;
        // L'OAM des chibis du tour d'avant : au départ, celle de la ville du parc (la photo).
        let mut previous = start_oam.clone();
        // Les chibis de chaque tour : l'image où part le tour suivant, l'OAM, les tuiles.
        let mut frames = Vec::new();
        replay(rom, &table, &block, id, ts, |k, field| {
            if ts[k + 1].image <= SHOT {
                let c = chibis.get_or_insert_with(|| map_chibis(rom, field).expect("chibis"));
                let mut frame = c.draw(&field.shown, CHIBI_MOSAIC);
                frame.keep_stale(&previous);
                previous.clone_from(&frame.oam);
                frames.push((ts[k + 1].image, frame));
                states.push((
                    field
                        .cells
                        .iter()
                        .map(|c| c.player.page.max(0) as usize)
                        .collect::<Vec<_>>(),
                    field.sea_clock,
                    field.scene.vars.get(9).copied().unwrap_or(0),
                    (field.camera.x, field.camera.y),
                ));
                true
            } else {
                false
            }
        });
        let n = states.len();
        let (Some((_, clock, var9, _)), Some((pages, _, _, _))) = (
            states.get(n.wrapping_sub(2)).cloned(),
            states.get(n.wrapping_sub(3)).cloned(),
        ) else {
            continue;
        };
        judged += 1;
        let top = load_map_top(rom, table[id].picture(), var9).expect("écran du haut");
        let mut tiles = top.picture.tiles.clone();
        if let Some(cells) = &top.cells {
            cells.upload(&mut tiles, &pages);
        }
        // L'écran de mer posé le dernier : le compteur avant son dernier pas, ÷ 10.
        let shown = (((clock + SEA_START - 2).rem_euclid(80)) / 10) as usize;
        let colors = |p: &[u16]| p.iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
        // Les chibis visibles à l'image relevée : ceux du dernier tour dont le suivant est
        // parti avant elle (règle de `map_sprites`, EXP-065).
        let Some((_, chibi)) = frames.iter().rev().find(|f| f.0 < SHOT) else {
            continue;
        };
        let mut obj_ours = obj.clone();
        let mut oam_ours = oam.clone();
        for (i, a) in chibi.oam.iter().enumerate() {
            for (j, v) in a.iter().enumerate() {
                let at = 0x400 + 8 * i + 2 * j;
                oam_ours[at..at + 2].copy_from_slice(&v.to_le_bytes());
            }
        }
        let chibi_tiles = CHIBI_TILES_AT..CHIBI_TILES_AT + chibi.tiles.len();
        obj_ours[chibi_tiles.clone()].copy_from_slice(&chibi.tiles);
        let mut obj_ext_ours = obj_ext[..0x2000].to_vec();
        chibis
            .as_ref()
            .expect("chibis montés")
            .place_palettes(&mut obj_ext_ours);
        let regions: [(&str, &[u8], &[u8]); 10] = [
            (
                "OAM des chibis",
                &oam[0x400..0x400 + 8 * CHIBI_OAM],
                &oam_ours[0x400..0x400 + 8 * CHIBI_OAM],
            ),
            (
                "tuiles des chibis",
                &obj[chibi_tiles.clone()],
                &obj_ours[chibi_tiles],
            ),
            ("palettes des chibis", &obj_ext[..0x2000], &obj_ext_ours),
            (
                "tuiles",
                &bg[map_top::TILES_AT..map_top::TILES_AT + tiles.len()],
                &tiles,
            ),
            (
                "high",
                &bg[map_top::HIGH_AT..map_top::HIGH_AT + 0x2000],
                &top.picture.high,
            ),
            (
                "low",
                &bg[map_top::LOW_AT..map_top::LOW_AT + 0x2000],
                &top.picture.low,
            ),
            (
                "tuiles de la mer",
                &bg[map_sea::TILES_AT..map_sea::TILES_AT + top.sea.tiles.len()],
                &top.sea.tiles,
            ),
            (
                "écran de la mer",
                &bg[map_sea::SCREEN_AT..map_sea::SCREEN_AT + 0x800],
                &top.sea.screens[shown],
            ),
            (
                "palette de la carte",
                &ext[map_top::BG1_EXT_PALETTE_AT..map_top::BG1_EXT_PALETTE_AT + 0x200],
                &colors(&top.picture.palette),
            ),
            (
                "palette de la mer",
                &ext[map_sea::EXT_PALETTE_AT..map_sea::EXT_PALETTE_AT + 0x20],
                &colors(&top.sea.palette),
            ),
        ];
        for (name, game, ours) in regions {
            let t = tally.entry(name).or_default();
            if game == ours {
                t.0 += 1;
            } else if t.1.len() < 12 {
                t.1.push(id);
            }
        }

        // L'écran dessiné. Le défilement du jeu : la caméra d'un des derniers tours rejoués.
        let game = Registers::from_bytes(Unit::B, &regs);
        let scroll = (i32::from(game.hofs[1]), i32::from(game.vofs[1]));
        let recent: Vec<(i32, i32)> = states
            .iter()
            .rev()
            .take(3)
            .map(|s| (s.3.0 & 0x1FF, s.3.1 & 0x1FF))
            .collect();
        let ours = Registers {
            dispcnt: map_top::DISPCNT & 0xC0B1_FFF7,
            bgcnt: [
                map_top::BG0_CONTROL,
                map_top::BG1_CONTROL,
                map_top::BG2_CONTROL,
                map_top::BG3_CONTROL,
            ],
            hofs: game.hofs,
            vofs: game.vofs,
            win_h: [map_top::WIN0H, 0],
            win_v: [map_top::WIN0V, 0],
            winin: map_top::WININ,
            winout: map_top::WINOUT,
            bldalpha: map_top::BLDALPHA,
            ..Registers::default()
        };
        // Ce que le relevé connaît des registres doit être à nous (fenêtres : inconnues).
        let mut known = ours;
        known.win_h = game.win_h;
        known.win_v = game.win_v;
        // Notre mémoire (BG0 et les sprites restent ceux du relevé).
        let (mut vram, mut ext_ours) = (bg.clone(), ext.clone());
        let mut top_place = top.picture.clone();
        top_place.tiles = tiles;
        top_place.place(&mut vram, &mut ext_ours);
        let put =
            |to: &mut [u8], at: usize, from: &[u8]| to[at..at + from.len()].copy_from_slice(from);
        put(&mut vram, map_sea::TILES_AT, &top.sea.tiles);
        put(&mut vram, map_sea::SCREEN_AT, &top.sea.screens[shown]);
        put(
            &mut ext_ours,
            map_sea::EXT_PALETTE_AT,
            &colors(&top.sea.palette),
        );
        let engine = Engine {
            unit: Unit::B,
            enabled: true,
            registers: ours,
            memory: Memory {
                palette: &pal[0x400..0x800],
                oam: &oam_ours[0x400..0x800],
                bg_vram: &vram,
                obj_vram: &obj_ours,
                bg_ext_palettes: &ext_ours,
                obj_ext_palettes: &obj_ext_ours,
            },
            layer3d: None,
        };
        let drawn = engine.draw().to_rgba8();
        let shot = image::open(dir.join("shot.png"))
            .expect("shot.png")
            .to_rgba8()
            .into_raw();
        let differ = (0..256 * 192)
            .filter(|&i| drawn[4 * i..4 * i + 3] != shot[4 * i..4 * i + 3])
            .count();
        let why = [
            (!recent.contains(&scroll)).then_some("défilement"),
            (game.hofs[1] != game.hofs[2] || game.vofs[1] != game.vofs[2]).then_some("BG1 ≠ BG2"),
            (known != game).then_some("registres"),
            (differ != 0).then_some("pixels"),
        ];
        if why.iter().all(Option::is_none) {
            drawn_same += 1;
        } else {
            drawn_wrong.push((id, differ, why.into_iter().flatten().collect::<Vec<_>>()));
        }
    }
    eprintln!("{judged} cartes jugées");
    eprintln!("  écran dessiné : {drawn_same} identiques ; différents : {drawn_wrong:?}");
    let mut bad = Vec::new();
    for (name, (same, wrong)) in &tally {
        eprintln!("  {name} : {same} identiques ; cartes différentes : {wrong:?}");
        if !wrong.is_empty() {
            bad.push(*name);
        }
    }
    assert!(judged >= 175, "{judged} cartes jugées");
    assert!(bad.is_empty(), "régions différentes : {bad:?}");
    assert!(
        drawn_wrong.is_empty(),
        "écrans différents : {drawn_wrong:?}"
    );
}
