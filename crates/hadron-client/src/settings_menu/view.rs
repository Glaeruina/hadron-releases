//! Le menu des réglages dessiné en grand (13.2, maquette « système » validée le 2026-12-13) :
//! une toile de [`OVERLAY_WIDTH`] × [`OVERLAY_HEIGHT`] pixels DS posée par-dessus toute la
//! fenêtre, dans le style de l'écran System du jeu : son fond, son icône et son titre (lus dans la
//! ROM), des blocs aux coins coupés, des cartouches bleues pour les noms, des boutons orange pour
//! les choix, les jauges rouges d'Infos combats pour les volumes ; les catégories en onglets en
//! haut, entre L et R.
//!
//! Image : une affiche qu'on repeint à chaque image d'après l'état du menu ; la logique (la croix,
//! L et R, A, B) reste dans [`SettingsMenu::tour`].

use super::{
    Action, FAST_FACTORS, FRAME_RATES, Line, MAX_WINDOW_SCALE, MenuArt, OPENING, RESOLUTIONS, Row,
    SOUND_BACK, SOUND_MOVE, SOUND_TAB, SettingsMenu, TABS, VISIBLE_ROWS, text_width,
};
use crate::enhancements::{Counter, Display, Enhancements, Language, SoundSmoothing, WidePart};
use crate::menu_text::{menu_language, tr};
use crate::screen::{Layout, OVERLAY_HEIGHT, OVERLAY_WIDTH};
use hadron_sim::Buttons;

// Les couleurs de l'écran System, relevées sur ses images (2026-12-13).
const WHITE: [u8; 3] = [251, 251, 251];
const GREY: [u8; 3] = [162, 162, 162];
const DIM: [u8; 3] = [96, 96, 96];
const YELLOW: [u8; 3] = [251, 251, 0];
const CYAN_TITLE: [u8; 3] = [162, 243, 243];
const LIME: [u8; 3] = [211, 251, 130];
const TEAL: [u8; 3] = [0, 227, 178];
const BLOCK: [u8; 3] = [16, 28, 44];
const BLOCK_EDGE: [u8; 3] = [138, 178, 199];
const TAB: [u8; 3] = [24, 40, 60];
/// Le filet à droite du titre d'une partie.
const RULE: [u8; 3] = [62, 92, 112];
const HELP: [u8; 3] = [4, 12, 28];
const HELP_EDGE: [u8; 3] = [97, 121, 154];
const ORANGE: [u8; 3] = [243, 113, 0];
const ORANGE_SHADE: [u8; 3] = [178, 65, 0];
const BROWN: [u8; 3] = [105, 48, 0];
const BROWN_SHADE: [u8; 3] = [89, 32, 0];

// La mise en page (pixels DS de la toile).
/// Les réglages de la catégorie ouverte, sur toute la largeur ; les catégories sont en onglets
/// en haut, à droite du titre (maquette « c », choisie par le développeur le 2026-12-13).
const MAIN_BLOCK: [i32; 4] = [12, 44, 488, 228];
/// La ligne des onglets, alignée à droite sur le bloc.
const TABS_Y: i32 = 14;
const TABS_END: i32 = 500;
/// Un onglet : son nom, plus cette marge ; et l'écart entre deux onglets (serrés : le titre
/// espagnol, « CONFIGURACIÓN », laisse peu de place).
const TAB_PAD: i32 = 10;
const TAB_PAD_LEAST: i32 = 6;
/// Le bord gauche du titre (« SYSTEM » dans la langue du jeu).
const TITLE_X: i32 = 48;
const ICON_X: i32 = 14;
const TAB_GAP: i32 = 3;
/// L'aide : toute la largeur, cinq lignes (la cinquième loin du bord : 13.4, l'allemand).
const HELP_BOX: [i32; 4] = [12, 278, 488, 82];
pub(super) const HELP_LINES: usize = 5;
const FIRST_ROW_Y: i32 = 55;
const ROW_PITCH: i32 = 18;
/// La cartouche du nom d'un réglage, et où commencent ses choix.
const LABEL_X: i32 = 20;
pub(super) const LABEL_WIDTH: i32 = 120;
const VALUES_X: i32 = 146;
const VALUES_END: i32 = 492;

/// Ce qu'une ligne montre à droite de son nom.
enum Shape {
    /// Les choix en boutons (le retenu allumé) ; grisés si la ligne est refusée.
    Choices(Vec<&'static str>, usize, bool),
    /// Une jauge de 10 gélules, et le pour cent.
    Gauge(u8),
    /// Une boîte de liste déroulante (A l'ouvre) ; grisée si refusée.
    List(String, bool),
    /// Une boîte de texte (la touche d'une ligne de KEYS ou PAD).
    Key(String, bool),
    /// Rien : une action (Quit, Reset).
    Action,
}

/// Ce qu'un clic de la souris fait sur un endroit de la toile (13.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Une catégorie (un onglet).
    Tab(usize),
    /// Une ligne (son nom, ou sa place) : la choisit ; une action (Quit, Reset) se lance.
    Row(usize),
    /// Le choix n° `k` de la ligne `i`.
    Choice(usize, usize),
    /// La jauge de la ligne `i`, et sa place sur la toile (`[x, y, largeur, hauteur]`).
    Gauge(usize, [i32; 4]),
    /// La boîte de la ligne `i` (une liste déroulante, une touche) : comme A.
    Open(usize),
    /// La ligne `k` de la liste déroulante ouverte.
    Pick(usize),
    /// Les aides du bas : B (revenir) et A.
    Back,
    Confirm,
}

/// Les endroits cliquables de la toile : rectangle (`[x, y, largeur, hauteur]`), effet ; le
/// dernier posé est au-dessus.
pub type Hits = Vec<([i32; 4], Hit)>;

