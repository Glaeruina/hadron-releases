//! Le choix de l'emplacement de sauvegarde en mode DS (13.2 ; maquette D1, choix du développeur le
//! 2026-12-22) : sur les deux écrans de la console, en pixels de la DS.
//!
//! Image : la cartouche qu'on regarde avant de l'allumer. En haut, la fiche de commandeur de la
//! partie visée, celle que la carte montre sur son écran du bas (le cadre, le Robo porté, le nom,
//! la classe, l'expérience, l'argent), avec le jour et le temps de jeu en dessous ; en bas, trois
//! barres à toucher, une par emplacement.
//!
//! La fiche passe par le chemin de la carte ([`crate::map_scene::MapScene::bottom`]) : le jeu la
//! pose en mémoire vidéo (`CommanderPanelLoad`), y écrit ses textes ([`crate::map_panel`]) et
//! peint le Robo en 3D dessous. Le bouton « Open Menu » et la jauge de style n'y sont pas : ils
//! appartiennent à la carte. Le reste (les barres, le titre, la ligne du jour) est à nous, écrit
//! avec la police du jeu.

use std::sync::Arc;

use hadron_assets::{CommanderPanelArt, panel_bottom, plain_file};
use hadron_formats::Font;
use hadron_raster::engine2d::{Engine, Memory, Registers, Unit};
use hadron_rom::Rom;

use crate::enhancements::Language;
use crate::garage_robo::ShownRobo;
use crate::hd::Recipe;
use crate::hud2d::Oam;
use crate::map_scene::LowerMemory;
use crate::menu_text::tr;
use crate::slot_cards::{SlotArt, SlotCard, SlotGame};
use crate::slot_picker::SLOTS;

const WIDTH: usize = 256;
const HEIGHT: usize = 192;

type Rgba = [u8; 4];
const WHITE: Rgba = [255, 255, 255, 255];
const SHADE: Rgba = [24, 24, 56, 255];
const TITLE: Rgba = [200, 212, 255, 255];
const DAY: Rgba = [191, 232, 232, 255];
const SOFT: Rgba = [143, 176, 196, 255];
const GOLD: Rgba = [255, 226, 122, 255];
const WARNING: Rgba = [255, 144, 128, 255];
const PALE: Rgba = [207, 227, 227, 255];
const KEYCAP: Rgba = [230, 250, 250, 255];
const KEY_INK: Rgba = [16, 35, 58, 255];

/// Une barre d'emplacement sur l'écran du bas : x, y du premier, largeur, hauteur, écart.
const BAR: (i32, i32, i32, i32, i32) = (8, 24, 240, 41, 47);
/// Le coin coupé en haut à droite des barres.
const CUT: i32 = 7;
/// Les deux lignes sous la fiche de l'écran du haut (la place de la jauge de style) : le jour,
/// puis les nombres de la partie (comme la ligne du bas au large).
const DAY_LINE: i32 = 166;
const NUMBERS_LINE: i32 = 179;

/// L'écran des emplacements en mode DS, prêt à peindre.
#[derive(Debug)]
pub struct DsSlots {
    /// L'écran du haut de chaque emplacement (RGBA, 256 × 192), et la recette qui en redessine
    /// le Robo en haute définition (13.5) selon les réglages.
    tops: [(Vec<u8>, Recipe); SLOTS],
    /// Le décor de l'écran du bas.
    decor: Vec<u8>,
    cards: Arc<[SlotCard; SLOTS]>,
    font: Font,
    language: Language,
}

impl DsSlots {
    /// Les écrans des emplacements `cards`, dans la langue `language`.
    pub fn load(
        rom: &Rom,
        cards: Arc<[SlotCard; SLOTS]>,
        art: &SlotArt,
        language: Language,
    ) -> anyhow::Result<Self> {
        let panel = hadron_assets::load_commander_panel(rom)?;
        let pose = plain_file(rom, crate::garage_robo::POSE_FILE)?;
        let font = panel.font.clone();
        let mut tops: [(Vec<u8>, Recipe); SLOTS] = Default::default();
        for (top, card) in tops.iter_mut().zip(cards.iter()) {
            *top = match card {
                SlotCard::Game(game) => {
                    // (La photo complétée après la recette : la fenêtre ne redessine que les
                    // points restés ceux de la recette, la 3D ; `hd::HdRenderer::compose`.)
                    let (mut photo, recipe) = fiche(rom, &panel, &pose, game)?;
                    day_line(&mut photo, &font, game, language);
                    numbers_line(&mut photo, &font, game, language);
                    (photo, recipe)
                }
                other => (empty_top(art, &font, other, language), None),
            };
        }
        Ok(Self {
            tops,
            decor: art.decor.rgba.clone(),
            cards,
            font,
            language,
        })
    }

