//! Le HUD de l'escalier de la survie au large (13.6, maquette E3) : la porte du donjon au milieu de
//! l'image ; le titre, le compteur et la récompense de la DS devant elle, leurs chiffres à volets ;
//! dessous la piste des récompenses (un ajout : les dix paliers du jeu, où en est la série, ce qui
//! manque pour le suivant), puis la question et ses deux boutons ([`crate::stairs_scene`]).

use super::shop::Look;
use super::*;
use crate::hud_wide::reward_text;
use hadron_sim::stairs::{BUTTONS, CountWidget, Digit, FOLDED, PrizeWidget};

/// L'escalier, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct StairsValues {
    pub wins: i32,
    /// Les deux afficheurs, au volet près.
    pub count: CountWidget,
    pub prize: PrizeWidget,
    /// La récompense de chaque dizaine (centimes).
    pub rewards: [i32; 11],
    /// L'ouverture de la boîte (0 à 1), son texte, *Yes* visé (`None` : pas de boutons).
    pub open: f32,
    pub text: Option<String>,
    pub yes: Option<bool>,
}

const LOOK: Look = Look {
    dark: rgb(0x04040c),
    edge: rgb(0x9fd8dc),
    soft: rgb(0x9fd8dc),
};
const DIM: Color = rgb(0x9a98b0);
/// La piste, la boîte ; le bord gauche et la longueur de la route.
const TRACK: [f32; 4] = [12.0, 106.0, 318.0, 32.0];
const BOX: [f32; 4] = [12.0, 141.0, 318.0, 36.0];
const ROAD: (f32, f32) = (84.0, 232.0);
/// Le bas des grands chiffres et leur pas ; le milieu de la récompense, ses bords, son pas, celui de
/// ses signes.
const COUNT: (f32, f32) = (77.0, 27.0);
const PRIZE_Y: f32 = 90.5;
const PRIZE: (f32, f32) = (64.0, 278.0);
const PRIZE_PITCH: (f32, f32) = (16.0, 9.0);
/// La largeur du texte de la boîte (les boutons à sa droite).
const TEXT_WIDTH: f32 = 178.0;