/// Ce qui est sous le point `(x, y)` de la toile : le plus haut des endroits qui le couvrent.
pub fn hit_at(hits: &Hits, (x, y): (i32, i32)) -> Option<Hit> {
    hits.iter()
        .rev()
        .find(|([rx, ry, w, h], _)| (*rx..rx + w).contains(&x) && (*ry..ry + h).contains(&y))
        .map(|(_, hit)| *hit)
}

/// La toile, ses pixels RGBA ligne par ligne, et ses endroits cliquables.
struct Canvas {
    px: Vec<u8>,
    hits: Hits,
}

impl Canvas {
    const W: i32 = OVERLAY_WIDTH as i32;
    const H: i32 = OVERLAY_HEIGHT as i32;

    fn put(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if (0..Self::W).contains(&x) && (0..Self::H).contains(&y) {
            let at = 4 * (y * Self::W + x) as usize;
            self.px[at..at + 3].copy_from_slice(&c);
        }
    }

    fn get(&self, x: i32, y: i32) -> [u8; 3] {
        let at = 4 * (y * Self::W + x) as usize;
        [self.px[at], self.px[at + 1], self.px[at + 2]]
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, c);
            }
        }
    }

    /// Un cadre d'un pixel, coins coupés, rempli de `fill`.
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, edge: [u8; 3], fill: [u8; 3]) {
        self.rect(x, y, w, h, fill);
        for xx in x + 1..x + w - 1 {
            self.put(xx, y, edge);
            self.put(xx, y + h - 1, edge);
        }
        for yy in y + 1..y + h - 1 {
            self.put(x, yy, edge);
            self.put(x + w - 1, yy, edge);
        }
    }

    /// Un bloc translucide aux coins coupés en biais (en haut à gauche, en bas à droite), comme
    /// ceux de l'écran System : `alpha` sur 255.
    fn panel(
        &mut self,
        [x, y, w, h]: [i32; 4],
        cut: i32,
        fill: [u8; 3],
        alpha: u32,
        edge: [u8; 3],
    ) {
        for yy in 0..h {
            let left = (cut - yy).max(0);
            let right = (cut - (h - 1 - yy)).max(0);
            for xx in left..w - right {
                let (px, py) = (x + xx, y + yy);
                if !(0..Self::W).contains(&px) || !(0..Self::H).contains(&py) {
                    continue;
                }
                let border = xx == left || xx == w - right - 1 || yy == 0 || yy == h - 1;
                let c = if border {
                    edge
                } else {
                    let under = self.get(px, py);
                    let mix = |a: u8, b: u8| {
                        ((u32::from(a) * alpha + u32::from(b) * (255 - alpha)) / 255) as u8
                    };
                    [0, 1, 2].map(|k| mix(fill[k], under[k]))
                };
                self.put(px, py, c);
            }
        }
    }

    /// Un texte dans la police du jeu ; rend sa largeur.
    fn text(&mut self, font: &hadron_formats::Font, s: &str, x: i32, y: i32, ink: [u8; 3]) -> i32 {
        let mut pen = x;
        for c in s.chars() {
            let index = font.index(c as u16);
            let w = font.width(index);
            for gy in 0..u32::from(font.cell_height) {
                for gx in 0..u32::from(font.cell_width) {
                    match font.pixel(index, gx, gy) {
                        0 => {}
                        1 => self.put(pen + i32::from(w.left) + gx as i32, y + gy as i32, ink),
                        _ => self.put(
                            pen + i32::from(w.left) + gx as i32,
                            y + gy as i32,
                            ink.map(|c| c / 3),
                        ),
                    }
                }
            }
            pen += (i32::from(w.left) + i32::from(w.glyph) + 1).max(0);
        }
        pen - x
    }

    /// Le même texte en gras (doublé d'un pixel), comme les boutons et les titres du jeu.
    fn bold(&mut self, font: &hadron_formats::Font, s: &str, x: i32, y: i32, ink: [u8; 3]) {
        self.text(font, s, x, y, ink);
        self.text(font, s, x + 1, y, ink);
    }

    /// Une image rognée (largeur, hauteur, pixels ; alpha 0 : rien) posée en `(x, y)`.
    fn sprite(&mut self, (w, h, px): &(usize, usize, Vec<[u8; 4]>), x: i32, y: i32) {
        for yy in 0..*h {
            for xx in 0..*w {
                let p = px[yy * w + xx];
                if p[3] != 0 {
                    self.put(x + xx as i32, y + yy as i32, [p[0], p[1], p[2]]);
                }
            }
        }
    }

    /// Un petit triangle de 3 × 5 pixels : vers la gauche (`'l'`) ou la droite (`'r'`) ; ou de
    /// 5 × 3 vers le haut (`'u'`) ou le bas.
    fn arrow(&mut self, x: i32, y: i32, dir: char, c: [u8; 3]) {
        for k in 0..5i32 {
            let reach = 2 - (k - 2).abs();
            for d in 0..=reach {
                match dir {
                    'l' => self.put(x + 2 - d, y + k, c),
                    'r' => self.put(x + d, y + k, c),
                    'u' => self.put(x + k, y + 2 - d, c),
                    _ => self.put(x + k, y + d, c),
                }
            }
        }
    }

    /// Le liseré vert du curseur du jeu autour d'un rectangle.
    fn cursor(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for k in -2..w + 2 {
            self.put(x + k, y - 2, LIME);
            self.put(x + k, y + h + 1, LIME);
        }
        for k in -2..h + 2 {
            self.put(x - 2, y + k, LIME);
            self.put(x + w + 1, y + k, LIME);
        }
        for (dx, dy) in [(-2, -2), (w + 1, -2), (-2, h + 1), (w + 1, h + 1)] {
            self.put(x + dx, y + dy, TEAL);
        }
    }
}