    /// Les deux écrans, l'emplacement `cursor` visé, à la lumière `light` (0 noir, 1 plein jour :
    /// l'ouverture et la fermeture en fondu, comme les écrans du jeu), et la recette haute
    /// définition de l'écran du haut (assombri, il reste en qualité DS jusqu'au plein jour).
    pub fn screens(&self, cursor: usize, light: f32) -> (Vec<u8>, Vec<u8>, Recipe) {
        let (top, recipe) = &self.tops[cursor.min(SLOTS - 1)];
        let mut top = top.clone();
        let mut bottom = self.decor.clone();
        self.bottom(&mut bottom, cursor);
        for screen in [&mut top, &mut bottom] {
            dim(screen, light);
        }
        (top, bottom, recipe.clone())
    }

    /// L'emplacement sous le point (`x`, `y`) de l'écran du bas.
    pub fn slot_at(x: i32, y: i32) -> Option<usize> {
        let (x0, y0, w, h, pitch) = BAR;
        (0..SLOTS).find(|&k| {
            let top = y0 + pitch * k as i32;
            (x0..x0 + w).contains(&x) && (top..top + h).contains(&y)
        })
    }

    fn bottom(&self, img: &mut [u8], cursor: usize) {
        let font = &self.font;
        let title = tr(self.language, "SELECT A FILE");
        print(img, font, title, 10, 4, TITLE, Some(SHADE));
        let (x0, y0, w, h, pitch) = BAR;
        for (k, card) in self.cards.iter().enumerate() {
            let on = k == cursor;
            let (x, y) = (x0, y0 + pitch * k as i32);
            frame(img, x, y, w, h, on);
            match card {
                SlotCard::Game(game) => {
                    let (day, ink) = day_text(game, self.language);
                    print(img, font, &game.name, x + 20, y + 5, WHITE, None);
                    let at = x + w - 7 - text_width(font, &day);
                    print(img, font, &day, at, y + 5, ink, None);
                    if game.done {
                        medal(img, at - 8, y + 12);
                    }
                    // Le temps de jeu et la date de la sauvegarde (le niveau est sur la fiche).
                    print(img, font, &game.time, x + 20, y + 21, SOFT, None);
                    print(img, font, &game.saved, x + 66, y + 21, DAY, None);
                    let at = x + w - 7 - text_width(font, &game.money);
                    print(img, font, &game.money, at, y + 21, GOLD, None);
                }
                other => {
                    let (text, ink) = state_text(other, self.language);
                    let at = x + (w - text_width(font, &text)) / 2;
                    print(img, font, &text, at, y + 13, ink, None);
                }
            }
            number(img, font, k, x, y, on);
            if on {
                brackets(img, x - 2, y - 2, w + 4, h + 4);
            } else {
                shade(img, x, y, w, h);
            }
        }
        // Les touches, en bas à gauche.
        let mut at = 8;
        for (key, label) in [("A", "Confirm"), ("START", "Settings")] {
            at += keycap(img, font, key, at, 177) + 3;
            at += print(
                img,
                font,
                tr(self.language, label),
                at,
                176,
                WHITE,
                Some(SHADE),
            ) + 9;
        }
    }
}

