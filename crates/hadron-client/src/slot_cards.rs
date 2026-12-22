//! Les emplacements de sauvegarde au large (13.2 et 13.6, maquette S2, choix du développeur le
//! 2026-12-16) : ce que chaque fichier raconte, et les images de l'écran.
//!
//! Image : le fichier d'un club. À gauche, trois intercalaires ; à droite, la fiche de commandeur
//! du jeu (celle de l'écran du bas de la carte), remplie avec la partie visée, son Robo compris ;
//! en bas, une ligne de chiffres. Le dessin est dans [`crate::garage_hud`].
//!
//! Tout se lit dans la sauvegarde, sans y toucher ; seule la date vient du fichier.

use std::path::Path;
use std::sync::Arc;

use hadron_assets::plain_file;
use hadron_rom::Rom;

use crate::enhancements::Language;
use crate::garage_robo::ShownRobo;
use crate::hud_wide::HudSheet;
use crate::map_hud::Badge;
use crate::slot_picker::{SLOTS, slot_path};

/// L'état de la partie (`+0x14`) écrit par « On to the Grand Battles! » : l'histoire est finie
/// (`hadron_sim::tobe` ; le dernier jour, le 21, est celui de l'après-jeu).
const STORY_DONE: i32 = 2;
/// Les genres du catalogue qui sont des pièces de Robo : corps, gun, bombe, pod, jambes.
const PART_GENRES: [u32; 5] = [5, 8, 9, 10, 11];
/// La fenêtre du Robo sur la fiche (pixels de l'écran du bas : x, y, largeur, hauteur).
pub(crate) const WINDOW: [usize; 4] = [11, 21, 117, 133];

/// Un emplacement.
#[derive(Clone, Debug)]
pub enum SlotCard {
    Empty,
    Unreadable,
    Damaged,
    Game(Box<SlotGame>),
}

/// Ce qu'une partie montre.
#[derive(Clone, Debug)]
pub struct SlotGame {
    pub name: String,
    pub day: i32,
    /// L'histoire est finie.
    pub done: bool,
    pub class: usize,
    /// Le niveau (le dernier rang n'en a pas), et son mot dans la langue de la ROM (« Lv »,
    /// « Niv. »…).
    pub level: Option<i32>,
    pub level_word: String,
    pub badge: Option<Badge>,
    pub exp: i32,
    pub money: String,
    /// Le temps de jeu (« 5h05 ») et la date du fichier.
    pub time: String,
    pub saved: String,
    /// Les pièces possédées sur toutes, les victoires, les missions réussies sur toutes.
    pub parts: (usize, usize),
    pub wins: i32,
    pub missions: (usize, usize),
    /// Le Robo porté, dans sa fenêtre ([`WINDOW`]) ; vide en mode DS, où la fiche se refait
    /// entière depuis [`Self::known`].
    pub robo: Arc<HudSheet>,
    /// Ce que la carte lit de la sauvegarde (le nom, l'argent, l'expérience, le Robo porté).
    pub known: hadron_assets::SavedGame,
}

/// Les images de l'écran.
#[derive(Debug)]
pub struct SlotArt {
    /// Le décor (342 × 192, RGBA), et le même à la largeur de la DS (256 × 192).
    pub back: Vec<u8>,
    pub(crate) decor: HudSheet,
    /// Le fond de la fenêtre du Robo, et la fiche percée de cette fenêtre, à leur place sur
    /// l'écran du bas (256 × 192).
    pub(crate) window: HudSheet,
    pub(crate) sheet: HudSheet,
    /// L'emblème des commandeurs, un pochoir (blanc sur rien).
    pub(crate) emblem: HudSheet,
}

/// Un fond de l'archive `archive` (`map`, ses tuiles, sa palette) en image.
fn layer(rom: &Rom, archive: &str, [map, tiles, colors]: [&str; 3]) -> anyhow::Result<HudSheet> {
    let file = |name: &str| plain_file(rom, &format!("{archive}/{name}"));
    let picture = hadron_formats::render_screen(
        &hadron_formats::read_screen(&file(map)?)?,
        &hadron_formats::read_tiles(&file(tiles)?)?,
        &hadron_formats::read_palette(&file(colors)?)?,
    )?;
    Ok(HudSheet {
        width: picture.width as usize,
        height: picture.height as usize,
        rgba: picture.pixels.into_flattened(),
    })
}

