//! Le HUD de *Mission Battle* au large (13.6, maquette M1) : les deux écrans de la DS côte à côte.
//! À gauche les cinq groupes et ce qu'ils demandent ; à droite les pastilles du groupe, et la fiche
//! de la mission choisie. Rien ne bouge quand un groupe s'ouvre : le curseur passe sur ses
//! pastilles. Le cadre de métal du jeu est dessous ([`crate::mission_check_scene`]).

use super::shop::{BAR, BAR_EDGE, Look};
use super::*;

/// *Mission Battle*, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct MissionsValues {
    /// Les groupes : leur nom, leurs missions réussies ; le choisi, et s'il est ouvert.
    pub groups: Vec<(String, usize)>,
    pub group: usize,
    pub open: bool,
    /// Ses pastilles (0 jamais tentée, 1 tentée, 2 réussie), et la choisie.
    pub marks: Vec<usize>,
    pub rank: usize,
    /// « No. 1 ».
    pub number: String,
    /// Ce que demande le groupe, ou la mission.
    pub text: String,
    /// La fiche de la mission : l'intitulé (vide : le temps) et ce qui est imposé ; vide : jamais
    /// tentée, et ce que le jeu en dit.
    pub rules: Vec<(String, String)>,
    pub unknown: String,
    /// A la relance.
    pub playable: bool,
}

/// Les couleurs de l'écran du jeu.
const LOOK: Look = Look {
    dark: rgb(0x060e14),
    edge: rgb(0xa8d4dc),
    soft: rgb(0x8fb8c0),
};
const NAME: Color = rgb(0xc4dce0);
const LABEL: Color = rgb(0x4fe0d0);

/// Les deux colonnes : leur bord gauche, leur largeur.
const LEFT: (f32, f32) = (16.0, 148.0);
const RIGHT: (f32, f32) = (168.0, 158.0);
/// Le pas des groupes ; celui des pastilles.
const ROW: f32 = 15.6;
const MARK: (f32, f32) = (18.4, 18.0);
/// L'interligne de l'objectif, celui de la fiche.
const TEXT_LINE: f32 = 10.8;
const RULE_LINE: f32 = 10.4;
/// Les mots de la légende : jamais tentée, tentée, réussie.
const STATES: [&str; 3] = ["Not tried", "Battled", "Cleared"];

