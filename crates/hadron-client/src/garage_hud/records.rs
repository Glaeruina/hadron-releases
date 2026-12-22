//! Le HUD de Battle Data au large (13.6, maquette D1 : comme Items) : à gauche les résultats de la
//! fiche, les six onglets et la liste avec le nombre d'utilisations ; en bas le nom, les jauges et
//! la description de la pièce, sans cadre ; la 3D est dessous ([`crate::battle_data_scene`]).

use super::shop::{BAR, Look, shelf_name};
use super::*;

/// Les lignes visibles de la liste, et leur pas.
const ROWS: usize = 6;
const PITCH: f32 = 14.8;

/// Battle Data, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct RecordsValues {
    /// L'onglet : corps, gun, bombe, pod, jambes, arène.
    pub tab: usize,
    /// Le nom de la fiche de résultats ; ses victoires et ses défaites, avec leurs intitulés.
    pub sheet: String,
    pub wins: (String, i32),
    pub losses: (String, i32),
    /// L'intitulé *Times Used*, et chaque ligne de l'onglet : son nom, ses utilisations.
    pub used: String,
    pub rows: Vec<(String, i32)>,
    pub line: usize,
    /// La pièce choisie.
    pub card: PartCard,
}

/// Les couleurs de l'écran du jeu.
const LOOK: Look = Look {
    dark: rgb(0x0e163a),
    edge: rgb(0xa8c8ff),
    soft: rgb(0xa9bdf0),
};
const NAME: Color = rgb(0xc4d0f0);
const WON: Color = rgb(0x8dffa8);
const LOST: Color = rgb(0xffa0a0);

