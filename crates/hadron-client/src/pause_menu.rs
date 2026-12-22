//! Le menu de pause dessiné sur l'écran du haut (EXP-064, partie c).
//!
//! Image : un tableau noir (le fond BG3, une carte de `scr_2line` ou `scr_3line`) qui grandit
//! depuis le centre de l'écran ; dessus, des lignes de texte écrites dans des sprites, une
//! barre lumineuse sous la ligne choisie, une petite marque devant les autres, et l'aide
//! « B Back / A Confirm » qui clignote.
//!
//! Ce module ne fait que traduire l'état du menu de la simulation ([`PauseMenu`]) en ce que le
//! jeu range dans le moteur 2D du haut `[CRA][code lu ; CONFIRMÉ EXP-064]` :
//! - **BG3** (`BgEffectStep`) : visible tant que le compteur de l'effet n'est pas nul ; matrice
//!   de la loupe [`frame_opening`] au compteur, sur la durée 5 ; carte au bloc 3, ou 4 pour la
//!   confirmation (`HudPauseBg3ScreenBase`) ;
//! - **les cellules** (`HudPauseMenu`, `cell2`) : dessinées quand le tableau est ouvert et
//!   l'effet éteint, après le reste du HUD ; leur image est celle de leur animation au compteur
//!   de boucle du tour (les animations tournent depuis la création du HUD, une image par tour) ;
//!   leurs tuiles décalées de [`PAUSE_TILES_AT`] ;
//! - **le texte** (système de texte du HUD, `HudPauseMenuBuild`, `ListMenuDrawRows`) : des
//!   rectangles pavés de sprites de la palette 14 à partir de la tuile 318 ; la ligne sous le
//!   curseur en couleur 8, les autres en 9.

use hadron_assets::{PAUSE_TILES_AT, PauseArt};
use hadron_raster::engine2d::Affine;
use hadron_sim::pause::{LAYOUT_CONFIRM, LAYOUT_OBJECTIVE, PauseMenu};

use crate::ending::{animated_cell, frame_opening};
use crate::text::{Align, Canvas, Pitch, Slate};

/// La durée de l'effet du tableau (`BgEffectOpen(…, 5, …)`).
const EFFECT_LENGTH: i32 = 5;
/// `BG3CNT` du menu : affine 256 × 256, tuiles en base 0, carte au bloc 3 (+ 1 pour la
/// confirmation), priorité 0.
const BG3CNT: u16 = 0x4300;
/// La première tuile du texte (`TextSlotsSetBaseChar(…, 0x27C0 >> 5)`) et sa palette.
const TEXT_FIRST_TILE: usize = 0x27C0 >> 5;
const TEXT_PALETTE: u16 = 14;
/// L'unité des tuiles des sprites du haut (frontière 1D de 32 octets).
const TOP_TILE_UNIT: usize = 32;
/// Les couleurs du texte : la ligne sous le curseur, les autres (`ListMenuDrawRows`), le titre.
const INK_CHOSEN: u8 = 8;
const INK_OTHER: u8 = 9;
const INK_TITLE: u8 = 8;

/// Le haut du rectangle de la liste selon son nombre de lignes (table locale de
/// `HudPauseMenuBuild`) : 1 → 86, 2 → 76, 3 → 68, 4 → 52.
fn list_base(rows: usize) -> i32 {
    match rows {
        0 | 1 => 0x56,
        2 => 0x4C,
        3 => 0x44,
        _ => 0x34,
    }
}

/// Ce que le fond BG3 montre après un tour ; gardé d'un tour à l'autre (le jeu ne récrit ses
/// registres que pendant l'effet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bg3 {
    pub visible: bool,
    pub bgcnt: u16,
    pub affine: Affine,
}

impl Default for Bg3 {
    fn default() -> Self {
        Self {
            visible: false,
            // Avant la première pause (relevé) : la carte au bloc 4.
            bgcnt: 0x4400,
            affine: Affine::default(),
        }
    }
}

impl Bg3 {
    /// Après le tour : l'effet en cours règle la loupe et la visibilité ; sa carte suit la page.
    pub fn after(&mut self, menu: &PauseMenu) {
        if menu.open {
            self.bgcnt = BG3CNT + (u16::from(menu.layout == LAYOUT_CONFIRM) << 8);
        }
        let effect = menu.effect;
        if effect.state == 0 {
            return;
        }
        self.visible = effect.counter != 0;
        if effect.counter != 0 {
            self.affine = frame_opening(effect.counter, EFFECT_LENGTH);
        }
    }
}

