//! Le HUD de la page *Score* de l'arcade et de son classement de fin au large (13.6, maquette C1 et
//! la piste de C2) : les trophées du parcours à gauche (ou, au classement, celui qu'on reçoit, en
//! 3D), les résultats à droite, et dessous la piste des trophées : où en est le total, ce qui manque
//! pour le suivant. Le mur de l'arcade défile dessous ([`crate::arcade_scene`]).

use super::shop::Look;
use super::*;

/// Les résultats de l'arcade, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ScoreValues {
    /// Le parcours, depuis 0.
    pub course: usize,
    /// Le score montré de chaque combat ; `None` : pas joué, ou pas encore compté.
    pub fights: [Option<i32>; 5],
    /// Les pièces employées, ce qu'elles multiplient, le total.
    pub parts: Option<String>,
    pub total: Option<i32>,
    /// Où en est la piste.
    pub reached: i32,
    /// L'or, l'argent, le bronze : le seuil, le gain, déjà obtenu.
    pub trophies: [(i32, i32, bool); 3],
    /// La médaille spéciale du parcours (le seuil caché du jeu), obtenue.
    pub special: bool,
    /// « Score », « Award ».
    pub words: [String; 2],
    /// Au classement, le trophée en 3D est montré : son gain, une fois écrit.
    pub given: Option<Option<i32>>,
    /// Le classement de fin (A), ou la page du menu (B).
    pub ranking: bool,
}

/// Les couleurs de l'écran du jeu.
pub(super) const LOOK: Look = Look {
    dark: rgb(0x100c24),
    edge: rgb(0x8fb4dc),
    soft: rgb(0xb8c8e8),
};
const LINE: Color = [0.0, 0.0, 0.0, 0.72];

/// Les deux panneaux, et celui de la piste.
pub(crate) const LEFT: [f32; 4] = [8.0, 27.0, 152.0, 114.0];
const RIGHT: [f32; 4] = [164.0, 27.0, 170.0, 114.0];
const TRACK: [f32; 4] = [8.0, 145.0, 326.0, 28.0];
/// La piste : son bord gauche, sa longueur, la part qui mène au bronze.
const ROAD: (f32, f32) = (100.0, 222.0);
const TO_BRONZE: f32 = 0.6;

/// Où tombe `points` sur la piste (0 à 1) : la première part jusqu'au bronze, le reste jusqu'à l'or.
fn along(points: i32, trophies: &[(i32, i32, bool); 3]) -> f32 {
    let (gold, bronze) = (trophies[0].0 as f32, trophies[2].0 as f32);
    let p = points as f32;
    if p <= bronze {
        TO_BRONZE * (p / bronze.max(1.0)).max(0.0)
    } else {
        (TO_BRONZE + (1.0 - TO_BRONZE) * (p - bronze) / (gold - bronze).max(1.0)).min(1.0)
    }
}

