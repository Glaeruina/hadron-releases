//! Le HUD de la carte au large (13.5, amélioration PC ; maquettes `out/maquettes/carte/carte.html`,
//! choix du développeur du 2026-12-14) : ce que la fiche de l'écran du bas montre (nom, rang,
//! niveau, étoiles, argent, Fusion pure, Robo) redessiné par-dessus la carte, qui se joue alors
//! sur l'écran du haut seul.
//!
//! Deux dispositions ([`MapHud`]), que Y montre et cache : le liseré du haut (au choix, une
//! fenêtre où descend le Robo) et le dégradé du bas (au choix, le Robo dans un petit cadre). Le dessin est le nôtre (une
//! invention du PC) : formes lissées à la finesse de la haute définition ; la police, le nom
//! des rangs (découpé des insignes du jeu, dans chaque langue) et le Robo viennent du jeu.
//!
//! Image : on recopie la fiche sur une feuille transparente posée sur la carte, comme le HUD du
//! combat ([`crate::hud_wide`]), dont on reprend la feuille et l'envoi.

use hadron_assets::CommanderPanelArt;
use serde::{Deserialize, Serialize};

use crate::hud_wide::{Canvas, Color, HudArt, HudFrame, Paint};

/// L'image de la carte au large, en pixels DS.
const W: f32 = 342.0;
const H: f32 = 192.0;
/// Les tours du jeu par seconde : les animations du HUD comptent en secondes.
const TOURS_PER_SECOND: f32 = 29.9;

/// Où la carte au large montre les informations du joueur (réglage `map_hud`). La carte elle-même se
/// met en 16:9 ou aux deux écrans de la DS dans l'onglet 16:9 seul
/// ([`crate::enhancements::WidePart::Map`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapHud {
    /// Le liseré du haut, montré et caché par Y ; avec `map_hud_robo`, la fenêtre du Robo aussi.
    Top,
    /// Le dégradé du bas, montré et caché par Y ; avec `map_hud_robo`, le Robo dans un petit
    /// cadre. (`ds`, l'ancien troisième choix, retiré le 2026-12-21 : se lit comme celui-ci.)
    #[default]
    #[serde(alias = "ds")]
    Bottom,
}

impl MapHud {
    /// Toutes, dans l'ordre du menu.
    pub const ALL: [MapHud; 2] = [MapHud::Top, MapHud::Bottom];

    /// Son nom dans le menu (en anglais ; traduit par `menu_text`).
    pub fn name(self) -> &'static str {
        match self {
            MapHud::Top => "Top",
            MapHud::Bottom => "Bottom",
        }
    }
}

/// Le nom d'un rang, découpé de son insigne dans la police du jeu (les icônes `4 × rang + 4`) :
/// les pixels de l'encre (couleur 1 ; pour le dernier rang, aussi le dégradé d'or, 12 à 14) et
/// leur contour (les couleurs 6 et 15 qui les touchent) ; et les couleurs claire et sombre de
/// l'insigne, pour le nôtre.
#[derive(Clone, Debug)]
pub struct Badge {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Option<Color>>,
    pub light: Color,
    pub dark: Color,
    /// La couleur du corps de l'insigne du jeu : la plus fréquente de sa pastille, hors des
    /// lettres et de leur contour (celle d'un cadre clair aux rangs 12 à 14 n'y gagne pas).
    pub body: Color,
}

/// Une couleur BGR555 en RGB (opaque).
fn bgr(c: u16) -> Color {
    let v = |s: u16| f32::from(((c >> s) & 31) << 3) / 255.0;
    [v(0), v(5), v(10), 1.0]
}

/// Le nom du rang `class` (0 à 15) découpé des icônes de la fiche `panel` ([`Badge`]).
pub fn badge(panel: &CommanderPanelArt, class: usize) -> Option<Badge> {
    let palette = panel.class_palettes.get(class)?;
    let first = 4 * class + 4;
    let count = if class == 15 { 6 } else { 4 };
    let (w, h) = (16 * count, 16);
    // Les numéros de couleur, icône par icône (4 tuiles de 8 × 8 en 16 couleurs : haut gauche,
    // haut droite, bas gauche, bas droite).
    let mut index = vec![0u8; w * h];
    for k in 0..count {
        let icon = panel.icons.get((first + k) * 128..(first + k + 1) * 128)?;
        for y in 0..16 {
            for x in 0..16 {
                let b = icon[((y / 8) * 2 + x / 8) * 32 + (y % 8) * 4 + (x % 8) / 2];
                index[y * w + 16 * k + x] = if x % 2 == 0 { b & 0xF } else { b >> 4 };
            }
        }
    }
    let ink = |v: u8| v == 1 || (class == 15 && (12..=14).contains(&v));
    let mut counts = [0usize; 16];
    for &v in &index {
        if v != 0 && !ink(v) && v != 6 && v != 15 {
            counts[usize::from(v)] += 1;
        }
    }
    let common = (1..16).max_by_key(|&v| counts[v]).unwrap_or(2);
    let at = |x: i64, y: i64| -> u8 {
        if (0..w as i64).contains(&x) && (0..h as i64).contains(&y) {
            index[y as usize * w + x as usize]
        } else {
            0
        }
    };
    let mut px = vec![None; w * h];
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let v = at(x, y);
            let near_ink = (-1..=1).any(|dy| (-1..=1).any(|dx| ink(at(x + dx, y + dy))));
            if ink(v) || ((v == 6 || v == 15) && near_ink) {
                px[y as usize * w + x as usize] = Some(bgr(palette[usize::from(v)]));
            }
        }
    }
    // Recadré sur le nom.
    let lit = |x: usize, y: usize| px[y * w + x].is_some();
    let xs: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| lit(x, y))).collect();
    let ys: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| lit(x, y))).collect();
    let (x0, x1, y0, y1) = (*xs.first()?, *xs.last()?, *ys.first()?, *ys.last()?);
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut cut = vec![None; cw * ch];
    for y in 0..ch {
        cut[y * cw..(y + 1) * cw].copy_from_slice(&px[(y0 + y) * w + x0..(y0 + y) * w + x0 + cw]);
    }
    // Le corps de l'insigne : couleur 4 (5 pour les rangs 12 à 14), son bord clair 2 et sombre 6.
    Some(Badge {
        w: cw,
        h: ch,
        px: cut,
        light: bgr(palette[2]),
        dark: bgr(palette[6]),
        body: bgr(palette[common]),
    })
}

/// Ce que la fiche montre, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct MapHudValues {
    pub name: String,
    /// L'argent, déjà écrit dans la langue du jeu.
    pub money: String,
    /// Le rang (0 à 15) ; son niveau (le dernier rang n'en a pas).
    pub class: usize,
    pub level: Option<u8>,
    /// Le mot du niveau dans la langue de la ROM (« Lv », « Niv. »…).
    pub level_word: String,
    pub stars: i32,
    /// La jauge de la Fusion pure (0 à 1), si la fiche la montre.
    pub fusion: Option<f32>,
    pub badge: Option<Badge>,
    /// Le Robo de la fiche (l'image 3D du jeu, 256 × 192, transparente autour) et sa boîte
    /// `[x, y, largeur, hauteur]`, s'il est montré.
    pub robo: Option<(Vec<u8>, [u32; 4])>,
    /// L'interface de Y montrée (0 : cachée, 1 : montrée ; elle glisse entre les deux).
    pub open: f32,
    /// Un script joue (une scène, une réplique) : rien de dessiné, l'écran du haut seul quand
    /// même (la mise en page ne saute pas).
    pub quiet: bool,
    /// L'écran des rangs et l'annonce du gain (13.6), et les images des insignes du jeu.
    pub rank: Option<crate::rank_screen::RankValues>,
    /// La carte du monde ouverte (Phase 13).
    pub world: Option<crate::world_map::WorldMapValues>,
}