/// Le tableau est-il prêt (ouvert, effet éteint) : cellules et texte dessinés.
pub fn shown(menu: &PauseMenu) -> bool {
    // (La page de l'objectif n'a pas de ligne.)
    menu.open && menu.effect.state == 0 && (menu.rows > 0 || menu.layout == LAYOUT_OBJECTIVE)
}

/// Le numéro (hors table) du titre de la confirmation.
const TITLE: usize = 0xFF;
/// Les numéros (hors table) des lignes du texte de l'objectif : celui-ci plus le rang de la
/// ligne.
const OBJECTIVE: usize = 0x100;
/// La première tuile du texte de l'objectif (`TextSlotsSetBaseChar(…, 0xDC)`) et l'écart de ses
/// lignes.
const OBJECTIVE_FIRST_TILE: usize = 0xDC;
const OBJECTIVE_PITCH: u32 = 16;

/// Un rectangle de texte : sa place, sa taille, ses lignes (texte, couleur, hauteur, plume).
struct TextBox {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    lines: Vec<(String, u8, u32, Pen)>,
}

/// Où commence un texte dans sa ligne : calé (à gauche, à droite, au centre), ou à ce x.
#[derive(Clone, Copy)]
enum Pen {
    Align(Align),
    At(i32),
}

/// Les rectangles de texte de la page (`HudPauseMenuBuild`) : la confirmation a son titre
/// (« Quit battle? ») au-dessus de la liste.
fn text_boxes(art: &PauseArt, menu: &PauseMenu) -> Vec<TextBox> {
    // La page de l'objectif (`HudPauseMenuBuild`, mise en page 7) : un seul rectangle,
    // (40 ; 68) de 184 × 64, où le texte s'écrit ligne par ligne.
    if menu.layout == LAYOUT_OBJECTIVE {
        return vec![TextBox {
            x: 0x28,
            y: 0x44,
            width: 0xB8,
            height: 0x40,
            lines: (0..art.objective.lines().count())
                .map(|k| {
                    let text = line_text(art, OBJECTIVE + k).to_owned();
                    (
                        text,
                        INK_TITLE,
                        k as u32 * OBJECTIVE_PITCH,
                        Pen::Align(Align::Left),
                    )
                })
                .collect(),
        }];
    }
    let rows = menu.rows;
    let base = list_base(rows);
    let pitch = if rows == 1 { 12 } else { 12 + 8 };
    let list = |y: i32, width: u32| TextBox {
        x: 0x38,
        y,
        width,
        height: (rows * 24 - 8) as u32,
        lines: menu
            .lines()
            .enumerate()
            .map(|(r, line)| {
                let ink = if r == menu.cursor {
                    INK_CHOSEN
                } else {
                    INK_OTHER
                };
                let text = line_text(art, usize::from(line)).to_owned();
                (text, ink, (r * pitch) as u32, Pen::Align(Align::Left))
            })
            .collect(),
    };
    if menu.layout == LAYOUT_CONFIRM {
        vec![
            TextBox {
                x: 0x38,
                y: base - 4,
                width: 0x90,
                height: 0x10,
                lines: vec![(
                    line_text(art, TITLE).to_owned(),
                    INK_TITLE,
                    0,
                    Pen::Align(Align::Left),
                )],
            },
            list(base + 0x18, 0x90),
        ]
    } else {
        vec![list(base + 4, 0x98)]
    }
}

/// Le texte d'un numéro de ligne (`LINES` de la simulation) dans les textes lus
/// (`0x135` Continue, `0x136` Quit, `0x137` Quit battle?, `0x138` Yes, `0x139` No, `0x13A`
/// View Objective?, `0x13B` et `0x13C` Back to…).
fn line_text(art: &PauseArt, line: usize) -> &str {
    if line >= OBJECTIVE {
        return art.objective.lines().nth(line - OBJECTIVE).unwrap_or("");
    }
    let message = match line {
        0 => 0,
        1 => 1,
        2 => 5,
        3 => 6,
        4 => 7,
        6 => 3,
        7 => 4,
        // Le titre de la confirmation, « Quit battle? » (`0x137`).
        _ => 2,
    };
    art.texts.get(message).map_or("", String::as_str)
}