impl Painter<'_> {
    pub(super) fn missions(&mut self, v: &MissionsValues) {
        let art = self.art;
        self.shop_sprite(&art.missions.title, 22.0, 9.0, 1.0);
        self.mission_groups(v);
        self.mission_marks(v);
        self.shop_frame(&LOOK, [LEFT.0, 115.0, LEFT.1, 48.0], 5.0, false);
        for (k, line) in v.text.trim().lines().enumerate() {
            let y = 118.5 + TEXT_LINE * k as f32;
            self.text(line.trim_end(), LEFT.0 + 7.0, y, MID, INK, true);
        }
        self.shop_frame(&LOOK, [RIGHT.0, 86.0, RIGHT.1, 77.0], 5.0, false);
        if !v.open {
            self.mission_count(v);
        } else if v.rules.is_empty() {
            let x = RIGHT.0 + (RIGHT.1 - self.width(&v.unknown, MID)) / 2.0;
            self.text(&v.unknown, x, 120.0, MID, LOOK.soft, true);
        } else {
            self.mission_rules(v);
        }
        self.mission_keys(v);
        // (La DS n'a rien au stylet ici.)
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// La pastille `state` au milieu de sa case, dont le coin est en (x, y) : 16 pixels de côté, ou
    /// 12 (les trois quarts) si elle est petite.
    fn mission_mark(&mut self, state: usize, x: f32, y: f32, small: bool) {
        let mark = &self.art.missions.marks[state.min(2)];
        let (k, side) = if small { (0.75, 10.5) } else { (1.0, 16.0) };
        let (w, h) = (mark.width as f32 * k, mark.height as f32 * k);
        let at = [x + (side - w) / 2.0, y + (side - h) / 2.0, w, h];
        self.cv.pixels(&mark.rgba, mark.width, at, self.light);
    }

    /// Les cinq groupes, leurs missions réussies à droite.
    fn mission_groups(&mut self, v: &MissionsValues) {
        let (x, w) = LEFT;
        self.shop_frame(&LOOK, [x, 28.0, w, 83.0], 5.0, false);
        for (k, (name, cleared)) in v.groups.iter().enumerate() {
            let (y, h) = (31.0 + ROW * k as f32, ROW - 2.0);
            let on = k == v.group;
            if on {
                // Le groupe ouvert garde sa barre, plus pâle : le curseur est sur les pastilles.
                let bar = cut(x + 3.0, y, w - 6.0, h, 3.0);
                let a = if v.open { 0.55 } else { 0.95 };
                self.fill(&bar, faint(BAR, a));
                self.stroke(&bar, 0.5, faint(BAR_EDGE, a));
                if !v.open {
                    self.brackets(x + 3.0, y, w - 6.0, h);
                }
            }
            let ink = if on { INK } else { NAME };
            let k = self.size(name, w - 44.0);
            self.text(name, x + 10.0, y + (h - 12.0 * k) / 2.0, k, ink, true);
            let n = cleared.to_string();
            let nw = self.width(&n, MID);
            self.text(&n, x + w - 10.0 - nw, y + 2.3, MID, ink, true);
            self.mission_mark(2, x + w - 36.0, y + 1.5, true);
        }
        for k in 0..v.groups.len() {
            let at = [x, 30.0 + ROW * k as f32, w, ROW];
            self.hit(at, HitTarget::Pick(Pick::Entry(k as i32)));
        }
    }

    /// Les pastilles du groupe, deux rangées de huit ; un clic ouvre le groupe sur l'une d'elles.
    fn mission_marks(&mut self, v: &MissionsValues) {
        let (x, w) = RIGHT;
        self.shop_frame(&LOOK, [x, 28.0, w, 54.0], 5.0, false);
        let nw = self.width(&v.number, MID);
        if v.open {
            self.text(&v.number, x + w - 7.0 - nw, 31.0, MID, INK, true);
        }
        let name = &v.groups[v.group].0;
        let k = self.size(name, w - 20.0 - nw);
        self.text(name, x + 7.0, 35.5 - 6.0 * k, k, GOLD, true);
        for (n, &mark) in v.marks.iter().enumerate() {
            let cx = x + 7.0 + MARK.0 * (n % 8) as f32;
            let cy = 43.5 + MARK.1 * (n / 8) as f32;
            self.mission_mark(mark, cx, cy, false);
            if v.open && n == v.rank {
                self.brackets(cx, cy, 16.0, 16.0);
            }
            let at = [cx - 1.2, cy - 1.0, MARK.0, MARK.1];
            self.hit(at, HitTarget::Pick(Pick::Line(n)));
        }
    }

    /// Un groupe fermé : combien de ses missions sont réussies, tentées, jamais tentées.
    fn mission_count(&mut self, v: &MissionsValues) {
        for (row, state) in [2, 1, 0].into_iter().enumerate() {
            let y = 91.0 + 23.0 * row as f32;
            self.mission_mark(state, RIGHT.0 + 14.0, y, false);
            let word = self.tr(STATES[state]).to_owned();
            self.text(&word, RIGHT.0 + 38.0, y + 3.5, MID, NAME, true);
            let n = v.marks.iter().filter(|&&m| m == state).count().to_string();
            let nw = self.width(&n, BIG);
            self.text(&n, RIGHT.0 + 132.0 - nw, y + 2.0, BIG, INK, true);
        }
    }

    /// Où commence ce qui est imposé, après le plus long intitulé de la fiche.
    fn rule_column(&self, rules: &[(String, String)]) -> f32 {
        let wide = rules.iter().map(|(label, _)| self.width(label, SMALL));
        wide.fold(0.0, f32::max) + 8.0
    }

    /// La fiche d'une mission : le temps, les pièces, l'arène.
    fn mission_rules(&mut self, v: &MissionsValues) {
        let x = RIGHT.0 + 7.0;
        let column = self.rule_column(&v.rules);
        for (k, (label, rule)) in v.rules.iter().enumerate() {
            let y = 89.0 + RULE_LINE * k as f32;
            self.text(label, x, y + 1.8, SMALL, LABEL, false);
            let at = if label.is_empty() { 0.0 } else { column };
            let k = self.size(rule, RIGHT.1 - 12.0 - at);
            self.text(rule, x + at, y + 4.5 - 6.0 * k, k, INK, true);
        }
    }

    /// Les aides et la légende, au-dessus du métal (son coin prend le bas à gauche).
    fn mission_keys(&mut self, v: &MissionsValues) {
        use hadron_sim::Buttons as B;
        let mut keys = vec![("B", B::B, if v.open { "Back" } else { "Exit" })];
        match v.open {
            false => keys.push(("A", B::A, "Open")),
            true if v.playable => keys.push(("A", B::A, "Battle")),
            true => {}
        }
        let mut x = 92.0;
        for (key, held, label) in keys {
            let w = self.hint(&[key], label, x, 167.0, MID);
            self.hit([x, 165.0, w, 13.0], HitTarget::Key(held.bits()));
            x += w + 9.0;
        }
        let mut right = RIGHT.0 + RIGHT.1 - 2.0;
        for state in [2, 1] {
            let word = self.tr(STATES[state]).to_owned();
            right -= self.width(&word, MID);
            self.text(&word, right, 167.0, MID, NAME, true);
            right -= 13.0;
            self.mission_mark(state, right, 166.5, true);
            right -= 7.0;
        }
    }
}

/// Pour les juges : ce qui déborde de son cadre.
#[cfg(test)]
pub(crate) fn missions_overflow(v: &MissionsValues, art: &HudArt) -> Vec<String> {
    let wide = |s: &str, k: f32| super::text_size(s, art).0 * k;
    let mut out = Vec::new();
    let mut check = |s: &str, w: f32, room: f32| {
        if w > room {
            out.push(format!("{s:?} : {w} > {room}"));
        }
    };
    let lines = v.text.trim().lines();
    check(&v.text, lines.clone().count() as f32, 4.0);
    for line in lines {
        check(line, wide(line.trim_end(), MID), LEFT.1 - 8.0);
    }
    check(&v.unknown, wide(&v.unknown, MID), RIGHT.1 - 12.0);
    check("fiche", v.rules.len() as f32, 7.0);
    let labels = v.rules.iter().map(|(label, _)| wide(label, SMALL));
    let column = labels.fold(0.0, f32::max) + 8.0;
    for (label, rule) in &v.rules {
        let at = if label.is_empty() { 0.0 } else { column };
        check(rule, wide(rule, SMALL), RIGHT.1 - 12.0 - at);
    }
    for (name, _) in &v.groups {
        check(name, wide(name, SMALL), LEFT.1 - 44.0);
    }
    out
}
