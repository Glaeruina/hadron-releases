//! Le HUD de System au large (13.6, maquette S1) : les deux écrans de la DS côte à côte. À gauche
//! le tableau des trois réglages ; à droite l'aperçu de la ligne choisie (le schéma des touches,
//! la main du stylet, les deux caméras) et son aide. Le décor est dessous
//! ([`crate::system_scene`]).

use super::shop::{BAR, BAR_EDGE, Look};
use super::*;
use crate::hud_wide::HudSheet;
use crate::system_scene::bottom_text;

/// System, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct SystemValues {
    /// La ligne choisie, et la valeur des trois.
    pub line: usize,
    pub values: [usize; 3],
    /// Les étiquettes des trois lignes.
    pub labels: [String; 3],
    /// Ce que fait chaque bouton (A, B, X, Y, R, L), et s'il ne fait rien ; la croix ; SELECT.
    pub actions: [(String, bool); 6],
    pub moves: String,
    pub select: String,
    /// La phrase du stylet.
    pub hand: String,
    /// L'aide, jusqu'où elle est écrite.
    pub help: String,
    /// La question posée : ce que font A et B.
    pub question: Option<[String; 2]>,
}

/// Les couleurs de l'écran du jeu.
const LOOK: Look = Look {
    dark: rgb(0x080e22),
    edge: rgb(0x7fa6bd),
    soft: rgb(0x8fb0c4),
};
const HEAD: Color = rgb(0x4fe0d0);
const CURSOR: Color = rgb(0xf0f08c);
const IDLE: Color = rgb(0x1e4a62);
const IDLE_EDGE: Color = rgb(0x3d6478);
const NOTHING: Color = rgb(0x7c90a4);

/// Le panneau de droite.
const PANEL: [f32; 4] = [150.0, 8.0, 188.0, 126.0];
/// L'échelle du schéma des touches, et son coin.
const PAD: f32 = 0.7;
const PAD_AT: (f32, f32) = (157.0, 12.5);