/// La largeur de la ligne des onglets dans la langue `lang`, chaque onglet ayant `pad` pixels de
/// marge : la touche L, les onglets, la touche R.
fn tab_bar_width(font: &hadron_formats::Font, lang: Language, pad: i32) -> i32 {
    let tabs: i32 = TABS
        .iter()
        .map(|tab| text_width(font, &title_case(tr(lang, tab.name()))) as i32 + pad + TAB_GAP)
        .sum();
    16 + 4 + tabs + 1 + 16
}

/// L'en-tête : où est le titre, large de `title_width`, où commence la ligne des onglets (calée à
/// droite, jusqu'à [`TABS_END`]) et la marge de ses onglets : [`TAB_PAD`], resserrée seulement si la
/// ligne mordrait sur le titre. Un titre trop long (l'espagnol, « CONFIGURACIÓN », depuis les sept
/// onglets) prend la place de l'icône.
pub(super) fn header_layout(
    font: &hadron_formats::Font,
    lang: Language,
    title_width: i32,
) -> (i32, i32, i32) {
    let fits =
        |title: i32, pad: i32| TABS_END - tab_bar_width(font, lang, pad) >= title + title_width + 4;
    let (title, pad) = [TITLE_X, ICON_X]
        .into_iter()
        .flat_map(|title| (TAB_PAD_LEAST..=TAB_PAD).rev().map(move |pad| (title, pad)))
        .find(|&(title, pad)| fits(title, pad))
        .unwrap_or((ICON_X, TAB_PAD_LEAST));
    (title, TABS_END - tab_bar_width(font, lang, pad), pad)
}

/// Le nombre de lignes de l'aide `text` dans sa boîte.
#[cfg(test)]
pub(super) fn help_lines(font: &hadron_formats::Font, text: &str) -> usize {
    wrap(font, text, HELP_BOX[2] - 16).len()
}

/// Un nom d'onglet écrit comme un nom (« VIDÉO » → « Vidéo ») ; un sigle reste en capitales.
fn title_case(s: &str) -> String {
    if s == "HUD" {
        return s.to_owned();
    }
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_string() + &chars.as_str().to_lowercase()
    })
}

/// Les mots coupés en lignes d'au plus `width` pixels.
fn wrap(font: &hadron_formats::Font, s: &str, width: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().expect("au moins une ligne");
        let candidate = if last.is_empty() {
            word.to_owned()
        } else {
            format!("{last} {word}")
        };
        if text_width(font, &candidate) as i32 > width && !last.is_empty() {
            lines.push(word.to_owned());
        } else {
            *last = candidate;
        }
    }
    lines
}

impl SettingsMenu {
    /// La taille de la toile pendant la loupe de l'ouverture et de la fermeture (0 : fermé,
    /// 1 : grand ouvert).
    pub fn zoom(&self) -> f32 {
        self.counter as f32 / OPENING as f32
    }