impl Painter<'_> {
    pub(super) fn score(&mut self, v: &ScoreValues) {
        let art = &self.art.score;
        self.level_tag(v.course, 8.0, 7.0);
        self.centered(&art.title, 72.0, 15.0, 1.0, 1.0);
        match v.given {
            Some(award) => self.score_given(v, award),
            None => self.score_trophies(v),
        }
        self.score_results(v);
        self.score_track(v);
        self.fade(false, 20.0, 0.85);
        let key: (&[&str], &str) = if v.ranking {
            (&["A"], "Continue")
        } else {
            (&["B"], "Back")
        };
        self.key_bar(&[key], &[]);
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Une image du jeu depuis `x`, son milieu à la hauteur `y`, à l'échelle `k`.
    pub(super) fn centered(
        &mut self,
        sheet: &crate::hud_wide::HudSheet,
        x: f32,
        y: f32,
        k: f32,
        a: f32,
    ) {
        let (w, h) = (sheet.width as f32 * k, sheet.height as f32 * k);
        let at = [x, y - h / 2.0, w, h];
        self.cv.pixels(&sheet.rgba, sheet.width, at, self.light * a);
    }

    /// Un texte calé à droite en `right`.
    pub(super) fn score_number(&mut self, s: &str, right: f32, y: f32, k: f32, ink: Color) {
        let w = self.width(s, k);
        self.text(s, right - w, y, k, ink, true);
    }

    pub(super) fn score_line(&mut self, [x, y, w, h]: [f32; 4], a: f32) {
        self.fill(&cut(x, y, w, h, 0.0), faint(LINE, a));
    }

    /// Les trois trophées : leur seuil, leur gain ; cernés d'or quand le total les atteint, et
    /// l'étampe du jeu sur ceux qu'on a déjà.
    fn score_trophies(&mut self, v: &ScoreValues) {
        self.shop_frame(&LOOK, LEFT, 5.0, false);
        for (n, &(points, award, won)) in v.trophies.iter().enumerate() {
            let at = [13.0, 31.0 + 36.0 * n as f32, 142.0, 34.0];
            self.trophy_row(at, n, (points, award, won), v.reached, &v.words);
        }
    }

    /// Le trophée `n` (0 l'or) dans `at` : son seuil, son gain ; cerné d'or quand `reached`
    /// l'atteint, et l'étampe du jeu s'il est obtenu.
    pub(super) fn trophy_row(
        &mut self,
        at: [f32; 4],
        n: usize,
        (points, award, won): (i32, i32, bool),
        reached: i32,
        words: &[String; 2],
    ) {
        let [x, y, w, h] = at;
        self.score_line(at, 1.0);
        if reached >= points {
            self.stroke(&cut(x, y, w, h, 0.0), 0.8, GOLD);
        }
        let cup = &self.art.score.trophies[n];
        self.shop_scaled(cup, [x + 2.0, y + h / 2.0 - 16.0, 32.0, 32.0], 1.0);
        if won {
            let won = &self.art.score.won;
            let left = x + 18.0 - won.width as f32 * 0.375;
            self.centered(won, left, y + h / 2.0, 0.75, 1.0);
        }
        let money = crate::text::money(award.max(0) as u32);
        // Les deux mots à la même taille.
        let k = words.iter().fold(MID, |k, s| k.min(self.size(s, w - 98.0)));
        for (n, (word, value)) in words.iter().zip([points.to_string(), money]).enumerate() {
            let y = y + h / 2.0 - 13.5 + 15.0 * n as f32;
            self.text(word, x + 39.0, y + 6.0 - 6.0 * k, k, LOOK.soft, true);
            self.score_number(&value, x + w - 5.0, y, BIG, INK);
        }
    }

    /// Le trophée reçu, que la 3D montre dans le panneau : le bandeau du jeu et le gain.
    fn score_given(&mut self, v: &ScoreValues, award: Option<i32>) {
        let [x, y, w, h] = LEFT;
        self.stroke(&cut(x, y, w, h, 5.0), 0.6, LOOK.edge);
        let Some(award) = award else { return };
        let band = &self.art.score.congratulations;
        let k = ((w - 10.0) / band.width as f32).min(1.0);
        self.centered(
            band,
            x + (w - band.width as f32 * k) / 2.0,
            y + 13.0,
            k,
            1.0,
        );
        self.score_line([x + 5.0, y + h - 20.0, w - 10.0, 15.0], 1.0);
        self.text(&v.words[1], x + 12.0, y + h - 17.0, MID, LOOK.soft, true);
        let money = crate::text::money(award.max(0) as u32);
        self.score_number(&money, x + w - 12.0, y + h - 18.5, BIG, GOLD);
    }

    /// Les cinq combats, les pièces, le total.
    fn score_results(&mut self, v: &ScoreValues) {
        let art = &self.art.score;
        let [x, y, w, _] = RIGHT;
        self.shop_frame(&LOOK, RIGHT, 5.0, false);
        let title = x + (w - art.results.width as f32) / 2.0;
        self.centered(&art.results, title, y + 8.5, 1.0, 1.0);
        let (left, wide, pitch, h) = (x + 6.0, w - 12.0, 13.2, 11.6);
        let right = left + wide - 5.0;
        let row = |n: usize, gap: f32| y + 16.0 + pitch * n as f32 + gap;
        for (n, points) in v.fights.iter().enumerate() {
            let at = [left, row(n, 0.0), wide, h];
            let a = if points.is_some() { 1.0 } else { 0.35 };
            self.score_line(at, a);
            self.centered(&art.fights[n], left + 4.0, at[1] + h / 2.0, 1.0, a);
            if let Some(points) = points {
                self.score_number(&points.to_string(), right, at[1], BIG, INK);
            }
        }
        let at = [left, row(5, 1.0), wide, h];
        self.score_line(at, 1.0);
        self.centered(&art.parts, left + 4.0, at[1] + h / 2.0, 1.0, 1.0);
        if let Some(parts) = &v.parts {
            self.score_number(parts, right, at[1] + 1.4, MID, INK);
        }
        let at = [left, row(6, 2.6), wide, h];
        let rule = cut(left - 2.0, at[1] - 1.9, wide + 4.0, 0.7, 0.0);
        self.fill(&rule, rgb(0x7fb0e8));
        self.score_line(at, 1.0);
        self.centered(&art.total, left + 4.0, at[1] + h / 2.0, 1.0, 1.0);
        if v.special {
            let x = left + 10.0 + art.total.width as f32;
            let medal = &art.special;
            let k = 11.0 / medal.height.max(1) as f32;
            let size = (medal.width as f32 * k, medal.height as f32 * k);
            self.shop_scaled(medal, [x, at[1] + 0.3, size.0, size.1], 1.0);
        }
        if let Some(total) = v.total {
            self.score_number(&total.to_string(), right, at[1], BIG, GOLD);
        }
    }

    /// La piste des trophées (un ajout) : le total y avance vers le bronze, l'argent, l'or ; à
    /// gauche, ce qui manque pour le suivant.
    fn score_track(&mut self, v: &ScoreValues) {
        let [x, y, w, h] = TRACK;
        self.shop_frame(&LOOK, [x, y, w, h], 5.0, false);
        let next = (v.trophies.iter().rev()).find(|t| t.0 > v.reached);
        if let Some(next) = next {
            let label = self.tr("Next trophy").to_owned();
            self.text(&label, x + 8.0, y + 4.5, SMALL, LOOK.soft, false);
            let left = format!("{} pts", next.0 - v.reached);
            self.text(&left, x + 8.0, y + 12.0, BIG, INK, true);
        } else {
            let label = self.tr("All trophies!").to_owned();
            let k = self.size(&label, ROAD.0 - x - 12.0);
            self.text(&label, x + 8.0, y + h / 2.0 - 6.0 * k, k, GOLD, true);
        }
        let (left, long) = ROAD;
        self.road([left, y + 19.0, long, 5.0], v.reached, &v.trophies);
        for (n, &(points, _, won)) in v.trophies.iter().enumerate() {
            let at = left + long * along(points, &v.trophies);
            let a = if v.reached >= points || won { 1.0 } else { 0.5 };
            let cup = &self.art.score.medals[n];
            self.shop_scaled(cup, [at - 7.0, y + 2.5, 14.0, 14.0], a);
        }
    }

    /// Une forme remplie de l'or des pistes, de `y` sur la hauteur `h`.
    pub(super) fn gold(&mut self, shape: &[(f32, f32)], y: f32, h: f32) {
        let stops = [
            (0.0, faint(rgb(0xffe070), self.light)),
            (0.5, faint(rgb(0xff9a20), self.light)),
            (1.0, faint(rgb(0xc83a00), self.light)),
        ];
        self.cv.fill(shape, &Paint::Grad(y, y + h, &stops));
    }

    /// La piste dans `road` : `reached` y avance, un trait à chaque trophée.
    pub(super) fn road(&mut self, road: [f32; 4], reached: i32, trophies: &[(i32, i32, bool); 3]) {
        let [left, _, long, _] = road;
        let full = cut(road[0], road[1], road[2], road[3], 0.0);
        self.fill(&full, faint(LINE, 1.0));
        let part = long * along(reached, trophies);
        if part > 0.0 {
            self.gold(&cut(road[0], road[1], part, road[3], 0.0), road[1], road[3]);
        }
        self.stroke(&full, 0.5, rgb(0xcfe3e3));
        for &(points, ..) in trophies {
            let at = left + long * along(points, trophies);
            let tick = cut(at - 0.4, road[1] - 1.5, 0.8, road[3] + 3.0, 0.0);
            self.fill(&tick, if reached >= points { GOLD } else { INK });
        }
    }
}

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn score_overflow(
    v: &ScoreValues,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |s: &str, k: f32, room: f32| {
        let wide = super::text_size(s, art).0 * k;
        if wide > room {
            out.push(format!("{s:?} : {wide} > {room}"));
        }
    };
    let room = ROAD.0 - TRACK[0] - 12.0;
    check(crate::menu_text::tr(language, "Next trophy"), SMALL, room);
    check(crate::menu_text::tr(language, "All trophies!"), SMALL, room);
    check("145000 pts", BIG, room);
    for word in &v.words {
        check(word, SMALL, 44.0);
    }
    if let Some(parts) = &v.parts {
        let label = art.score.parts.width as f32;
        check(parts, MID, RIGHT[2] - 25.0 - label);
    }
    out
}