/// Les sprites qui pavent un rectangle de `width` × `height` (multiples de 8), bande par bande
/// de haut en bas, chacune de gauche à droite avec les plus larges formes de sa hauteur
/// `[CRA][CONFIRMÉ EXP-064]` (152 × 40 : 64, 64, 16, 8 × 32, puis 32, 32, 32, 32, 16, 8 × 8).
fn slates(width: u32, height: u32, first_tile: usize) -> Vec<Slate> {
    let mut out = Vec::new();
    let mut tile = first_tile;
    let mut y = 0;
    while y < height {
        let band = [32, 16, 8]
            .into_iter()
            .find(|&h| h <= height - y)
            .unwrap_or(8);
        let widths: &[u32] = if band == 32 {
            &[64, 32, 16, 8]
        } else {
            &[32, 16, 8]
        };
        let mut x = 0;
        while x < width {
            let w = widths
                .iter()
                .copied()
                .find(|&w| w <= width - x)
                .unwrap_or(8);
            out.push(Slate {
                x,
                y,
                columns: w / 8,
                rows: band / 8,
                tile,
            });
            tile += ((w / 8) * (band / 8)) as usize;
            x += w;
        }
        y += band;
    }
    out
}

/// L'attribut des formes et tailles d'un sprite de `w` × `h` (attribut 0 bits 14-15, attribut
/// 1 bits 14-15).
fn shape(w: u32, h: u32) -> (u16, u16) {
    match (w, h) {
        (8, 8) => (0, 0),
        (16, 16) => (0, 1),
        (32, 32) => (0, 2),
        (64, 64) => (0, 3),
        (16, 8) => (1, 0),
        (32, 8) => (1, 1),
        (32, 16) => (1, 2),
        (64, 32) => (1, 3),
        (8, 16) => (2, 0),
        (8, 32) => (2, 1),
        (16, 32) => (2, 2),
        _ => (2, 3),
    }
}

/// Écrit le texte de la page dans la mémoire des sprites `vram` et rend ses sprites (attributs
/// 0 à 2), dans l'ordre des rectangles (OAM 0 et suivantes).
pub fn write_text(art: &PauseArt, menu: &PauseMenu, vram: &mut [u8]) -> Vec<[u16; 3]> {
    let first_tile = if menu.layout == LAYOUT_OBJECTIVE {
        OBJECTIVE_FIRST_TILE
    } else {
        TEXT_FIRST_TILE
    };
    write_boxes(art, text_boxes(art, menu), first_tile, vram)
}

/// De combien la liste d'un menu à onglets descend sous sa place dans le jeu, pour la barre
/// des onglets sous le titre (plus, et la quatrième ligne touche les aides B et A).
pub const TABBED_SHIFT: i32 = 12;
/// Le nombre de lignes du tableau des onglets (le plus grand du jeu) : leurs places sont
/// celles d'une liste de quatre, même si un onglet en a moins.
const TABBED_ROWS: usize = 4;
/// L'écart entre deux noms d'onglets, en pixels.
const TAB_GAP: i32 = 5;
/// La place des noms d'onglets dans la barre (en pixels depuis son bord gauche), entre les
/// boutons L et R que le menu des réglages dessine à ses bords.
const BAR_ROOM: std::ops::Range<i32> = 16..176;
/// La boîte des lignes d'un menu à onglets : son bord gauche, sa largeur (les valeurs sont
/// alignées sur son bord droit), l'écart entre deux lignes.
const TABBED_LIST_X: i32 = 0x38;
const TABBED_LIST_WIDTH: i32 = 0x98;
const TABBED_PITCH: i32 = 12 + 8;

/// Où [`write_tabbed`] écrit la valeur `value` de sa ligne n° `r` : ses bords gauche et droit, et
/// le haut de la ligne.
pub fn tabbed_value_at(art: &PauseArt, r: usize, value: &str) -> (i32, i32, i32) {
    let right = TABBED_LIST_X + TABBED_LIST_WIDTH;
    let top = list_base(TABBED_ROWS) + 4 + TABBED_SHIFT + r as i32 * TABBED_PITCH;
    (right - text_width(&art.font, value), right, top)
}

/// La largeur d'un texte écrit en avance proportionnelle.
fn text_width(font: &hadron_formats::Font, text: &str) -> i32 {
    text.chars()
        .map(|c| {
            let w = font.width(font.index(c as u16));
            (i32::from(w.left) + i32::from(w.glyph) + 1).max(0)
        })
        .sum()
}