    /// La toile du menu (RGBA, [`OVERLAY_WIDTH`] × [`OVERLAY_HEIGHT`]) et ses endroits
    /// cliquables ; `None` fermé.
    pub fn canvas(&self, art: &MenuArt, settings: &Enhancements) -> Option<(Vec<u8>, Hits)> {
        if self.counter == 0 {
            return None;
        }
        let font = &art.pause.font;
        let lang = menu_language(settings);
        let tw = |s: &str| text_width(font, s) as i32;
        let mut c = Canvas {
            px: vec![255; (OVERLAY_WIDTH * OVERLAY_HEIGHT * 4) as usize],
            hits: Vec::new(),
        };
        // Le fond de System, agrandi deux fois ; l'icône et le titre.
        for y in 0..Canvas::H {
            for x in 0..Canvas::W {
                let at = 4 * ((y / 2) * 256 + x / 2) as usize;
                let p = &art.background[at..at + 3];
                c.put(x, y, [p[0], p[1], p[2]]);
            }
        }
        let (title_x, mut x, pad) = header_layout(font, lang, art.title.0 as i32);
        if title_x == TITLE_X {
            c.sprite(&art.icon, ICON_X, 6);
        }
        c.sprite(&art.title, title_x, 9);

        // Les catégories, en onglets entre les touches L et R (cliquables aussi : l'onglet
        // d'avant, celui d'après) ; l'onglet ouvert souligné.
        let n = TABS.len();
        c.hits
            .push(([x, TABS_Y, 15, 15], Hit::Tab((self.tab + n - 1) % n)));
        x += round_key(&mut c, font, x, TABS_Y, "L") + 4;
        for (k, tab) in TABS.iter().enumerate() {
            let name = title_case(tr(lang, tab.name()));
            let w = tw(&name) + pad;
            cartouche(&mut c, font, x, TABS_Y, w, &name, k == self.tab);
            if k == self.tab {
                c.rect(x + 2, TABS_Y + 16, w - 4, 2, YELLOW);
            }
            c.hits.push(([x, TABS_Y, w, 15], Hit::Tab(k)));
            x += w + TAB_GAP;
        }
        x += 1;
        round_key(&mut c, font, x, TABS_Y, "R");
        c.hits
            .push(([x, TABS_Y, 15, 15], Hit::Tab((self.tab + 1) % n)));

        // L'onglet ouvert.
        let tab = TABS[self.tab];
        self.block(
            &mut c,
            font,
            MAIN_BLOCK,
            &tr(lang, tab.name()).to_uppercase(),
        );
        let lines = self.lines(settings);
        let rows = tab.rows();
        let board = tab.lines();
        let end = (self.scroll + VISIBLE_ROWS).min(board.len());
        for (k, line) in board[self.scroll..end].iter().enumerate() {
            let y = FIRST_ROW_Y + k as i32 * ROW_PITCH;
            let i = match *line {
                Line::Row(i) => i,
                // Le titre d'une partie, et son filet jusqu'au bord.
                Line::Title(title) => {
                    let title = tr(lang, title).to_uppercase();
                    c.bold(font, &title, LABEL_X - 2, y + 3, CYAN_TITLE);
                    let x = LABEL_X + tw(&title) + 6;
                    c.rect(x, y + 10, VALUES_END - x, 1, RULE);
                    continue;
                }
            };
            let selected = i == self.cursor;
            // Toute la ligne la choisit ; ses boutons et ses boîtes, posés après, font plus.
            c.hits
                .push(([LABEL_X - 6, y - 1, 484, ROW_PITCH], Hit::Row(i)));
            cartouche(&mut c, font, LABEL_X, y, LABEL_WIDTH, &lines[i].0, selected);
            let shape = self.shape(rows[i], &lines[i].1, settings);
            self.draw_shape(&mut c, font, lang, (i, y), shape, selected);
            // Ce que Widescreen change d'autre, dit d'avance.
            if rows[i] == Row::Widescreen && !settings.hd() {
                let why = tr(lang, "Also sets 3D resolution to x2");
                c.text(font, why, VALUES_END - tw(why), y + 1, YELLOW);
            }
        }
        // Des lignes au-delà : un petit triangle en haut ou en bas du bloc.
        let [bx, by, bw, bh] = MAIN_BLOCK;
        if self.scroll > 0 {
            c.arrow(bx + bw - 8, by + 8, 'u', YELLOW);
        }
        if end < board.len() {
            c.arrow(bx + bw - 8, by + bh - 6, 'd', YELLOW);
        }

        // L'aide, et les touches.
        let (title, text) = self.help_text(settings);
        c.panel(HELP_BOX, 0, HELP, 240, HELP_EDGE);
        let [hx, hy, hw, _] = HELP_BOX;
        c.bold(font, &title.to_uppercase(), hx + 8, hy + 3, CYAN_TITLE);
        for (k, line) in wrap(font, &text, hw - 16)
            .iter()
            .take(HELP_LINES)
            .enumerate()
        {
            c.text(font, line, hx + 8, hy + 16 + k as i32 * 12, WHITE);
        }
        let mut pen = 330;
        for (key, what, hit) in [
            ("B", tr(lang, "Back"), Hit::Back),
            ("A", tr(lang, "Confirm"), Hit::Confirm),
        ] {
            let start = pen;
            pen += round_key(&mut c, font, pen, 365, key) + 1;
            pen += 2 + c.text(font, what, pen + 2, 366, YELLOW);
            c.hits.push(([start, 363, pen - start, 18], hit));
            pen += 10;
        }

        // La liste déroulante ouverte, par-dessus sa ligne.
        if let Some((cursor, scroll)) = self.picking {
            let row = rows[self.cursor];
            let choices: Vec<_> = (self.choices(row).iter())
                .map(|(a, b)| (tr(lang, a).to_owned(), b.clone()))
                .collect();
            let shown = (choices.len() - scroll).min(8);
            let k = (self.cursor_line() - self.scroll) as i32;
            let width = choices
                .iter()
                .map(|(a, b)| tw(a) + tw(b) + 24)
                .max()
                .unwrap_or(0)
                .max(140);
            let height = shown as i32 * 16 + 8;
            let top = (FIRST_ROW_Y + (k + 1) * ROW_PITCH).min(by + bh - height);
            let panel = [VALUES_X, top, width, height];
            c.panel(panel, 4, BLOCK, 250, BLOCK_EDGE);
            for (j, (a, b)) in choices.iter().enumerate().skip(scroll).take(shown) {
                let y = top + 4 + (j - scroll) as i32 * 16;
                let on = j == cursor;
                if on {
                    c.rect(VALUES_X + 2, y - 1, width - 4, 15, ORANGE);
                    c.rect(VALUES_X + 2, y + 12, width - 4, 2, ORANGE_SHADE);
                }
                let ink = if on { WHITE } else { GREY };
                c.hits
                    .push(([VALUES_X + 2, y - 1, width - 4, 16], Hit::Pick(j)));
                c.text(font, a, VALUES_X + 8, y, ink);
                c.text(font, b, VALUES_X + width - 8 - tw(b), y, ink);
            }
            if scroll > 0 {
                c.arrow(VALUES_X + width - 10, top - 4, 'd', YELLOW);
            }
            if scroll + shown < choices.len() {
                c.arrow(VALUES_X + width - 10, top + height + 1, 'd', YELLOW);
            }
        }
        Some((c.px, c.hits))
    }

    /// Un bloc de l'écran System, avec son titre en onglet en haut à droite.
    fn block(&self, c: &mut Canvas, font: &hadron_formats::Font, rect: [i32; 4], title: &str) {
        c.panel(rect, 8, BLOCK, 225, BLOCK_EDGE);
        let [x, y, w, _] = rect;
        let width = text_width(font, title) as i32 + 16;
        c.panel(
            [x + w - width - 6, y - 7, width, 13],
            5,
            TAB,
            255,
            BLOCK_EDGE,
        );
        c.bold(font, title, x + w - width + 2, y - 6, CYAN_TITLE);
    }

