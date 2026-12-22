//! Le HUD de l'écran Items au large (13.6, maquette I4) : la collection en petites images à gauche,
//! le nom et la description de l'objet choisi en bas, sans cadre ; l'objet et le décor du jeu sont
//! dessous ([`crate::items_scene`]).

use super::shop::{BAR, BAR_EDGE, Look};
use super::*;
use crate::items_scene::ItemThumbs;

/// Les colonnes de la collection.
pub const COLUMNS: usize = 4;
/// Ses rangées visibles : les 24 objets du jeu tiennent ; au-delà, elle suit l'objet choisi.
const ROWS: usize = 6;

/// La largeur de la description, sur trois lignes.
pub(super) const TEXT_WIDTH: f32 = 208.0;

/// L'écran Items, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ItemsValues {
    /// Les objets possédés, par nom de fiche, et le choisi.
    pub files: Vec<String>,
    pub line: usize,
    /// Son nom et sa description.
    pub name: String,
    pub description: String,
    /// De la collection (0) à la caméra libre (1) : les cadres sortent de l'écran.
    pub free: f32,
    pub thumbs: std::sync::Arc<ItemThumbs>,
}

/// Les couleurs de l'écran du jeu.
const LOOK: Look = Look {
    dark: rgb(0x281204),
    edge: rgb(0xf0a860),
    soft: rgb(0xf2b878),
};
const CELL: Color = rgb(0x5a2e0e);

impl Painter<'_> {
    pub(super) fn items(&mut self, v: &ItemsValues) {
        let art = self.art;
        let [icon, title] = &art.items;
        // Le dégradé du bas : le texte et les touches, puis les touches seules.
        self.fade(false, 62.0 - 40.0 * v.free, 0.85);
        let out = -130.0 * v.free;
        self.shop_scaled(icon, [8.0 + out, 3.0, 20.0, 20.0], 1.0);
        // Le titre ne va pas jusqu'à l'objet (« INVENTAIRE », en français, rapetisse).
        const TITLE_ROOM: f32 = 88.0;
        let (tw, th) = (title.width as f32, title.height as f32);
        let k = (TITLE_ROOM / tw).min(1.0);
        if k < 1.0 {
            let at = [33.0 + out, 13.0 - th * k / 2.0, tw * k, th * k];
            self.shop_scaled(title, at, 1.0);
        } else {
            self.shop_sprite(title, 33.0 + out, 13.0 - (title.height / 2) as f32, 1.0);
        }
        self.item_grid(v, out);
        let low = 60.0 * v.free;
        // Le rang de l'objet : à côté du titre s'il y tient, sinon au bout de son nom.
        let place = format!("{}/{}", (v.line + 1).min(v.files.len()), v.files.len());
        let pw = self.width(&place, SMALL);
        let (x, y) = if 33.0 + tw + 4.0 + pw <= 33.0 + TITLE_ROOM {
            ((114.0 - pw).max(37.0 + tw) + out, 11.0)
        } else {
            (W - 8.0 - pw, 141.0 + low)
        };
        self.text(&place, x, y, SMALL, LOOK.soft, true);
        self.text(&v.name, 126.0, 138.0 + low, MID, GOLD, true);
        self.shop_lines(&v.description, [126.0, 149.5 + low, TEXT_WIDTH], 3, INK);
        let keys: [(&[&str], &str); 4] = [
            (&["B"], "Back"),
            (&["X"], "Rotate"),
            (&["L"], "Zoom"),
            (&["Y"], "Move"),
        ];
        self.key_bar(&keys, &[]);
    }

    /// Les petites images dans leur cadre, décalées de `out` ; cliquables tant qu'elles sont là.
    fn item_grid(&mut self, v: &ItemsValues, out: f32) {
        let rows = v.files.len().div_ceil(COLUMNS);
        if rows == 0 || v.free >= 1.0 {
            return;
        }
        let top = (v.line / COLUMNS)
            .saturating_sub(ROWS / 2)
            .min(rows.saturating_sub(ROWS));
        let frame = [6.0 + out, 27.0, 109.0, 23.4 * rows.min(ROWS) as f32 + 4.6];
        self.shop_frame(&LOOK, frame, 4.0, false);
        let shown = v.files.iter().enumerate();
        for (k, file) in shown.skip(top * COLUMNS).take(ROWS * COLUMNS) {
            let (w, h) = (25.0, 22.0);
            let x = 9.0 + 26.0 * (k % COLUMNS) as f32 + out;
            let y = 30.0 + 23.4 * (k / COLUMNS - top) as f32;
            let on = k == v.line;
            let cell = cut(x, y, w, h, 2.5);
            let (fill, edge) = if on {
                (faint(BAR, 0.95), BAR_EDGE)
            } else {
                (faint(CELL, 0.7 * self.opacity), faint(LOOK.edge, 0.5))
            };
            self.fill(&cell, fill);
            self.stroke(&cell, 0.4, edge);
            if let Some(image) = v.thumbs.get(file) {
                // Quatre fois plus fine que l'écran de la DS ; une petite, agrandie à la case.
                let (iw, ih) = (image.width as f32, image.height as f32);
                let fit = (21.0 / iw.max(1.0)).min(19.0 / ih.max(1.0));
                let (iw, ih) = (iw * fit, ih * fit);
                let at = [x + (w - iw) / 2.0, y + (h - ih) / 2.0, iw, ih];
                self.shop_scaled(image, at, 1.0);
            }
            if on {
                self.brackets(x, y, w, h);
            }
            if v.free == 0.0 {
                self.hit([x, y, 26.0, 23.4], HitTarget::Pick(Pick::Line(k)));
            }
        }
        if v.free == 0.0 {
            self.hit(frame, HitTarget::Block);
        }
    }
}
