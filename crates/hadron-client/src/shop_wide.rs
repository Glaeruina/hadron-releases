//! Les boutiques au large (13.6, maquette B1, choix du développeur) : le décor du jeu qui défile
//! sur toute la largeur, et la vitrine 3D dans une fenêtre ; par-dessus, le HUD
//! ([`crate::garage_hud`]).
//!
//! Image : un mur de papier peint (le décor de l'écran du haut) percé d'une fenêtre ; derrière,
//! la vitrine de l'écran du bas. Quand une boîte de diorama s'ouvre, la fenêtre s'agrandit
//! jusqu'à remplir l'écran.
//!
//! Détail : la recette haute définition dit pixel par pixel où la 3D se voit (l'alpha de
//! `behind` au centre, de `back_wide` sur les côtés) ; la fenêtre n'est que ce masque, et la 3D
//! est recadrée pour s'y centrer ([`crate::software::DrawList::reframed`]).

use std::sync::Arc;

use hadron_raster::engine2d::{Registers, Unit};

use crate::garage_scene::EngineMemory;
use crate::hd::{BACK_BAND, BACK_WIDTH, Hd3d, HdRecipe, Recipe};
use crate::screen::WIDE_WIDTH;
use crate::system_scene::master_bright;

/// Les pixels de chaque côté de l'écran du jeu dans l'image au large.
const SIDE: i32 = (WIDE_WIDTH as i32 - 256) / 2;

/// La fenêtre de la vitrine sur l'image au large (pixels DS).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Ses coins coupés (en haut à gauche, en bas à droite).
    pub cut: f32,
    /// Le recadrage de la 3D : son échelle, son décalage (vers la droite, vers le bas).
    zoom: f32,
    shift: (f32, f32),
    /// Le point du fond 2D de la vitrine (pixels de l'écran du bas) que montre le coin de l'image.
    back: (f32, f32),
}

/// Toute l'image : la vitrine comme sur la DS, élargie.
pub const FULL: Window = Window {
    x: 0.0,
    y: 0.0,
    w: WIDE_WIDTH as f32,
    h: 192.0,
    cut: 0.0,
    zoom: 1.0,
    shift: (0.0, 0.0),
    back: (-SIDE as f32, 0.0),
};

impl Window {
    /// La fenêtre `[x, y, w, h]` : la 3D réduite à `zoom`, le centre de l'image de la DS posé au
    /// point `center` de l'image au large.
    const fn new([x, y, w, h]: [f32; 4], zoom: f32, center: (f32, f32)) -> Self {
        Self {
            x,
            y,
            w,
            h,
            cut: 6.0,
            zoom,
            shift: (center.0 - WIDE_WIDTH as f32 / 2.0, center.1 - 96.0),
            back: (128.0 - (x + w / 2.0), 96.0 - (y + h / 2.0)),
        }
    }

    /// Toute l'image, sans cadre (Items, maquette I4) : la 3D recadrée pour que `seen` (x0, y0, x1,
    /// y1 sur l'image de la DS) tienne au milieu de `place` (x, y, largeur, hauteur sur l'image au
    /// large), agrandie `most` fois au plus.
    pub fn fitted([x0, y0, x1, y1]: [f32; 4], [x, y, w, h]: [f32; 4], most: f32) -> Self {
        let zoom = most.min(w / (x1 - x0).max(1.0)).min(h / (y1 - y0).max(1.0));
        let middle = ((x0 + x1) / 2.0 - 128.0, (y0 + y1) / 2.0 - 96.0);
        Self {
            zoom,
            shift: (
                x + w / 2.0 - WIDE_WIDTH as f32 / 2.0 - middle.0 * zoom,
                y + h / 2.0 - 96.0 - middle.1 * zoom,
            ),
            ..FULL
        }
    }

