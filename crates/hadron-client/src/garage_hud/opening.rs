//! Le HUD du début du jeu au large (13.6) : les logos du démarrage (maquette L1 : l'avis de
//! l'écran du bas sur une ligne) et l'écran-titre (T2 : le logo en haut, les boutons dessous, deux
//! par deux). Les décors sont dessous ([`crate::movie_scene`], [`crate::title_wide`]).

use super::*;
use crate::hud_wide::HudSheet;
use crate::title_wide::{FINE, LOGO_SCALE};

/// Le début du jeu, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub enum OpeningValues {
    /// Entre deux écrans : une image unie.
    Blank,
    /// Le logo n° `logo`, et les luminosités (−16 noir, 16 blanc) des deux écrans de la DS : la
    /// sienne, celle de l'avis.
    Logos {
        logo: usize,
        bright: [i8; 2],
    },
    /// Le film d'ouverture : rien par-dessus.
    Film,
    Title(TitleValues),
}

#[derive(Clone, Debug)]
pub struct TitleValues {
    /// Les portes sont fermées, ou s'ouvrent.
    pub waiting: bool,
    /// Le sous-menu d'*Options* à la place du menu.
    pub options: bool,
    /// Le bouton choisi (aucun avant que le menu ne soit ouvert).
    pub choice: Option<usize>,
    pub has_save: bool,
    /// La taille du bouton qu'on valide (1 au repos).
    pub pulse: f32,
    /// « Touch to Start!! » est allumé.
    pub touch: bool,
    /// La part montrée des boutons : la luminosité de l'écran du bas.
    pub low: f32,
    /// Ce qu'on voit des boutons en chaque point de l'image (sur 16) pendant que l'écran s'ouvre.
    pub seen: Option<Vec<u8>>,
}

/// Le milieu du logo.
const LOGO: (f32, f32) = (W / 2.0, 31.0);
/// Le milieu de chaque bouton : le menu, puis le sous-menu.
const PLACES: [(f32, f32); 8] = [
    (171.0, 88.0),
    (97.5, 121.0),
    (244.5, 121.0),
    (126.5, 154.0),
    (215.5, 154.0),
    (171.0, 90.0),
    (171.0, 123.0),
    (171.0, 156.0),
];
const CURSOR: Color = rgb(0xd8f890);

impl Painter<'_> {
    pub(super) fn opening(&mut self, v: &OpeningValues) {
        match v {
            OpeningValues::Blank | OpeningValues::Film => {}
            OpeningValues::Logos { logo, bright } => self.logos(*logo, *bright),
            OpeningValues::Title(title) => self.title(title),
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Un logo, un peu plus haut que sur la DS, et l'avis de l'écran du bas, ses lignes à la suite.
    /// Sur le blanc du papier, un fondu au blanc les efface ; un fondu au noir les assombrit.
    fn logos(&mut self, logo: usize, bright: [i8; 2]) {
        const GAP: f32 = 4.0;
        const UP: f32 = 6.0;
        let art = self.art;
        let fades = bright.map(|level| {
            let left = 1.0 - f32::from(level.unsigned_abs().min(16)) / 16.0;
            if level > 0 { (left, 1.0) } else { (1.0, left) }
        });
        let (sheet, (x, y)) = &art.title.logos[logo];
        self.fine_image(sheet, (SIDE + x, y - UP), 1.0, fades[0]);
        let lines = &art.title.notice;
        let size = |l: &HudSheet| l.width as f32 / FINE + GAP;
        let mut x = (W - lines.iter().map(size).sum::<f32>() + GAP) / 2.0;
        for line in lines {
            self.fine_image(line, (x, 176.0), 1.0, fades[1]);
            x += size(line);
        }
    }

    fn title(&mut self, v: &TitleValues) {
        let art = &self.art.title;
        if !v.waiting || v.seen.is_some() {
            let light = std::mem::replace(&mut self.light, v.low * self.motion.shown);
            for n in if v.options { 5..8 } else { 0..5 } {
                self.title_button(v, n);
            }
            self.light = light;
        }
        if let Some(seen) = &v.seen {
            self.cv
                .veil(|x, y| f32::from(seen[(y * W as u32 + x) as usize]) / 16.0);
        }
        // (Le milieu du logo, son halo et son « TM » à part, est en (120, 47) de son image.)
        let (cx, cy) = LOGO;
        let corner = (cx - 120.0 * LOGO_SCALE, cy - 47.0 * LOGO_SCALE);
        self.fine_image(&art.logo, corner, 1.0, (self.light, 1.0));
        if v.touch {
            let (sheet, (x, y)) = &art.touch;
            let at = (SIDE + x, crate::title_wide::LOWERED as f32 + y);
            self.fine_image(sheet, at, 1.0, (v.low * self.motion.shown, 1.0));
        }
        if v.waiting {
            self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Tap(128, 96));
        } else {
            self.fade(false, 18.0, 0.85);
            let keys: [(&[&str], &str); 2] = [(&["A"], "Confirm"), (&["B"], "Back")];
            self.key_bar(&keys[..1 + usize::from(v.options)], &[]);
        }
        let w = self.width(&art.footer, SMALL);
        self.text(&art.footer, W - 6.0 - w, H - 10.5, SMALL, INK, true);
    }

    /// Une image agrandie d'avance ([`crate::title_wide::TitleSheets`]), son coin en (x, y), `k` fois
    /// sa taille, à l'opacité `a` et assombrie de `shade`.
    fn fine_image(&mut self, sheet: &HudSheet, (x, y): (f32, f32), k: f32, (a, shade): (f32, f32)) {
        let size = |n: usize| k * n as f32 / FINE;
        let at = [x, y, size(sheet.width), size(sheet.height)];
        if self.cv.blit(sheet, at, a, shade) {
            return;
        }
        let mut rgba = sheet.rgba.clone();
        for px in rgba.as_chunks_mut::<4>().0 {
            for (c, k) in px.iter_mut().zip([shade, shade, shade, a]) {
                *c = (f32::from(*c) * k) as u8;
            }
        }
        let (w, h) = (sheet.width as u32, sheet.height as u32);
        self.cv.image(&rgba, sheet.width, [0, 0, w, h], at);
    }

    /// Le bouton `n` (0 à 4 le menu, 5 à 7 le sous-menu), son ombre, et les coins de celui qui est
    /// choisi ; un clic touche le bouton de la DS.
    fn title_button(&mut self, v: &TitleValues, n: usize) {
        let art = &self.art.title;
        let place = if v.options { n - 5 } else { n };
        let chosen = v.choice == Some(place);
        let sheet = if chosen {
            &art.chosen[n]
        } else if !v.has_save && n > 0 {
            &art.grey[n]
        } else {
            &art.plain[n]
        };
        let k = if chosen { v.pulse } else { 1.0 };
        let size = k / FINE;
        let (w, h) = (size * sheet.width as f32, size * sheet.height as f32);
        let (cx, cy) = PLACES[n];
        let (x, y) = (cx - w / 2.0, cy - h / 2.0);
        self.fill(&cut(x + 2.5, y + 2.5, w, h, 3.0), [0.16, 0.0, 0.0, 0.45]);
        self.fine_image(sheet, (x, y), k, (self.light, 1.0));
        if chosen {
            self.corners(x, y, w, h, CURSOR);
        }
        if !v.waiting {
            let (tx, ty) = hadron_sim::title::ENTRY_AT[place];
            self.hit([x, y, w, h], HitTarget::Tap(tx, ty));
        }
    }
}