/// La fiche de commandeur de la partie `game`, comme l'écran du bas de la carte la montre.
fn fiche(
    rom: &Rom,
    panel: &CommanderPanelArt,
    pose: &[u8],
    game: &SlotGame,
) -> anyhow::Result<(Vec<u8>, Recipe)> {
    let known = &game.known;
    let mut lower = LowerMemory {
        bg: vec![0u8; 0x10000],
        bg_ext: vec![0u8; 0x8000],
        obj: vec![0u8; 0x20000],
        palette: vec![0u8; 0x400],
        oam: Oam::default(),
    };
    panel.place(
        &mut lower.bg,
        &mut lower.bg_ext,
        &mut lower.obj,
        &mut lower.palette,
    );
    let (name, money, exp) = &known.player;
    crate::map_panel::write_stats(&mut lower, panel, (name, *money, *exp));
    let mut robo = ShownRobo::load(rom, &known.loadout, &known.dirt, pose)?;
    let list = crate::part_get::adventure(robo.draw_list());
    let painted = robo.render_list(&list);
    let oam = lower.oam.to_bytes();
    let engine = Engine {
        unit: Unit::A,
        enabled: true,
        registers: Registers {
            dispcnt: panel_bottom::DISPCNT,
            bgcnt: panel_bottom::BG_CONTROL,
            ..Registers::default()
        },
        memory: Memory {
            palette: &lower.palette,
            oam: &oam,
            bg_vram: &lower.bg,
            obj_vram: &lower.obj,
            bg_ext_palettes: &lower.bg_ext,
            obj_ext_palettes: &[],
        },
        layer3d: None,
    };
    Ok(crate::hd::shot(engine, Some(&painted)))
}

/// Sous la fiche : le jour (ou l'histoire finie) et le temps de jeu ; pas de jauge (choix du
/// développeur, 2026-12-22).
fn day_line(img: &mut [u8], font: &Font, game: &SlotGame, language: Language) {
    let (day, ink) = day_text(game, language);
    print(img, font, &day, 8, DAY_LINE, ink, Some(SHADE));
    let time_at = 248 - text_width(font, &game.time);
    print(img, font, &game.time, time_at, DAY_LINE, WHITE, Some(SHADE));
}

/// Sous la ligne du jour : les pièces, les victoires, les missions réussies, réparties sur la
/// largeur (leurs intitulés en turquoise).
fn numbers_line(img: &mut [u8], font: &Font, game: &SlotGame, language: Language) {
    let of = |(n, all): (usize, usize)| format!("{n}/{all}");
    let items = [
        (tr(language, "PARTS"), of(game.parts)),
        (tr(language, "WINS"), game.wins.to_string()),
        (tr(language, "MISSIONS"), of(game.missions)),
    ];
    let widths: i32 = (items.iter())
        .map(|(label, value)| text_width(font, label) + 4 + text_width(font, value))
        .sum();
    let gap = ((240 - widths) / (items.len() as i32 - 1)).max(6);
    let mut at = 8;
    for (label, value) in &items {
        at += print(img, font, label, at, NUMBERS_LINE, DAY, Some(SHADE)) + 4;
        at += print(img, font, value, at, NUMBERS_LINE, WHITE, Some(SHADE)) + gap;
    }
}

/// L'écran du haut d'un emplacement sans partie : le décor, l'emblème des commandeurs, ce qu'il en
/// est.
fn empty_top(art: &SlotArt, font: &Font, card: &SlotCard, language: Language) -> Vec<u8> {
    let mut img = art.decor.rgba.clone();
    let emblem = &art.emblem;
    let (ex, ey) = (
        (WIDTH - emblem.width) as i32 / 2,
        (HEIGHT as i32 - emblem.height as i32) / 2 - 16,
    );
    for y in 0..emblem.height {
        for x in 0..emblem.width {
            if emblem.rgba[4 * (y * emblem.width + x) + 3] != 0 {
                blend(
                    &mut img,
                    ex + x as i32,
                    ey + y as i32,
                    [42, 60, 88, 255],
                    0.55,
                );
            }
        }
    }
    let (text, ink) = state_text(card, language);
    let at = (WIDTH as i32 - text_width(font, &text)) / 2;
    print(
        &mut img,
        font,
        &text,
        at,
        ey + emblem.height as i32 + 6,
        ink,
        Some(SHADE),
    );
    img
}

/// Le jour de la partie, ou « Clear! » une fois l'histoire finie, et sa couleur.
fn day_text(game: &SlotGame, language: Language) -> (String, Rgba) {
    if game.done {
        (tr(language, "Clear!").to_owned(), GOLD)
    } else {
        let day = tr(language, "Day {}").replace("{}", &game.day.to_string());
        (day, WHITE)
    }
}