impl Painter<'_> {
    pub(super) fn system(&mut self, v: &SystemValues) {
        let art = &self.art.system;
        self.shop_scaled(&art.icon, [8.0, 3.0, 20.0, 20.0], 1.0);
        // (« CONFIGURACIÓN » est plus large que la place.)
        let (tw, th) = (art.title.width as f32, art.title.height as f32);
        let k = (114.0 / tw).min(1.0);
        self.shop_scaled(&art.title, [32.0, 13.0 - th * k / 2.0, tw * k, th * k], 1.0);
        self.shop_frame(&LOOK, [6.0, 28.0, 140.0, 90.0], 5.0, false);
        self.system_head("CONTROL", 32.0);
        self.system_line(v, 0, 41.0);
        self.system_line(v, 1, 77.0);
        self.shop_frame(&LOOK, [6.0, 122.0, 140.0, 48.0], 5.0, false);
        self.system_head("CAMERA", 126.0);
        self.system_line(v, 2, 135.0);
        self.shop_frame(&LOOK, PANEL, 5.0, false);
        match v.line {
            0 => self.system_pad(v),
            1 => self.system_hand(v),
            _ => self.system_views(v),
        }
        self.shop_frame(&LOOK, [150.0, 138.0, 188.0, 32.0], 5.0, false);
        for (k, line) in v.help.lines().enumerate() {
            self.text(line, 157.0, 143.5 + 11.5 * k as f32, MID, INK, true);
        }
        self.fade(false, 20.0, 0.85);
        let keys: [(&[&str], &str); 3] =
            [(&["B"], "Back"), (&["A"], "Confirm"), (&["R"], "Default")];
        self.key_bar(&keys, &[]);
        if let Some(answers) = &v.question {
            self.system_question(answers);
        }
        // (La DS n'a rien au stylet ici.)
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Le titre d'un groupe de réglages et son filet.
    fn system_head(&mut self, name: &str, y: f32) {
        let name = self.tr(name).to_owned();
        let w = self.text(&name, 12.0, y, SMALL, HEAD, false) + 3.0;
        self.across(12.0 + w, y + 3.0, 128.0 - w, 0.5, |_| faint(HEAD, 0.35));
    }

    /// Un réglage : son étiquette, ses valeurs dessous (les boutons orange du jeu ; celles qui ne
    /// sont pas en vigueur, éteintes).
    fn system_line(&mut self, v: &SystemValues, line: usize, y: f32) {
        let (x, w, h) = (12.0, 128.0, 12.0);
        let on = line == v.line;
        let bar = cut(x, y, w, h, 2.0);
        self.fill(&bar, if on { BAR } else { faint(IDLE, 0.8) });
        self.stroke(&bar, 0.5, if on { BAR_EDGE } else { IDLE_EDGE });
        let name = &v.labels[line];
        let k = self.size(name, w - 10.0);
        let at = (
            x + (w - self.width(name, k)) / 2.0,
            y + (h - 12.0 * k) / 2.0,
        );
        self.text(name, at.0, at.1, k, if on { INK } else { LOOK.soft }, true);
        self.hit([x, y, w, h], HitTarget::Pick(Pick::Entry(line as i32)));
        let art = &self.art.system;
        // De gauche à droite : A à E ; *Lefty*, *Righty* (la valeur 0) ; *NORMAL*, *REAR*.
        let chips: Vec<(usize, &HudSheet)> = match line {
            0 => art.letters.iter().enumerate().collect(),
            1 => vec![(1, &art.hands[1]), (0, &art.hands[0])],
            _ => art.cameras.iter().enumerate().collect(),
        };
        let step = w / chips.len() as f32;
        for (k, (value, chip)) in chips.into_iter().enumerate() {
            let (cw, ch) = (chip.width as f32, chip.height as f32);
            let (left, top) = (x + step * k as f32, y + h + 3.0);
            let cx = left + ((step - cw) / 2.0).round();
            let set = value == v.values[line];
            self.shop_sprite(chip, cx, top, if set { 1.0 } else { 0.36 });
            if set && on && v.question.is_none() {
                self.corners(cx, top, cw, ch, CURSOR);
            }
            let target = Pick::Line(hadron_sim::options::pick_value(line, value));
            self.hit([left, top - 1.0, step, ch + 2.0], HitTarget::Pick(target));
        }
    }

    /// Le schéma des touches du jeu, avec ce que fait chaque bouton.
    fn system_pad(&mut self, v: &SystemValues) {
        let pad = &self.art.system.pad;
        let (x, y) = PAD_AT;
        let size = (pad.width as f32 * PAD, pad.height as f32 * PAD);
        self.shop_scaled(pad, [x, y, size.0, size.1], 1.0);
        let place = |(bx, by): (i32, i32)| {
            let (px, py) = crate::hud_wide::SYSTEM_PAD_FROM;
            // (Les cadres de texte du jeu commencent deux pixels sous leur bord.)
            let at = |v: i32, from: usize| (v - from as i32) as f32 * PAD;
            (x + at(bx, px) - 0.8, y + at(by, py) + 0.8)
        };
        // Une seule taille pour les six boutons.
        let k = (v.actions.iter()).fold(MID, |k, (word, _)| k.min(self.size(word, KEY_WIDTH)));
        for ((word, nothing), at) in v.actions.iter().zip(bottom_text::KEY_BOXES) {
            let (x, y) = place(at);
            let ink = if *nothing { NOTHING } else { INK };
            self.text(word, x, y + 4.5 - 6.0 * k, k, ink, true);
        }
        for (word, at, w) in [
            (&v.moves, bottom_text::MOVE_BOX, KEY_WIDTH),
            (&v.select, bottom_text::SELECT_BOX, 96.0),
        ] {
            let (x, y) = place(at);
            let k = self.size(word, w);
            self.text(word, x, y + 4.5 - 6.0 * k, k, INK, true);
        }
    }

    /// La main qui tient le stylet : la phrase du jeu, et un stylet penché de son côté.
    fn system_hand(&mut self, v: &SystemValues) {
        let cx = PANEL[0] + PANEL[2] / 2.0;
        let side = if v.values[1] == 0 { 1.0 } else { -1.0 };
        let (sin, cos) = 0.7f32.sin_cos();
        // Le stylet dessiné debout, la pointe en (0, 0), puis penché.
        let lean = |points: &[(f32, f32)]| -> Vec<(f32, f32)> {
            (points.iter())
                .map(|&(x, y)| (cx + side * (x * cos - y * sin), 66.0 + x * sin + y * cos))
                .collect()
        };
        let body = lean(&[(-3.0, -44.0), (3.0, -44.0), (3.0, -7.0), (-3.0, -7.0)]);
        let ring = lean(&[(-3.0, -15.0), (3.0, -15.0), (3.0, -11.5), (-3.0, -11.5)]);
        let tip = lean(&[(-3.0, -7.0), (3.0, -7.0), (0.8, 0.0), (-0.8, 0.0)]);
        for (part, color) in [
            (&body, rgb(0xe8eef4)),
            (&ring, rgb(0xf07810)),
            (&tip, rgb(0xb8c8d4)),
        ] {
            self.fill(part, color);
        }
        self.stroke(&body, 0.6, EDGE);
        self.stroke(&tip, 0.6, EDGE);
        let lines: Vec<&str> = v.hand.lines().map(str::trim).collect();
        let w = (lines.iter()).fold(0.0, |w, l| self.width(l, BIG).max(w));
        let frame = [
            cx - w / 2.0 - 7.0,
            78.0,
            w + 14.0,
            9.0 + 14.0 * lines.len() as f32,
        ];
        self.shop_frame(&LOOK, frame, 4.0, false);
        for (k, line) in lines.iter().enumerate() {
            self.text(line, cx - w / 2.0, 83.0 + 14.0 * k as f32, BIG, INK, true);
        }
    }

    /// Les deux caméras, celle en vigueur allumée ; un clic la choisit.
    fn system_views(&mut self, v: &SystemValues) {
        let art = &self.art.system;
        for (k, view) in art.views.iter().enumerate() {
            let on = k == v.values[2];
            let [w, h] = VIEW;
            let (x, y) = (PANEL[0] + 6.0 + 92.0 * k as f32, 42.0);
            self.fill(&cut(x + 2.0, y + 2.0, w, h, 0.0), faint(NIGHT, 0.6));
            self.shop_scaled(view, [x, y, w, h], 1.0);
            if k == 1 {
                self.system_sight(x, y);
            }
            let edge = cut(x, y, w, h, 0.0);
            if !on {
                self.fill(&edge, faint(NIGHT, 0.62));
            }
            self.stroke(
                &edge,
                if on { 0.9 } else { 0.4 },
                if on { BRIGHT } else { IDLE_EDGE },
            );
            let name = &art.names[k][usize::from(!on)];
            let (nw, nh) = (name.width as f32, name.height as f32);
            let s = (88.0 / nw).min(0.75);
            let at = [x + (w - nw * s) / 2.0, y - 3.0 - nh * s, nw * s, nh * s];
            self.shop_scaled(name, at, 1.0);
            let target = Pick::Line(hadron_sim::options::pick_value(2, k));
            self.hit([x, y - 14.0, w, h + 14.0], HitTarget::Pick(target));
        }
    }

    /// Le viseur de la vue arrière, sur sa vignette en (x, y) : les traits de l'image du jeu, à leur
    /// place, dessinés.
    fn system_sight(&mut self, x: f32, y: f32) {
        let at = |(px, py): (f32, f32)| (x + px * VIEW_SCALE, y + py * VIEW_SCALE);
        let mut line = |a, b| self.segment(at(a), at(b), 0.7, INK);
        let outline = [
            (7.0, 4.5),
            (103.0, 4.5),
            (106.5, 8.0),
            (106.5, 80.5),
            (95.5, 91.5),
            (14.5, 91.5),
            (3.5, 80.5),
            (3.5, 8.0),
        ];
        for (k, &a) in outline.iter().enumerate() {
            line(a, outline[(k + 1) % outline.len()]);
        }
        for (side, inward) in [(7.5, 4.5), (102.5, -4.5)] {
            line((side, 4.5), (side, 84.5));
            for k in 0..6 {
                let y = 16.5 + 12.0 * k as f32;
                line((side, y), (side + inward, y));
            }
        }
    }

    /// La question de A, par-dessus l'écran assombri : ses deux réponses sont A et B, et rien
    /// d'autre ne se touche.
    fn system_question(&mut self, answers: &[String; 2]) {
        let dark = faint(NIGHT, 0.62 * self.light);
        self.cv.rect(0.0, 0.0, W, H, &Paint::Solid(dark));
        self.hits.clear();
        let (x, y, w) = (71.0, 64.0, 200.0);
        self.shop_frame(&LOOK, [x, y, w, 60.0], 6.0, false);
        use hadron_sim::Buttons as B;
        for (k, (answer, (key, held))) in
            (answers.iter().zip([("A", B::A), ("B", B::B)])).enumerate()
        {
            let at = [x + 8.0, y + 9.0 + 23.0 * k as f32, w - 16.0, 19.0];
            let bar = cut(at[0], at[1], at[2], at[3], 3.0);
            self.fill(&bar, if k == 0 { BAR } else { faint(IDLE, 0.9) });
            self.stroke(&bar, 0.5, if k == 0 { BAR_EDGE } else { IDLE_EDGE });
            self.hint(&[key], "", at[0] + 5.0, at[1] + 5.0, SMALL);
            self.text(answer, at[0] + 18.0, at[1] + 3.5, BIG, INK, true);
            self.hit(at, HitTarget::Key(held.bits()));
        }
    }
}