    /// Ce que la ligne `row` montre à droite de son nom (`value` : sa valeur telle que la ligne
    /// l'écrit, pour les boîtes).
    fn shape(&self, row: Row, value: &str, settings: &Enhancements) -> Shape {
        let on_off = |on: bool| Shape::Choices(vec!["On", "Off"], usize::from(!on), false);
        let choices = |names: Vec<&'static str>, k: usize| Shape::Choices(names, k, false);
        match row {
            Row::Autosave => choices(
                super::AUTOSAVE_NAMES.to_vec(),
                super::autosave_choice(settings),
            ),
            Row::SkipIntro => on_off(settings.skip_intro),
            Row::QuickStart => on_off(settings.quick_start),
            Row::Halburn | Row::Woman => {
                let on = if row == Row::Halburn {
                    settings.europe_halburn
                } else {
                    settings.europe_woman
                };
                Shape::Choices(
                    vec!["On", "Off"],
                    usize::from(!on),
                    settings.europe.is_none(),
                )
            }
            Row::Swap => on_off(settings.swap_screens),
            Row::AutoSwap => on_off(settings.auto_swap),
            Row::Vsync => on_off(settings.vsync),
            Row::Smoothing => choices(
                SoundSmoothing::ALL.iter().map(|s| s.name()).collect(),
                settings.sound_smoothing as usize,
            ),
            Row::Antialiasing => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.antialiasing),
                !settings.hd(),
            ),
            Row::SmoothTextures => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.smooth_textures),
                !settings.hd(),
            ),
            Row::DetailedRobos => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.detailed_robos),
                !settings.hd(),
            ),
            Row::Widescreen => {
                Shape::Choices(vec!["On", "Off"], usize::from(!settings.wide()), false)
            }
            Row::Hud => Shape::Choices(
                crate::hud_wide::HudStyle::ALL
                    .iter()
                    .map(|h| h.name())
                    .collect(),
                (crate::hud_wide::HudStyle::ALL.iter())
                    .position(|&h| h == settings.hud)
                    .unwrap_or(0),
                !settings.wide_in(WidePart::Battles),
            ),
            Row::HudOpacity => Shape::Gauge(settings.hud_opacity),
            Row::MapHud => Shape::Choices(
                crate::map_hud::MapHud::ALL
                    .iter()
                    .map(|h| h.name())
                    .collect(),
                (crate::map_hud::MapHud::ALL.iter())
                    .position(|&h| h == settings.map_hud)
                    .unwrap_or(0),
                !settings.wide_in(WidePart::Map),
            ),
            Row::MapEdges => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.map_edges),
                !settings.wide_in(WidePart::Map),
            ),
            Row::ClassBadges => Shape::Choices(
                vec!["Game", "Redrawn"],
                usize::from(!settings.class_badges_game),
                !settings.wide_in(WidePart::Map),
            ),
            Row::GainNotice => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.gain_notice),
                !settings.wide_in(WidePart::Map),
            ),
            Row::MapHudRobo => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.map_hud_robo),
                !settings.wide_in(WidePart::Map),
            ),
            Row::WideIn(part) => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.wide_in(part)),
                !settings.wide(),
            ),
            Row::HudHidden => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.hud_hidden),
                !settings.wide_in(WidePart::Battles),
            ),
            Row::SurviveRobo | Row::SurviveScore => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!if row == Row::SurviveRobo {
                    settings.survive_robo
                } else {
                    settings.survive_score
                }),
                !super::survive_rows_apply(settings),
            ),
            Row::LabelSize => Shape::Choices(
                vec!["100%", "90%", "80%", "70%", "60%"],
                (super::HUD_SIZES.iter())
                    .position(|&p| p == settings.label_size)
                    .unwrap_or(0),
                !settings.wide_in(WidePart::Battles),
            ),
            Row::HudSize => Shape::Choices(
                vec!["100%", "90%", "80%", "70%", "60%"],
                (super::HUD_SIZES.iter())
                    .position(|&p| p == settings.hud_size)
                    .unwrap_or(0),
                !super::hud_items_apply(settings),
            ),
            Row::CameraPull => choices(
                vec!["100%", "110%", "125%", "150%"],
                (super::CAMERA_PULLS.iter())
                    .position(|&p| p == settings.camera_pull)
                    .unwrap_or(0),
            ),
            Row::HudItem(k) => Shape::Choices(
                vec!["On", "Off"],
                usize::from(!settings.hud_items.get(crate::hud_wide::Item::ALL[k])),
                !super::hud_items_apply(settings),
            ),
            Row::FastForward => choices(
                vec!["x2", "x4", "x8"],
                FAST_FACTORS
                    .iter()
                    .position(|&f| f == settings.fast_forward)
                    .unwrap_or(0),
            ),
            Row::Rumble => choices(
                vec!["Off", "Low", "Medium", "High"],
                if settings.rumble {
                    usize::from(settings.rumble_strength.clamp(1, 3))
                } else {
                    0
                },
            ),
            Row::StylusSpeed => choices(
                vec!["Slow", "Normal", "Fast", "Very fast", "Max"],
                usize::from(settings.stylus_speed.clamp(1, 5) - 1),
            ),
            Row::Screens => choices(
                vec!["Stacked", "Side by side", "Large + small", "Single"],
                match settings.screens {
                    Layout::Stacked => 0,
                    Layout::SideBySide => 1,
                    Layout::LargeSmall => 2,
                    Layout::TopOnly => 3,
                },
            ),
            Row::Scale => choices(vec!["Pixel perfect", "Fit"], usize::from(settings.stretch)),
            Row::Display => choices(
                vec!["Windowed", "Borderless", "Fullscreen"],
                match settings.display {
                    Display::Windowed => 0,
                    Display::Borderless => 1,
                    Display::Fullscreen => 2,
                },
            ),
            Row::WindowSize => Shape::Choices(
                vec!["Auto", "x1", "x2", "x3", "x4", "x5"],
                usize::from(settings.window_scale.min(MAX_WINDOW_SCALE)),
                settings.display != Display::Windowed,
            ),
            Row::Resolution => choices(
                vec!["DS", "x2", "x3", "x4", "x5", "x6"],
                RESOLUTIONS
                    .iter()
                    .position(|&r| r == settings.resolution)
                    .unwrap_or(0),
            ),
            Row::FrameRate => {
                const NAMES: [&str; 10] = [
                    "30",
                    "60",
                    "90",
                    "120",
                    "144",
                    "165",
                    "170",
                    "200",
                    "240",
                    "Unlimited",
                ];
                // En qualité DS, 30 et 60 seuls ; la cadence en vigueur.
                let n = if settings.hd() { NAMES.len() } else { 2 };
                let k = match settings.rate() {
                    None => 0,
                    Some(_) if !settings.hd() => 1,
                    Some(_) => FRAME_RATES
                        .iter()
                        .position(|&r| r == settings.frame_rate)
                        .unwrap_or(0),
                };
                choices(NAMES[..n].to_vec(), k)
            }
            Row::FpsCounter => choices(
                vec!["Off", "FPS", "ms", "FPS+ms"],
                match settings.fps_counter {
                    Counter::Off => 0,
                    Counter::Fps => 1,
                    Counter::Ms => 2,
                    Counter::Both => 3,
                },
            ),
            Row::Volume => Shape::Gauge(settings.volume),
            Row::Music => Shape::Gauge(settings.music_volume),
            Row::Effects => Shape::Gauge(settings.effects_volume),
            Row::Language => Shape::List(value.to_owned(), settings.europe.is_none()),
            Row::AudioDevice => Shape::List(value.to_owned(), self.audio_devices.is_empty()),
            Row::FullscreenMode => Shape::List(
                value.to_owned(),
                settings.display != Display::Fullscreen || self.video_modes.is_empty(),
            ),
            Row::Bind(k) => Shape::Key(value.to_owned(), self.waiting == Some(k)),
            Row::Quit | Row::ResetKeys => Shape::Action,
        }
    }

    /// Pour les juges : le nombre de choix en boutons de `row`, et le choix allumé.
    #[cfg(test)]
    pub(super) fn choice_count(&self, row: Row, settings: &Enhancements) -> usize {
        match self.shape(row, "", settings) {
            Shape::Choices(names, ..) => names.len(),
            _ => 0,
        }
    }

    #[cfg(test)]
    pub(super) fn chosen(&self, row: Row, settings: &Enhancements) -> Option<usize> {
        match self.shape(row, "", settings) {
            Shape::Choices(_, chosen, false) => Some(chosen),
            _ => None,
        }
    }

    /// Dessine la forme `shape` de la ligne dont le haut est `y`.
    fn draw_shape(
        &self,
        c: &mut Canvas,
        font: &hadron_formats::Font,
        lang: Language,
        (i, y): (usize, i32),
        shape: Shape,
        selected: bool,
    ) {
        let tw = |s: &str| text_width(font, s) as i32;
        match shape {
            Shape::Choices(names, chosen, off) => {
                let names: Vec<&str> = names.iter().map(|n| tr(lang, n)).collect();
                let width: i32 = names.iter().map(|n| tw(n) + 9 + 3).sum::<i32>() - 3;
                if width <= VALUES_END - VALUES_X {
                    let mut x = VALUES_X;
                    for (k, name) in names.iter().enumerate() {
                        let w = orange(c, font, x, y, name, k == chosen && !off, off);
                        c.hits.push(([x, y, w, 15], Hit::Choice(i, k)));
                        if selected && k == chosen && !off {
                            c.cursor(x, y, w, 15);
                        }
                        x += w + 3;
                    }
                } else {
                    // Trop de choix pour la ligne : le retenu entre deux flèches, et sa place.
                    let w = orange(c, font, VALUES_X + 8, y, names[chosen], true, false);
                    // Les flèches : le choix d'avant, celui d'après (en boucle).
                    let n = names.len();
                    let before = Hit::Choice(i, (chosen + n - 1) % n);
                    c.hits.push(([VALUES_X - 2, y, 10, 15], before));
                    c.hits.push((
                        [VALUES_X + 9 + w, y, 10, 15],
                        Hit::Choice(i, (chosen + 1) % n),
                    ));
                    if selected {
                        c.cursor(VALUES_X + 8, y, w, 15);
                    }
                    c.arrow(VALUES_X + 1, y + 5, 'l', YELLOW);
                    c.arrow(VALUES_X + 13 + w, y + 5, 'r', YELLOW);
                    let place = format!("{}/{}", chosen + 1, names.len());
                    c.text(font, &place, VALUES_X + 22 + w, y + 1, GREY);
                }
            }
            Shape::Gauge(percent) => {
                let filled = i32::from(percent.min(100)) / 10;
                for k in 0..10 {
                    let x = VALUES_X + k * 13;
                    if k < filled {
                        c.rect(x, y + 1, 10, 13, [195, 0, 40]);
                        c.rect(x + 1, y + 2, 3, 11, [251, 121, 146]);
                        c.rect(x + 4, y + 2, 4, 11, [227, 0, 48]);
                        c.rect(x + 8, y + 2, 1, 11, [154, 0, 32]);
                    } else {
                        c.frame(x, y + 1, 10, 13, [70, 40, 52], [30, 20, 30]);
                    }
                }
                if selected {
                    c.cursor(VALUES_X, y + 1, 10 * 13 - 3, 13);
                }
                let rect = [VALUES_X, y, 10 * 13 - 3, 15];
                c.hits.push((rect, Hit::Gauge(i, rect)));
                let text = format!("{percent}%");
                c.bold(
                    font,
                    &text,
                    VALUES_END - 4 - tw(&text),
                    y + 1,
                    if selected { WHITE } else { GREY },
                );
            }
            Shape::List(value, off) => {
                let w = (tw(&value) + 22).max(120);
                c.frame(VALUES_X, y, w, 15, HELP_EDGE, HELP);
                c.hits.push(([VALUES_X, y, w, 15], Hit::Open(i)));
                let ink = if off { DIM } else { WHITE };
                c.text(font, &value, VALUES_X + 5, y + 1, ink);
                c.arrow(
                    VALUES_X + w - 10,
                    y + 6,
                    'd',
                    if off { DIM } else { YELLOW },
                );
                if selected && !off {
                    c.cursor(VALUES_X, y, w, 15);
                }
            }
            Shape::Key(value, waiting) => {
                c.frame(VALUES_X, y, 150, 15, HELP_EDGE, HELP);
                c.hits.push(([VALUES_X, y, 150, 15], Hit::Open(i)));
                c.text(
                    font,
                    &value,
                    VALUES_X + 5,
                    y + 1,
                    if waiting { YELLOW } else { WHITE },
                );
                if selected {
                    c.cursor(VALUES_X, y, 150, 15);
                }
            }
            Shape::Action => {}
        }
    }
}