/// Ce qu'un emplacement sans partie dit de lui, et sa couleur.
fn state_text(card: &SlotCard, language: Language) -> (String, Rgba) {
    match card {
        SlotCard::Damaged => (tr(language, "Damaged").to_owned(), WARNING),
        SlotCard::Unreadable => (tr(language, "Unreadable").to_owned(), WARNING),
        _ => (tr(language, "New game").to_owned(), PALE),
    }
}

/// La largeur de `text` dans la police, en pixels.
fn text_width(font: &Font, text: &str) -> i32 {
    text.chars()
        .map(|c| {
            let w = font.width(font.index(c as u16));
            (i32::from(w.left) + i32::from(w.glyph) + 1).max(0)
        })
        .sum()
}

/// Écrit `text` en (`x`, `y`) (le haut de la case des lettres), à l'encre `ink`, avec un liseré
/// `outline` s'il y en a un ; rend la largeur écrite.
fn print(
    img: &mut [u8],
    font: &Font,
    text: &str,
    x: i32,
    y: i32,
    ink: Rgba,
    outline: Option<Rgba>,
) -> i32 {
    let lit = |pen: i32, f: &mut dyn FnMut(i32, i32)| {
        let mut pen = pen;
        for c in text.chars() {
            let index = font.index(c as u16);
            let w = font.width(index);
            for gy in 0..u32::from(font.cell_height) {
                for gx in 0..u32::from(font.cell_width) {
                    if font.pixel(index, gx, gy) != 0 {
                        f(pen + i32::from(w.left) + gx as i32, y + gy as i32);
                    }
                }
            }
            pen += (i32::from(w.left) + i32::from(w.glyph) + 1).max(0);
        }
    };
    if let Some(outline) = outline {
        lit(x, &mut |px, py| {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                put(img, px + dx, py + dy, outline);
            }
        });
    }
    lit(x, &mut |px, py| put(img, px, py, ink));
    text_width(font, text)
}

fn put(img: &mut [u8], x: i32, y: i32, c: Rgba) {
    if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
        let at = 4 * (y as usize * WIDTH + x as usize);
        img[at..at + 4].copy_from_slice(&c);
    }
}

/// Mélange `c` au point (`x`, `y`), à `a` (0 rien, 1 tout).
fn blend(img: &mut [u8], x: i32, y: i32, c: Rgba, a: f32) {
    if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
        let at = 4 * (y as usize * WIDTH + x as usize);
        for i in 0..3 {
            let v = f32::from(img[at + i]) * (1.0 - a) + f32::from(c[i]) * a;
            img[at + i] = v.round() as u8;
        }
    }
}

/// Entre `a` et `b`, à `t` (0 à 1).
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let m = |i: usize| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8;
    [m(0), m(1), m(2), 255]
}

/// Le point (`dx`, `dy`) d'une barre de `w` × `h` est dedans : le coin du haut à droite coupé.
fn inside(dx: i32, dy: i32, w: i32, h: i32) -> bool {
    (0..w).contains(&dx) && (0..h).contains(&dy) && dx - (w - CUT) <= dy
}

/// Une barre : un cadre turquoise (clair si elle est visée), le fond sombre des boîtes du jeu.
fn frame(img: &mut [u8], x: i32, y: i32, w: i32, h: i32, on: bool) {
    let (light, deep, edge) = if on {
        (
            [180, 228, 220, 255],
            [53, 110, 112, 255],
            [228, 255, 248, 255],
        )
    } else {
        (
            [124, 156, 156, 255],
            [44, 74, 80, 255],
            [140, 172, 172, 255],
        )
    };
    for dy in 0..h {
        let t = dy as f32 / (h - 1) as f32;
        for dx in 0..w {
            if !inside(dx, dy, w, h) {
                continue;
            }
            let border = !inside(dx - 1, dy, w, h)
                || !inside(dx + 1, dy, w, h)
                || !inside(dx, dy - 1, w, h)
                || !inside(dx, dy + 1, w, h);
            let boxed = (3..w - 3).contains(&dx) && (3..h - 3).contains(&dy);
            let c = if border {
                edge
            } else if boxed {
                mix(
                    [4, 6, 12, 255],
                    [20, 40, 72, 255],
                    (dy - 3) as f32 / (h - 7) as f32,
                )
            } else {
                mix(light, deep, t)
            };
            put(img, x + dx, y + dy, c);
        }
    }
}

