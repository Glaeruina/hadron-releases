//! Le HUD du choix du parcours de l'arcade au large (13.6, maquette P1 et la piste de P2) : les
//! parcours ouverts à gauche, leur record et leurs trophées ; à droite les trois trophées du parcours
//! visé, sous la piste où son record avance. Le mur de l'arcade défile dessous
//! ([`crate::arcade_scene`]).

use super::score::LOOK;
use super::*;
use hadron_sim::garage::Pick;

/// Le choix du parcours, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct CoursesValues {
    /// Les parcours ouverts : le record, les drapeaux de leurs trophées.
    pub courses: Vec<(i32, u8)>,
    /// Le parcours visé, et le premier montré.
    pub cursor: usize,
    pub top: usize,
    /// L'or, l'argent, le bronze du parcours visé : le seuil, le gain, déjà obtenu.
    pub trophies: [(i32, i32, bool); 3],
    /// « Score », « Award ».
    pub words: [String; 2],
    /// « OK? », et si *Yes* est choisi.
    pub question: Option<(String, bool)>,
}

const LIST: [f32; 4] = [8.0, 26.0, 190.0, 147.0];
const SHEET: [f32; 4] = [204.0, 26.0, 130.0, 147.0];
/// Une ligne de la liste : sa largeur, son pas, sa hauteur.
const ROW: (f32, f32, f32) = (174.0, 27.7, 25.0);

impl Painter<'_> {
    pub(super) fn courses(&mut self, v: &CoursesValues) {
        let title = &self.art.score.title;
        let k = (LIST[2] / title.width.max(1) as f32).min(1.0);
        self.centered(title, 10.0, 15.0, k, 1.0);
        self.shop_frame(&LOOK, LIST, 5.0, false);
        let seen = hadron_sim::arcade::WIDE_ROWS as usize;
        for r in 0..seen {
            let y = LIST[1] + 5.0 + ROW.1 * r as f32;
            self.course_row(v, v.top + r, [LIST[0] + 5.0, y, ROW.0, ROW.2]);
        }
        if v.courses.len() > seen {
            let (x, y, h) = (LIST[0] + 183.0, LIST[1] + 5.0, 136.0);
            let n = v.courses.len() as f32;
            self.score_line([x, y, 3.0, h], 0.8);
            let (from, part) = (h * v.top as f32 / n, h * seen as f32 / n);
            self.fill(&cut(x, y + from, 3.0, part, 0.0), rgb(0x58c8f0));
        }
        // La fiche du parcours visé.
        self.level_tag(v.cursor, SHEET[0], 7.0);
        self.shop_frame(&LOOK, SHEET, 5.0, false);
        let best = v.courses.get(v.cursor).map_or(0, |c| c.0);
        let left = SHEET[0] + 5.0;
        self.road([left, SHEET[1] + 6.5, 120.0, 5.0], best, &v.trophies);
        for n in 0..3 {
            let at = [left, SHEET[1] + 17.0 + 42.5 * n as f32, 120.0, 40.5];
            self.trophy_row(at, n, v.trophies[n], best, &v.words);
        }
        self.fade(false, 20.0, 0.85);
        let keys: [(&[&str], &str); 2] = [(&["B"], "Back"), (&["A"], "Confirm")];
        self.key_bar(&keys, &[]);
        if let Some((text, yes)) = &v.question {
            self.course_question(v.cursor, text, *yes);
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Le parcours `n` de la liste ; pas ouvert : une ligne vide, comme sur la DS.
    fn course_row(&mut self, v: &CoursesValues, n: usize, at: [f32; 4]) {
        let [x, y, w, h] = at;
        let Some(&(best, flags)) = v.courses.get(n) else {
            return self.score_line(at, 0.65);
        };
        if n == v.cursor {
            let shape = cut(x, y, w, h, 0.0);
            self.fill(&shape, faint(rgb(0x145470), 0.92));
            self.stroke(&shape, 0.8, rgb(0x18c8b0));
            self.corners(x + 1.0, y + 1.0, w - 2.0, h - 2.0, rgb(0xc8f070));
        } else {
            self.score_line(at, 1.0);
        }
        self.level(n, x + 6.0, y + h / 2.0);
        self.text("SCORE", x + 54.0, y + 3.0, SMALL, LOOK.soft, true);
        let ink = if best > 0 { INK } else { rgb(0x7f8aa8) };
        self.text(&best.to_string(), x + 54.0, y + 10.5, BIG, ink, true);
        // L'or, l'argent, le bronze, leur place vide s'ils manquent ; les deux autres médailles du
        // jeu (les drapeaux 0 et 4), en petit, seulement obtenues.
        for bit in 0..5 {
            let place = match bit {
                0 => [x + 105.0, y + 2.5, 9.5, 9.5],
                4 => [x + 105.0, y + 13.0, 9.5, 9.5],
                _ => [x + 98.5 + 18.5 * bit as f32, y + 4.0, 17.0, 17.0],
            };
            if flags & (1 << bit) != 0 {
                // (La médaille est plus haute que large.)
                let mark = &self.art.score.marks[bit];
                let [x, y, w, h] = place;
                let wide = w * (mark.width as f32 / mark.height.max(1) as f32).min(1.0);
                self.shop_scaled(mark, [x + (w - wide) / 2.0, y, wide, h], 1.0);
            } else if (1..4).contains(&bit) {
                let [x, y, w, h] = place;
                self.stroke(&cut(x, y, w, h, 0.0), 0.5, faint(LOOK.edge, 0.35));
            }
        }
        self.hit(at, HitTarget::Pick(Pick::Line(n)));
    }

    /// « Lv. n » au milieu de son cadre (54 × 16), dont le coin est en (x, y).
    pub(super) fn level_tag(&mut self, course: usize, x: f32, y: f32) {
        self.shop_frame(&LOOK, [x, y, 54.0, 16.0], 4.0, false);
        let art = &self.art.score;
        let w = (art.level.width + art.numbers[course.min(9)].width) as f32 + 3.0;
        self.level(course, x + 27.0 - w / 2.0, y + 8.0);
    }

    /// « Lv. n » depuis `x`, son milieu à la hauteur `y`.
    pub(super) fn level(&mut self, course: usize, x: f32, y: f32) {
        let art = &self.art.score;
        self.centered(&art.level, x, y, 1.0, 1.0);
        let x = x + art.level.width as f32 + 3.0;
        self.centered(&art.numbers[course.min(9)], x, y, 1.0, 1.0);
    }

    /// « OK? » : le parcours rappelé ; un clic répond. (Sur la DS, haut et bas passent de l'un à
    /// l'autre ; *No* est aussi B.)
    fn course_question(&mut self, course: usize, text: &str, yes: bool) {
        use hadron_sim::Buttons as B;
        self.hits.clear();
        self.fill(&cut(-100.0, 0.0, W + 200.0, H, 0.0), faint(NIGHT, 0.55));
        let [x, y, w, h] = [96.0, 62.0, 150.0, 62.0];
        self.fill(&cut(x, y, w, h, 6.0), faint(LOOK.dark, 0.95));
        self.stroke(&cut(x, y, w, h, 6.0), 0.6, LOOK.edge);
        self.level(course, x + 26.0, y + 16.0);
        self.text(text, x + 92.0, y + 10.0, BIG, INK, true);
        let held = if yes { B::A } else { B::UP };
        for (left, label, on, key) in [(12.0, "No", !yes, B::B), (82.0, "Yes", yes, held)] {
            let at = [x + left, y + 36.0, 56.0, 14.0];
            self.button(at, label, MID, on);
            self.hit(at, HitTarget::Key(key.bits()));
        }
    }
}