/// Écrit un menu à onglets à nous dans le tableau à quatre lignes du jeu (le menu des réglages
/// du PC, Phase 13) et rend ses sprites, comme [`write_text`] :
/// - sous le titre, la barre des onglets `tabs` : les noms au milieu, celui de `tab` dans la
///   couleur de la ligne choisie, les autres dans celle des autres lignes (les boutons L et R
///   sont dessinés à part, [`crate::settings_menu`]) ;
/// - la liste `rows` (au plus quatre lignes : texte calé à gauche, valeur calée à droite), à
///   la place d'une liste de quatre du jeu descendue de [`TABBED_SHIFT`] ; `cursor` la ligne
///   choisie.
pub fn write_tabbed(
    art: &PauseArt,
    tabs: &[&str],
    tab: usize,
    rows: &[(&str, &str)],
    cursor: usize,
    vram: &mut [u8],
) -> Vec<[u16; 3]> {
    let mut lines = Vec::new();
    for (r, (label, value)) in rows.iter().enumerate() {
        let ink = if r == cursor { INK_CHOSEN } else { INK_OTHER };
        let y = r as u32 * TABBED_PITCH as u32;
        lines.push(((*label).to_owned(), ink, y, Pen::Align(Align::Left)));
        lines.push(((*value).to_owned(), ink, y, Pen::Align(Align::Right)));
    }
    let list = TextBox {
        x: TABBED_LIST_X,
        y: list_base(TABBED_ROWS) + 4 + TABBED_SHIFT,
        width: TABBED_LIST_WIDTH as u32,
        height: (TABBED_ROWS * 24 - 8) as u32,
        lines,
    };
    // La barre : toute la largeur du dedans du tableau (colonnes 4 à 27 de sa carte), sous le
    // titre.
    let width: i32 = 0xC0;
    let font = &art.font;
    let widths: Vec<i32> = tabs.iter().map(|t| text_width(font, t)).collect();
    let total = widths.iter().sum::<i32>() + TAB_GAP * (tabs.len() as i32 - 1);
    // Les débuts des noms, collés les uns aux autres (à décaler de `shift`).
    let starts: Vec<i32> = (widths.iter())
        .scan(0, |x, w| {
            let start = *x;
            *x += w + TAB_GAP;
            Some(start)
        })
        .collect();
    let fits = total <= BAR_ROOM.end - BAR_ROOM.start;
    let shift = if fits {
        (width - total) / 2
    } else {
        // Trop long (une langue d'Europe, 13.4) : la barre défile pour montrer l'onglet choisi,
        // et seuls les noms entiers entre les boutons L et R se montrent.
        let end = starts[tab] + widths[tab];
        BAR_ROOM.start.min(BAR_ROOM.end - end)
    };
    let mut bar = Vec::new();
    for (k, name) in tabs.iter().enumerate() {
        let x = starts[k] + shift;
        if !fits && (x < BAR_ROOM.start || x + widths[k] > BAR_ROOM.end) {
            continue;
        }
        let ink = if k == tab { INK_CHOSEN } else { INK_OTHER };
        bar.push(((*name).to_owned(), ink, 0, Pen::At(x)));
    }
    let bar = TextBox {
        x: 0x20,
        y: 0x2F,
        width: width as u32,
        height: 16,
        lines: bar,
    };
    write_boxes(art, vec![list, bar], TEXT_FIRST_TILE, vram)
}

/// Les cellules d'un menu à onglets ([`write_tabbed`]) : celles du tableau à quatre lignes du
/// jeu (mise en page 3), la barre et les marques descendues de [`TABBED_SHIFT`], une marque
/// par ligne de l'onglet (`rows`).
pub fn tabbed_cells(
    art: &PauseArt,
    rows: usize,
    cursor: usize,
    time: u32,
) -> Vec<(usize, i32, i32)> {
    let list_y = list_base(TABBED_ROWS) + 4 + TABBED_SHIFT;
    // La hauteur des aides de la mise en page 3 (`HudPauseMenu`).
    let hint_y = 0x9E - 2;
    let cell = |object: usize| animated_cell(&art.animations, object, time);
    let mut out = Vec::new();
    let mut push = |object: usize, x: i32, y: i32| {
        if let Some(c) = cell(object) {
            out.push((c, x, y));
        }
    };
    push(0, 0x80, cursor as i32 * 0x14 + list_y + 7);
    push(1, 0x8C, hint_y);
    push(2, 0xC6, hint_y);
    for k in 0..rows.min(TABBED_ROWS) {
        if k != cursor {
            push(3 + k, 0x30, k as i32 * 0x14 + list_y + 6);
        }
    }
    out
}

