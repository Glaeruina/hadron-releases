//! Le HUD du choix de l'arène du combat libre de la borne au large (13.6, maquette B1) : les
//! vignettes du jeu à gauche, trois par rangée comme sur la DS (la croix y garde ses gestes) ; à
//! droite l'arène visée, qui tourne, son nom et sa description aux places de l'écran d'avant-combat
//! ([`super::ready`], [`crate::arena_select_scene`]).

use super::*;
use hadron_sim::arena_select::WIDE_ROWS;
use hadron_sim::garage::Pick;

/// Le choix de l'arène, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ArenasValues {
    /// Les cases (*Random Select* en tête), par nom de fichier, et leurs vignettes.
    pub files: Vec<String>,
    pub thumbs: std::sync::Arc<crate::items_scene::ItemThumbs>,
    /// La case visée, la première rangée montrée.
    pub line: usize,
    pub top: usize,
    /// L'arène montrée : son nom, sa description jusqu'où elle est écrite (`None` : elle n'en a pas).
    pub name: String,
    pub text: Option<String>,
    /// « Please select a stage. »
    pub prompt: String,
    /// L'annonce de l'arène choisie.
    pub decided: Option<String>,
    /// *Quit Free Battle?*, et si *Yes* est choisi.
    pub question: Option<(String, bool)>,
}

const PANEL: [f32; 4] = [6.0, 8.0, 124.0, 164.0];
/// Une vignette : son coin, ses pas, sa taille (4 sur 3, comme celles du jeu).
const FROM: (f32, f32) = (11.0, 21.5);
const PITCH: (f32, f32) = (37.6, 29.6);
const SIZE: (f32, f32) = (35.0, 26.25);

impl Painter<'_> {
    pub(super) fn arenas(&mut self, v: &ArenasValues) {
        let look = super::ready::LOOK;
        self.shop_frame(&look, PANEL, 5.0, false);
        let k = if self.width(&v.prompt, SMALL) <= PANEL[2] - 14.0 {
            SMALL
        } else {
            0.4
        };
        self.text(
            &v.prompt,
            PANEL[0] + 7.0,
            15.5 - 6.0 * k,
            k,
            look.soft,
            true,
        );
        let seen = WIDE_ROWS as usize;
        let shown = v.files.iter().enumerate();
        for (n, file) in shown.skip(3 * v.top).take(3 * seen) {
            let (column, row) = (n % 3, n / 3 - v.top);
            let x = FROM.0 + PITCH.0 * column as f32;
            let y = FROM.1 + PITCH.1 * row as f32;
            let at = [x, y, SIZE.0, SIZE.1];
            let on = n == v.line;
            if let Some(image) = v.thumbs.get(file) {
                self.shop_scaled(image, at, if on { 1.0 } else { 0.8 });
            }
            if on {
                self.stroke(&cut(x, y, at[2], at[3], 0.0), 0.8, rgb(0x18c8b0));
                self.corners(x, y, at[2], at[3], rgb(0xc8f070));
            }
            self.hit(at, HitTarget::Pick(Pick::Line(n)));
        }
        let rows = v.files.len().div_ceil(3);
        if rows > seen {
            let (x, y, h) = (PANEL[0] + PANEL[2] - 4.5, FROM.1, 144.5);
            let part = |n: usize| h * n as f32 / rows as f32;
            self.fill(&cut(x, y, 2.5, h, 0.0), faint(NIGHT, 0.6));
            let thumb = cut(x, y + part(v.top), 2.5, part(seen), 0.0);
            self.fill(&thumb, rgb(0x58c8f0));
        }
        self.arena_words(&v.name, v.text.as_deref());
        self.fade(false, 20.0, 0.85);
        self.key_bar(&[(&["B"], "Quit"), (&["A"], "Confirm")], &[]);
        if let Some(text) = &v.decided {
            // L'annonce, avant le noir : plus rien ne se choisit.
            self.hits.clear();
            let w = self.width(text, MID) + 24.0;
            let [x, y, h] = [(W - w) / 2.0, 78.0, 24.0];
            self.fill(&cut(x, y, w, h, 5.0), faint(look.dark, 0.92));
            self.stroke(&cut(x, y, w, h, 5.0), 0.7, look.edge);
            self.text(text, x + 12.0, y + 7.5, MID, INK, true);
        } else if let Some((text, yes)) = &v.question {
            self.ready_question(text, *yes);
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }
}