/// La cartouche d'un nom : bleu pétrole, plus claire sur la ligne choisie.
fn cartouche(
    c: &mut Canvas,
    font: &hadron_formats::Font,
    x: i32,
    y: i32,
    w: i32,
    s: &str,
    on: bool,
) {
    let (fill, edge, ink) = if on {
        ([36, 110, 146], [129, 210, 240], WHITE)
    } else {
        ([24, 73, 97], [56, 112, 140], GREY)
    };
    c.frame(x, y, w, 15, edge, fill);
    c.text(
        font,
        s,
        x + w / 2 - text_width(font, s) as i32 / 2,
        y + 1,
        ink,
    );
}

/// Un bouton orange (le choix retenu) ou brun ; rend sa largeur.
fn orange(
    c: &mut Canvas,
    font: &hadron_formats::Font,
    x: i32,
    y: i32,
    s: &str,
    chosen: bool,
    off: bool,
) -> i32 {
    let w = text_width(font, s) as i32 + 9;
    let (fill, shade, ink) = if chosen {
        (ORANGE, ORANGE_SHADE, WHITE)
    } else {
        (BROWN, BROWN_SHADE, if off { DIM } else { [130, 130, 130] })
    };
    c.rect(x, y, w, 15, fill);
    c.rect(x, y + 13, w, 2, shade);
    c.bold(font, s, x + 4, y + 1, ink);
    w
}

