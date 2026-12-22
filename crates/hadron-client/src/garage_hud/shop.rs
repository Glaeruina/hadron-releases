//! Le HUD des boutiques au large (13.6, maquette B1 : « la boutique du jeu ») : les rayons, une
//! liste, les boîtes de dioramas, la question d'achat, aux couleurs de chaque boutique ; le décor
//! et la vitrine sont dessous ([`crate::shop_wide`]).

use super::*;
use crate::hud_wide::{HudSheet, ShopSprites};
use crate::shop_wide::{DIORAMAS, PARTS, Window};

/// Les lignes d'une liste visibles à la fois.
const ROWS: usize = 6;

/// Une boutique, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ShopValues {
    /// La boutique de dioramas (faux : celle de pièces).
    pub dioramas: bool,
    pub view: ShopView,
    /// Le message du jeu, et la question d'achat : ses deux réponses, la choisie.
    pub message: String,
    pub question: Option<([String; 2], usize)>,
    /// Le prix de l'article montré, et l'argent du joueur.
    pub price: Option<u32>,
    pub cash: u32,
}

#[derive(Clone, Debug)]
pub enum ShopView {
    /// Les six rayons : le choisi, le nombre d'articles de chacun.
    Shelves { shelf: usize, stock: [usize; 6] },
    /// Un rayon ouvert.
    List(ShopList),
    /// Les huit boîtes de dioramas (leur genre, de 1 à 5 ; 0 : vendue), la choisie, sa description.
    Boxes {
        kinds: [u8; 8],
        cursor: usize,
        text: String,
    },
    /// Une boîte qui s'ouvre, la vitrine en plein écran : le nom du diorama révélé, et si A
    /// referme.
    Opened { name: Option<String>, ready: bool },
}

/// Un rayon ouvert : ses lignes, la choisie, l'intitulé de son groupe, sa fiche.
#[derive(Clone, Debug)]
pub struct ShopList {
    pub shelf: usize,
    pub rows: Vec<ShopRow>,
    pub line: usize,
    pub group: String,
    pub card: PartCard,
}

/// Un article d'une liste.
#[derive(Clone, Debug)]
pub struct ShopRow {
    pub name: String,
    pub price: u32,
    pub owned: bool,
    /// L'étiquette *NEW* : ni vu, ni possédé.
    pub fresh: bool,
}

/// Les couleurs d'une boutique (celles de son décor) : les cadres, leur liseré, les intitulés.
pub(super) struct Look {
    pub(super) dark: Color,
    pub(super) edge: Color,
    pub(super) soft: Color,
}

const LOOKS: [Look; 2] = [
    Look {
        dark: rgb(0x301418),
        edge: rgb(0xf0c4bc),
        soft: rgb(0xe8b0a6),
    },
    Look {
        dark: rgb(0x082c18),
        edge: rgb(0xb8f0c4),
        soft: rgb(0x8fdca4),
    },
];
/// La barre du choix et ses coins, comme celle du jeu.
pub(super) const BAR: Color = rgb(0x2882ac);
pub(super) const BAR_EDGE: Color = rgb(0xb9f27c);
/// Un article possédé, en gris comme le jeu ; sur la barre, plus clair.
const OWNED: Color = rgb(0x8d98a8);
const OWNED_ON: Color = rgb(0xc4d2de);

/// Le symbole d'un rayon (5, au Garage, est celui des dioramas).
const fn shelf_icon(shelf: usize) -> usize {
    if shelf == 5 { 6 } else { shelf }
}

/// Le nom d'un rayon.
pub(super) fn shelf_name(shelf: usize) -> &'static str {
    KINDS.get(shelf).copied().unwrap_or("ARENA")
}