/// Le peintre du HUD de la carte, gardé d'un tour à l'autre par le fil du jeu (comme
/// [`crate::hud_wide::HudPainter`]).
#[derive(Default)]
pub struct MapHudPainter {
    canvas: Option<Canvas>,
}

impl MapHudPainter {
    /// Un autre peintre a envoyé sa feuille à la fenêtre : la prochaine part entière.
    pub fn forget(&mut self) {
        self.canvas.iter_mut().for_each(Canvas::forget);
    }

    /// La feuille du tour n° `tour` ; `None` hors du large.
    pub fn frame(
        &mut self,
        settings: &crate::enhancements::Enhancements,
        v: &MapHudValues,
        art: &HudArt,
        tour: u64,
    ) -> Option<HudFrame> {
        if !settings.wide() {
            return None;
        }
        let scale = u32::from(settings.resolution).clamp(2, 4);
        let cv = match &mut self.canvas {
            Some(cv) if (cv.width, cv.height) == Canvas::size(scale, false) => cv,
            slot => slot.insert(Canvas::new(scale, false)),
        };
        cv.redraw(false, |cv| {
            if v.quiet {
                return;
            }
            let t = tour as f32 / TOURS_PER_SECOND;
            let mut p = Painter {
                cv: &mut *cv,
                art,
                v,
                t,
                opacity: f32::from(settings.hud_opacity.min(100)) / 100.0,
            };
            match settings.map_hud {
                MapHud::Top => p.top(settings.map_hud_robo),
                MapHud::Bottom => p.bottom(settings.map_hud_robo),
            }
            // Par-dessus : l'annonce du gain, puis l'écran des rangs (13.6).
            if let Some(r) = &v.rank {
                let mut rp = crate::rank_screen::RankPainter {
                    cv,
                    hud: art,
                    v: r,
                    t,
                };
                if let Some(gain) = r.gain {
                    rp.gain(gain);
                }
                if r.screen > 0.0 {
                    rp.screen(r.screen);
                }
            }
            // Par-dessus tout : la carte du monde (Phase 13).
            if let Some(w) = &v.world {
                crate::world_map::paint(cv, art, w);
            }
        });
        Some(crate::hud_wide::send(cv, false, true))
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
/// `c` à l'opacité `a` (multipliée).
fn faint(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}
/// `c` mêlée de blanc (`k` > 0) ou de noir (`k` < 0).
fn tint(c: Color, k: f32) -> Color {
    let t = if k > 0.0 { 1.0 } else { 0.0 };
    let k = k.abs();
    [
        c[0] + (t - c[0]) * k,
        c[1] + (t - c[1]) * k,
        c[2] + (t - c[2]) * k,
        c[3],
    ]
}

const NAVY: Color = rgb(0x081224);
const INK: Color = rgb(0xffffff);
const EDGE: Color = rgb(0x0b1220);
const CYAN: Color = rgb(0x5fd6d6);
const PALE: Color = rgb(0xbff7f7);
const GOLD: Color = rgb(0xffd040);
const CASH: Color = rgb(0xffe27a);

/// La silhouette d'un insigne redessiné, celle du jeu pour le rang `class` : 0 à 7 et 12 la
/// pastille aux coins arrondis, 8, 9 et 13 les coins du bas coupés, 10 et 11 ceux du haut, 14 les
/// bouts en pointe ; dans `[x, y, w, h]` rentré de `i`. Toutes convexes.
fn badge_shape(class: usize, [x, y, w, h]: [f32; 4], i: f32) -> Vec<(f32, f32)> {
    let (x, y, w, h) = (x + i, y + i, w - 2.0 * i, h - 2.0 * i);
    let (c, k) = (h * 0.42, (h * 0.1).min(1.5));
    match class {
        8 | 9 | 13 => vec![
            (x + k, y),
            (x + w - k, y),
            (x + w, y + k),
            (x + w, y + h - c),
            (x + w - c, y + h),
            (x + c, y + h),
            (x, y + h - c),
            (x, y + k),
        ],
        10 | 11 => vec![
            (x + c, y),
            (x + w - c, y),
            (x + w, y + c),
            (x + w, y + h - k),
            (x + w - k, y + h),
            (x + k, y + h),
            (x, y + h - k),
            (x, y + c),
        ],
        14 | 15 => {
            let e = h / 2.0;
            vec![
                (x + e, y),
                (x + w - e, y),
                (x + w, y + e),
                (x + w - e, y + h),
                (x + e, y + h),
                (x, y + e),
            ]
        }
        _ => {
            // La pastille : quatre coins arrondis de rayon 0,32 × h, 4 points chacun (16 en tout :
            // le plus que `Canvas::fill` prend).
            let r = h * 0.32;
            let corners = [
                (x + w - r, y + r, -90.0f32),
                (x + w - r, y + h - r, 0.0),
                (x + r, y + h - r, 90.0),
                (x + r, y + r, 180.0),
            ];
            corners
                .iter()
                .flat_map(|&(cx, cy, from)| {
                    (0..4).map(move |k| {
                        let ang = (from + 30.0 * k as f32).to_radians();
                        (cx + r * ang.cos(), cy + r * ang.sin())
                    })
                })
                .collect()
        }
    }
}

/// La largeur d'un insigne redessiné du rang `class`, haut de `h`, dont le nom fait `name` pixels.
pub(crate) fn badge_width(class: usize, name: f32, h: f32) -> f32 {
    match class {
        15 => name + h * 1.4 + h * 0.9,
        14 => name + h * 1.7,
        _ => name + h * 1.25,
    }
}

/// `top` incrusté sur `base` (le mode `overlay` des navigateurs) : sur un fond clair, il
/// éclaircit ; sur un fond sombre, il assombrit et sature.
fn overlay(base: Color, top: Color) -> Color {
    std::array::from_fn(|j| match j {
        3 => 1.0,
        _ if base[j] < 0.5 => 2.0 * base[j] * top[j],
        _ => 1.0 - 2.0 * (1.0 - base[j]) * (1.0 - top[j]),
    })
}

/// `c` sous le reflet du prisme de couleur `top` : incrusté à 75 %, comme la maquette.
fn prismed(c: Color, top: Color) -> Color {
    let lit = overlay(c, top);
    std::array::from_fn(|j| c[j] + (lit[j] - c[j]) * 0.75)
}

/// La couleur vive de teinte `deg` (degrés) : `hsl(deg, 100 %, 65 %)`, celle du halo de la maquette.
fn hue(deg: f32) -> Color {
    let (l, s) = (0.65f32, 1.0f32);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = deg / 60.0;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    [r + m, g + m, b + m, 1.0]
}

/// La couleur au point `f` (0 à 1) du cercle des couleurs du prisme : rouge, or, vert, ciel,
/// violet, et retour au rouge, mêlées en continu.
fn rainbow(f: f32) -> Color {
    const RAINBOW: [u32; 6] = [0xff3a3a, 0xffd23a, 0x3aff7a, 0x3ad2ff, 0xa03aff, 0xff3a3a];
    let at = f.clamp(0.0, 0.9999) * 5.0;
    let (from, to) = (rgb(RAINBOW[at as usize]), rgb(RAINBOW[at as usize + 1]));
    std::array::from_fn(|j| from[j] + (to[j] - from[j]) * at.fract())
}

/// `subject` découpé par le polygone convexe `clip` (Sutherland-Hodgman) : ce qui en reste dedans.
///
/// Image : on coupe la feuille de papier `subject` le long de chaque côté de `clip`, en jetant ce
/// qui dépasse.
fn clip_convex(subject: &[(f32, f32)], clip: &[(f32, f32)]) -> Vec<(f32, f32)> {
    // Le sens de `clip` (l'aire signée) dit de quel côté de chaque arête est le dedans.
    let area: f32 = (0..clip.len())
        .map(|i| {
            let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let mut out = subject.to_vec();
    for i in 0..clip.len() {
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let side =
            |p: (f32, f32)| area.signum() * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0));
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// La place de la jauge de la Fusion pure entre le groupe de gauche (qui finit en `left`) et
/// celui de droite (qui commence en `right`) : au milieu de l'écran (choix du développeur) ;
/// un rang au nom long la pousse au milieu de la place libre, et elle rétrécit s'il le faut.
fn gauge_slot(left: f32, right: f32) -> (f32, f32) {
    const WIDTH: f32 = 79.0;
    let (from, to) = (left + 8.0, right - 8.0);
    let centered = (W - WIDTH) / 2.0;
    if centered >= from && centered + WIDTH <= to {
        return (centered, WIDTH);
    }
    let w = WIDTH.min(to - from).max(20.0);
    (from + ((to - from) - w).max(0.0) / 2.0, w)
}

/// Un nombre « au hasard » fixe pour (i, s), entre 0 et 1.
fn noise(i: f32, s: f32) -> f32 {
    let a = (i * 127.1 + s * 311.7).sin() * 43_758.547;
    a - a.floor()
}

struct Painter<'a> {
    cv: &'a mut Canvas,
    art: &'a HudArt,
    v: &'a MapHudValues,
    /// Le moment, en secondes (les éclats, les étincelles, les braises).
    t: f32,
    /// L'opacité des fonds (réglage `hud_opacity`).
    opacity: f32,
}

/// L'insigne `badge` du rang `class` en (x, y), haut de `h`, à l'opacité `a` et à l'instant `t`
/// (secondes), pour un autre écran ([`Painter::badge`]) ; rend sa largeur.
pub(crate) fn paint_badge(
    cv: &mut Canvas,
    art: &HudArt,
    (badge, class): (&Badge, usize),
    t: f32,
    (x, y): (f32, f32),
    h: f32,
    a: f32,
) -> f32 {
    let v = MapHudValues {
        name: String::new(),
        money: String::new(),
        class,
        level: None,
        level_word: String::new(),
        stars: 0,
        fusion: None,
        badge: Some(badge.clone()),
        robo: None,
        open: 1.0,
        quiet: false,
        rank: None,
        world: None,
    };
    let mut p = Painter {
        cv,
        art,
        v: &v,
        t,
        opacity: 1.0,
    };
    p.badge(x, y, h, a)
}

/// Les couleurs de la jauge du jeu, relevées sur l'écran du bas (captures d'EXP-045) : le socle de
/// métal (reflet, gris, bas qui s'éclaircit) ; un segment allumé (bande jaune en haut, orange) ;
/// éteint (bordeaux) ; interdit (gris, notre invention : le jeu ne la montre pas).
const METAL: [(f32, u32); 4] = [
    (0.0, 0xb2cbd3),
    (0.3, 0x515961),
    (0.6, 0x617171),
    (1.0, 0x92a2aa),
];
const SEG_ON: [(f32, u32); 6] = [
    (0.0, 0xfbc300),
    (0.15, 0xf3b200),
    (0.3, 0xc34100),
    (0.65, 0xc34100),
    (0.8, 0xdb6900),
    (1.0, 0xf3b200),
];
const SEG_OFF: [(f32, u32); 4] = [
    (0.0, 0x8a3800),
    (0.2, 0x410000),
    (0.8, 0x410000),
    (1.0, 0x591000),
];
const SEG_DEAD: [(f32, u32); 4] = [
    (0.0, 0x8a8a8a),
    (0.2, 0x383838),
    (0.8, 0x2c2c2c),
    (1.0, 0x4a4a4a),
];

/// Les couleurs d'un segment : allumé (`on`), éteint, ou interdit (`live` faux), à l'opacité `a`.
pub(crate) fn soul_colors(on: bool, live: bool, a: f32) -> Vec<(f32, Color)> {
    let stops: &[(f32, u32)] = match (live, on) {
        (false, _) => &SEG_DEAD,
        (true, true) => &SEG_ON,
        (true, false) => &SEG_OFF,
    };
    stops
        .iter()
        .map(|&(at, c)| (at, faint(rgb(c), a)))
        .collect()
}

/// Le contour de la jauge : noir ; pleine, il blanchit en pulsant (`pulse`, 0 à 1), comme les
/// contours du jeu à jauge pleine (`HudPalettePulse`).
pub(crate) fn soul_edge(full: bool, pulse: f32, a: f32) -> Color {
    let k = if full {
        0.9 * (0.35 + 0.65 * pulse)
    } else {
        0.0
    };
    faint(tint(rgb(0x000000), k), a)
}

/// Un trait du métal du jeu le long de `pts` (refermé si `closed`), cerné de `edge` ; son
/// dégradé va de `y0` à `y1`. Les coins sont en onglet : les deux bords du trait se rejoignent en
/// pointe ([`Canvas::stroke`] prolonge chaque côté, des ergots dépasseraient des coins ouverts).
pub(crate) fn metal_line(
    cv: &mut Canvas,
    pts: &[(f32, f32)],
    closed: bool,
    [y0, y1]: [f32; 2],
    (live, edge, a): (bool, Color, f32),
) {
    let metal: Vec<(f32, Color)> = METAL
        .iter()
        .map(|&(at, c)| (at, faint(rgb(c), a)))
        .collect();
    let body = if live {
        Paint::Grad(y0, y1, &metal)
    } else {
        Paint::Solid(faint(rgb(0x6a6a6a), a))
    };
    let n = pts.len();
    // La normale unitaire du côté qui part du point `i`.
    let normal = |i: usize| {
        let ((ax, ay), (bx, by)) = (pts[i % n], pts[(i + 1) % n]);
        let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt().max(1e-6);
        (-(by - ay) / len, (bx - ax) / len)
    };
    // Le décalage d'onglet de chaque point : la moyenne des normales des deux côtés, allongée
    // pour que le bord reste à la demi-largeur (au plus trois fois, aux coins aigus).
    let miter: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let before = if i > 0 || closed {
                Some(normal(i + n - 1))
            } else {
                None
            };
            let after = if i + 1 < n || closed {
                Some(normal(i))
            } else {
                None
            };
            match (before, after) {
                (Some(u), Some(v)) => {
                    let (mx, my) = (u.0 + v.0, u.1 + v.1);
                    let len = (mx * mx + my * my).sqrt().max(1e-6);
                    let cos = ((mx * u.0 + my * u.1) / len).max(1.0 / 3.0);
                    (mx / len / cos, my / len / cos)
                }
                (Some(u), None) | (None, Some(u)) => u,
                (None, None) => (0.0, 0.0),
            }
        })
        .collect();
    let sides = if closed { n } else { n - 1 };
    for (width, paint) in [(2.6, &Paint::Solid(edge)), (1.4, &body)] {
        let hw: f32 = width / 2.0;
        let side = |i: usize, s: f32| {
            (
                pts[i].0 + s * hw * miter[i].0,
                pts[i].1 + s * hw * miter[i].1,
            )
        };
        for i in 0..sides {
            let j = (i + 1) % n;
            cv.fill(
                &[side(i, 1.0), side(j, 1.0), side(j, -1.0), side(i, -1.0)],
                paint,
            );
        }
    }
}

/// La jauge de la Fusion pure en lame dans `[x, y, w, h]`, remplie à `level` (0 à 1), dans le style
/// de la jauge du jeu (choix du développeur, 2026-12-17, maquette B de
/// `out/maquettes/affichage/fusion.html`) : 10 segments en biais séparés, rayés à ses couleurs,
/// cernés de noir, le segment en cours rempli de gauche à droite ; le liseré gris en Z de son socle
/// de métal le long de la lame (un bout sur le haut à gauche, le biais, tout le dessous). Pleine, les
/// contours blanchissent en pulsant (1,1 s) ; `live` faux (interdite), elle est grise. `t` : l'horloge,
/// en secondes ; `a` : l'opacité. Partagée par la carte, l'avant-combat, la fin de combat et le HUD
/// du combat ([`crate::garage_hud`], [`crate::hud_wide`]).
pub(crate) fn soul_blade(
    cv: &mut Canvas,
    [x, y, w, h]: [f32; 4],
    level: f32,
    live: bool,
    t: f32,
    a: f32,
) {
    let k = h * 0.8;
    let level = if live { level.clamp(0.0, 1.0) } else { 0.0 };
    let pulse = 0.5 + 0.5 * (t * std::f32::consts::TAU / 1.1).sin();
    let edge = soul_edge(live && level >= 1.0, pulse, a);
    // Le liseré, à 1,3 pixel de la lame : son cerne noir la touche.
    let (d, lip) = (1.3, (0.15 * w).min(10.0));
    let trim = [
        (x + k + lip, y - d),
        (x + k - 0.55 * d, y - d),
        (x - 1.45 * d, y + h + d),
        (x + w - k + d, y + h + d),
    ];
    metal_line(
        cv,
        &trim,
        false,
        [y - d - 0.7, y + h + d + 0.7],
        (live, edge, a),
    );
    let blade = |x0: f32, w0: f32| [(x0 + k, y), (x0 + w0, y), (x0 + w0 - k, y + h), (x0, y + h)];
    let (off, on) = (soul_colors(false, live, a), soul_colors(true, live, a));
    let (step, gap) = ((w - k) / 10.0, 0.8);
    for i in 0..10 {
        let (sx, sw) = (x + i as f32 * step + gap / 2.0, step - gap + k);
        cv.fill(&blade(sx, sw), &Paint::Grad(y, y + h, &off));
        let part = (level * 10.0 - i as f32).clamp(0.0, 1.0);
        if part > 0.0 {
            cv.fill(&blade(sx, k + (sw - k) * part), &Paint::Grad(y, y + h, &on));
        }
        cv.stroke(&blade(sx, sw), 0.5, edge);
    }
}

impl Painter<'_> {
    fn width(&self, s: &str) -> f32 {
        let font = &self.art.font;
        s.chars()
            .map(|c| {
                let w = font.width(font.index(c as u16));
                (i32::from(w.left) + i32::from(w.glyph) + 1).max(0) as f32
            })
            .sum()
    }