/// Une touche ronde grise, sa lettre au milieu ; rend sa largeur.
fn round_key(c: &mut Canvas, font: &hadron_formats::Font, x: i32, y: i32, k: &str) -> i32 {
    for yy in 0..15 {
        for xx in 0..15 {
            let d = (xx - 7) * (xx - 7) + (yy - 7) * (yy - 7);
            if d <= 52 {
                c.put(
                    x + xx,
                    y + yy,
                    if d >= 38 {
                        [89, 97, 113]
                    } else {
                        [184, 190, 200]
                    },
                );
            }
        }
    }
    c.text(
        font,
        k,
        x + 8 - text_width(font, k) as i32 / 2,
        y + 1,
        [40, 44, 56],
    );
    16
}

/// Un réglage cliqué, changé au prochain tour du menu (là où il rend ses actions).
#[derive(Clone, Copy, Debug)]
pub(super) enum Pending {
    /// Le choix n° `k` de la ligne `i`.
    Choose(usize, usize),
    /// Le volume de la ligne `i`, en pour cent.
    Volume(usize, u8),
}

impl SettingsMenu {
    /// Le pointeur de la souris passe sur `hit` : la ligne sous lui devient la ligne choisie (son
    /// aide se montre) ; dans une liste ouverte, la ligne de la liste.
    pub fn hover(&mut self, hit: Option<Hit>) {
        if self.counter < OPENING || self.waiting.is_some() {
            return;
        }
        match (self.picking, hit) {
            (Some((_, scroll)), Some(Hit::Pick(k))) => self.picking = Some((k, scroll)),
            (None, Some(Hit::Row(i) | Hit::Choice(i, _) | Hit::Gauge(i, _) | Hit::Open(i))) => {
                self.cursor = i;
            }
            _ => {}
        }
    }

    /// Un clic gauche en `at` (pixels de la toile) sur `hit`.
    pub fn click(&mut self, hit: Option<Hit>, at: (i32, i32)) {
        if !self.open || self.counter < OPENING || self.waiting.is_some() {
            return;
        }
        // Une liste ouverte : une de ses lignes la prend ; ailleurs, elle se referme.
        if let Some((_, scroll)) = self.picking {
            if let Some(Hit::Pick(k)) = hit {
                self.picking = Some((k, scroll));
                self.inject(Buttons::A);
            } else {
                self.inject(Buttons::B);
            }
            return;
        }
        let rows = TABS[self.tab].rows();
        match hit {
            Some(Hit::Tab(k)) if k != self.tab => {
                (self.tab, self.cursor, self.scroll) = (k, 0, 0);
                self.sounds.push(SOUND_TAB);
            }
            Some(Hit::Row(i)) => {
                self.cursor = i;
                // Une action se lance d'un clic sur sa ligne.
                if matches!(rows[i], Row::Quit | Row::ResetKeys) {
                    self.inject(Buttons::A);
                }
            }
            Some(Hit::Open(i)) => {
                self.cursor = i;
                self.inject(Buttons::A);
            }
            Some(Hit::Choice(i, k)) => self.pending = Some(Pending::Choose(i, k)),
            Some(Hit::Gauge(i, [x, _, w, _])) => {
                let tenths = ((at.0 - x) * 10 + w / 2) / w.max(1);
                self.pending = Some(Pending::Volume(i, (tenths.clamp(0, 10) * 10) as u8));
            }
            Some(Hit::Back) => self.inject(Buttons::B),
            Some(Hit::Confirm) => self.inject(Buttons::A),
            _ => {}
        }
    }

