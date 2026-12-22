//! Le HUD de la scène de fin du combat au large (13.6, maquette F2) : la scène et le grand mot ne
//! bougent pas ; ce que la DS montre sur son écran du bas tient dans un bandeau : les notes et les
//! gains, la mission, « TRY AGAIN? », le ticket de l'arcade. La jauge de la Fusion pure, quand le
//! combat la montre, en lame au-dessus ([`crate::ending`]).

use super::shop::Look;
use super::*;

/// La scène de fin, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct EndValues {
    /// L'ouverture du bandeau (0 à 1).
    pub open: f32,
    pub body: EndBody,
    /// La jauge de la Fusion pure : sa part remplie, et si ce combat la permet.
    pub soul: Option<(f32, bool)>,
}

/// Ce que porte le bandeau.
#[derive(Clone, Debug)]
pub enum EndBody {
    /// Encore rien : la scène joue.
    Nothing,
    /// Les notes : les lignes montrées (PV, temps, combo), les rangs (0 = S … 4 = D), le combo, des
    /// pièces illégales ; l'argent (centimes) et l'expérience comptés.
    Results {
        rows: usize,
        ranks: [u8; 2],
        combo: u16,
        illegal: bool,
        gain: (u32, u32),
    },
    /// Une mission : réussie, montrée, la distance des deux mots à leur place (0 arrivés, 1 partis),
    /// la prime.
    Mission {
        won: bool,
        shown: bool,
        away: f32,
        gain: (u32, u32),
    },
    /// « TRY AGAIN? » : montrée, *Yes* choisi, l'échelle du bouton qu'on valide.
    Retry {
        text: String,
        shown: bool,
        yes: bool,
        scale: f32,
    },
    /// Le ticket de l'arcade : le parcours, ses cinq lignes (la valeur, les points) une fois écrites.
    Arcade {
        course: usize,
        lines: Box<[Option<(String, String)>; 5]>,
    },
    /// « GAME OVER », à cette distance de sa place (en pixels).
    GameOver { slide: f32 },
}

impl EndValues {
    /// La scène joue, le bandeau fermé.
    pub fn nothing() -> Self {
        Self {
            open: 0.0,
            body: EndBody::Nothing,
            soul: None,
        }
    }
}

const LOOK: Look = Look {
    dark: rgb(0x060c22),
    edge: rgb(0x9fc4e4),
    soft: rgb(0x9fc4e4),
};
/// Le bandeau, et le bord gauche des gains.
const STRIP: [f32; 4] = [6.0, 136.0, 330.0, 36.0];
const GAINS: f32 = 254.0;

