//! L'écran des rangs et l'annonce du gain d'étoiles (13.6, amélioration PC ; maquettes
//! `out/maquettes/rangs/rangs.html`, choix du développeur du 2026-12-17).
//!
//! Image : sur la carte de l'histoire en 16:9, L ouvre un tableau posé sur la carte assombrie :
//! à gauche l'échelle des 16 rangs et les étoiles qu'il faut pour chacun, à droite le rang du
//! joueur, ses 9 niveaux comptés en étoiles, ce qui manque pour le niveau et pour le rang
//! suivants. Après un combat, une petite boîte descend du haut : les étoiles gagnées, le rang, le
//! niveau, une barre qui se remplit.
//!
//! Le dessin reprend les images du jeu (les boîtes de la fiche du bas, sa plaque « CLASS », les
//! insignes et l'étoile des icônes du texte), ou, au choix du joueur, nos insignes redessinés
//! ([`crate::map_hud`]). Rien de tout cela n'existe sur la DS : la fiche du bas garde ses insignes.

use hadron_assets::CommanderPanelArt;

use crate::enhancements::Language;
use crate::hud_wide::{Canvas, Color, HudArt, Paint, text_width};
use crate::map_hud::Badge;

/// L'image de la carte au large, en pixels DS.
const W: f32 = 342.0;
const H: f32 = 192.0;

/// Une image RGBA (opacité non prémultipliée, 0 ou 255).
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub rgba: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

impl Picture {
    /// La part `[x, y, largeur, hauteur]` de l'image.
    fn crop(&self, [x, y, w, h]: [usize; 4]) -> Picture {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            rgba.extend_from_slice(&self.rgba[4 * (row * self.w + x)..][..4 * w]);
        }
        Picture { rgba, w, h }
    }

    /// Recadrée sur ses pixels opaques (vide : elle-même).
    fn trimmed(&self) -> Picture {
        let lit = |x: usize, y: usize| self.rgba[4 * (y * self.w + x) + 3] != 0;
        let xs: Vec<usize> = (0..self.w)
            .filter(|&x| (0..self.h).any(|y| lit(x, y)))
            .collect();
        let ys: Vec<usize> = (0..self.h)
            .filter(|&y| (0..self.w).any(|x| lit(x, y)))
            .collect();
        match (xs.first(), xs.last(), ys.first(), ys.last()) {
            (Some(&x0), Some(&x1), Some(&y0), Some(&y1)) => {
                self.crop([x0, y0, x1 - x0 + 1, y1 - y0 + 1])
            }
            _ => self.clone(),
        }
    }

    /// Chaque pixel opaque changé par `f` (les couleurs ; l'opacité gardée).
    fn recolored(&self, f: impl Fn([u8; 3]) -> [u8; 3]) -> Picture {
        let mut out = self.clone();
        for p in out.rgba.as_chunks_mut::<4>().0 {
            let [r, g, b] = f([p[0], p[1], p[2]]);
            (p[0], p[1], p[2]) = (r, g, b);
        }
        out
    }
}

/// Une couleur de la DS (BGR555) en RGBA opaque.
fn bgr(c: u16) -> [u8; 4] {
    let v = |s: u16| (((c >> s) & 31) << 3) as u8;
    [v(0), v(5), v(10), 255]
}

/// Un fond de la fiche du bas en RGBA, 256 × 192 : la carte `map` (32 × 32 cases de 2 octets :
/// n° de tuile sur 10 bits, retournements horizontal et vertical), les tuiles de 8 × 8 en 256
/// couleurs (un octet par pixel, depuis la base des tuiles), les couleurs de la fiche ; la couleur
/// 0 transparente.
pub fn panel_layer(panel: &CommanderPanelArt, map: &[u8]) -> Picture {
    let (w, h) = (256, 192);
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let at = 2 * ((y / 8) * 32 + x / 8);
            let Some(&[lo, hi]) = map.get(at..at + 2).and_then(|s| s.as_array()) else {
                continue;
            };
            let entry = u16::from_le_bytes([lo, hi]);
            let tile = usize::from(entry & 0x3FF);
            let px = if entry & 0x400 != 0 { 7 - x % 8 } else { x % 8 };
            let py = if entry & 0x800 != 0 { 7 - y % 8 } else { y % 8 };
            let index = panel
                .bg_tiles
                .get(tile * 64 + py * 8 + px)
                .copied()
                .unwrap_or(0);
            if index == 0 {
                continue;
            }
            if let Some(&c) = panel.bg_palette.get(usize::from(index)) {
                rgba[4 * (y * w + x)..][..4].copy_from_slice(&bgr(c));
            }
        }
    }
    Picture { rgba, w, h }
}

