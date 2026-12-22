//! Le concours de nettoyage et l'écran du nom au large (13.6, maquettes P3 et N1) : l'établi et le
//! clavier du Garage, sans lui. Le concours ajoute un bandeau quand le Robo est propre : le temps, que
//! le jeu compte sans le dire, sa place entre les deux limites, la prime ([`crate::brush_contest`]).
//! L'écran du nom a son décor, son icône et son titre ([`crate::name_entry_scene`]).

use super::shop::Look;
use super::*;

/// Le résultat du concours, pour le HUD d'un tour.
#[derive(Clone, Debug, PartialEq)]
pub struct ContestResult {
    /// L'ouverture du bandeau (0 à 1).
    pub open: f32,
    pub seconds: i32,
    /// Les deux limites (secondes), les trois primes (centimes), de la plus courte à la plus longue,
    /// et la gagnée (0 à 2).
    pub thresholds: [i32; 2],
    pub gains: [i32; 3],
    pub won: usize,
}

const LOOK: Look = Look {
    dark: rgb(0x0a162c),
    edge: rgb(0x5fd6d6),
    soft: rgb(0x5fd6d6),
};
/// Le bandeau, la route du temps (son bord gauche, sa longueur), le bord gauche de la prime.
const STRIP: [f32; 4] = [6.0, 132.0, 330.0, 40.0];
const ROAD: (f32, f32) = (104.0, 138.0);
const GAIN: f32 = 254.0;

impl Painter<'_> {
    /// Le bandeau du résultat ; `clean` : le message du jeu (« All clean! »).
    pub(super) fn contest_result(&mut self, r: &ContestResult, clean: &str) {
        if r.open <= 0.0 {
            return;
        }
        self.hits.clear();
        self.fill(
            &cut(-100.0, 0.0, W + 200.0, H, 0.0),
            faint(NIGHT, 0.5 * r.open),
        );
        let [x, rest, w, h] = STRIP;
        let y = rest + 64.0 * (1.0 - r.open);
        // Les touches de l'établi, dessous, ne servent plus.
        let low = cut(-100.0, H - 17.0, W + 200.0, 17.0, 0.0);
        self.fill(&low, faint(LOOK.dark, r.open));
        self.shop_frame(&LOOK, [x, y, w, h], 5.0, false);
        let k = self.size(clean, ROAD.0 - x - 16.0);
        self.text(clean, x + 10.0, y + 12.0 - 6.0 * k, k, GOLD, true);
        let label = self.tr("Time").to_owned();
        self.text(&label, x + 10.0, y + 24.5, SMALL, LOOK.soft, true);
        let left = x + 14.0 + self.width(&label, SMALL);
        let time = format!("{} s", r.seconds);
        self.text(&time, left, y + 21.0, BIG, INK, true);
        self.contest_road(r, y + 19.0);
        self.fill(&cut(GAIN, y + 5.0, 0.6, h - 10.0, 0.0), LOOK.edge);
        let label = self.tr("Reward").to_owned();
        self.text(&label, GAIN + 7.0, y + 6.5, SMALL, LOOK.soft, true);
        let money = crate::text::money(r.gains[r.won.min(2)].max(0) as u32);
        self.score_number(&money, x + w - 8.0, y + 18.0, BIG, INK);
        if r.open >= 1.0 {
            self.key_bar(&[(&["A"], "Continue")], &[]);
            let a = HitTarget::Key(hadron_sim::Buttons::A.bits());
            self.hit([-100.0, 0.0, W + 200.0, H], a);
        }
    }

    /// La route du temps : jusqu'à une fois et demie la seconde limite ; chaque part, sa prime.
    fn contest_road(&mut self, r: &ContestResult, y: f32) {
        let (left, long) = ROAD;
        let end = (r.thresholds[1] as f32 * 1.5).max(1.0);
        let at = |s: f32| left + long * (s / end).clamp(0.0, 1.0);
        let full = cut(left, y, long, 5.0, 0.0);
        self.fill(&full, rgb(0x08080e));
        let part = at(r.seconds as f32) - left;
        if part > 0.0 {
            self.gold(&cut(left, y, part, 5.0, 0.0), y, 5.0);
        }
        self.stroke(&full, 0.5, rgb(0xcfe3e3));
        let ends = [0.0, r.thresholds[0] as f32, r.thresholds[1] as f32, end];
        for (n, &gain) in r.gains.iter().enumerate() {
            let money = crate::text::money(gain.max(0) as u32);
            let middle = (at(ends[n]) + at(ends[n + 1]) - self.width(&money, SMALL)) / 2.0;
            let ink = if n == r.won { GOLD } else { DIM };
            self.text(&money, middle, y - 9.0, SMALL, ink, true);
        }
        for limit in r.thresholds {
            let x = at(limit as f32);
            self.fill(&cut(x - 0.4, y - 1.5, 0.8, 8.0, 0.0), INK);
            let s = format!("{limit} s");
            let wide = self.width(&s, SMALL);
            self.text(&s, x - wide / 2.0, y + 9.0, SMALL, PALE, true);
        }
    }

    /// Le haut de l'écran du nom : son icône et son titre, dans la langue de la ROM.
    pub(super) fn name_title(&mut self) {
        let [icon, title] = &self.art.name_entry;
        self.shop_scaled(icon, [8.0, 2.0, 16.0, 16.0], 1.0);
        let (w, h) = (title.width as f32, title.height as f32);
        let k = (200.0 / w.max(1.0)).min(0.75);
        self.shop_scaled(title, [29.0, 10.0 - h * k / 2.0, w * k, h * k], 1.0);
    }
}

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn contest_overflow(
    r: &ContestResult,
    clean: &str,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |s: &str, wide: f32, room: f32| {
        if wide > room {
            out.push(format!("{s:?} : {wide} > {room}"));
        }
    };
    let text = |s: &str| super::text_size(s, art).0;
    let tr = |s| crate::menu_text::tr(language, s);
    check(clean, text(clean) * SMALL, ROAD.0 - STRIP[0] - 16.0);
    let time = text(tr("Time")) * SMALL + 14.0 + text("999 s");
    check("Time", time, ROAD.0 - STRIP[0] - 2.0);
    let money = |cents: i32| text(&crate::text::money(cents.max(0) as u32));
    for gain in r.gains {
        check("prime", money(gain), STRIP[0] + STRIP[2] - 8.0 - GAIN - 4.0);
        check("part", money(gain) * SMALL, ROAD.1 / 3.0 - 4.0);
    }
    check("Reward", text(tr("Reward")) * SMALL, 70.0);
    out
}