impl SlotArt {
    pub fn load(rom: &Rom) -> anyhow::Result<Self> {
        const CARD: &str = "scenario/commander_data.lz";
        let decor = layer(
            rom,
            "title/dataclear/dataclear.lz",
            ["bg0_up.NSCR", "char_bg0.NCGR", "plt_bg0.NCLR"],
        )?;
        let window = layer(rom, CARD, ["scr3.NSCR", "char.NCGR", "plt.NCLR"])?;
        let mut sheet = layer(rom, CARD, ["scr2.NSCR", "char.NCGR", "plt.NCLR"])?;
        // La fiche seule : le décor de l'écran du bas autour d'elle s'en va.
        for (k, px) in sheet.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if !on_card(k % sheet.width, k / sheet.width) {
                px[3] = 0;
            }
        }
        Ok(Self {
            back: crate::shop_wide::repeated(&decor.rgba).into_flattened(),
            decor,
            emblem: emblem(&window),
            window,
            sheet,
        })
    }
}

/// Le point (x, y) de l'écran du bas est sur la fiche : un cadre dont le haut descend d'une marche
/// en biais après la fenêtre du Robo.
fn on_card(x: usize, y: usize) -> bool {
    let top = match x {
        ..=116 => 12,
        117..=130 => x - 104,
        _ => 27,
    };
    (4..=251).contains(&x) && (top..=164).contains(&y)
}

/// L'emblème du fond de la fenêtre : ce qui tire vers le bleu sur un dégradé de gris, sans les points
/// isolés que le dégradé y laisse.
fn emblem(window: &HudSheet) -> HudSheet {
    let (w, h) = (window.width as i32, window.height as i32);
    let pixels = window.rgba.as_chunks::<4>().0;
    let blue: Vec<bool> = (pixels.iter())
        .map(|p| p[3] > 0 && p[2] > p[0].saturating_add(5))
        .collect();
    // Une ligne entière bleutée est du dégradé.
    let lines: Vec<bool> = (blue.chunks(w as usize))
        .map(|row| row.iter().filter(|b| **b).count() > 72)
        .collect();
    let around = |map: &[bool], k: usize| {
        let (x, y) = (k as i32 % w, k as i32 / w);
        let near = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j)));
        near.filter(|&(x, y)| (0..w).contains(&x) && (0..h).contains(&y))
            .filter(|&(x, y)| map[(y * w + x) as usize])
            .count()
    };
    let kept: Vec<bool> = (0..blue.len())
        .map(|k| blue[k] && !lines[k / w as usize] && around(&blue, k) >= 4)
        .collect();
    let rgba: Vec<[u8; 4]> = (0..kept.len())
        .map(|k| kept[k] || around(&kept, k) >= 6)
        .map(|on| if on { [255; 4] } else { [0; 4] })
        .collect();
    HudSheet::trimmed(rgba.as_flattened(), window.width)
}

/// Les trois emplacements de `base`, lus sur le disque ; le Robo à `fine` pixels par pixel DS
/// (0 : pas d'image du Robo, le mode DS la refait sur sa fiche).
pub fn read_slots(
    rom: &Rom,
    base: &Path,
    lang: Language,
    fine: u32,
) -> anyhow::Result<[SlotCard; SLOTS]> {
    hadron_sim::adventure::scene::set_money_language(lang.console_code());
    let panel = hadron_assets::load_commander_panel(rom)?;
    let system = hadron_formats::read_messages(&plain_file(rom, "msg/msg_system.cbmg")?)?;
    let system: Vec<String> = (system.iter())
        .map(|m| hadron_assets::expand_message_codes(&m.raw))
        .collect();
    let card = |k: usize| -> SlotCard {
        let path = slot_path(base, k + 1);
        let Ok(bytes) = std::fs::read(&path) else {
            return SlotCard::Empty;
        };
        let save = match hadron_formats::read_save(&bytes) {
            Ok(save) if save.broken => return SlotCard::Damaged,
            Ok(save) => save,
            Err(_) => return SlotCard::Unreadable,
        };
        // (Une puce vierge, ou ses seuls réglages : la partie est à commencer.)
        if save.game.as_ref().is_none_or(|g| g.state == 0) {
            return SlotCard::Empty;
        }
        let date = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let saved = date.map(|d| date_text(d.into(), lang)).unwrap_or_default();
        match read_game(rom, &save, &panel, &system, fine) {
            Ok(game) => SlotCard::Game(Box::new(SlotGame { saved, ..game })),
            Err(error) => {
                eprintln!("{} : {error:#}", path.display());
                SlotCard::Unreadable
            }
        }
    };
    Ok(std::array::from_fn(card))
}

