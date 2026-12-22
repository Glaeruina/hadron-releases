//! Les textes de la fiche du joueur sur l'écran du bas de la carte (EXP-065, partie e1b) :
//! `CommanderPanelStatsTextDraw`.
//!
//! Image : quatre étiquettes collées sur la fiche (nom, argent, classe, expérience). Chacune
//! est une bande de papier découpée en morceaux de 32, 16 ou 8 pixels de large (les sprites),
//! où le système de texte écrit les lettres. Les petits dessins (l'insigne de la classe,
//! l'étoile de l'expérience) ne sont pas écrits sur la bande : ce sont des autocollants à part,
//! un sprite de 16 × 16 chacun, posés là où se trouve le curseur.

use hadron_assets::{CommanderPanelArt, panel_bottom};
use hadron_sim::adventure::class_level;

use crate::hud2d::Oam;
use crate::map_scene::LowerMemory;
use crate::text::{Canvas, InlineIcon, Pitch, Slate, TILE_UNIT, money, next_box_tile, strip};

/// Écrit la fiche du joueur `(nom, argent en centimes, expérience)` dans la mémoire du bas :
/// lettres et icônes dans la mémoire des sprites, leurs palettes (sprites 13 à 15), leurs cases
/// d'OAM depuis la case 48 (les icônes d'abord, puis les morceaux des boîtes).
pub fn write_stats(lower: &mut LowerMemory, art: &CommanderPanelArt, player: (&str, u32, i32)) {
    use panel_bottom::*;
    let (name, cents, exp) = player;
    // Le jeu laisse classe et niveau à 0 au-delà de sa table.
    let (class, level) = class_level(exp, &art.class_thresholds).unwrap_or((0, 0));
    // L'insigne de la classe : 4 icônes depuis 4 × classe + 4 (6 pour la classe 15, sans
    // niveau ; `TextAppendIconGlyphs`).
    let first = 4 * class + 4;
    let count = if class == 15 { 6 } else { 4 };
    let mut class_line: String = (first..first + count)
        .map(|n| format!("\u{b}{n:02}"))
        .collect();
    if class != 15 {
        class_line += &format!(" {}{level}", art.level_word);
    }
    let lines = [
        (NAME_BOX, format!("\u{8}RA{name}")),
        (MONEY_BOX, format!("\u{8}RA{}", money(cents))),
        (CLASS_BOX, class_line),
        (
            EXP_BOX,
            format!("\u{8}RA  \u{8}8-\u{8}8-\u{b}03\u{d7}{exp}"),
        ),
    ];

    let mut tile = TEXT_FIRST_TILE;
    let mut icons: Vec<(InlineIcon, i32, i32)> = Vec::new();
    let mut strips: Vec<(Vec<Slate>, i32, i32)> = Vec::new();
    for ((x, y, width, height), text) in lines {
        let slates = strip(width, tile);
        let canvas = Canvas {
            width,
            height,
            slates: &slates,
            ink: INK,
            unit: TILE_UNIT,
        };
        for icon in canvas.print(&mut lower.obj, &art.font, &text, Pitch::Proportional) {
            icons.push((icon, x, y));
        }
        // La boîte suivante commence une tuile après la fin de celle-ci.
        tile = next_box_tile(tile, width, height);
        strips.push((slates, x, y));
    }

    // Les palettes : lettres (13), petites icônes (14), insigne de la classe (15).
    let mut put_palette = |n: u16, colors: &[u16; 16]| {
        let at = 0x200 + 32 * usize::from(n);
        for (k, c) in colors.iter().enumerate() {
            lower.palette[at + 2 * k..at + 2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
    };
    put_palette(TEXT_PALETTE, &art.text_palettes[0]);
    put_palette(TEXT_PALETTE + 1, &art.text_palettes[1]);
    let badge = if first == 0x40 { 15 } else { (first - 4) / 4 };
    if let Some(colors) = art.class_palettes.get(badge) {
        put_palette(TEXT_PALETTE + 2, colors);
    }

    let oam: &mut Oam = &mut lower.oam;
    let mut case = TEXT_OAM;
    for (k, (icon, x, y)) in icons.iter().enumerate() {
        let n = usize::from(icon.number);
        let at = (ICON_FIRST_TILE + k) * TILE_UNIT;
        if let (Some(from), Some(to)) = (
            art.icons.get(n * 128..n * 128 + 128),
            lower.obj.get_mut(at..at + 128),
        ) {
            to.copy_from_slice(from);
        }
        let palette = TEXT_PALETTE + if icon.is_class() { 2 } else { 1 };
        // Carré de 16 × 16, priorité 0.
        oam.entries[case][..3].copy_from_slice(&[
            (*y as u16) & 0xFF,
            0x4000 | ((x + icon.x) as u16 & 0x1FF),
            (ICON_FIRST_TILE + k) as u16 | palette << 12,
        ]);
        case += 1;
    }
    for (slates, x, y) in &strips {
        for slate in slates {
            // 32 × 16 : large, taille 2 ; 16 × 16 : carré, taille 1 ; 8 × 16 : haut, taille 0.
            let (shape, size) = match slate.columns {
                4 => (0x4000, 0x8000),
                2 => (0x0000, 0x4000),
                _ => (0x8000, 0x0000),
            };
            oam.entries[case][..3].copy_from_slice(&[
                shape | ((y + slate.y as i32) as u16 & 0xFF),
                size | ((x + slate.x as i32) as u16 & 0x1FF),
                slate.tile as u16 | TEXT_PALETTE << 12,
            ]);
            case += 1;
        }
    }
}