    /// La même, sa 3D réduite à la part `t` de sa taille autour du milieu de `place`.
    pub fn shrunk(&self, [x, y, w, h]: [f32; 4], t: f32) -> Self {
        let middle = (x + w / 2.0 - WIDE_WIDTH as f32 / 2.0, y + h / 2.0 - 96.0);
        let toward = |middle: f32, shift: f32| middle + (shift - middle) * t;
        Self {
            zoom: self.zoom * t,
            shift: (
                toward(middle.0, self.shift.0),
                toward(middle.1, self.shift.1),
            ),
            ..*self
        }
    }

    /// Toute l'image, sans cadre (Battle Data, maquette D1) : la 3D réduite à `zoom`, l'image de la
    /// DS glissée de `shift`.
    const fn whole(zoom: f32, shift: (f32, f32)) -> Self {
        Self {
            zoom,
            shift,
            ..FULL
        }
    }

    /// La fenêtre agrandie vers l'image entière, de `t` (0 : elle-même, 1 : toute l'image).
    pub fn grown(&self, t: f32) -> Self {
        self.toward(&FULL, eased(t))
    }

    /// La part `t` du chemin vers la fenêtre `to`.
    pub fn toward(&self, to: &Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            w: mix(self.w, to.w),
            h: mix(self.h, to.h),
            cut: mix(self.cut, to.cut),
            zoom: mix(self.zoom, to.zoom),
            shift: (mix(self.shift.0, to.shift.0), mix(self.shift.1, to.shift.1)),
            back: (mix(self.back.0, to.back.0), mix(self.back.1, to.back.1)),
        }
    }

    /// Le pixel (x, y) de l'image au large est-il dans la fenêtre ?
    fn holds(&self, x: i32, y: i32) -> bool {
        let (px, py) = (x as f32 + 0.5 - self.x, y as f32 + 0.5 - self.y);
        (0.0..self.w).contains(&px)
            && (0.0..self.h).contains(&py)
            && px + py >= self.cut
            && (self.w - px) + (self.h - py) >= self.cut
    }
}