/// Écrit les rectangles `boxes` à partir de la tuile `tile` et rend leurs sprites.
fn write_boxes(
    art: &PauseArt,
    boxes: Vec<TextBox>,
    mut tile: usize,
    vram: &mut [u8],
) -> Vec<[u16; 3]> {
    let mut entries = Vec::new();
    for b in boxes {
        let slates = slates(b.width, b.height, tile);
        // Le rectangle suivant commence une tuile plus loin que la fin de celui-ci (relevé : le
        // titre de la confirmation finit à 353, la liste part de 355 ; un seul cas mesuré).
        tile = slates
            .last()
            .map_or(tile, |s| s.tile + (s.columns * s.rows) as usize + 1);
        let canvas = Canvas {
            width: b.width,
            height: b.height,
            slates: &slates,
            ink: INK_CHOSEN,
            unit: TOP_TILE_UNIT,
        };
        canvas.clear(vram);
        for (text, ink, y, pen) in &b.lines {
            let canvas = Canvas {
                ink: *ink,
                ..canvas
            };
            match *pen {
                Pen::Align(align) => {
                    canvas.draw_line(vram, &art.font, text, Pitch::Proportional, align, *y)
                }
                Pen::At(x) => canvas.draw_at(vram, &art.font, text, Pitch::Proportional, x, *y),
            }
        }
        for s in &slates {
            let (sh, size) = shape(8 * s.columns, 8 * s.rows);
            let x = (b.x + s.x as i32) as u16 & 0x1FF;
            let y = (b.y + s.y as i32) as u16 & 0xFF;
            entries.push([
                y | (sh << 14),
                x | (size << 14),
                s.tile as u16 | (TEXT_PALETTE << 12),
            ]);
        }
    }
    entries
}

/// Les cellules du menu (`HudPauseMenu`), dans l'ordre de ses sept objets : barre, aide B,
/// aide A, quatre marques ; `(cellule de cell2, x, y)`. `time` : le compteur de boucle du tour
/// (l'image des animations).
pub fn cells(art: &PauseArt, menu: &PauseMenu, time: u32) -> Vec<(usize, i32, i32)> {
    let rows = menu.rows;
    let base = list_base(rows);
    let list_y = if menu.layout == LAYOUT_CONFIRM {
        base + 0x18
    } else {
        base + 4
    };
    // La hauteur des aides : selon la mise en page (table locale de `HudPauseMenu`).
    let hint_y = match [2, 2, 1, 0, 2, 2, 1, 1][usize::from(menu.layout.min(7))] {
        0 => 0x9E,
        1 => 0x96,
        _ => 0x86,
    } - 2;
    let cell = |object: usize| animated_cell(&art.animations, object, time);
    let mut out = Vec::new();
    let mut push = |object: usize, x: i32, y: i32| {
        if let Some(c) = cell(object) {
            out.push((c, x, y));
        }
    };
    if menu.layout == LAYOUT_OBJECTIVE {
        push(1, 0xC6, hint_y);
        return out;
    }
    push(0, 0x80, menu.cursor as i32 * 0x14 + list_y + 7);
    push(1, if rows < 2 { 0xC6 } else { 0x8C }, hint_y);
    if rows >= 2 {
        push(2, 0xC6, hint_y);
    }
    for k in 0..4 {
        if k != menu.cursor && k < rows {
            push(3 + k, 0x30, k as i32 * 0x14 + list_y + 6);
        }
    }
    out
}

/// Le décalage des tuiles des cellules du menu dans l'OAM (`H + 0x378 >> 5`).
pub const CELL_TILE_OFFSET: u16 = (PAUSE_TILES_AT >> 5) as u16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_line_list_is_paved_like_the_game() {
        let s = slates(152, 40, 318);
        let shapes: Vec<_> = s
            .iter()
            .map(|s| (s.x, s.y, 8 * s.columns, 8 * s.rows, s.tile))
            .collect();
        assert_eq!(
            shapes,
            [
                (0, 0, 64, 32, 318),
                (64, 0, 64, 32, 350),
                (128, 0, 16, 32, 382),
                (144, 0, 8, 32, 390),
                (0, 32, 32, 8, 394),
                (32, 32, 32, 8, 398),
                (64, 32, 32, 8, 402),
                (96, 32, 32, 8, 406),
                (128, 32, 16, 8, 410),
                (144, 32, 8, 8, 412),
            ]
        );
    }
}