impl Painter<'_> {
    pub(super) fn stairs(&mut self, v: &StairsValues) {
        let title = &self.art.stairs.title;
        let k = 0.75;
        let x = (W - title.width as f32 * k) / 2.0;
        self.centered(title, x, 15.0, k, 1.0);
        self.stairs_count(v);
        self.stairs_prize(&v.prize);
        self.stairs_track(v);
        self.fade(false, 20.0, 0.85);
        self.stairs_box(v);
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// L'image `sheet` dans `[x, y, w, h]`, chaque pixel net.
    fn flap(&mut self, sheet: &crate::hud_wide::HudSheet, at: [f32; 4]) {
        self.cv.pixels(&sheet.rgba, sheet.width, at, self.light);
    }

    /// « 7 Defeated » au milieu : l'ancien chiffre se replie vers le bas, le nouveau se déplie
    /// depuis le haut.
    fn stairs_count(&mut self, v: &StairsValues) {
        let art = &self.art.stairs;
        let places = v.wins.clamp(0, 999).to_string().len();
        let (low, pitch) = COUNT;
        let wide = pitch * places as f32 + 5.0 + art.defeated.width as f32;
        let left = (W - wide) / 2.0;
        let mut draw = |digits: &[Digit; 3], down: bool| {
            for (n, d) in digits.iter().enumerate().filter(|(_, d)| d.shown) {
                let sheet = &art.digits[usize::from(d.value)];
                let (w, full) = (sheet.width as f32, sheet.height as f32);
                let h = full * scale(d);
                let column = (n + places) as f32 - 3.0;
                let x = left + pitch * column + (pitch - w) / 2.0;
                let y = if down { low - h } else { low - full };
                self.flap(sheet, [x, y, w, h]);
            }
        };
        draw(&v.count.new_digits, false);
        draw(&v.count.digits, true);
        let word = &art.defeated;
        let x = left + pitch * places as f32 + 5.0;
        self.centered(word, x, low - word.height as f32 / 2.0, 1.0, 1.0);
    }

    /// « Reward $ 10.00 », les chiffres de la DS.
    fn stairs_prize(&mut self, prize: &PrizeWidget) {
        let art = &self.art.stairs;
        let (left, right) = PRIZE;
        self.centered(&art.reward, left, PRIZE_Y, 1.0, 1.0);
        let place = |n: usize| prize_place(prize, right, n);
        for (n, d) in prize.digits.iter().enumerate().filter(|(_, d)| d.shown) {
            let sheet = &art.prize_digits[usize::from(d.value)];
            let (w, h) = (sheet.width as f32, sheet.height as f32 * scale(d));
            let x = place(n) + (PRIZE_PITCH.0 - w) / 2.0;
            self.flap(sheet, [x, PRIZE_Y - h / 2.0, w, h]);
        }
        // Le point et la virgule, à droite de leur chiffre, au pied des autres.
        let foot = PRIZE_Y + art.prize_digits[0].height as f32 / 2.0;
        let comma = prize.big_mark.then_some((&art.comma, 1));
        for (mark, after) in [Some((&art.point, 4)), comma].into_iter().flatten() {
            let (w, h) = (mark.width as f32, mark.height as f32);
            let x = place(after) + PRIZE_PITCH.0 + (PRIZE_PITCH.1 - w) / 2.0;
            self.centered(mark, x, foot - h / 2.0, 1.0, 1.0);
        }
        let sign = &art.sign;
        let x = place(first_digit(prize)) - sign.width as f32 - 1.0;
        self.centered(sign, x, PRIZE_Y, 1.0, 1.0);
    }

    /// La piste : un palier toutes les dix victoires, le dernier à cent.
    fn stairs_track(&mut self, v: &StairsValues) {
        self.shop_frame(&LOOK, TRACK, 5.0, false);
        let [x, y, _, h] = TRACK;
        let reached = (v.wins.max(0) / 10).min(10) as usize;
        if reached < 10 {
            let label = self.tr("Next reward").to_owned();
            self.text(&label, x + 6.0, y + 4.0, SMALL, LOOK.soft, true);
            let left = (10 * (reached as i32 + 1) - v.wins).to_string();
            let left = self.tr("{} more").replace("{}", &left);
            self.text(&left, x + 6.0, y + 11.0, MID, INK, true);
            let money = reward_text(v.rewards[reached + 1]);
            self.text(&money, x + 6.0, y + 22.5, SMALL, GOLD, true);
        } else {
            let label = self.tr("Top reward!").to_owned();
            let k = self.size(&label, ROAD.0 - x - 10.0);
            self.text(&label, x + 6.0, y + h / 2.0 - 6.0 * k, k, GOLD, true);
        }
        let (left, long) = ROAD;
        let road = [left, y + 13.5, long, 5.0];
        let full = cut(left, road[1], long, road[3], 0.0);
        self.fill(&full, rgb(0x08080e));
        let part = long * v.wins.clamp(0, 100) as f32 / 100.0;
        if part > 0.0 {
            self.gold(&cut(left, road[1], part, road[3], 0.0), road[1], road[3]);
        }
        self.stroke(&full, 0.5, rgb(0xcfe3e3));
        for n in 1..=10usize {
            let at = left + long * n as f32 / 10.0;
            let ink = match n {
                _ if n <= reached => GOLD,
                _ if n == reached + 1 => INK,
                _ => DIM,
            };
            let tick = cut(at - 0.4, road[1] - 1.5, 0.8, road[3] + 3.0, 0.0);
            self.fill(&tick, if n <= reached { GOLD } else { INK });
            let prize = reward_text(v.rewards[n]);
            let prize = prize.trim_end_matches(".00").to_owned();
            for (s, y) in [(prize, y + 4.0), ((10 * n).to_string(), y + 22.5)] {
                let x = at - self.width(&s, SMALL) / 2.0;
                self.text(&s, x, y, SMALL, ink, true);
            }
        }
    }

    /// La boîte de la DS à plat : le texte à gauche, les deux boutons à droite ; un clic y répond,
    /// comme le stylet.
    fn stairs_box(&mut self, v: &StairsValues) {
        if v.open <= 0.0 {
            return;
        }
        let [x, y, w, h] = BOX;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (ow, oh) = (w * v.open, h * v.open);
        let frame = [cx - ow / 2.0, cy - oh / 2.0, ow, oh];
        self.shop_frame(&LOOK, frame, 5.0 * v.open, false);
        if let Some(text) = &v.text {
            let lines: Vec<&str> = text.lines().collect();
            let k = if lines.len() > 1 { MID } else { BIG };
            let pitch = 13.0 * k;
            let top = cy - pitch * lines.len() as f32 / 2.0;
            for (n, line) in lines.iter().enumerate() {
                let left = x + 6.0 + (TEXT_WIDTH - self.width(line, k)) / 2.0;
                self.text(line, left, top + pitch * n as f32, k, INK, true);
            }
        }
        let Some(yes) = v.yes else { return };
        for (n, at) in [(0, x + w - 102.0), (1, x + w - 36.0)] {
            let on = yes == (n == 1);
            let button = &self.art.stairs.buttons[n][usize::from(on)];
            let (bw, bh) = (button.width as f32, button.height as f32);
            self.centered(button, at - bw / 2.0, cy, 1.0, 1.0);
            if on {
                self.corners(at - bw / 2.0, cy - bh / 2.0, bw, bh, rgb(0xc8f070));
            }
            let (tx, ty) = BUTTONS[n];
            let place = [at - 31.0, cy - 13.0, 62.0, 26.0];
            self.hit(place, HitTarget::Tap(tx, ty));
        }
        self.key_bar(&[(&["B"], "No"), (&["A"], "Confirm")], &[]);
    }
}