/// Un départ et une arrivée en douceur, de 0 à 1.
pub fn eased(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// La vitrine de la boutique de pièces : un Robo, que le jeu filme à droite du milieu (son
/// panneau est à gauche) ; une arène, qu'il filme au milieu, un peu bas (mesuré sur toute la
/// rotation de deux arènes : son milieu entre 109 et 145 sur 256 pixels, entre 63 et 191 en
/// hauteur) ; des jambes, qu'il vise aussi en plein milieu ([`hadron_sim::part_view::legs_framing`]), descendues un peu
/// pour laisser voir le bas du corps au-dessus. Celle des dioramas, plus basse, sous le titre : la boîte tourne au milieu.
pub const PARTS: Window = Window::new([176.0, 8.0, 158.0, 97.0], 0.55, (231.5, 54.0));
pub const LEGS: Window = Window::new([176.0, 8.0, 158.0, 97.0], 0.55, (258.5, 62.0));
pub const ARENAS: Window = Window::new([176.0, 8.0, 158.0, 97.0], 0.6, (255.0, 43.0));
pub const DIORAMAS: Window = Window::new([176.0, 25.0, 158.0, 96.0], 0.6, (255.0, 72.0));

/// Battle Data (maquette D1) : les mêmes sujets, à droite de la liste et au-dessus de leur fiche
/// (leur milieu vers (238, 70)) : un Robo, des jambes, une arène.
pub const RECORD_PARTS: Window = Window::whole(0.72, (38.0, -34.0));
/// La bombe et le pod, que le jeu filme de plus haut : le Robo descend plus bas dans l'image.
pub const RECORD_LOW: Window = Window::whole(0.64, (41.0, -46.0));
pub const RECORD_LEGS: Window = Window::whole(0.68, (70.0, -20.0));
pub const RECORD_ARENAS: Window = Window::whole(0.56, (67.0, -56.0));

/// Le trophée reçu au classement de l'arcade : dans le panneau de gauche, le mur derrière lui.
pub const TROPHY: Window = {
    let [x, y, w, h] = crate::garage_hud::SCORE_PANEL;
    Window {
        x,
        y,
        w,
        h,
        cut: 5.0,
        // (Entre le bandeau et le gain : le trophée du jeu est haut.)
        zoom: 0.46,
        shift: (x + w / 2.0 - WIDE_WIDTH as f32 / 2.0, y + h / 2.0 - 84.0),
        back: (-SIDE as f32, 0.0),
    }
};

/// Le cadrage d'une arène de Battle Data qui couvre `seen` sur l'image de la DS (x0, y0, x1, y1) :
/// à la hauteur et à la taille de sa place ; celle dont le décor déborde exprès (un avion, les
/// étoiles) garde [`RECORD_ARENAS`]. Elle tourne autour du milieu de l'image : jamais glissée en
/// largeur d'après son dessin.
pub fn record_arena(seen: [f32; 4]) -> Window {
    let fitted = Window::fitted(seen, [148.0, 8.0, 186.0, 110.0], 0.64);
    if fitted.zoom < 0.5 {
        return RECORD_ARENAS;
    }
    Window::whole(fitted.zoom, (RECORD_ARENAS.shift.0, fitted.shift.1))
}

/// L'écran d'avant-combat (maquette A1) : l'arène à droite du menu, au-dessus de sa description ; celle
/// dont le décor déborde exprès garde la place de la maquette.
pub fn ready_arena(seen: [f32; 4]) -> Window {
    const CENTER: f32 = 62.0;
    let fitted = Window::fitted(seen, [134.0, 24.0, 204.0, 122.0], 1.0);
    if fitted.zoom < 0.6 {
        return Window::whole(0.8, (CENTER, -14.0));
    }
    Window::whole(fitted.zoom, (CENTER, fitted.shift.1))
}

/// Une couleur de 8 bits à la luminosité `bright` (de −16, noir, à 16, blanc).
fn lit(c: u8, bright: i32) -> u8 {
    let (c, bright) = (i32::from(c), bright.clamp(-16, 16));
    let goal = if bright < 0 { 0 } else { 255 };
    (c + (goal - c) * bright.abs() / 16) as u8
}

/// L'image `pixels` à la luminosité `bright` (de −16, noir, à 16, blanc), opaque.
pub(crate) fn brighten(pixels: &mut [[u8; 4]], bright: i32) {
    if bright == 0 {
        return;
    }
    let tones: [u8; 256] = std::array::from_fn(|c| lit(c as u8, bright));
    for p in pixels {
        let [r, g, b, _] = p.map(|c| tones[usize::from(c)]);
        *p = [r, g, b, 255];
    }
}

/// Le décor d'un écran de la DS (RGBA, 256 × 192) répété sur toute la largeur, l'écran au milieu :
/// une image de 342 pixels.
pub(crate) fn repeated(decor: &[u8]) -> Vec<[u8; 4]> {
    const WIDTH: usize = crate::screen::WIDE_WIDTH as usize;
    let side = (WIDTH as i32 - 256) / 2;
    let decor = decor.as_chunks::<4>().0;
    (0..WIDTH * 192)
        .map(|k| {
            let x = (k % WIDTH) as i32 - side;
            decor[k / WIDTH * 256 + x.rem_euclid(256) as usize]
        })
        .collect()
}

/// Le papier peint d'une boutique : le décor de son écran du haut (BG0 du moteur B, 256 × 256
/// pixels qui se répètent), peint une fois ; le défilement n'est qu'une copie.
pub struct Wallpaper(Vec<[u8; 4]>);

impl Wallpaper {
    pub fn new(top: &EngineMemory) -> Self {
        let lines = |from: u16| {
            let registers = Registers {
                dispcnt: 0x0021_0110,
                // (Les deux boutiques : le même réglage de BG0.)
                bgcnt: [0x0087, 0, 0, 0],
                vofs: [from, 0, 0, 0],
                ..Registers::default()
            };
            top.image_with(Unit::B, registers, 0, None)
        };
        let mut all = lines(0);
        all.extend(&lines(192)[..4 * 256 * 64]);
        Self(all.as_chunks::<4>().0.to_vec())
    }

    /// Le même, depuis ses pixels (256 × 256) ; un trou y prend la couleur de son voisin de gauche
    /// (le mur de l'arcade allemand en a, que la console montre en bleu).
    pub fn from_pixels(mut pixels: Vec<[u8; 4]>) -> Self {
        for k in 1..pixels.len() {
            if pixels[k][3] == 0 {
                pixels[k] = pixels[k - 1];
            }
        }
        Self(pixels)
    }

    /// Le décor derrière une 3D ([`shot`]) : de [`BACK_WIDTH`] pixels de large, sans la luminosité.
    pub fn back(&self, scroll: (u16, u16)) -> Vec<u8> {
        let edge = (BACK_WIDTH as i32 - 256) / 2;
        (0..192 * BACK_WIDTH as usize)
            .flat_map(|k| {
                let (x, y) = (k % BACK_WIDTH as usize, k / BACK_WIDTH as usize);
                let x = (i32::from(scroll.0) + x as i32 - edge).rem_euclid(256) as usize;
                self.0[256 * ((usize::from(scroll.1) + y) % 256) + x]
            })
            .collect()
    }

    /// Le décor sur toute la largeur, défilé de `scroll`, à la luminosité `bright`.
    pub fn shown(&self, scroll: (u16, u16), bright: i32) -> Vec<u8> {
        let tones: [u8; 256] = std::array::from_fn(|c| lit(c as u8, bright));
        let mut out = Vec::with_capacity(4 * (WIDE_WIDTH * 192) as usize);
        for y in 0..192 {
            let row = 256 * ((usize::from(scroll.1) + y) % 256);
            for x in 0..WIDE_WIDTH as i32 {
                let x = (i32::from(scroll.0) + x - SIDE).rem_euclid(256) as usize;
                let [r, g, b, _] = self.0[row + x].map(|c| tones[usize::from(c)]);
                out.extend([r, g, b, 255]);
            }
        }
        out
    }
}

/// Un mur fixe de 256 × 192 pixels (RGBA) sur toute la largeur : ses deux bords repris en miroir, à la
/// luminosité `bright`.
pub fn mirrored(wall: &[u8], bright: i32) -> Vec<u8> {
    let tones: [u8; 256] = std::array::from_fn(|c| lit(c as u8, bright));
    let pixels = wall.as_chunks::<4>().0;
    (0..192 * WIDE_WIDTH as usize)
        .flat_map(|k| {
            let x = (k % WIDE_WIDTH as usize) as i32 - SIDE;
            let x = if x < 0 { -1 - x } else { x };
            let x = if x > 255 { 511 - x } else { x } as usize;
            let [r, g, b, _] =
                pixels[k / WIDE_WIDTH as usize * 256 + x].map(|c| tones[usize::from(c)]);
            [r, g, b, 255]
        })
        .collect()
}

/// Le fond 2D de la vitrine (BG1 du moteur A, 512 pixels de large), gardé d'un tour à
/// l'autre : repeint seulement quand sa mémoire a changé (le fond d'une autre arène, d'un diorama).
#[derive(Default)]
pub struct ShowcaseBack {
    bg: Vec<u8>,
    palette: Vec<u8>,
    bgcnt: [u16; 4],
    pixels: Vec<[u8; 4]>,
}

impl ShowcaseBack {
    /// Le fond défilé de `x`, sans la luminosité, de [`BACK_WIDTH`] pixels de large ; ses `period`
    /// premiers pixels se répètent (512, ou 256 quand le jeu n'en peint que la moitié).
    pub fn shown(
        &mut self,
        bg: &[u8],
        palette: &[u8],
        bgcnt: [u16; 4],
        x: u16,
        period: i32,
    ) -> Vec<u8> {
        // (Les fonds du moteur A des boutiques tiennent dans les 64 premiers Kio.)
        let bg = &bg[..bg.len().min(0x1_0000)];
        if self.pixels.is_empty() || self.bgcnt != bgcnt || self.palette != palette || self.bg != bg
        {
            self.bg = bg.to_vec();
            self.palette = palette.to_vec();
            self.bgcnt = bgcnt;
            self.paint();
        }
        let mut out = Vec::with_capacity(4 * (BACK_WIDTH * 192) as usize);
        for row in self.pixels.chunks(512) {
            for k in 0..BACK_WIDTH as i32 {
                let x = (i32::from(x) + k - BACK_BAND as i32).rem_euclid(period) as usize;
                out.extend(row[x]);
            }
        }
        out
    }

    fn paint(&mut self) {
        let mut memory = EngineMemory::new(0x10000);
        memory.bg[..self.bg.len()].copy_from_slice(&self.bg);
        let n = self.palette.len().min(memory.palette.len());
        memory.palette[..n].copy_from_slice(&self.palette[..n]);
        let half = |x: u16| {
            let registers = Registers {
                dispcnt: 0x8021_0219,
                bgcnt: self.bgcnt,
                hofs: [0, x, 0, 0],
                ..Registers::default()
            };
            memory.image_with(Unit::A, registers, 0, None)
        };
        let (left, right) = (half(0), half(256));
        let rows = (left.as_chunks::<4>().0.chunks(256)).zip(right.as_chunks::<4>().0.chunks(256));
        self.pixels = rows.flat_map(|(l, r)| l.iter().chain(r)).copied().collect();
    }
}

/// Le voile d'un objet reçu (maquette O1), à la force `t` (0 à 1) : la carte `map` (RGBA, au large)
/// assombrie, une lueur autour du point `glow` ; à la largeur d'un fond de [`shot`].
pub fn veiled(map: &[u8], glow: (f32, f32), t: f32) -> Vec<u8> {
    const NIGHT: [f32; 3] = [4.0, 10.0, 24.0];
    const LIGHT: [f32; 3] = [120.0, 190.0, 255.0];
    let edge = (BACK_WIDTH as usize - WIDE_WIDTH as usize) / 2;
    let map = map.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(4 * BACK_WIDTH as usize * 192);
    for (y, row) in map.chunks(WIDE_WIDTH as usize).enumerate() {
        for x in 0..BACK_WIDTH as usize {
            // (Hors de l'image : sa dernière colonne, jamais montrée.)
            let x = x.saturating_sub(edge).min(row.len() - 1);
            let far = (x as f32 - glow.0).hypot(y as f32 - glow.1) / 105.0;
            let light = 0.36 * t * (1.0 - far).max(0.0);
            let mix = |from: f32, to: f32, k: f32| from + (to - from) * k;
            let lit = |c: usize| {
                let dark = mix(f32::from(row[x][c]), NIGHT[c], 0.62 * t);
                mix(dark, LIGHT[c], light) as u8
            };
            out.extend([lit(0), lit(1), lit(2), 255]);
        }
    }
    out
}

/// Un écran du haut au large : le décor `backdrop` ([`Wallpaper`]), percé de la fenêtre `window` où
/// la vitrine se voit : sa 3D `scene` (aucune pendant qu'une pièce se charge) sur son fond `back`
/// ([`ShowcaseBack`]), à la luminosité `bright`. Sans 3D, une image toute faite de 342 pixels.
pub fn shot(
    backdrop: &[u8],
    window: &Window,
    back: &[u8],
    scene: Option<&Arc<Hd3d>>,
    bright: i32,
) -> (Vec<u8>, Recipe) {
    let (width, band) = (BACK_WIDTH as i32, BACK_BAND as i32);
    let edge = (width - WIDE_WIDTH as i32) / 2;
    // Toute la largeur : alpha 255 dans la fenêtre, nul ailleurs.
    let mut wide = Vec::with_capacity(4 * (width * 192) as usize);
    for y in 0..192 {
        for x in 0..width {
            let x = x - edge;
            if window.holds(x, y) {
                let bx = (x as f32 + window.back.0).round() as i32 + band;
                let by = (y as f32 + window.back.1).round() as i32;
                let at = 4 * (by.clamp(0, 191) * width + bx.clamp(0, width - 1)) as usize;
                wide.extend([back[at], back[at + 1], back[at + 2], 255]);
            } else if (0..WIDE_WIDTH as i32).contains(&x) {
                let at = 4 * (y * WIDE_WIDTH as i32 + x) as usize;
                wide.extend([backdrop[at], backdrop[at + 1], backdrop[at + 2], 0]);
            } else {
                wide.extend([0, 0, 0, 0]);
            }
        }
    }
    let photo = |px: &[u8; 4]| {
        let [r, g, b, a] = *px;
        if a == 0 {
            [r, g, b, 255]
        } else {
            [lit(r, bright), lit(g, bright), lit(b, bright), 255]
        }
    };
    // Les colonnes `from..from + n` de chaque ligne.
    let columns = |from: i32, n: i32| {
        (wide.as_chunks::<4>().0)
            .chunks(width as usize)
            .flat_map(move |row| &row[from as usize..(from + n) as usize])
    };
    let Some(scene) = scene else {
        let flat = columns(edge, WIDE_WIDTH as i32).flat_map(photo).collect();
        return (flat, None);
    };
    let composite: Vec<u8> = columns(band, 256).flat_map(photo).collect();
    let behind = columns(band, 256).flatten().copied().collect();
    let shift = (f64::from(window.shift.0), f64::from(window.shift.1));
    let recipe = HdRecipe {
        scene: Arc::new(Hd3d {
            list: scene.list.reframed(f64::from(window.zoom), shift),
            vram: scene.vram.clone(),
            disp3dcnt: scene.disp3dcnt,
        }),
        composite: composite.clone(),
        behind,
        master_bright: master_bright(bright),
        back_wide: Some(wide),
    };
    (composite, Some(Arc::new(recipe)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La fenêtre montre la vitrine, le reste le décor ; agrandie à fond, elle montre tout, la 3D
    /// comme sur la DS. Témoin : un coin coupé reste du décor.
    #[test]
    fn the_window_shows_the_showcase_and_grows_to_the_whole_screen() {
        let backdrop = [10, 20, 30, 255].repeat(342 * 192);
        let back = [200, 100, 50, 255].repeat(380 * 192);
        let flat = |window: &Window, bright: i32| shot(&backdrop, window, &back, None, bright).0;
        let at = |image: &[u8], x: usize, y: usize| image[4 * (y * 342 + x)..][..3].to_vec();
        let shop = flat(&PARTS, 0);
        assert_eq!(shop.len(), 4 * 342 * 192);
        assert_eq!(at(&shop, 250, 60), [200, 100, 50], "la vitrine");
        assert_eq!(at(&shop, 100, 60), [10, 20, 30], "le décor");
        assert_eq!(at(&shop, 177, 9), [10, 20, 30], "le coin coupé");
        // La luminosité de la vitrine ne touche pas le décor, qui a la sienne.
        let dark = flat(&PARTS, -16);
        assert_eq!(at(&dark, 250, 60), [0, 0, 0]);
        assert_eq!(at(&dark, 100, 60), [10, 20, 30]);
        let full = PARTS.grown(1.0);
        assert_eq!(full, FULL);
        let all = flat(&full, 0);
        assert!(all.as_chunks::<4>().0.iter().all(|p| p[0] == 200));
    }
}