impl Painter<'_> {
    pub(super) fn records(&mut self, v: &RecordsValues) {
        let art = self.art;
        let [icon, title, tabs @ ..] = &art.records;
        // Le côté gauche et le bas s'assombrissent sous les textes.
        let a = 0.85 * self.opacity;
        self.across(0.0, 0.0, 190.0, H, |t| faint(NIGHT, a * (1.0 - t)));
        self.fade(false, 78.0, 0.9);
        self.shop_scaled(icon, [8.0, 3.0, 20.0, 20.0], 1.0);
        let (tw, th) = (title.width as f32, title.height as f32);
        let k = (106.0 / tw).min(1.0);
        self.shop_scaled(title, [32.0, 13.0 - th * k / 2.0, tw * k, th * k], 1.0);
        self.record_sheet(v);
        for (k, tab) in tabs.iter().enumerate() {
            let at = [8.0 + 22.0 * k as f32, 47.0, 19.0, 19.0];
            let on = k == v.tab;
            self.shop_scaled(tab, at, if on { 1.0 } else { 0.55 });
            if on {
                self.brackets(at[0], at[1], at[2], at[3]);
            }
            let hit = [at[0] - 1.5, 46.0, 22.0, 21.0];
            self.hit(hit, HitTarget::Pick(Pick::Entry(k as i32)));
        }
        self.record_list(v);
        self.record_card(v);
        let keys: [(&[&str], &str); 2] = [(&["B"], "Back"), (&["R"], "Switch")];
        self.key_bar(&keys, &[]);
        // (La DS n'a rien au stylet ici.)
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// La fiche de résultats : son nom, les victoires et les défaites ; un clic passe à la suivante.
    fn record_sheet(&mut self, v: &RecordsValues) {
        let [x, y, w, h] = [6.0, 27.0, 134.0, 18.0];
        self.shop_frame(&LOOK, [x, y, w, h], 3.0, false);
        let wide = (self.width(&v.wins.0, SMALL)).max(self.width(&v.losses.0, SMALL));
        let label = x + w - 6.0 - 22.0 - wide;
        let k = self.size(&v.sheet, label - x - 10.0);
        self.text(&v.sheet, x + 6.0, y + (h - 12.0 * k) / 2.0, k, INK, true);
        for (i, ((name, n), ink)) in [(&v.wins, WON), (&v.losses, LOST)].into_iter().enumerate() {
            let yy = y + 1.75 + 7.75 * i as f32;
            self.text(name, label, yy, SMALL, LOOK.soft, false);
            let n = n.to_string();
            let nw = self.width(&n, SMALL);
            self.text(&n, x + w - 6.0 - nw, yy, SMALL, ink, true);
        }
        self.hit([x, y, w, h], HitTarget::Key(hadron_sim::Buttons::R.bits()));
    }

    /// Les pièces de l'onglet et leurs utilisations, la choisie gardée au milieu.
    fn record_list(&mut self, v: &RecordsValues) {
        let (x, y, w) = (6.0, 69.0, 134.0);
        let n = v.rows.len();
        let frame = [x, y, w, PITCH * ROWS as f32 + 13.0];
        self.shop_frame(&LOOK, frame, 5.0, false);
        let kind = self.tr(shelf_name(v.tab)).to_owned();
        let place = format!("{kind}  {}/{n}", (v.line + 1).min(n));
        self.text(&place, x + 7.0, y + 2.5, SMALL, LOOK.soft, false);
        let uw = self.width(&v.used, SMALL);
        self.text(&v.used, x + w - 11.0 - uw, y + 2.5, SMALL, LOOK.soft, false);
        // Une seule taille pour tous les noms de l'onglet.
        let fits = v.rows.iter().all(|r| self.width(&r.0, MID) <= w - 42.0);
        let k = if fits { MID } else { SMALL };
        let top = (v.line.saturating_sub(ROWS / 2)).min(n.saturating_sub(ROWS));
        for (i, (name, used)) in v.rows.iter().enumerate().skip(top).take(ROWS) {
            let (yy, h) = (y + 10.5 + PITCH * (i - top) as f32, 12.8);
            let on = i == v.line;
            if on {
                self.shop_frame(&LOOK, [x + 3.0, yy, w - 12.0, h], 2.5, true);
            }
            let ink = if on { INK } else { NAME };
            self.text(name, x + 8.0, yy + (h - 12.0 * k) / 2.0, k, ink, true);
            let used = used.to_string();
            let uw = self.width(&used, MID);
            self.text(&used, x + w - 14.0 - uw, yy + 1.9, MID, ink, true);
            let hit = [x, yy - 1.0, w, PITCH];
            self.hit(hit, HitTarget::Pick(Pick::Line(i)));
        }
        if n > ROWS {
            let (bx, by, bh) = (x + w - 6.0, y + 10.5, PITCH * ROWS as f32 - 2.0);
            let bar = |y: f32, h: f32| [(bx, y), (bx + 2.0, y), (bx + 2.0, y + h), (bx, y + h)];
            self.fill(&bar(by, bh), faint(EDGE, 0.6));
            let part = |k: usize| bh * k as f32 / n as f32;
            self.fill(&bar(by + part(top), part(ROWS)), BAR);
        }
    }

    /// Les colonnes de la fiche du genre `slot` : le bord des jauges, celui de la description, et
    /// sa largeur.
    pub(super) fn record_columns(&self, slot: usize) -> (f32, f32, f32) {
        let names = gauge_names(self.language, slot);
        if names.is_empty() {
            return (CARD_X, CARD_X, W - 8.0 - CARD_X);
        }
        let wide = (names.iter())
            .map(|l| self.width(&l.to_uppercase(), SMALL))
            .fold(0.0, f32::max);
        let gauge = CARD_X + 4.0 + wide;
        (gauge, gauge + 52.0, W - 8.0 - gauge - 52.0)
    }

    /// En bas à droite : le nom, le style d'un corps, les jauges, la description.
    fn record_card(&mut self, v: &RecordsValues) {
        let card = &v.card;
        let (gauge, left, room) = self.record_columns(v.tab);
        self.text(&card.name, CARD_X, 125.5, MID, GOLD, true);
        if let Some(style) = card.style {
            self.style_tag(style, W - 8.0, 127.0);
        }
        let names = gauge_names(self.language, v.tab);
        for (i, (name, &value)) in names.iter().zip(&card.gauges).enumerate() {
            let y = 138.0 + 7.75 * i as f32;
            self.text(&name.to_uppercase(), CARD_X, y, SMALL, CYAN, false);
            self.gauge(gauge, y + 1.0, value, 3.6);
        }
        if let Some(charge) = card.charge {
            self.charge_line(charge, CARD_X, gauge, 138.0 + 7.75 * names.len() as f32);
        }
        self.shop_lines(&card.description, [left, 138.0, room], 5, INK);
    }
}

/// Le bord gauche de la fiche.
const CARD_X: f32 = 148.0;