    /// Un texte dans la police du jeu, calé sur les pixels DS entiers : à une place à virgule,
    /// chaque carré de la police déborde sur ses voisins et leurs bords se mêlent (la grille se
    /// voit ; avis du développeur, « Lv7 » après l'insigne).
    fn text(&mut self, s: &str, x: f32, y: f32, ink: Color, a: f32) {
        let font = &self.art.font;
        let (x, y) = (x.round(), y.round());
        self.cv
            .text(font, s, x, y, faint(ink, a), Some(faint(EDGE, a)));
    }

    /// Un trait de (x0, y) à (x1, y), plus clair au milieu (`glow`) ou au début : en 12 morceaux.
    fn line(&mut self, x0: f32, x1: f32, y: f32, color: Color, a: f32, middle: bool) {
        let n = 12;
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            let k_a = if middle {
                1.0 - (2.0 * t - 1.0).abs()
            } else {
                1.0 - t
            };
            let (xa, xb) = (
                x0 + (x1 - x0) * k as f32 / n as f32,
                x0 + (x1 - x0) * (k + 1) as f32 / n as f32,
            );
            self.cv.rect(
                xa.min(xb),
                y,
                (xb - xa).abs(),
                0.6,
                &Paint::Solid(faint(color, a * k_a)),
            );
        }
    }

    /// L'étoile d'or des étoiles (5 branches : 5 triangles autour d'un pentagone).
    fn star(&mut self, cx: f32, cy: f32, r: f32, a: f32) {
        let point = |k: usize, rr: f32| {
            let ang = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            (cx + rr * ang.cos(), cy + rr * ang.sin())
        };
        let paint = Paint::Grad(
            cy - r,
            cy + r,
            &[
                (0.0, rgb(0xfff7b8)),
                (0.55, rgb(0xffd23a)),
                (1.0, rgb(0xe08a10)),
            ],
        );
        let paint = match paint {
            Paint::Grad(..) if a < 1.0 => Paint::Solid(faint(rgb(0xffd23a), a)),
            p => p,
        };
        let inner: Vec<(f32, f32)> = (0..5).map(|k| point(2 * k + 1, r * 0.46)).collect();
        self.cv.fill(&inner, &paint);
        for k in 0..5 {
            let tri = [point(2 * k + 1, r * 0.46), point(2 * k, r), {
                point((2 * k + 9) % 10, r * 0.46)
            }];
            self.cv.fill(&tri, &paint);
        }
        let outline: Vec<(f32, f32)> = (0..10)
            .map(|k| point(k, if k % 2 == 1 { r * 0.46 } else { r }))
            .collect();
        self.cv.stroke(&outline, 0.35, faint(rgb(0x5a3500), a));
    }

    /// Des étincelles à quatre branches qui scintillent autour du rectangle (x, y, w, h).
    fn sparkles(&mut self, [x, y, w, h]: [f32; 4], n: usize, seed: f32, color: Color) {
        for i in 0..n {
            let f = noise(i as f32, seed);
            let (px, py) = (
                x + f * w,
                if i % 2 == 1 {
                    y - h * 0.15
                } else {
                    y + h * 1.1
                },
            );
            let tw = (self.t * 3.0 + i as f32 * 2.1 + seed).sin().max(0.0);
            let r = h * 0.32 * tw;
            if r < 0.2 {
                continue;
            }
            let p = Paint::Solid(color);
            self.cv.fill(
                &[
                    (px, py - r),
                    (px + r * 0.25, py),
                    (px, py + r),
                    (px - r * 0.25, py),
                ],
                &p,
            );
            self.cv.fill(
                &[
                    (px - r, py),
                    (px, py + r * 0.25),
                    (px + r, py),
                    (px, py - r * 0.25),
                ],
                &p,
            );
        }
    }

    /// L'insigne du rang à (x, y), haut de `h` : le contour de prestige, qui gagne en éclat à
    /// chaque palier (choix du développeur) ; le dernier rang, nacré, un reflet arc-en-ciel qui
    /// glisse, une couronne, des braises d'or. Rend sa largeur.
    fn badge(&mut self, x: f32, y: f32, h: f32, a: f32) -> f32 {
        // Les insignes du jeu (réglage `class_badges_game`) : celui de la fiche, à 3/4 (12 pixels
        // de haut, des pixels entiers sur la feuille à ×4), centré sur la hauteur `h`.
        if let Some(r) = self.v.rank.as_ref().filter(|r| r.game_badges)
            && let Some(pic) = r.art.badges.get(self.v.class)
        {
            let (w, bh) = (pic.w as f32 * 0.75, pic.h as f32 * 0.75);
            let dst = [x.round(), (y + (h - bh) / 2.0).round(), w, bh];
            self.cv.pixels(&pic.rgba, pic.w, dst, a);
            return w;
        }
        let Some(b) = self.v.badge.clone() else {
            return 0.0;
        };
        // Le nom à sa taille, comme les autres textes : réduit, ses pixels faisaient des carrés
        // inégaux (avis du développeur).
        let h = h.max(b.h as f32 + 1.0);
        if self.v.class != 15 {
            return self.glass_badge(&b, x, y, h, a);
        }
        // Le dernier rang (gardé, choix du développeur du 2026-12-17) : or nacré qui luit, le
        // reflet arc-en-ciel, l'éclat, la couronne, les étincelles et les braises.
        let k = 1.0;
        let w = badge_width(15, b.w as f32, h);
        let shape = badge_shape(15, [x, y, w, h], 0.0);
        // Un liseré sombre autour : l'insigne se détache de la carte, quelle qu'elle soit.
        self.cv.stroke(&shape, 1.8, faint(EDGE, 0.75 * a));
        // Le halo du prisme (maquette `out/maquettes/rangs/rangs.html`, « Le prisme et les
        // braises ») : sa couleur vive fait le tour du cercle des teintes (90° par seconde) ; doux
        // et à la mesure de l'insigne (avis du développeur : celui de `Canvas::glow`, d'une portée
        // fixe, écrasait l'insigne en grand).
        // Le flou du navigateur imité : 12 traits très légers, de plus en plus larges (4 traits
        // larges faisaient des marches, avis du développeur).
        const STEPS: usize = 12;
        let reach = h * 0.4;
        let halo = hue((self.t * 90.0).rem_euclid(360.0));
        for k in (1..=STEPS).rev() {
            let f = k as f32 / STEPS as f32;
            self.cv.stroke(
                &shape,
                1.0 + 2.0 * reach * f,
                faint(halo, 0.05 * (1.0 - f + 1.0 / STEPS as f32) * a),
            );
        }
        self.cv.fill(
            &shape,
            &Paint::Grad(
                y,
                y + h,
                &[
                    (0.0, faint(rgb(0xffffff), a)),
                    (0.5, faint(rgb(0xffe9a8), a)),
                    (1.0, faint(rgb(0xd49a30), a)),
                ],
            ),
        );
        self.cv.stroke(&shape, 1.0, faint(GOLD, a));
        // Le reflet arc-en-ciel du prisme, comme la maquette : un dégradé arc-en-ciel le long de
        // la diagonale de l'insigne, qui glisse (décalé de −w à +w), incrusté (le mode `overlay`
        // du navigateur, calculé ici) sur l'or nacré à 75 % ; hors du dégradé, sa couleur du bout
        // (le rouge) : incrusté sur l'or, l'orangé du phénix. En fines bandes perpendiculaires à la
        // diagonale, coupées à la forme.
        // Le dégradé arc-en-ciel le long de la diagonale (w, h), décalé de `o` : sa couleur au point
        // (px, py) ; hors du dégradé, celle de son bout.
        let o = (self.t * 0.6).fract() * w * 2.0 - w;
        let (dx, dy) = (w, h);
        let len2 = dx * dx + dy * dy;
        let prism = |px: f32, py: f32| {
            rainbow((((px - (x + o)) * dx + (py - y) * dy) / len2).clamp(0.0, 1.0))
        };
        {
            // L'or nacré sous l'incrustation, de haut en bas (blanc, or, or orangé foncé).
            let pearl = |v: f32| -> Color {
                let (top, mid, low) = (rgb(0xffffff), rgb(0xffe9a8), rgb(0xd49a30));
                let (from, to, f) = if v < 0.5 {
                    (top, mid, v * 2.0)
                } else {
                    (mid, low, v * 2.0 - 1.0)
                };
                std::array::from_fn(|j| from[j] + (to[j] - from[j]) * f)
            };
            const SLICES: usize = 36;
            const ROWS: usize = 6;
            // Une ligne de même teinte va de biais : perpendiculaire à la diagonale (w, h).
            let lean = h * h / w;
            let slice = (w + lean) / SLICES as f32;
            for i in 0..SLICES {
                let sx = x - lean / 2.0 + slice * i as f32;
                let band = [
                    (sx + lean / 2.0, y),
                    (sx + slice + lean / 2.0 + 0.05, y),
                    (sx + slice - lean / 2.0 + 0.05, y + h),
                    (sx - lean / 2.0, y + h),
                ];
                let band = clip_convex(&band, &shape);
                if band.len() < 3 {
                    continue;
                }
                // Chaque bande en 6 lignes : l'incrustation se fait sur l'or de sa hauteur (en bas,
                // elle assombrit et sature : le rouge-orangé du phénix).
                for r in 0..ROWS {
                    let (y0, y1) = (
                        y + h * r as f32 / ROWS as f32,
                        y + h * (r + 1) as f32 / ROWS as f32,
                    );
                    let row = [
                        (x - h, y0),
                        (x + w + h, y0),
                        (x + w + h, y1 + 0.05),
                        (x - h, y1 + 0.05),
                    ];
                    let part = clip_convex(&band, &row);
                    if part.len() < 3 {
                        continue;
                    }
                    let (cx, cy) = (sx + slice / 2.0, (y0 + y1) / 2.0);
                    let lit = overlay(pearl((cy - y) / h), prism(cx, cy));
                    self.cv.fill(&part, &Paint::Solid(faint(lit, 0.75 * a)));
                }
            }
        }
        // L'éclat qui balaie l'insigne en biais, d'un bout à l'autre comme celui des autres insignes
        // ([`Self::glass_badge`]) : il part avant la pointe de gauche et sort après celle de
        // droite, coupé à la forme (avis du développeur : il ne parcourait que le milieu).
        {
            let cx = x - h + (w + 2.0 * h) * (self.t / 1.6).fract() * 1.6;
            if cx < x + w + h {
                let s = h * 0.3;
                let band = [
                    (cx - h * 0.5 + s, y),
                    (cx + h * 0.5 + s, y),
                    (cx + h * 0.5 - s, y + h),
                    (cx - h * 0.5 - s, y + h),
                ];
                let shine = clip_convex(&band, &shape);
                if shine.len() >= 3 {
                    self.cv.fill(&shine, &Paint::Solid(faint(INK, 0.6 * a)));
                }
            }
        }
        // La couronne, teinte par le prisme qui passe dessus (la maquette le pose par-dessus tout
        // l'insigne : la couronne orangée, cernée de pourpre, quand il passe).
        let s = h * 0.7;
        let tint = prism(x + h * 0.55 + s / 2.0, y + h * 0.15 + s / 2.0);
        self.crown(x + h * 0.55, y + h * 0.15, s, tint, a);
        // Le nom, découpé de l'insigne du jeu, pixel pour pixel, centré entre la couronne (finie à
        // x + 1,25 h) et la pointe de droite (avis du développeur) ; calé sur les pixels DS entiers.
        let (left, right) = (x + h * 1.25, x + w - h * 0.5);
        let (tx, ty) = (
            ((left + right - b.w as f32) / 2.0).round(),
            (y + (h - b.h as f32) / 2.0).round(),
        );
        // Comme la maquette : les lettres brun foncé, leur contour crème (les pixels clairs du nom
        // du jeu sont ses lettres, les sombres leur contour).
        for (i, c) in b.px.iter().enumerate() {
            let Some(c) = c else { continue };
            let (px, py) = ((i % b.w) as f32, (i / b.w) as f32);
            let light = c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1 > 0.5;
            let ink = if light { rgb(0x3a1a00) } else { rgb(0xfff6d0) };
            let ink = prismed(ink, prism(tx + px + 0.5, ty + py + 0.5));
            self.cv
                .rect(tx + px * k, ty + py * k, k, k, &Paint::Solid(faint(ink, a)));
        }
        // Les étincelles, les braises.
        self.sparkles([x, y, w, h], 5, 15.0, faint(INK, a));
        {
            for i in 0..12 {
                let fi = i as f32;
                let p = (self.t * (0.35 + noise(fi, 1.0) * 0.3) + noise(fi, 2.0)).fract();
                let px = x + noise(fi, 3.0) * w + (self.t * 2.0 + fi).sin() * h * 0.15;
                let py = y + h * 0.6 - p * h * 2.2;
                let r = h * 0.07 * (1.2 - p);
                let color = if i % 3 == 0 {
                    rgb(0xff6a10)
                } else {
                    rgb(0xffd060)
                };
                let dot: Vec<(f32, f32)> = (0..6)
                    .map(|k| {
                        let ang = k as f32 * std::f32::consts::PI / 3.0;
                        (px + r * ang.cos(), py + r * ang.sin())
                    })
                    .collect();
                self.cv
                    .fill(&dot, &Paint::Solid(faint(color, (1.0 - p) * a)));
            }
        }
        w
    }

    /// Un insigne redessiné des rangs 0 à 14 en verre poli (maquette V2, `out/maquettes/rangs/
    /// insignes.html`, choix du développeur du 2026-12-17) : la silhouette du jeu ([`badge_shape`])
    /// en dégradé de ses couleurs, un reflet sur le haut, un liseré clair dedans, un contour
    /// sombre ; les rangs 12 à 14 sertis de métal (acier, argent pour le 14), avec les étincelles
    /// de l'ancien dessin ; à partir du rang 8, un éclat qui balaie de temps en temps. Le nom de la
    /// fiche au milieu. Rend la largeur.
    fn glass_badge(&mut self, b: &Badge, x: f32, y: f32, h: f32, a: f32) -> f32 {
        let class = self.v.class;
        let w = badge_width(class, b.w as f32, h);
        let area = [x, y, w, h];
        let outer = badge_shape(class, area, 0.0);
        // Un liseré sombre autour : l'insigne se détache de la carte, quelle qu'elle soit.
        self.cv.stroke(&outer, 1.8, faint(EDGE, 0.75 * a));
        let framed = (12..=14).contains(&class);
        if framed {
            let metal: [(f32, u32); 4] = if class == 14 {
                [
                    (0.0, 0xffffff),
                    (0.45, 0xc8d2dc),
                    (0.55, 0x8c98a6),
                    (1.0, 0xeef2f6),
                ]
            } else {
                [
                    (0.0, 0xe4e9ee),
                    (0.45, 0x9aa6b2),
                    (0.55, 0x6c7884),
                    (1.0, 0xc4ccd4),
                ]
            };
            let stops = metal.map(|(o, c)| (o, faint(rgb(c), a)));
            self.cv.fill(&outer, &Paint::Grad(y, y + h, &stops));
        }
        let inset = if framed { h * 0.14 } else { 0.0 };
        let inner = badge_shape(class, area, inset);
        let body = b.body;
        // Serti (12 à 14), l'émail est petit : son haut moins éclairci, qu'il garde sa couleur.
        let (lift, sheen) = if framed { (0.15, 0.12) } else { (0.4, 0.22) };
        let stops = [
            (0.0, faint(tint(body, lift), a)),
            (0.5, faint(body, a)),
            (1.0, faint(b.dark, a)),
        ];
        self.cv.fill(&inner, &Paint::Grad(y, y + h, &stops));
        // Le reflet de verre : le haut de l'émail, éclairci.
        let top = y + inset + h * 0.42;
        let gloss = clip_convex(&[(x, y), (x + w, y), (x + w, top), (x, top)], &inner);
        if gloss.len() >= 3 {
            self.cv.fill(&gloss, &Paint::Solid(faint(INK, sheen * a)));
        }
        let rim = badge_shape(class, area, inset + h * 0.07);
        self.cv.stroke(&rim, h * 0.035, faint(INK, 0.45 * a));
        self.cv
            .stroke(&outer, h * 0.05, faint(tint(b.dark, -0.45), a));
        // L'éclat, à partir du rang 8 (plus vif et plus souvent à partir du rang 12).
        if class >= 8 {
            let (period, strength) = if framed { (2.2, 0.6) } else { (3.4, 0.35) };
            let cx = x - h + (w + 2.0 * h) * (self.t / period).fract() * 1.6;
            if cx < x + w + h {
                let s = h * 0.3;
                let band = [
                    (cx - h * 0.5 + s, y),
                    (cx + h * 0.5 + s, y),
                    (cx + h * 0.5 - s, y + h),
                    (cx - h * 0.5 - s, y + h),
                ];
                let shine = clip_convex(&band, &outer);
                if shine.len() >= 3 {
                    self.cv
                        .fill(&shine, &Paint::Solid(faint(INK, strength * a)));
                }
            }
        }
        // Le nom, découpé de l'insigne du jeu, pixel pour pixel, au milieu.
        let (tx, ty) = (
            (x + (w - b.w as f32) / 2.0).round(),
            (y + (h - b.h as f32) / 2.0).round(),
        );
        for (i, c) in b.px.iter().enumerate() {
            let Some(c) = c else { continue };
            let (px, py) = ((i % b.w) as f32, (i / b.w) as f32);
            self.cv
                .rect(tx + px, ty + py, 1.0, 1.0, &Paint::Solid(faint(*c, a)));
        }
        // Les étincelles de l'ancien dessin, gardées à partir du rang 12 (avis du développeur).
        if framed {
            self.sparkles([x, y, w, h], 3, class as f32, faint(rgb(0xfffbe0), a));
        }
        w
    }

    /// Une couronne d'or à trois pointes (le dernier rang).
    fn crown(&mut self, x: f32, y: f32, s: f32, tint: Color, a: f32) {
        // L'or métallique de la maquette : clair, or, orangé, clair (de haut en bas), teint par le
        // prisme (`tint`).
        let stops = [
            (0.0, faint(prismed(rgb(0xfff6c8), tint), a)),
            (0.45, faint(prismed(rgb(0xffd040), tint), a)),
            (0.55, faint(prismed(rgb(0xc88a10), tint), a)),
            (1.0, faint(prismed(rgb(0xfff0a0), tint), a)),
        ];
        let gold = Paint::Grad(y, y + s, &stops);
        self.cv.rect(x, y + s * 0.6, s, s * 0.4, &gold);
        for (k, peak) in [(0.0, 0.35), (0.5, 0.0), (1.0, 0.35)] {
            let px = x + s * k;
            let half = s * 0.22;
            self.cv.fill(
                &[
                    (px, y + s * peak),
                    ((px + half).min(x + s), y + s * 0.62),
                    ((px - half).max(x), y + s * 0.62),
                ],
                &gold,
            );
        }
        // Le contour brun de la maquette, tout autour.
        let outline = [
            (x, y + s),
            (x, y + s * 0.35),
            (x + s * 0.25, y + s * 0.6),
            (x + s * 0.5, y),
            (x + s * 0.75, y + s * 0.6),
            (x + s, y + s * 0.35),
            (x + s, y + s),
            (x, y + s),
        ];
        self.cv
            .stroke(&outline, 0.4, faint(prismed(rgb(0x7a3a00), tint), a));
    }

    /// Le Robo de la fiche dans le cadre (x, y, w, h) : notre fond (un halo turquoise, une grille
    /// fine en biais, un sol qui luit), le Robo posé sur le bas, son ombre, et le cadre aux
    /// coins coupés avec ses deux coins clairs.
    fn robo_card(&mut self, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let c = 6.0f32.min(h / 4.0);
        let cut = |x: f32, y: f32, w: f32, h: f32| {
            vec![
                (x + c, y),
                (x + w, y),
                (x + w, y + h - c),
                (x + w - c, y + h),
                (x, y + h),
                (x, y + c),
            ]
        };
        self.cv
            .fill(&cut(x, y, w, h), &Paint::Solid(faint(NAVY, 0.6 * a)));
        // Le halo : des cadres emboîtés, de plus en plus clairs vers le milieu.
        for k in 1..=4 {
            let m = k as f32 * w.min(h) * 0.09;
            self.cv.fill(
                &cut(x + m, y + m * 1.1, w - 2.0 * m, h - 2.0 * m),
                &Paint::Solid(faint(CYAN, 0.07 * a)),
            );
        }
        // La grille en biais, coupée au cadre.
        let mut i = -h;
        while i < w {
            let (x0, x1) = ((x + i).max(x), (x + i + h).min(x + w));
            if x1 > x0 {
                let (ya, yb) = (y + h - (x0 - x - i), y + h - (x1 - x - i));
                self.cv.fill(
                    &[(x0, ya), (x1, yb), (x1 + 0.3, yb), (x0 + 0.3, ya)],
                    &Paint::Solid(faint(rgb(0xcfe3e3), 0.1 * a)),
                );
            }
            i += 5.0;
        }
        self.cv.rect(
            x,
            y + h * 0.75,
            w,
            h * 0.25,
            &Paint::Grad(
                y + h * 0.75,
                y + h,
                &[(0.0, faint(CYAN, 0.0)), (1.0, faint(CYAN, 0.3 * a))],
            ),
        );
        if let Some((rgba, [bx, by, bw, bh])) = &self.v.robo {
            let (iw, ih) = (w - 4.0, h - 4.0);
            let s = (iw / *bw as f32).min(ih * 0.92 / *bh as f32);
            let (dw, dh) = (*bw as f32 * s, *bh as f32 * s);
            let (dx, dy) = (x + 2.0 + (iw - dw) / 2.0, y + 2.0 + ih - dh - ih * 0.04);
            // L'ombre au sol.
            let (ox, oy, rx, ry) = (
                dx + dw / 2.0,
                dy + dh - 0.5,
                dw * 0.38,
                (dh * 0.04).max(1.0),
            );
            let shadow: Vec<(f32, f32)> = (0..10)
                .map(|k| {
                    let ang = k as f32 * std::f32::consts::TAU / 10.0;
                    (ox + rx * ang.cos(), oy + ry * ang.sin())
                })
                .collect();
            self.cv
                .fill(&shadow, &Paint::Solid(faint(rgb(0x000000), 0.45 * a)));
            self.cv
                .image(rgba, 256, [*bx, *by, *bw, *bh], [dx, dy, dw, dh]);
        }
        self.cv.stroke(&cut(x, y, w, h), 0.8, faint(CYAN, 0.85 * a));
        let bright = faint(PALE, a);
        for seg in [
            [(x, y + c + 8.0), (x, y + c)],
            [(x, y + c), (x + c, y)],
            [(x + c, y), (x + c + 8.0, y)],
            [(x + w, y + h - c - 8.0), (x + w, y + h - c)],
            [(x + w, y + h - c), (x + w - c, y + h)],
            [(x + w - c, y + h), (x + w - c - 8.0, y + h)],
        ] {
            self.cv.stroke(&seg, 1.2, bright);
        }
    }

    /// Le niveau (« Lv7 ») à (x, y) ; rend la largeur.
    fn level(&mut self, x: f32, y: f32, a: f32) -> f32 {
        let Some(level) = self.v.level else {
            return 0.0;
        };
        let s = format!("{}{level}", self.v.level_word);
        self.text(&s, x, y, INK, a);
        self.width(&s)
    }

    /// Les étoiles et l'argent, ensemble, finissant en `right` ; rend où ils commencent.
    fn stars_and_money(&mut self, right: f32, y: f32, a: f32) -> f32 {
        let money = self.v.money.clone();
        let mut x = right - self.width(&money);
        self.text(&money, x, y, CASH, a);
        let stars = self.v.stars.to_string();
        x -= 10.0 + self.width(&stars);
        self.text(&stars, x, y, INK, a);
        x -= 13.0;
        self.star(x + 6.0, y + 5.0, 4.5, a);
        x
    }

    /// I : le liseré du haut (nom, rang, niveau ; la Fusion au milieu ; les étoiles et l'argent
    /// à droite), que Y montre et cache ; avec `robo`, la fenêtre du Robo descend à droite.
    fn top(&mut self, robo: bool) {
        let open = self.v.open;
        let t = 1.0 - (1.0 - open).powi(3);
        if robo && t > 0.0 && self.v.robo.is_some() {
            let (w, h) = (70.0, 62.0);
            let (x, y) = (W - w - 6.0, 22.0 - (h + 22.0) * (1.0 - t));
            self.cv
                .rect(x, y, w, h, &Paint::Solid(faint(NAVY, 0.6 * self.opacity)));
            self.line(x, x + w, y + h, PALE, 1.0, true);
            self.robo_card(x + 4.0, y + 4.0, w - 8.0, h - 8.0, 1.0);
        }
        if t <= 0.0 {
            return;
        }
        let a = t;
        self.cv.rect(
            0.0,
            0.0,
            W,
            24.0,
            &Paint::Grad(
                0.0,
                24.0,
                &[
                    (0.0, faint(NAVY, 0.8 * self.opacity * a)),
                    (0.7, faint(NAVY, 0.35 * self.opacity * a)),
                    (1.0, faint(NAVY, 0.0)),
                ],
            ),
        );
        self.line(8.0, 130.0, 18.0, CYAN, 0.9 * a, false);
        self.line(W - 8.0, W - 130.0, 18.0, CYAN, 0.9 * a, false);
        let name = self.v.name.clone();
        self.text(&name, 8.0, 3.0, INK, a);
        let mut pen = 14.0 + self.width(&name);
        pen += self.badge(pen, 2.5, 11.0, a) + 5.0;
        let left = pen + self.level(pen, 3.0, a);
        let right = self.stars_and_money(W - 8.0, 3.0, a);
        if let Some(level) = self.v.fusion {
            let (x, w) = gauge_slot(left, right);
            soul_blade(self.cv, [x, 6.0, w, 5.0], level, true, self.t, a);
        }
    }

    /// K2b : le dégradé du bas, que Y montre et cache ; avec `robo`, le Robo dans un petit cadre
    /// qui dépasse ; nom, rang, niveau à gauche ; la Fusion, puis les étoiles et l'argent à
    /// droite.
    fn bottom(&mut self, robo: bool) {
        let t = 1.0 - (1.0 - self.v.open).powi(3);
        if t <= 0.0 {
            return;
        }
        // Il monte du bas en s'éclaircissant.
        let (a, dy) = (t, (1.0 - t) * 18.0);
        let fade = 32.0;
        self.cv.rect(
            0.0,
            H - fade,
            W,
            fade,
            &Paint::Grad(
                H - fade,
                H,
                &[
                    (0.0, faint(NAVY, 0.0)),
                    (1.0, faint(NAVY, 0.9 * self.opacity * a)),
                ],
            ),
        );
        let y = H - 15.0 + dy;
        // Sans le Robo, tout se cale à gauche ; les étoiles et l'argent restent à droite.
        let mut x0 = 8.0;
        if robo && self.v.robo.is_some() {
            let (w, h) = (36.0, 42.0);
            self.robo_card(5.0, H - h - 3.0 + dy, w, h, a);
            x0 = 5.0 + w + 6.0;
        }
        self.line(x0, W - 8.0, y - 4.0, CYAN, 0.9 * a, true);
        let name = self.v.name.clone();
        self.text(&name, x0, y, INK, a);
        let mut pen = x0 + self.width(&name) + 5.0;
        pen += self.badge(pen, y - 0.5, 11.0, a) + 5.0;
        let left = pen + self.level(pen, y, a);
        let right = self.stars_and_money(W - 8.0, y, a);
        if let Some(level) = self.v.fusion {
            let (x, w) = gauge_slot(left, right);
            soul_blade(self.cv, [x, y + 3.0, w, 5.0], level, true, self.t, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'aire d'un polygone (valeur absolue).
    fn area(p: &[(f32, f32)]) -> f32 {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum::<f32>()
            .abs()
            / 2.0
    }

    #[test]
    fn the_clip_keeps_what_is_inside() {
        let square = |x: f32, y: f32, s: f32| vec![(x, y), (x + s, y), (x + s, y + s), (x, y + s)];
        // Deux carrés de 10 qui se chevauchent sur 5 × 5 ; un carré tout dedans ; un tout dehors.
        assert!(
            (area(&clip_convex(
                &square(0.0, 0.0, 10.0),
                &square(5.0, 5.0, 10.0)
            )) - 25.0)
                .abs()
                < 1e-3
        );
        assert!(
            (area(&clip_convex(
                &square(2.0, 2.0, 3.0),
                &square(0.0, 0.0, 10.0)
            )) - 9.0)
                .abs()
                < 1e-3
        );
        assert!(clip_convex(&square(20.0, 0.0, 3.0), &square(0.0, 0.0, 10.0)).len() < 3);
        // Le sens du polygone qui découpe ne compte pas.
        let mut reversed = square(5.0, 5.0, 10.0);
        reversed.reverse();
        assert!((area(&clip_convex(&square(0.0, 0.0, 10.0), &reversed)) - 25.0).abs() < 1e-3);
    }

    /// Les 16 insignes redessinés (verre poli, le dernier gardé), aux tailles du liseré (11), de la
    /// liste (12) et du détail (16) : la largeur dessinée est celle que [`badge_width`] annonce ;
    /// planche `out/rangs/insignes_redessines.png`. Sans ROM, test ignoré.
    #[test]
    fn the_redrawn_badges_take_the_games_shapes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(bytes) = std::fs::read(root.join("rom/cra-usa.nds")) else {
            eprintln!("ROM absente : test ignoré.");
            return;
        };
        let rom = hadron_rom::Rom::from_bytes(bytes).expect("ROM");
        let art = HudArt::load(&rom).expect("images du HUD");
        let panel = hadron_assets::load_commander_panel(&rom).expect("fiche");
        let badges: Vec<Badge> = (0..16)
            .map(|c| badge(&panel, c).expect("insigne"))
            .collect();
        let mut cv = Canvas::new(4, false);
        let widths = cv.redraw(false, |cv| {
            cv.rect(0.0, 0.0, W, H, &Paint::Solid(rgb(0x1a2440)));
            let mut widths = Vec::new();
            for (class, b) in badges.iter().enumerate() {
                for (row, h) in [11.0, 12.0, 16.0].into_iter().enumerate() {
                    let (x, y) = (
                        4.0 + 84.0 * (class % 4) as f32,
                        4.0 + 46.0 * (class / 4) as f32,
                    );
                    let w = paint_badge(
                        cv,
                        &art,
                        (b, class),
                        0.3,
                        (x, y + 14.0 * row as f32),
                        h,
                        1.0,
                    );
                    widths.push((class, b.w, w, h.max(b.h as f32 + 1.0)));
                }
            }
            widths
        });
        for (class, name, w, h) in widths {
            assert_eq!(w, badge_width(class, name as f32, h), "rang {class}");
        }
        let out = root.join("out/rangs");
        std::fs::create_dir_all(&out).expect("dossier");
        let (w, h) = (cv.width, cv.height);
        image::save_buffer(
            out.join("insignes_redessines.png"),
            &cv.to_rgba(),
            w,
            h,
            image::ColorType::Rgba8,
        )
        .expect("planche");
        // Le dernier rang à six moments de son animation (le prisme passe), haut de 16.
        let mut cv = Canvas::new(4, false);
        cv.redraw(false, |cv| {
            cv.rect(0.0, 0.0, W, H, &Paint::Solid(rgb(0x1a2440)));
            for k in 0..6 {
                let (x, y) = (12.0 + 165.0 * (k % 2) as f32, 12.0 + 30.0 * (k / 2) as f32);
                paint_badge(
                    cv,
                    &art,
                    (&badges[15], 15),
                    k as f32 * 0.3,
                    (x, y),
                    16.0,
                    1.0,
                );
            }
        });
        let (w, h) = (cv.width, cv.height);
        image::save_buffer(
            out.join("king_moments.png"),
            &cv.to_rgba(),
            w,
            h,
            image::ColorType::Rgba8,
        )
        .expect("planche");
    }
}