/// Les icônes en ligne n° `first` à `first + count − 1` (16 × 16, 16 couleurs, 4 tuiles de 8 × 8 :
/// haut gauche, haut droite, bas gauche, bas droite) côte à côte, aux couleurs `palette` (la
/// couleur 0 transparente).
fn icons(panel: &CommanderPanelArt, first: usize, count: usize, palette: &[u16; 16]) -> Picture {
    let (w, h) = (16 * count, 16);
    let mut rgba = vec![0u8; w * h * 4];
    for k in 0..count {
        let Some(icon) = panel.icons.get((first + k) * 128..(first + k + 1) * 128) else {
            continue;
        };
        for y in 0..16 {
            for x in 0..16 {
                let b = icon[((y / 8) * 2 + x / 8) * 32 + (y % 8) * 4 + (x % 8) / 2];
                let v = if x % 2 == 0 { b & 0xF } else { b >> 4 };
                if v != 0 {
                    rgba[4 * (y * w + 16 * k + x)..][..4]
                        .copy_from_slice(&bgr(palette[usize::from(v)]));
                }
            }
        }
    }
    Picture { rgba, w, h }
}

/// La plaque « CLASS » de la fiche du bas (« CLASSE » avec la ROM Europe), sur le fond BG3, au-
/// dessus de la boîte du rang, posée sur le cadre turquoise de la fiche.
const PLATE_AREA: [usize; 4] = [135, 70, 112, 10];

/// Un pixel du cadre turquoise de la fiche (clair, vert et bleu forts) : ni le bleu de la plaque,
/// ni ses lettres jaunes, ni son trait sombre.
fn is_frame([r, g, b]: [u8; 3]) -> bool {
    g >= 130 && b >= 130 && r < 160
}

/// Les images du jeu que l'écran des rangs reprend, tirées de la fiche du joueur.
#[derive(Clone, Debug)]
pub struct RankArt {
    /// La plaque « CLASS », sans le turquoise du cadre autour et entre ses rayures.
    pub plate: Picture,
    /// L'insigne de chaque rang, tel que la fiche le montre (le nom écrit dans sa pastille), sa
    /// silhouette (un rang pas encore atteint), et le nôtre (le nom découpé, [`crate::map_hud`]).
    pub badges: Vec<Picture>,
    shadows: Vec<Picture>,
    drawn: Vec<Option<Badge>>,
    /// L'étoile des icônes du texte (`0B 03`), et éteinte.
    pub star: Picture,
    star_off: Picture,
}

impl RankArt {
    pub fn new(panel: &CommanderPanelArt) -> Self {
        let mut plate = panel_layer(panel, &panel.bg3_map).crop(PLATE_AREA);
        for p in plate.rgba.as_chunks_mut::<4>().0 {
            if is_frame([p[0], p[1], p[2]]) {
                p.fill(0);
            }
        }
        let badges: Vec<Picture> = (0..16)
            .map(|class| {
                let count = if class == 15 { 6 } else { 4 };
                let palette = panel.class_palettes.get(class).copied().unwrap_or([0; 16]);
                icons(panel, 4 * class + 4, count, &palette).trimmed()
            })
            .collect();
        let shadows = badges
            .iter()
            .map(|b| b.recolored(|_| [20, 28, 44]))
            .collect();
        let drawn = (0..16)
            .map(|class| crate::map_hud::badge(panel, class))
            .collect();
        let star = icons(panel, 3, 1, &panel.text_palettes[1]).trimmed();
        let gray = |[r, g, b]: [u8; 3]| (u16::from(r) * 3 + u16::from(g) * 6 + u16::from(b)) / 10;
        let star_off = star.recolored(|c| [(gray(c) * 2 / 5) as u8; 3]);
        Self {
            plate: plate.trimmed(),
            badges,
            shadows,
            drawn,
            star,
            star_off,
        }
    }
}