    /// `b` compté comme appuyé au prochain tour (la souris ; l'appui d'une manette arrivé entre
    /// deux tours).
    pub fn inject(&mut self, b: Buttons) {
        self.injected = self.injected | b;
    }

    /// La molette : une ligne vers le haut (`up`) ou le bas.
    pub fn wheel(&mut self, up: bool) {
        self.inject(if up { Buttons::UP } else { Buttons::DOWN });
    }

    /// Le clic droit : comme B.
    pub fn back(&mut self) {
        self.inject(Buttons::B);
    }

    /// Change le réglage cliqué (un tour du menu, [`SettingsMenu::tour`]).
    pub(super) fn apply(&mut self, pending: Pending, settings: &mut Enhancements) -> Action {
        let rows = TABS[self.tab].rows();
        let (i, changed) = match pending {
            Pending::Choose(i, k) => (i, choose(rows[i], k, settings)),
            Pending::Volume(i, percent) => {
                let volume = match rows[i] {
                    Row::Volume => &mut settings.volume,
                    Row::Music => &mut settings.music_volume,
                    Row::HudOpacity => &mut settings.hud_opacity,
                    _ => &mut settings.effects_volume,
                };
                *volume = percent;
                (i, true)
            }
        };
        self.cursor = i;
        self.sounds
            .push(if changed { SOUND_MOVE } else { SOUND_BACK });
        if changed {
            Action::Changed
        } else {
            Action::Nothing
        }
    }
}

/// Le choix n° `k` de la ligne `row`, dans l'ordre où [`SettingsMenu::shape`] les montre ; rend
/// faux si la ligne le refuse (grisée).
fn choose(row: Row, k: usize, settings: &mut Enhancements) -> bool {
    let on = k == 0;
    match row {
        Row::Autosave => super::set_autosave(settings, k),
        Row::SkipIntro => settings.skip_intro = on,
        Row::QuickStart => settings.quick_start = on,
        Row::Halburn if settings.europe.is_some() => settings.europe_halburn = on,
        Row::Woman if settings.europe.is_some() => settings.europe_woman = on,
        Row::Swap => settings.swap_screens = on,
        Row::AutoSwap => settings.auto_swap = on,
        Row::Vsync => settings.vsync = on,
        Row::Smoothing => settings.sound_smoothing = SoundSmoothing::ALL[k],
        Row::Antialiasing if settings.hd() => settings.antialiasing = on,
        Row::SmoothTextures if settings.hd() => settings.smooth_textures = on,
        Row::DetailedRobos if settings.hd() => settings.detailed_robos = on,
        Row::Widescreen => super::set_widescreen(settings, on),
        Row::CameraPull => settings.camera_pull = super::CAMERA_PULLS[k.min(3)],
        Row::Hud if settings.wide_in(WidePart::Battles) => {
            settings.hud = crate::hud_wide::HudStyle::ALL[k.min(3)];
        }
        Row::MapHud if settings.wide_in(WidePart::Map) => {
            settings.map_hud = crate::map_hud::MapHud::ALL[k.min(1)];
        }
        Row::MapEdges if settings.wide_in(WidePart::Map) => settings.map_edges = on,
        Row::ClassBadges if settings.wide_in(WidePart::Map) => settings.class_badges_game = on,
        Row::GainNotice if settings.wide_in(WidePart::Map) => settings.gain_notice = on,
        Row::MapHudRobo if settings.wide_in(WidePart::Map) => settings.map_hud_robo = on,
        Row::WideIn(part) if settings.wide() => super::show_wide(settings, part, on),
        Row::HudHidden if settings.wide_in(WidePart::Battles) => settings.hud_hidden = on,
        Row::SurviveRobo if super::survive_rows_apply(settings) => settings.survive_robo = on,
        Row::SurviveScore if super::survive_rows_apply(settings) => settings.survive_score = on,
        Row::LabelSize if settings.wide_in(WidePart::Battles) => {
            settings.label_size = super::HUD_SIZES[k.min(4)];
        }
        Row::HudSize if super::hud_items_apply(settings) => {
            settings.hud_size = super::HUD_SIZES[k.min(4)];
        }
        Row::HudItem(i) if super::hud_items_apply(settings) => {
            *settings.hud_items.get_mut(crate::hud_wide::Item::ALL[i]) = on;
        }
        Row::FastForward => settings.fast_forward = FAST_FACTORS[k.min(FAST_FACTORS.len() - 1)],
        Row::Rumble => {
            settings.rumble = k > 0;
            if k > 0 {
                settings.rumble_strength = k as u8;
            }
        }
        Row::StylusSpeed => settings.stylus_speed = k as u8 + 1,
        Row::Screens => {
            settings.screens = [
                Layout::Stacked,
                Layout::SideBySide,
                Layout::LargeSmall,
                Layout::TopOnly,
            ][k];
        }
        Row::Scale => settings.stretch = k == 1,
        Row::Display => {
            settings.display = [Display::Windowed, Display::Borderless, Display::Fullscreen][k];
        }
        Row::WindowSize if settings.display == Display::Windowed => settings.window_scale = k as u8,
        Row::Resolution => settings.resolution = RESOLUTIONS[k],
        Row::FrameRate => settings.frame_rate = FRAME_RATES[k],
        Row::FpsCounter => {
            settings.fps_counter = [Counter::Off, Counter::Fps, Counter::Ms, Counter::Both][k];
        }
        _ => return false,
    }
    true
}