/// Une barre qui n'est pas visée : un voile sombre.
fn shade(img: &mut [u8], x: i32, y: i32, w: i32, h: i32) {
    for dy in 0..h {
        for dx in 0..w {
            if inside(dx, dy, w, h) {
                blend(img, x + dx, y + dy, [6, 10, 24, 255], 0.38);
            }
        }
    }
}

/// Le numéro de l'emplacement, sur une étiquette en biais au coin de la barre.
fn number(img: &mut [u8], font: &Font, k: usize, x: i32, y: i32, on: bool) {
    let tag = if on {
        [240, 240, 140, 255]
    } else {
        [136, 164, 164, 255]
    };
    for dy in 0..12 {
        for dx in 0..17 - dy * 5 / 12 {
            put(img, x + dx, y + dy, tag);
        }
    }
    print(img, font, &(k + 1).to_string(), x + 4, y, KEY_INK, None);
}

/// Les quatre coins du cadre de l'emplacement visé.
fn brackets(img: &mut [u8], x: i32, y: i32, w: i32, h: i32) {
    for i in 0..6 {
        for (cx, cy, sx, sy) in [
            (x, y, 1, 1),
            (x + w - 1, y, -1, 1),
            (x, y + h - 1, 1, -1),
            (x + w - 1, y + h - 1, -1, -1),
        ] {
            put(img, cx + sx * i, cy, WHITE);
            put(img, cx, cy + sy * i, WHITE);
        }
    }
}

/// La médaille « histoire finie », centrée en (`cx`, `cy`).
fn medal(img: &mut [u8], cx: i32, cy: i32) {
    const R: i32 = 4;
    for dy in -R..=R {
        for dx in -R..=R {
            let d = dx * dx + dy * dy;
            if d > R * R + 1 {
                continue;
            }
            let c = if d > (R - 1) * (R - 1) {
                [90, 56, 6, 255]
            } else {
                mix(
                    [255, 246, 192, 255],
                    [184, 120, 16, 255],
                    (dy + R) as f32 / (2 * R) as f32,
                )
            };
            put(img, cx + dx, cy + dy, c);
        }
    }
}

/// Une touche : un bouton clair de 11 pixels de haut, ses lettres sombres centrées (les polices
/// USA et Europe ne posent pas leurs lettres à la même hauteur de leur case) ; rend sa largeur.
fn keycap(img: &mut [u8], font: &Font, key: &str, x: i32, y: i32) -> i32 {
    const H: i32 = 11;
    let w = text_width(font, key) + 5;
    for dy in 0..H {
        for dx in 0..w {
            let corner = (dx == 0 || dx == w - 1) && (dy == 0 || dy == H - 1);
            if !corner {
                put(img, x + dx, y + dy, KEYCAP);
            }
        }
    }
    // Les lignes de la case où les lettres ont des pixels.
    let lit: Vec<i32> = (0..i32::from(font.cell_height))
        .filter(|&gy| {
            key.chars().any(|c| {
                let index = font.index(c as u16);
                (0..u32::from(font.cell_width)).any(|gx| font.pixel(index, gx, gy as u32) != 0)
            })
        })
        .collect();
    let (first, last) = (
        lit.first().copied().unwrap_or(0),
        lit.last().copied().unwrap_or(0),
    );
    let top = y + (H - (last - first + 1)) / 2 - first;
    print(img, font, key, x + 3, top, KEY_INK, None);
    w
}