fn read_game(
    rom: &Rom,
    save: &hadron_formats::Save,
    panel: &hadron_assets::CommanderPanelArt,
    system: &[String],
    fine: u32,
) -> anyhow::Result<SlotGame> {
    use anyhow::Context;
    let game = save.game.as_ref().context("pas de partie")?;
    let known = hadron_assets::read_saved_game(rom, save)?;
    let block = game.to_bytes();
    let (class, level) = hadron_sim::adventure::class_level(game.exp, &panel.class_thresholds)
        .map_or((0, 0), |(class, level)| (class, i32::from(level)));
    // Les pièces que les listes du jeu montrent (groupes 1 à 20).
    let mut parts = (0, 0);
    for genre in PART_GENRES {
        let rows =
            |flags: &[u8]| hadron_assets::catalog_rows(rom, genre, flags).map(|rows| rows.len());
        parts.0 += rows(hadron_assets::part_flags(game, genre))?;
        parts.1 += rows(&[0x0F; 0x100])?;
    }
    let missions = hadron_assets::mission_check::mission_cards(rom, &block, system).concat();
    Ok(SlotGame {
        name: known.player.0.clone(),
        day: hadron_assets::game_day(&block) as i32,
        done: game.state == STORY_DONE,
        class,
        level: (class != 15).then_some(level),
        level_word: panel.level_word.clone(),
        badge: crate::map_hud::badge(panel, class),
        exp: game.exp,
        money: crate::text::money(game.money.max(0) as u32),
        time: time_text(game.play_time),
        saved: String::new(),
        parts,
        wins: hadron_assets::PlayRecord::read(game, None, 0).wins(),
        missions: (
            missions.iter().filter(|m| m.state & 2 != 0).count(),
            missions.len(),
        ),
        robo: Arc::new(robo_picture(rom, &known, fine)?),
        known,
    })
}

/// Le Robo de la fiche, comme l'écran du bas de la carte le pose, à `fine` fois sa finesse : la
/// puce 3D ne peint que 256 × 192 points, l'image est donc faite de plusieurs carreaux.
fn robo_picture(rom: &Rom, game: &hadron_assets::SavedGame, fine: u32) -> anyhow::Result<HudSheet> {
    const TILE: (usize, usize) = (256, 192);
    if fine == 0 {
        return Ok(HudSheet::default());
    }
    let pose = plain_file(rom, crate::garage_robo::POSE_FILE)?;
    let mut robo = ShownRobo::load(rom, &game.loadout, &game.dirt, &pose)?;
    let list = crate::part_get::adventure(robo.draw_list());
    let k = fine as usize;
    let [left, top, w, h] = WINDOW;
    let (width, height) = (w * k, h * k);
    let mut rgba = vec![0; 4 * width * height];
    let zoom = f64::from(fine);
    for ty in (0..height).step_by(TILE.1) {
        for tx in (0..width).step_by(TILE.0) {
            // Le point (tx, ty) de l'image au coin de ce que la puce peint.
            let shift = |from: usize, at: usize, middle: f64| {
                -middle - zoom * (from as f64 - middle) - at as f64
            };
            let part = list.reframed(zoom, (shift(left, tx, 128.0), shift(top, ty, 96.0)));
            let painted = robo.render_list(&part).image.to_rgba8();
            let wide = TILE.0.min(width - tx);
            for y in 0..TILE.1.min(height - ty) {
                let to = 4 * ((ty + y) * width + tx);
                let from = 4 * y * TILE.0;
                rgba[to..to + 4 * wide].copy_from_slice(&painted[from..from + 4 * wide]);
            }
        }
    }
    Ok(HudSheet {
        rgba,
        width,
        height,
    })
}

/// Le temps de jeu, en tics du compteur de la console (33 513 982 / 64 par seconde).
fn time_text(ticks: u64) -> String {
    let minutes = (ticks as f64 * 64.0 / 33_513_982.0 / 60.0) as u64;
    format!("{}h{:02}", minutes / 60, minutes % 60)
}

/// La date `at` à l'heure du PC : « 16 Dec, 18:51 » en anglais, en chiffres ailleurs.
fn date_text(at: chrono::DateTime<chrono::Local>, lang: Language) -> String {
    let format = match lang {
        Language::English => "%-d %b, %H:%M",
        Language::German => "%d.%m.%y %H:%M",
        _ => "%d/%m/%y %H:%M",
    };
    at.format(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_dates_are_written_for_the_player() {
        use chrono::TimeZone;
        // La partie du développeur du 2026-12-16 : 5 h 05.
        assert_eq!(time_text(9_597_630_920), "5h05");
        assert_eq!(time_text(0), "0h00");
        let at = chrono::Local.with_ymd_and_hms(2026, 12, 6, 18, 5, 0);
        let at = at.single().expect("une heure");
        assert_eq!(date_text(at, Language::English), "6 Dec, 18:05");
        assert_eq!(date_text(at, Language::French), "06/12/26 18:05");
        assert_eq!(date_text(at, Language::German), "06.12.26 18:05");
    }
}