impl Painter<'_> {
    pub(super) fn ending(&mut self, v: &EndValues) {
        if let EndBody::GameOver { slide } = v.body {
            let word = &self.art.ending.game_over;
            let x = W / 2.0 - word.width as f32 / 2.0 + slide;
            self.centered(word, x, 132.0, 1.0, 1.0);
            if slide == 0.0 {
                self.fade(false, 20.0, 0.85);
                self.key_bar(&[(&["A"], "Continue")], &[]);
                let a = HitTarget::Key(hadron_sim::Buttons::A.bits());
                self.hit([-100.0, 0.0, W + 200.0, H], a);
            }
        }
        if v.open > 0.0 {
            self.end_strip(v);
        }
    }

    fn end_strip(&mut self, v: &EndValues) {
        use hadron_sim::Buttons as B;
        let [x, rest, w, h] = STRIP;
        let y = rest + 56.0 * (1.0 - v.open);
        self.shop_frame(&LOOK, [x, y, w, h], 5.0, false);
        let mut from = x + 8.0;
        if let EndBody::Arcade { course, .. } = v.body {
            self.level_tag(course, x, y - 18.5);
            from = x + 60.0;
        }
        if let Some((level, live)) = v.soul {
            let at = [from, y - 9.0, x + w - 8.0 - from, 5.0];
            crate::map_hud::soul_blade(self.cv, at, level, live, self.t, self.light);
        }
        let mut keys: Vec<(&[&str], &str)> = vec![(&["A"], "Continue")];
        match &v.body {
            EndBody::Nothing | EndBody::GameOver { .. } => {}
            EndBody::Results {
                rows,
                ranks,
                combo,
                illegal,
                gain,
            } => {
                self.end_notes(y, *rows, *ranks, *combo);
                if *rows > 0 {
                    self.end_gains(y, *gain);
                }
                if *illegal {
                    let tag = &self.art.ending.illegal;
                    let (w, h) = (tag.width as f32 * 0.75, tag.height as f32 * 0.75);
                    let at = (W - w) / 2.0;
                    let back = cut(at, y - 20.0 - h / 2.0, w, h, 0.0);
                    self.fill(&back, faint(LOOK.dark, 0.85));
                    self.word(tag, at, y - 20.0, 0.75);
                }
            }
            EndBody::Mission {
                won,
                shown,
                away,
                gain,
            } => {
                if *shown {
                    self.end_mission(y, *won, *away);
                    self.end_gains(y, *gain);
                }
            }
            EndBody::Retry {
                text,
                shown,
                yes,
                scale,
            } => {
                keys = vec![(&["B"], "No"), (&["A"], "Confirm")];
                if *shown {
                    // (La question espagnole est la plus longue.)
                    let k = if self.width(text, BIG) <= QUESTION_WIDTH {
                        BIG
                    } else {
                        MID
                    };
                    self.text(text, x + 18.0, y + 18.0 - 6.0 * k, k, INK, true);
                    let next = if *yes { B::A } else { B::LEFT };
                    for (n, at, key) in [(0, 226.0, B::B), (1, 292.0, next)] {
                        self.end_button(n, (at, y + 18.0), *yes == (n == 1), *scale);
                        let place = [at - 30.0, y + 6.0, 60.0, 24.0];
                        self.hit(place, HitTarget::Key(key.bits()));
                    }
                }
            }
            EndBody::Arcade { lines, .. } => self.end_ticket(y, lines),
        }
        if v.open < 1.0 {
            return;
        }
        self.fade(false, 20.0, 0.85);
        self.key_bar(&keys, &[]);
        // Les notes lues, un clic n'importe où continue.
        let anywhere = match v.body {
            EndBody::Retry { .. } => HitTarget::Block,
            _ => HitTarget::Key(B::A.bits()),
        };
        self.hit([-100.0, 0.0, W + 200.0, H], anywhere);
    }

    /// *No* (0) ou *Yes* (1), son milieu en (x, y) ; choisi, il est allumé, à l'échelle `k`.
    fn end_button(&mut self, n: usize, (x, y): (f32, f32), on: bool, k: f32) {
        let button = &self.art.ending.buttons[n][usize::from(on)];
        let k = if on { k } else { 1.0 };
        let (w, h) = (button.width as f32 * k, button.height as f32 * k);
        self.word(button, x - w / 2.0, y, k);
        if on {
            self.corners(x - w / 2.0, y - h / 2.0, w, h, rgb(0xc8f070));
        }
    }

    /// Une image du jeu nette à l'échelle `k`, depuis `x`, son milieu à la hauteur `y`.
    fn word(&mut self, sheet: &crate::hud_wide::HudSheet, x: f32, y: f32, k: f32) {
        let (w, h) = (sheet.width as f32 * k, sheet.height as f32 * k);
        self.shop_scaled(sheet, [x, y - h / 2.0, w, h], 1.0);
    }

    /// Les notes des PV et du temps, le combo.
    fn end_notes(&mut self, y: f32, rows: usize, ranks: [u8; 2], combo: u16) {
        const PITCH: f32 = 80.0;
        let art = &self.art.ending;
        let widest = art.labels.iter().map(|l| l.width).max().unwrap_or(1);
        let k = (66.0 / widest.max(1) as f32).min(0.9);
        for (n, label) in art.labels.iter().enumerate().take(rows) {
            let x = STRIP[0] + 8.0 + PITCH * n as f32;
            // (« PV » est court : centré sur la place du plus long.)
            let middle = x + widest as f32 * k / 2.0;
            self.word(label, middle - label.width as f32 * k / 2.0, y + 10.0, k);
            if n < 2 {
                let rank = &art.ranks[usize::from(ranks[n]).min(4)];
                self.word(rank, middle - rank.width as f32 / 2.0, y + 25.0, 1.0);
                continue;
            }
            // (Les chiffres du jeu avancent de 16 pixels ; ici 15, quatre au plus.)
            let digits = combo.min(9999).to_string();
            let mut at = middle - 7.5 * digits.len() as f32;
            for d in digits.bytes() {
                let digit = &art.digits[usize::from(d - b'0')];
                let inset = (15.0 - digit.width as f32) / 2.0;
                self.word(digit, at + inset, y + 25.0, 1.0);
                at += 15.0;
            }
        }
    }

    /// L'argent et l'expérience gagnés.
    fn end_gains(&mut self, y: f32, (cash, exp): (u32, u32)) {
        self.fill(&cut(GAINS, y + 5.0, 0.6, 26.0, 0.0), LOOK.edge);
        let right = STRIP[0] + STRIP[2] - 7.0;
        let label = self.tr("Cash").to_owned();
        self.text(&label, GAINS + 6.0, y + 7.5, SMALL, LOOK.soft, true);
        let money = crate::text::money(cash);
        // (En Europe, « 10000 ¢ » est plus large que « $100.00 ».)
        let room = right - GAINS - 9.0 - self.width(&label, SMALL);
        let k = if self.width(&money, BIG) <= room {
            BIG
        } else {
            MID
        };
        self.score_number(&money, right, y + 10.0 - 6.0 * k, k, INK);
        self.word(&self.art.ending.star, GAINS + 6.0, y + 25.5, 0.9);
        self.score_number(&format!("+{exp}"), right, y + 19.0, BIG, INK);
    }

    /// « MISSION COMPLETE » ou « MISSION FAILED » : les deux mots arrivent des deux côtés.
    fn end_mission(&mut self, y: f32, won: bool, away: f32) {
        let words = &self.art.ending.mission[usize::from(won)];
        let room = GAINS - STRIP[0] - 24.0;
        let wide = words.iter().map(|w| w.width as f32).sum::<f32>();
        let k = (room / wide.max(1.0)).min(0.65);
        let mut x = STRIP[0] + (GAINS - STRIP[0] - wide * k - 8.0) / 2.0;
        let keep = self.light;
        self.light *= 1.0 - away;
        for (word, side) in words.iter().zip([-1.0, 1.0]) {
            self.word(word, x + side * 6.0 * away, y + 18.0, k);
            x += word.width as f32 * k + 8.0;
        }
        self.light = keep;
    }

    /// Le ticket de l'arcade : les PV, le temps, le combo, les pièces illégales, le score.
    fn end_ticket(&mut self, y: f32, lines: &[Option<(String, String)>; 5]) {
        let art = &self.art.ending;
        for (n, (label, line)) in art.ticket.iter().zip(lines).enumerate() {
            let x = STRIP[0] + 7.0 + TICKET_PITCH * n as f32;
            let k = ((TICKET_PITCH - 5.0) / label.width.max(1) as f32).min(0.85);
            self.word(label, x, y + 8.5, k);
            let Some((value, points)) = line else {
                continue;
            };
            self.text(value, x, y + 15.0, SMALL, LOOK.soft, true);
            let ink = if n == 4 { GOLD } else { INK };
            self.text(points, x, y + 21.5, BIG, ink, true);
        }
    }
}

/// La place de « TRY AGAIN? », à gauche des boutons.
const QUESTION_WIDTH: f32 = 168.0;
/// La largeur d'une colonne du ticket.
const TICKET_PITCH: f32 = 64.5;

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn ending_overflow(v: &EndValues, art: &HudArt, cash: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |what: &str, wide: f32, room: f32| {
        if wide > room {
            out.push(format!("{what:?} : {wide} > {room}"));
        }
    };
    let text = |s: &str| super::text_size(s, art).0;
    match &v.body {
        EndBody::Results { gain, .. } | EndBody::Mission { gain, .. } => {
            let room = STRIP[0] + STRIP[2] - 7.0 - GAINS - 9.0;
            let money = text(&crate::text::money(gain.0));
            check(cash, text(cash) * SMALL + money * MID, room);
        }
        EndBody::Retry { text: t, .. } => check(t, text(t) * MID, QUESTION_WIDTH),
        EndBody::Arcade { lines, .. } => {
            for (value, points) in lines.iter().flatten() {
                check(value, text(value) * SMALL, TICKET_PITCH - 4.0);
                check(points, text(points), TICKET_PITCH - 4.0);
            }
        }
        _ => {}
    }
    out
}