/// L'échelle verticale d'un chiffre (1 : posé ; replié, presque rien).
fn scale(d: &Digit) -> f32 {
    d.scale.unwrap_or(0x1000).max(FOLDED) as f32 / 4096.0
}

/// Le bord gauche du chiffre `n` (0 à 6) du montant calé à droite en `right` : le point après le 4,
/// la virgule après le 1.
fn prize_place(prize: &PrizeWidget, right: f32, n: usize) -> f32 {
    let (pitch, mark) = PRIZE_PITCH;
    let marks = usize::from(n <= 4) + usize::from(n <= 1 && prize.big_mark);
    right - pitch * (7 - n) as f32 - mark * marks as f32
}

/// Le premier chiffre du montant (`symbol_x`, où la DS colle le signe).
fn first_digit(prize: &PrizeWidget) -> usize {
    let mark = if prize.big_mark { 0x18 } else { 8 };
    ((prize.symbol_x + mark - hadron_sim::stairs::PRIZE_BASE_X) / 16).clamp(0, 6) as usize
}

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn stairs_overflow(
    v: &StairsValues,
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
    for line in v.text.iter().flat_map(|t| t.lines()) {
        let many = v.text.as_ref().is_some_and(|t| t.contains('\n'));
        check(line, text(line) * if many { MID } else { BIG }, TEXT_WIDTH);
    }
    let room = ROAD.0 - TRACK[0] - 8.0;
    check("Next reward", text(tr("Next reward")) * SMALL, room);
    check("Top reward!", text(tr("Top reward!")) * SMALL, room);
    check("more", text(&tr("{} more").replace("{}", "10")) * MID, room);
    let sheets = &art.stairs;
    let sign = prize_place(&v.prize, PRIZE.1, first_digit(&v.prize)) - sheets.sign.width as f32;
    check("Reward", PRIZE.0 + sheets.reward.width as f32, sign - 1.0);
    let count = 3.0 * COUNT.1 + 5.0 + sheets.defeated.width as f32;
    check("Defeated", count, W - 20.0);
    out
}