impl Painter<'_> {
    /// Un cadre de boutique ; `on` : la barre du choix.
    pub(super) fn shop_frame(
        &mut self,
        look: &Look,
        [x, y, w, h]: [f32; 4],
        corner: f32,
        on: bool,
    ) {
        let poly = cut(x, y, w, h, corner);
        let fill = if on {
            faint(BAR, 0.95)
        } else {
            faint(look.dark, 0.88 * self.opacity)
        };
        self.fill(&poly, fill);
        self.stroke(&poly, 0.5, if on { BAR_EDGE } else { look.edge });
        if on {
            self.brackets(x, y, w, h);
        }
    }

    /// Le symbole du rayon `shelf` dans sa pastille bleu-vert, comme ceux du jeu.
    pub(super) fn shop_badge(&mut self, shelf: usize, x: f32, y: f32, s: f32, on: bool) {
        let frame = cut(x, y, s, s, s * 0.2);
        self.fill(&frame, if on { rgb(0x18a0a8) } else { rgb(0x0f6a78) });
        self.stroke(&frame, 0.6, if on { BAR_EDGE } else { rgb(0x7fd0d8) });
        self.icon(shelf_icon(shelf), x, y, s, INK);
    }

    /// Une image du jeu, pixel pour pixel, son coin en (x, y).
    pub(super) fn shop_sprite(&mut self, sprite: &HudSheet, x: f32, y: f32, a: f32) {
        let at = [x, y, sprite.width as f32, sprite.height as f32];
        let a = self.light * a;
        self.cv.pixels(&sprite.rgba, sprite.width, at, a);
    }

    /// Une image du jeu étirée sur `at`, nette ([`crate::hud_wide::Canvas::image`]).
    pub(super) fn shop_scaled(&mut self, sprite: &HudSheet, at: [f32; 4], a: f32) {
        let mut rgba = sprite.rgba.clone();
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = (f32::from(px[3]) * self.light * a) as u8;
        }
        let (w, h) = (sprite.width as u32, sprite.height as u32);
        self.cv.image(&rgba, sprite.width, [0, 0, w, h], at);
    }

    pub(super) fn shop(&mut self, s: &ShopValues) {
        let look = &LOOKS[usize::from(s.dioramas)];
        let art = self.art;
        let sprites = &art.shops[usize::from(s.dioramas)];
        let asked = s.question.is_some();
        let mut keys: Vec<(&[&str], &str)> = Vec::new();
        match &s.view {
            ShopView::Shelves { shelf, stock } => {
                self.shop_title(sprites);
                self.shop_shelves(look, sprites, *shelf, stock);
                self.shop_frame(look, [14.0, 138.0, 190.0, 25.0], 3.0, false);
                let k = self.size(&s.message, 174.0);
                let y = 138.0 + (25.0 - 12.0 * k) / 2.0;
                self.text(&s.message, 22.0, y, k, INK, true);
                self.shop_till(look, s, 212.0, 138.0, 116.0);
                keys.extend([(&["A"][..], "Confirm"), (&["B"], "Exit")]);
            }
            ShopView::List(list) => {
                self.shop_list(look, sprites, list, asked);
                self.shop_window(look, &PARTS);
                self.shop_card(look, list);
                self.shop_counter(look, s);
                let owned = list.rows.get(list.line).is_some_and(|r| r.owned);
                if asked {
                    keys.push((&["A"], "Confirm"));
                } else if !owned {
                    keys.push((&["A"], "Buy"));
                }
                keys.push((&["B"], "Back"));
                // (Pas d'essai pour une arène.)
                if !asked && list.shelf < 5 {
                    keys.push((&["R"], "Test Fire"));
                }
            }
            ShopView::Boxes {
                kinds,
                cursor,
                text,
            } => {
                self.shop_title(sprites);
                self.shop_boxes(look, sprites, kinds, *cursor, asked);
                self.shop_window(look, &DIORAMAS);
                self.shop_frame(look, [176.0, 125.0, 158.0, 42.0], 3.0, false);
                self.shop_lines(text, [182.0, 131.0, 146.0], 4, INK);
                self.shop_counter(look, s);
                if asked {
                    keys.extend([(&["A"][..], "Confirm"), (&["B"], "Back")]);
                } else {
                    if kinds[*cursor] != 0 {
                        keys.push((&["A"], "Buy"));
                    }
                    keys.push((&["B"], "Exit"));
                }
            }
            ShopView::Opened { name, ready } => {
                if let Some(name) = name {
                    let w = (self.width(name, MID) + 30.0).max(110.0);
                    self.shop_frame(look, [8.0, 8.0, w, 18.0], 3.0, false);
                    if let Some(lit) = sprites.boxes.first() {
                        self.shop_scaled(lit, [10.5, 10.0, 14.0, 14.0], 1.0);
                    }
                    self.text(name, 29.0, 12.5, MID, INK, true);
                }
                if *ready {
                    keys.push((&["A"], "Continue"));
                }
            }
        }
        if !keys.is_empty() {
            self.fade(false, 22.0, 0.85);
            self.key_bar(&keys, &[]);
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Le titre du jeu, en haut au milieu.
    fn shop_title(&mut self, sprites: &ShopSprites) {
        let x = ((W - sprites.title.width as f32) / 2.0).round();
        self.shop_sprite(&sprites.title, x, 5.0, 1.0);
    }

    /// Les six rayons sur leurs planches, chacun son nom et son nombre d'articles ; la silhouette
    /// du jeu, la pièce du rayon allumée.
    fn shop_shelves(
        &mut self,
        look: &Look,
        sprites: &ShopSprites,
        shelf: usize,
        stock: &[usize; 6],
    ) {
        self.shop_frame(look, [14.0, 24.0, 218.0, 108.0], 5.0, false);
        const GAP: f32 = 66.0;
        for row in 0..2 {
            let y = 28.0 + 52.0 * row as f32;
            self.shop_scaled(&sprites.wood, [24.0, y + 27.0, 198.0, 5.0], 1.0);
            for column in 0..3 {
                let k = 3 * row + column;
                let cx = 24.0 + GAP * (column as f32 + 0.5);
                let on = shelf == k;
                let keep = self.light;
                if stock[k] == 0 {
                    self.light *= 0.5;
                }
                self.shop_badge(k, cx - 13.0, y, 26.0, on);
                if on {
                    self.brackets(cx - 13.0, y, 26.0, 26.0);
                }
                let name = self.tr(shelf_name(k)).to_owned();
                let count = match stock[k] {
                    0 => self.tr("Empty").to_owned(),
                    1 => self.tr("1 item").to_owned(),
                    n => crate::menu_text::tr_with(self.language, "{} items", &n.to_string()),
                };
                let ink = if on { INK } else { PALE };
                for (text, dy, ink) in [(&name, 33.5, ink), (&count, 41.0, look.soft)] {
                    let w = self.width(text, SMALL);
                    self.text(text, cx - w / 2.0, y + dy, SMALL, ink, true);
                }
                self.light = keep;
                let pick = HitTarget::Pick(Pick::Entry(k as i32));
                self.hit([cx - GAP / 2.0, y - 2.0, GAP, 52.0], pick);
            }
        }
        self.shop_frame(look, [240.0, 24.0, 88.0, 108.0], 5.0, false);
        let x = (284.0 - sprites.robo.width as f32 / 2.0).round();
        let y = (78.0 - sprites.robo.height as f32 / 2.0).round();
        self.shop_sprite(&sprites.robo, x, y, 1.0);
        if let Some((lit, dx, dy)) = sprites.lit.get(shelf) {
            let glow = 0.8 + 0.2 * (self.t * 5.0).sin();
            self.shop_sprite(lit, x + dx, y + dy, glow);
        }
    }

    /// La liste d'un rayon : son symbole, son groupe, ses articles et leur prix.
    fn shop_list(&mut self, look: &Look, sprites: &ShopSprites, l: &ShopList, asked: bool) {
        let (x, w) = (8.0, 160.0);
        let (rows, line) = (&l.rows, l.line);
        self.shop_frame(look, [x, 4.0, w, 18.5], 3.0, false);
        self.shop_badge(l.shelf, x + 2.0, 6.0, 14.5, true);
        let kind = self.tr(shelf_name(l.shelf)).to_owned();
        if l.group.is_empty() {
            self.text(&kind, x + 21.0, 9.0, MID, INK, true);
        } else {
            self.text(&kind, x + 21.0, 5.5, SMALL, look.soft, true);
            let k = self.size(&l.group, 110.0);
            let dy = if k == MID { 11.5 } else { 13.5 };
            self.text(&l.group, x + 21.0, dy, k, INK, true);
        }
        if rows.len() > ROWS {
            let place = format!("{}/{}", line + 1, rows.len());
            let pw = self.width(&place, SMALL);
            self.text(&place, x + w - 6.0 - pw, 13.5, SMALL, INK, true);
        }
        let shown = rows.len().clamp(4, ROWS) as f32;
        self.shop_frame(look, [x, 25.0, w, 17.0 * shown + 5.0], 5.0, false);
        let owned = self.tr("Owned").to_owned();
        let note = |r: &ShopRow| {
            if r.owned {
                owned.clone()
            } else {
                crate::text::money(r.price)
            }
        };
        let tag = |r: &ShopRow| {
            let sheet = sprites.fresh.first().filter(|_| r.fresh);
            sheet.map_or(0.0, |t| 0.6 * t.width as f32 + 4.0)
        };
        // Une seule taille pour tous les noms du rayon.
        let fits = rows.iter().all(|r| {
            let room = w - 20.0 - tag(r) - self.width(&note(r), SMALL);
            self.width(&r.name, MID) <= room
        });
        let k = if fits { MID } else { SMALL };
        // La fenêtre de la liste suit la ligne choisie, gardée au milieu.
        let top = line
            .saturating_sub(ROWS / 2)
            .min(rows.len().saturating_sub(ROWS));
        for (i, r) in rows.iter().enumerate().skip(top).take(ROWS) {
            let (y, h) = (28.0 + 17.0 * (i - top) as f32, 15.0);
            let on = i == line;
            self.shop_frame(look, [x + 3.0, y, w - 6.0, h], 2.5, on);
            let keep = self.light;
            // Pendant la question, les autres lignes s'effacent (comme le jeu).
            if asked && !on {
                self.light *= 0.5;
            }
            if r.fresh {
                let blink = usize::from((self.t * 4.0) as i32 % 2 == 1);
                if let Some(t) = sprites.fresh.get(blink) {
                    let (tw, th) = (0.6 * t.width as f32, 0.6 * t.height as f32);
                    self.shop_scaled(t, [x + 7.0, y + (h - th) / 2.0, tw, th], 1.0);
                }
            }
            let (ink, gold) = match (r.owned, on) {
                (true, true) => (OWNED_ON, OWNED_ON),
                (true, false) => (OWNED, OWNED),
                _ => (INK, GOLD),
            };
            let (pen, yy) = (x + 7.0 + tag(r), y + (h - 12.0 * k) / 2.0);
            self.text(&r.name, pen, yy, k, ink, true);
            let note = note(r);
            let nw = self.width(&note, SMALL);
            self.text(&note, x + w - 8.0 - nw, y + 4.5, SMALL, gold, true);
            self.light = keep;
            self.hit([x, y - 1.0, w, 17.0], HitTarget::Pick(Pick::Line(i)));
        }
    }

    /// Les huit boîtes sur leurs deux planches ; pendant la question, la choisie seule allumée.
    fn shop_boxes(
        &mut self,
        look: &Look,
        sprites: &ShopSprites,
        kinds: &[u8; 8],
        cursor: usize,
        asked: bool,
    ) {
        self.shop_frame(look, [8.0, 25.0, 160.0, 96.0], 5.0, false);
        const SIZE: f32 = 33.0;
        for (k, &kind) in kinds.iter().enumerate() {
            let x = 14.5 + 38.0 * (k % 4) as f32;
            let y = 29.0 + 45.0 * (k / 4) as f32;
            if k % 4 == 0 {
                self.shop_scaled(&sprites.wood, [12.0, y + SIZE + 1.0, 152.0, 5.0], 1.0);
            }
            let at = [x, y, SIZE, SIZE];
            let image = usize::from(kind).checked_sub(1);
            if let Some(image) = image.and_then(|n| sprites.boxes.get(n)) {
                let a = if asked && k != cursor { 0.45 } else { 1.0 };
                self.shop_scaled(image, at, a);
            }
            if k == cursor {
                self.brackets(x, y, SIZE, SIZE);
            }
            self.hit(at, HitTarget::Pick(Pick::Entry(k as i32)));
        }
    }

    /// Le cadre de la vitrine.
    fn shop_window(&mut self, look: &Look, w: &Window) {
        self.stroke(&cut(w.x, w.y, w.w, w.h, w.cut), 1.25, look.edge);
    }

    /// La fiche de l'article, sous la vitrine.
    fn shop_card(&mut self, look: &Look, l: &ShopList) {
        let [x, y, w, h] = [176.0, 109.0, 158.0, 58.0];
        let card = &l.card;
        self.shop_frame(look, [x, y, w, h], 3.0, false);
        self.text(&card.name, x + 6.0, y + 2.5, SMALL, GOLD, true);
        let labels = gauge_names(self.language, l.shelf);
        if labels.is_empty() {
            self.shop_lines(&card.description, [x + 6.0, y + 11.5, w - 12.0], 5, INK);
            return;
        }
        let wide = (labels.iter())
            .map(|l| self.width(&l.to_uppercase(), SMALL))
            .fold(0.0, f32::max);
        let gauge = x + 9.0 + wide;
        // Les jauges des plaques du Garage : plus grandes, des descriptions déborderaient.
        let mut yy = y + 12.0;
        for (label, &value) in labels.iter().zip(&card.gauges) {
            self.text(&label.to_uppercase(), x + 6.0, yy, SMALL, CYAN, false);
            self.gauge(gauge, yy + 1.0, value, 3.6);
            yy += 8.75;
        }
        if let Some(charge) = card.charge {
            self.charge_line(charge, x + 6.0, gauge, yy);
        }
        let left = gauge + 50.0;
        let room = [left, y + 4.0, x + w - 4.0 - left];
        self.shop_lines(&card.description, room, 7, INK);
    }

    /// Un texte du jeu en petites lignes dans `w` pixels, `max` au plus.
    pub(super) fn shop_lines(&mut self, text: &str, [x, y, w]: [f32; 3], max: usize, ink: Color) {
        let lines = wrap(text, w, |s| self.width(s, SMALL));
        for (k, line) in lines.iter().take(max).enumerate() {
            self.text(line, x, y + 7.75 * k as f32, SMALL, ink, true);
        }
    }

    /// En bas à gauche : le message du jeu ou la question d'achat, et la caisse.
    fn shop_counter(&mut self, look: &Look, s: &ShopValues) {
        let (x, w) = (8.0, 88.0);
        if let Some((choices, answer)) = &s.question {
            for (k, choice) in choices.iter().enumerate() {
                let at = [x, 140.0 + 14.0 * k as f32, w, 12.5];
                self.shop_frame(look, at, 2.5, k == *answer);
                let size = self.size(choice, w - 12.0);
                let y = at[1] + (12.5 - 12.0 * size) / 2.0;
                self.text(choice, x + 6.0, y, size, INK, true);
                self.hit(at, HitTarget::Pick(Pick::Entry(k as i32)));
            }
        } else {
            self.shop_frame(look, [x, 140.0, w, 27.0], 3.0, false);
            self.shop_lines(&s.message, [x + 5.0, 143.5, w - 9.0], 3, INK);
        }
        self.shop_till(look, s, 100.0, 140.0, 68.0);
    }

    /// La caisse : le prix (rouge s'il manque de l'argent) et l'argent du joueur.
    fn shop_till(&mut self, look: &Look, s: &ShopValues, x: f32, y: f32, w: f32) {
        let h = if s.price.is_some() { 27.0 } else { 14.0 };
        self.shop_frame(look, [x, y, w, h], 3.0, false);
        let price = s.price.map(|p| {
            let ink = if p > s.cash { LOSS } else { INK };
            ("Cost", p, ink)
        });
        let lines: Vec<_> = (price.into_iter())
            .chain([("Cash", s.cash, GOLD)])
            .map(|(label, cents, ink)| (self.tr(label).to_owned(), crate::text::money(cents), ink))
            .collect();
        // Une seule taille pour les deux montants.
        let fits = lines
            .iter()
            .all(|(label, money, _)| self.width(label, SMALL) + self.width(money, MID) <= w - 14.0);
        let size = if fits { MID } else { SMALL };
        for (k, (label, money, ink)) in lines.into_iter().enumerate() {
            let yy = y + 2.5 + 12.0 * k as f32;
            self.text(&label, x + 5.0, yy + 1.5, SMALL, look.soft, false);
            let mw = self.width(&money, size);
            let dy = if size == MID { 0.0 } else { 1.5 };
            self.text(&money, x + w - 5.0 - mw, yy + dy, size, ink, true);
        }
    }
}