/// Où en est le joueur pour `stars` étoiles, d'après la table des rangs (`ExpToClassLevel` :
/// 16 rangs de 9 niveaux, les étoiles de chaque niveau).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub stars: i32,
    pub class: usize,
    /// 1 à 9 (1 au dernier rang, qui n'a pas de niveau).
    pub level: u8,
    /// Le dernier rang (le plafond de 9 999 étoiles y tombe) : plus rien à gagner.
    pub max: bool,
    /// La part faite du niveau en cours et du rang en cours (0 à 1).
    pub level_part: f32,
    pub class_part: f32,
    /// Les étoiles qui manquent pour le niveau suivant et pour le rang suivant.
    pub to_level: i32,
    pub to_class: i32,
}

/// Les étoiles qu'il faut pour entrer dans chaque rang (la somme des niveaux d'avant).
pub fn class_starts(thresholds: &[[i32; 9]; 16]) -> [i32; 16] {
    let mut total = 0;
    std::array::from_fn(|c| {
        let start = total;
        total += thresholds[c].iter().sum::<i32>();
        start
    })
}

pub fn progress(stars: i32, thresholds: &[[i32; 9]; 16]) -> Progress {
    let starts = class_starts(thresholds);
    let (class, level) = hadron_sim::adventure::class_level(stars, thresholds).unwrap_or((15, 1));
    let max = class == 15;
    let level_start = starts[class]
        + thresholds[class][..usize::from(level) - 1]
            .iter()
            .sum::<i32>();
    let step = thresholds[class][usize::from(level) - 1].max(1);
    let class_size = thresholds[class].iter().sum::<i32>().max(1);
    let part = |done: i32, of: i32| (done as f32 / of as f32).clamp(0.0, 1.0);
    Progress {
        stars,
        class,
        level,
        max,
        level_part: if max {
            1.0
        } else {
            part(stars - level_start, step)
        },
        class_part: if max {
            1.0
        } else {
            part(stars - starts[class], class_size)
        },
        to_level: if max { 0 } else { level_start + step - stars },
        to_class: if max { 0 } else { starts[class + 1] - stars },
    }
}

/// L'écran des rangs ou l'annonce du gain, pour le HUD d'un tour ([`crate::map_hud`]).
#[derive(Clone, Debug)]
pub struct RankValues {
    pub art: std::sync::Arc<RankArt>,
    pub thresholds: [[i32; 9]; 16],
    pub stars: i32,
    /// Les insignes du jeu (réglage `class_badges_game`), sinon les nôtres.
    pub game_badges: bool,
    pub language: Language,
    /// Le mot du niveau dans la langue de la ROM (« Lv », « Niv. »…, `msg_system` 0x21).
    pub level_word: String,
    /// L'écran ouvert (0 à 1 : il apparaît en fondu), le premier rang montré en haut de la liste
    /// (compté depuis le dernier : 0, le dernier rang en haut).
    pub screen: f32,
    pub first: usize,
    /// Le rang sous le curseur de la liste (haut et bas le déplacent).
    pub cursor: usize,
    /// L'annonce en cours : les étoiles d'avant, d'après, et les secondes depuis son début.
    pub gain: Option<(i32, i32, f32)>,
}

/// La durée de l'annonce du gain, en secondes (elle descend, compte, attend, remonte).
pub const GAIN_SECONDS: f32 = 3.8;
/// Les lignes de la liste des rangs, et le premier rang montré au plus bas de la liste.
pub const ROWS: usize = 8;
pub const LAST_FIRST: usize = 16 - ROWS;

/// Le premier rang montré pour que la ligne du rang `class` soit la quatrième de la liste.
pub fn first_for(class: usize) -> usize {
    (15usize.saturating_sub(class))
        .saturating_sub(3)
        .min(LAST_FIRST)
}

/// Le premier rang montré après un pas du curseur sur le rang `cursor` : la liste ne défile que
/// si sa ligne sortait (comme les listes du jeu).
pub fn follow(first: usize, cursor: usize) -> usize {
    let row = 15 - cursor.min(15);
    if row < first {
        row
    } else if row >= first + ROWS {
        row + 1 - ROWS
    } else {
        first
    }
}