/// Une vignette de caméra : sa place, et son échelle sur celle du jeu (112 × 96).
const VIEW: [f32; 2] = [84.0, 72.0];
const VIEW_SCALE: f32 = 0.75;

/// La largeur d'un mot dans le cadre d'un bouton du schéma (le pixel vide après sa dernière lettre
/// compris).
const KEY_WIDTH: f32 = 36.8;

/// Pour les juges : ce qui déborde (l'aide, la question, les mots du schéma, la phrase du stylet).
#[cfg(test)]
pub(crate) fn system_overflow(v: &SystemValues, art: &HudArt) -> Vec<String> {
    let wide = |s: &str| super::text_size(s, art).0;
    let mut out = Vec::new();
    let mut check = |s: &str, k: f32, room: f32, lines: usize| {
        if wide(s) * k > room || s.lines().count() > lines {
            out.push(format!("{s:?} : {} > {room}", wide(s) * k));
        }
    };
    check(&v.help, MID, 176.0, 2);
    for answer in v.question.iter().flatten() {
        check(answer, BIG, 164.0, 1);
    }
    for (word, _) in &v.actions {
        check(word, SMALL, KEY_WIDTH, 1);
    }
    check(&v.moves, MID, KEY_WIDTH, 1);
    check(&v.select, MID, 96.0, 1);
    check(&v.hand, BIG, PANEL[2] - 20.0, 2);
    out
}
