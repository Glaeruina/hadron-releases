//! Le « KO » à l'écran contre le jeu, au pixel près (EXP-042, palier C ; relevé
//! `tools/bizhawk-lua/banner_ko.lua` : objets du KO, captures de chaque image).
//!
//! Image : le KO est un sprite de priorité 0, collé en tête de l'OAM, jamais mélangé : partout
//! où il a un pixel, c'est lui qu'on voit. À chaque tour du KO, on dessine **seul** notre KO
//! (nos lecteurs, lancés au départ relevé ; nos tuiles copiées par-dessus celles de READY ;
//! nos palettes) avec notre moteur 2D, et chacun de ses pixels doit être celui de la capture
//! du jeu, 3 images après le dessin (le retard d'un collage jusqu'à l'écran, comme pour le
//! reste du HUD, EXP-040 ; essayés de 1 à 4 au premier passage : seul 3 colle dans les deux
//! scènes). Seulement avant le fondu au blanc (luminosité maître nulle).
//!
//! Sans ROM ou sans relevé, le test l'annonce et s'arrête.

use std::collections::BTreeMap;

use hadron_client::banner::{Banners, Cue};
use hadron_client::hud2d::{Oam, TOP_COUNT, TOP_FIRST};
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};

use crate::files::{rom, trace};

/// Le retard entre un dessin du jeu et la capture qui le montre.
const DELAY: u32 = 3;

/// Mode 1, sprites seuls, en 1D par blocs de 32 octets (comme le haut en combat, sans fonds).
const OBJ_ONLY: u32 = 0x0001_1010;

/// Dessine l'OAM `oam` seule ; rend l'écran du haut en RGBA.
fn draw(oam: &Oam, palette: &[u8], obj_vram: &[u8]) -> Vec<u8> {
    let bytes = oam.to_bytes();
    Engine {
        unit: Unit::A,
        enabled: true,
        registers: Registers {
            dispcnt: OBJ_ONLY,
            ..Registers::default()
        },
        memory: Memory {
            palette,
            oam: &bytes,
            bg_vram: &[],
            obj_vram,
            bg_ext_palettes: &[],
            obj_ext_palettes: &[],
        },
        layer3d: None,
    }
    .draw()
    .to_rgba8()
}

#[test]
fn the_ko_pixels_are_the_game_ones() {
    let (Some(rom), Some(probe)) = (rom(), trace("traces/banner/banner_ko.log")) else {
        return;
    };
    let top = hadron_assets::load_hud_sprites(rom, hadron_assets::HUD_TOP).expect("HUD");
    let ko = hadron_assets::load_ko_sprites(rom).expect("KO");
    // Notre mémoire des sprites du haut après le départ du KO, et nos palettes (fonds à 0 :
    // la couleur de fond n'est que le repère « rien »).
    let mut obj_vram = vec![0u8; hadron_assets::TOP_OBJ_VRAM_SIZE];
    let n = top.tiles.len().min(obj_vram.len());
    obj_vram[..n].copy_from_slice(&top.tiles[..n]);
    hadron_assets::copy_ko_tiles(&mut obj_vram, &ko);
    let mut palette = vec![0u8; 0x400];
    for (i, c) in top.palette.iter().take(256).enumerate() {
        palette[0x200 + 2 * i..0x202 + 2 * i].copy_from_slice(&c.to_le_bytes());
    }

    // Le relevé, par scène : départ du KO, dessins du KO, luminosité, captures.
    let mut scene = String::new();
    let mut starts: BTreeMap<String, u32> = BTreeMap::new();
    let mut draws: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut fade_from: BTreeMap<String, u32> = BTreeMap::new();
    let mut shots: BTreeMap<(String, u32), String> = BTreeMap::new();
    for line in probe.lines() {
        let f: Vec<&str> = line.split(';').collect();
        match f[0] {
            "#" if f.get(1) == Some(&"scène") => scene = f[2].to_string(),
            "N" if f[2] == "4" => {
                starts.insert(scene.clone(), f[1].parse().unwrap());
            }
            "A" if f[4] == "K" => draws
                .entry(scene.clone())
                .or_default()
                .push(f[1].parse().unwrap()),
            "G" if f[5] != "0000" => {
                fade_from
                    .entry(scene.clone())
                    .or_insert(f[1].parse().unwrap());
            }
            "S" => {
                shots.insert((scene.clone(), f[1].parse().unwrap()), f[2].to_string());
            }
            _ => {}
        }
    }

    let blank = {
        let mut oam = Oam::default();
        oam.begin(TOP_FIRST, TOP_COUNT);
        oam.finish();
        draw(&oam, &palette, &obj_vram)
    };
    for (name, &start) in &starts {
        {
            let delay = DELAY;
            let mut banners = Banners::new(&top.animations, &ko.animations);
            banners.start(Cue::Ko);
            let (mut compared, mut wrong, mut pixels) = (0, 0, 0);
            for &at in draws[name].iter().filter(|&&d| d >= start) {
                let mut oam = Oam::default();
                oam.begin(TOP_FIRST, TOP_COUNT);
                banners.draw(&mut oam, &top.cells, &ko.cells);
                oam.finish();
                banners.tick();
                let shown = at + delay;
                if shown + 1 >= fade_from[name] {
                    break;
                }
                let Some(file) = shots.get(&(name.clone(), shown)) else {
                    continue;
                };
                let ours = draw(&oam, &palette, &obj_vram);
                let capture = image::open(file).expect("capture").to_rgba8();
                compared += 1;
                for (i, (o, b)) in ours.chunks(4).zip(blank.chunks(4)).enumerate() {
                    if o == b {
                        continue;
                    }
                    pixels += 1;
                    let (x, y) = (i % 256, i / 256);
                    let theirs = capture.get_pixel(x as u32, y as u32).0;
                    if o[..3] != theirs[..3] {
                        wrong += 1;
                    }
                }
            }
            eprintln!("{name} : {compared} images, {pixels} pixels du KO, {wrong} différents");
            assert!(compared > 70 && pixels > 0, "{name} : trop peu comparé");
            assert_eq!(wrong, 0, "{name} : pixels du KO différents du jeu");
        }
    }
}