const fn rgb(c: u32) -> Color {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        1.0,
    ]
}
fn faint(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}
const INK: Color = rgb(0xffffff);
const EDGE: Color = rgb(0x0b1220);
const YELLOW: Color = rgb(0xf8d818);
const GOLDEN: Color = rgb(0xffe9a0);
const DIM: Color = rgb(0x6c7890);
const LIME: Color = rgb(0xc8f070);
const PLATE: Color = rgb(0x2c5c80);

/// Le peintre de l'écran des rangs et de l'annonce, sur la feuille du HUD de la carte.
pub(crate) struct RankPainter<'a> {
    pub cv: &'a mut Canvas,
    pub hud: &'a HudArt,
    pub v: &'a RankValues,
    /// Le moment, en secondes (les clignotements).
    pub t: f32,
}

impl RankPainter<'_> {
    fn tr(&self, english: &'static str) -> &'static str {
        crate::menu_text::tr(self.v.language, english)
    }

    fn width(&self, s: &str, k: f32) -> f32 {
        text_width(&self.hud.font, s) * k
    }

    /// Un texte dans la police du jeu, à la taille `k` (1, 0,75 ou 0,5 : des pixels entiers).
    fn text(&mut self, s: &str, (x, y): (f32, f32), k: f32, ink: Color, a: f32) {
        let (x, y) = (x.round(), y.round());
        let edge = Some(faint(EDGE, a));
        if k == 1.0 {
            self.cv.text(&self.hud.font, s, x, y, faint(ink, a), edge);
        } else {
            self.cv
                .text_scaled(&self.hud.font, s, (x, y, k), faint(ink, a), edge);
        }
    }

    /// Une image du jeu à l'échelle `k`, à l'opacité `a` ; rend sa largeur.
    fn picture(&mut self, p: &Picture, (x, y): (f32, f32), k: f32, a: f32) -> f32 {
        let (w, h) = (p.w as f32 * k, p.h as f32 * k);
        self.cv
            .pixels(&p.rgba, p.w, [x.round(), y.round(), w, h], a);
        w
    }

    /// L'insigne du rang `class` à l'échelle `k` (16 pixels de haut à 1) ; un rang pas encore
    /// atteint : sa silhouette et « ??? ». Rend sa largeur.
    fn badge(&mut self, class: usize, (x, y): (f32, f32), k: f32, a: f32) -> f32 {
        let art = self.v.art.clone();
        if class > progress(self.v.stars, &self.v.thresholds).class {
            let w = self.picture(&art.shadows[class], (x, y), k, 0.85 * a);
            let q = "???";
            let tk = if k >= 1.0 { 1.0 } else { 0.75 };
            let (tw, th) = (self.width(q, tk), 12.0 * tk);
            let h = art.shadows[class].h as f32 * k;
            self.text(
                q,
                (x + (w - tw) / 2.0, y + (h - th) / 2.0),
                tk,
                rgb(0x9aa6b8),
                a,
            );
            return w;
        }
        if self.v.game_badges {
            return self.picture(&art.badges[class], (x, y), k, a);
        }
        match &art.drawn[class] {
            Some(b) => {
                let h = 16.0 * k;
                crate::map_hud::paint_badge(self.cv, self.hud, (b, class), self.t, (x, y), h, a)
            }
            None => 0.0,
        }
    }

    /// Une boîte de la fiche : dégradé du noir au bleu nuit, angles droits, bord sombre en haut à
    /// gauche, clair en bas à droite.
    fn panel_box(&mut self, [x, y, w, h]: [f32; 4], a: f32) {
        let stops = [
            (0.0, faint(rgb(0x000000), 0.92 * a)),
            (0.35, faint(rgb(0x0e1430), 0.92 * a)),
            (1.0, faint(rgb(0x223060), 0.92 * a)),
        ];
        self.cv.rect(x, y, w, h, &Paint::Grad(y, y + h, &stops));
        let dark = Paint::Solid(faint(rgb(0x1c3a56), a));
        let light = Paint::Solid(faint(rgb(0xd8e4ec), a));
        self.cv.rect(x, y, w, 1.0, &dark);
        self.cv.rect(x, y, 1.0, h, &dark);
        self.cv.rect(x, y + h - 1.0, w, 1.0, &light);
        self.cv.rect(x + w - 1.0, y, 1.0, h, &light);
    }

    /// Une plaque à la façon de celles de la fiche (barre bleue, lettres jaunes, rayures), pour
    /// les mots que le jeu n'a pas.
    fn plate(&mut self, label: &str, (x, y): (f32, f32), a: f32) {
        let (k, h) = (0.75, 9.0);
        let w = self.width(label, k) + 8.0;
        let bar = Paint::Solid(faint(PLATE, a));
        self.cv.fill(
            &[(x, y), (x + w, y), (x + w + 4.0, y + h), (x, y + h)],
            &bar,
        );
        self.cv
            .rect(x, y, w, 1.0, &Paint::Solid(faint(rgb(0x4682a8), a)));
        for i in 0..5 {
            let sx = x + w + 6.0 + 6.0 * i as f32;
            self.cv.fill(
                &[
                    (sx, y + 3.0),
                    (sx + 3.0, y + 3.0),
                    (sx + 6.0, y + h),
                    (sx + 3.0, y + h),
                ],
                &bar,
            );
        }
        self.text(label, (x + 3.0, y), k, YELLOW, a);
    }

    /// Une barre droite : or sur bleu nuit, bord clair.
    fn bar(&mut self, [x, y, w, h]: [f32; 4], part: f32, a: f32) {
        self.cv
            .rect(x, y, w, h, &Paint::Solid(faint(rgb(0x060a18), a)));
        let fw = (w * part.clamp(0.0, 1.0)).round();
        if fw > 0.0 {
            let stops = [
                (0.0, faint(rgb(0xfff0a0), a)),
                (0.5, faint(rgb(0xf8c020), a)),
                (1.0, faint(rgb(0xc87800), a)),
            ];
            self.cv.rect(x, y, fw, h, &Paint::Grad(y, y + h, &stops));
        }
        let edge = [
            (x - 0.5, y - 0.5),
            (x + w + 0.5, y - 0.5),
            (x + w + 0.5, y + h + 0.5),
            (x - 0.5, y + h + 0.5),
        ];
        self.cv.stroke(&edge, 0.5, faint(rgb(0x8aa0b4), a));
    }

    /// « ★×7 » comme sur la fiche, fini en `right` ; rend sa largeur.
    fn star_times(&mut self, n: i32, (right, y): (f32, f32), a: f32) -> f32 {
        let s = format!("×{n}");
        let star = self.v.art.star.clone();
        let w = star.w as f32 + 1.0 + self.width(&s, 1.0);
        let x = right - w;
        self.picture(&star, (x, y), 1.0, a);
        self.text(&s, (x + star.w as f32 + 1.0, y + 1.0), 1.0, INK, a);
        w
    }

    /// Les 9 niveaux du rang en étoiles du jeu : gagnées en couleur, celle du niveau en cours en
    /// fondu, de presque rien à l'étoile pleine et retour (avis du développeur : le clignotement
    /// d'avant se voyait à peine), les autres éteintes.
    fn level_stars(&mut self, p: &Progress, (x, y): (f32, f32), a: f32) {
        let art = self.v.art.clone();
        for i in 0..9u8 {
            let sx = x + 16.0 * f32::from(i);
            let done = p.max || i + 1 < p.level;
            let current = !p.max && i + 1 == p.level;
            if done {
                self.picture(&art.star, (sx, y), 1.0, a);
                continue;
            }
            if current {
                // Un aller-retour toutes les 1,6 s, en douceur (un cosinus).
                let wave = 0.5 - 0.5 * (self.t * std::f32::consts::TAU / 1.6).cos();
                self.picture(&art.star, (sx, y), 1.0, (0.06 + 0.94 * wave) * a);
            } else {
                self.picture(&art.star_off, (sx, y), 1.0, a);
            }
        }
    }

    /// L'écran des rangs, à l'opacité `a` (son fondu).
    pub fn screen(&mut self, a: f32) {
        let p = progress(self.v.stars, &self.v.thresholds);
        let starts = class_starts(&self.v.thresholds);
        // La carte assombrie.
        self.cv
            .rect(0.0, 0.0, W, H, &Paint::Solid(faint(rgb(0x040814), 0.6 * a)));
        // La liste : la plaque CLASS du jeu, 8 lignes, la ligne du rang du joueur comme une ligne
        // choisie des listes du jeu (cadre vert clair ; sans le repère rouge, avis du développeur).
        let (lx, top, lw) = (8.0, 8.0, 162.0);
        let plate = self.v.art.plate.clone();
        self.picture(&plate, (lx, top), 1.0, a);
        let (ly, row_h) = (top + 10.0, 18.0);
        let lh = ROWS as f32 * row_h + 4.0;
        self.panel_box([lx, ly, lw, lh], a);
        let first = self.v.first.min(LAST_FIRST);
        for i in 0..ROWS {
            let class = 15 - (first + i);
            let y = ly + 2.0 + row_h * i as f32;
            // La ligne du rang du joueur : un fond bleu-vert ; celle du curseur : le cadre vert clair
            // des lignes choisies des listes du jeu, sur un fond plus clair.
            if class == p.class || class == self.v.cursor {
                let fill = if class == self.v.cursor {
                    0x1c5a66
                } else {
                    0x103642
                };
                self.cv.rect(
                    lx + 3.0,
                    y,
                    lw - 6.0,
                    row_h - 1.0,
                    &Paint::Solid(faint(rgb(fill), 0.9 * a)),
                );
            }
            if class == self.v.cursor {
                let edge = [
                    (lx + 3.5, y + 0.5),
                    (lx + lw - 3.5, y + 0.5),
                    (lx + lw - 3.5, y + row_h - 1.5),
                    (lx + 3.5, y + row_h - 1.5),
                ];
                self.cv.stroke(&edge, 1.0, faint(LIME, a));
            }
            self.badge(class, (lx + 14.0, y + 2.5), 0.75, a);
            let s = starts[class].to_string();
            let ink = if class <= p.class { GOLDEN } else { DIM };
            let right = lx + lw - 8.0;
            let tw = self.width(&s, 0.75);
            self.text(&s, (right - tw, y + 4.0), 0.75, ink, a);
            let star = self.v.art.star.clone();
            self.picture(&star, (right - tw - 9.0, y + 4.5), 0.75, a);
        }
        // Les flèches de défilement, dans la marge gauche de la liste.
        let arrow = Paint::Solid(faint(LIME, a));
        if first > 0 {
            self.cv.fill(
                &[
                    (lx + 4.0, ly + 7.0),
                    (lx + 12.0, ly + 7.0),
                    (lx + 8.0, ly + 3.0),
                ],
                &arrow,
            );
        }
        if first < LAST_FIRST {
            let b = ly + lh;
            self.cv.fill(
                &[
                    (lx + 4.0, b - 7.0),
                    (lx + 12.0, b - 7.0),
                    (lx + 8.0, b - 3.0),
                ],
                &arrow,
            );
        }
        // À droite : le rang du joueur et ses 9 niveaux.
        let (rx, rw) = (178.0, W - 8.0 - 178.0);
        let xr = rx + rw - 6.0;
        let mut y = ly;
        self.panel_box([rx, y, rw, 44.0], a);
        self.badge(p.class, (rx + 5.0, y + 4.0), 1.0, a);
        let lv = if p.max {
            self.tr("MAX").to_string()
        } else {
            format!("{}{}", self.v.level_word, p.level)
        };
        let lw2 = self.width(&lv, 1.0);
        self.text(&lv, (xr - lw2, y + 4.0), 1.0, INK, a);
        let stars_w = 16.0 * 9.0 - 4.0;
        self.level_stars(&p, (rx + ((rw - stars_w) / 2.0).round(), y + 26.0), a);
        y += 48.0;
        // Le niveau suivant.
        self.plate(self.tr("NEXT LV"), (rx, y), a);
        y += 10.0;
        self.panel_box([rx, y, rw, 22.0], a);
        if p.max {
            let m = self.tr("MAX");
            let mw = self.width(m, 1.0);
            self.text(m, (xr - mw, y + 3.0), 1.0, GOLDEN, a);
        } else {
            self.star_times(p.to_level, (xr, y + 2.0), a);
        }
        self.bar([rx + 5.0, y + 16.0, rw - 10.0, 3.0], p.level_part, a);
        y += 26.0;
        // Le rang suivant.
        self.plate(self.tr("NEXT CLASS"), (rx, y), a);
        y += 10.0;
        self.panel_box([rx, y, rw, 34.0], a);
        if p.max {
            let m = self.tr("MAX");
            let mw = self.width(m, 1.0);
            self.text(m, (xr - mw, y + 3.0), 1.0, GOLDEN, a);
        } else {
            self.badge(p.class + 1, (rx + 5.0, y + 4.0), 0.75, a);
            self.star_times(p.to_class, (xr, y + 3.0), a);
            self.bar([rx + 5.0, y + 27.0, rw - 10.0, 3.0], p.class_part, a);
        }
        // « B Back » comme les aides de nos autres écrans (`garage_hud`) : la touche sur un
        // capuchon clair aux coins coupés, l'action à côté.
        let back = self.tr("Back");
        let bw = self.width(back, 0.75);
        // (11 × 11 et la lettre aux 3/4 : à 9 et à 1/2, le B se lisait comme un 0.)
        let cap_w = 11.0;
        let (bx, by) = (W - 10.0 - bw - cap_w - 3.0, H - 16.0);
        let cap = crate::garage_hud::cut(bx, by, cap_w, cap_w, 2.5);
        self.cv
            .fill(&cap, &Paint::Solid(faint(rgb(0xe6fafa), 0.92 * a)));
        let kw = self.width("B", 0.75) - 0.75;
        // La lettre sans contour : sombre sur le capuchon clair (avec un contour sombre, une tache).
        let ink = faint(rgb(0x10233a), a);
        let at = ((bx + (cap_w - kw) / 2.0).round(), (by + 1.5).round(), 0.75);
        self.cv.text_scaled(&self.hud.font, "B", at, ink, None);
        self.text(back, (bx + cap_w + 3.0, by + 2.0), 0.75, INK, a);
    }

    /// L'annonce du gain : une boîte de la fiche de 132 × 24 qui descend du haut, les étoiles qui
    /// comptent, le rang, le niveau (qui saute en jaune à chaque passage), une barre qui se remplit
    /// et repart à zéro à chaque niveau, « LEVEL UP! » qui monte dessous.
    pub fn gain(&mut self, (from, to, t): (i32, i32, f32)) {
        let thresholds = self.v.thresholds;
        let shown = |t: f32| {
            let c = ((t - 0.4) / 1.4).clamp(0.0, 1.0);
            from + ((to - from) as f32 * (1.0 - (1.0 - c).powi(3))).floor() as i32
        };
        let now = shown(t);
        let p = progress(now, &thresholds);
        // Le dernier passage de niveau (ou de rang) avant `t`, retrouvé au 1/60 s.
        let mut passed = None;
        let mut before = progress(from, &thresholds);
        let mut s = 1.0 / 60.0;
        while s <= t {
            let q = progress(shown(s), &thresholds);
            if (q.class, q.level) != (before.class, before.level) {
                passed = Some(s);
            }
            before = q;
            s += 1.0 / 60.0;
        }
        let ease = |v: f32| 1.0 - (1.0 - v.clamp(0.0, 1.0)).powi(3);
        let slide = 1.0 - ease(t / 0.25) + ((t - (GAIN_SECONDS - 0.25)) / 0.25).clamp(0.0, 1.0);
        let (w, h) = (132.0, 24.0);
        let (x, y) = (((W - w) / 2.0).round(), (4.0 - slide * 32.0).round());
        if y + h < 0.0 {
            return;
        }
        self.panel_box([x, y, w, h], 1.0);
        let star = self.v.art.star.clone();
        self.picture(&star, (x + 4.0, y + 6.0), 1.0, 1.0);
        self.text(
            &format!("+{}", now - from),
            (x + 18.0, y + 6.0),
            1.0,
            rgb(0xffe27a),
            1.0,
        );
        self.cv
            .rect(x + 45.0, y + 3.0, 1.0, h - 6.0, &Paint::Solid(PLATE));
        // Le rang atteint pendant le gain n'est plus caché.
        let shown_values = RankValues {
            stars: now,
            ..self.v.clone()
        };
        let mut inner = RankPainter {
            cv: &mut *self.cv,
            hud: self.hud,
            v: &shown_values,
            t: self.t,
        };
        inner.badge(p.class, (x + 49.0, y + 3.0), 0.5, 1.0);
        let since = passed.map(|s| t - s);
        let flash = since.filter(|&d| d < 0.4);
        let lv = if p.max {
            self.tr("MAX").to_string()
        } else {
            format!("{}{}", self.v.level_word, p.level)
        };
        let lw = self.width(&lv, 0.75);
        let jump = flash.map_or(0.0, |d| (2.0 * (1.0 - d / 0.4)).round());
        let ink = if flash.is_some() { YELLOW } else { INK };
        self.text(&lv, (x + w - 5.0 - lw, y + 3.0 - jump), 0.75, ink, 1.0);
        let bar = [x + 49.0, y + 16.0, w - 54.0, 3.0];
        self.bar(bar, p.level_part, 1.0);
        if let Some(d) = flash {
            let [bx, by, bw, bh] = bar;
            self.cv.rect(
                bx,
                by,
                bw,
                bh,
                &Paint::Solid(faint(INK, 0.8 * (1.0 - d / 0.4))),
            );
        }
        if let Some(d) = since.filter(|&d| d < 1.0) {
            let up = self.tr("LEVEL UP!");
            let uw = self.width(up, 0.75);
            let a = ((1.0 - d) * 2.0).clamp(0.0, 1.0);
            let uy = (y + h + 3.0 - d * 4.0).round();
            self.text(up, (((W - uw) / 2.0).round(), uy), 0.75, YELLOW, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La table du jeu (ARM9 `0x020B9090`) : chaque niveau d'un rang coûte le même nombre
    /// d'étoiles, le dernier rang 9 999.
    fn table() -> [[i32; 9]; 16] {
        let steps = [
            8, 13, 20, 28, 37, 46, 55, 64, 73, 82, 91, 100, 112, 128, 254, 9999,
        ];
        std::array::from_fn(|c| [steps[c]; 9])
    }

    #[test]
    fn the_progress_counts_what_is_left() {
        let t = table();
        // La partie du développeur : Novice Lv7, 49 étoiles (niveau 7 de 48 à 55).
        let p = progress(49, &t);
        assert_eq!((p.class, p.level, p.max), (0, 7, false));
        assert_eq!((p.to_level, p.to_class), (7, 23));
        assert!((p.level_part - 1.0 / 8.0).abs() < 1e-6);
        // Un niveau tout juste atteint ; le premier pas du rang suivant.
        assert_eq!(progress(56, &t).level, 8);
        let p = progress(72, &t);
        assert_eq!((p.class, p.level, p.level_part), (1, 1, 0.0));
        // Le dernier niveau du rang 14, puis le plafond : le dernier rang.
        let p = progress(9998, &t);
        assert_eq!((p.class, p.level, p.to_level, p.to_class), (14, 9, 1, 1));
        let p = progress(9999, &t);
        assert!(p.max && p.class == 15 && p.to_level == 0);
        assert_eq!(class_starts(&t)[15], 9999);
    }

    #[test]
    fn the_list_follows_the_cursor() {
        // Tout en haut (le dernier rang) ; au milieu, rien ne bouge ; en sortant par le bas.
        assert_eq!(follow(4, 15), 0);
        assert_eq!(follow(4, 8), 4);
        assert_eq!(follow(4, 3), 5);
        assert_eq!(follow(LAST_FIRST, 0), LAST_FIRST);
    }

    #[test]
    fn the_list_opens_on_the_players_class() {
        assert_eq!(first_for(0), LAST_FIRST);
        assert_eq!(first_for(15), 0);
        // Le rang 8 (Baronet) : quatrième ligne (15 − 8 − 3 = 4 rangs au-dessus de la liste).
        assert_eq!(first_for(8), 4);
    }
}