/// Assombrit l'écran vers le noir : `light` 1 laisse tout, 0 éteint (comme `MASTER_BRIGHT`).
fn dim(img: &mut [u8], light: f32) {
    if light >= 1.0 {
        return;
    }
    let light = light.clamp(0.0, 1.0);
    for px in img.as_chunks_mut::<4>().0 {
        for c in &mut px[..3] {
            *c = (f32::from(*c) * light).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slot_cards::read_slots;
    use crate::slot_picker::slot_path;
    use std::path::Path;

    /// Les trois emplacements en mode DS (une partie, une partie neuve, une puce abîmée) : l'écran du
    /// haut d'une partie est la fiche de la carte, son Robo peint ; les barres se touchent ; les
    /// photos agrandies ×4 vont dans `target/tmp/emplacements_ds/` pour être regardées, dans les cinq
    /// langues si la ROM Europe est là.
    #[test]
    fn the_ds_screens_show_the_fiche_and_three_bars() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let usa = Arc::new(Rom::from_bytes(bytes).expect("ROM"));
        let save = std::fs::read(root.join("rom/cra-usa.sav")).expect("sauvegarde");
        let dir = root.join("target/tmp/emplacements_ds");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier");
        let base = dir.join("partie");
        std::fs::write(slot_path(&base, 1), &save).expect("puce");
        // Le seul bloc de la partie : sans les deux autres, la puce est abîmée.
        let mut broken = vec![0xFF; hadron_formats::SAVE_SIZE];
        let game = hadron_formats::read_save(&save)
            .expect("sauvegarde")
            .game
            .expect("partie");
        hadron_formats::write_block(
            &mut broken,
            hadron_formats::BlockKind::Game,
            &game.to_bytes(),
        )
        .expect("bloc");
        std::fs::write(slot_path(&base, 3), &broken).expect("puce");

        let europe = std::fs::read(root.join("rom/cra-europe.nds")).ok();
        let europe = europe.map(|bytes| Rom::from_bytes(bytes).expect("ROM Europe"));
        let mut languages = vec![Language::English];
        if europe.is_some() {
            languages.extend([
                Language::French,
                Language::German,
                Language::Spanish,
                Language::Italian,
            ]);
        }
        for language in languages {
            let rom = match (language.suffix(), &europe) {
                (Some(suffix), Some(europe)) => {
                    let mut rom = Rom::clone(&usa);
                    hadron_assets::use_europe_language(&mut rom, europe, suffix).expect("langue");
                    Arc::new(rom)
                }
                _ => usa.clone(),
            };
            let cards = read_slots(&rom, &base, language, 0).expect("emplacements");
            assert!(matches!(cards[0], SlotCard::Game(_)));
            assert!(matches!(cards[1], SlotCard::Empty));
            assert!(matches!(cards[2], SlotCard::Damaged), "{:?}", cards[2]);
            let art = SlotArt::load(&rom).expect("images");
            crate::hd::set_wanted(true);
            let ds = DsSlots::load(&rom, Arc::new(cards), &art, language).expect("écrans");
            for cursor in 0..SLOTS {
                let (top, bottom, _) = ds.screens(cursor, 1.0);
                assert_eq!(
                    (top.len(), bottom.len()),
                    (4 * WIDTH * HEIGHT, 4 * WIDTH * HEIGHT)
                );
                let mut both = top;
                both.extend(bottom);
                let big = image::imageops::resize(
                    &image::RgbaImage::from_raw(WIDTH as u32, 2 * HEIGHT as u32, both)
                        .expect("image"),
                    4 * WIDTH as u32,
                    8 * HEIGHT as u32,
                    image::imageops::FilterType::Nearest,
                );
                big.save(dir.join(format!("{language:?}_{}.png", cursor + 1)))
                    .expect("photo");
            }
            // La fiche de la partie : le Robo peint dans sa fenêtre (pas le seul fond de la fiche).
            let (top, _, recipe) = ds.screens(0, 1.0);
            assert!(recipe.is_some(), "la recette haute définition de la fiche");
            let (empty, _, _) = ds.screens(1, 1.0);
            let window = |img: &[u8]| -> Vec<u8> {
                (40..120)
                    .flat_map(|y| img[4 * (y * WIDTH + 30)..4 * (y * WIDTH + 110)].to_vec())
                    .collect()
            };
            assert_ne!(window(&top), window(&empty));
            // Le fondu : noir à 0.
            let (dark, _, _) = ds.screens(0, 0.0);
            assert!(dark.as_chunks::<4>().0.iter().all(|p| p[..3] == [0, 0, 0]));
        }
        assert_eq!(DsSlots::slot_at(20, 30), Some(0));
        assert_eq!(DsSlots::slot_at(20, 24 + 47 * 2 + 5), Some(2));
        assert_eq!(DsSlots::slot_at(4, 30), None);
        assert_eq!(DsSlots::slot_at(20, 180), None);
    }
}
