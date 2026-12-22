//! Le choix de l'emplacement de sauvegarde au large (maquette S2) : la liste à gauche, la fiche de
//! commandeur de la partie visée à droite, ses chiffres sur une ligne en bas. Le décor est dessous
//! ([`crate::slot_cards`]).

use std::sync::Arc;

use super::shop::Look;
use super::*;
use crate::hud_wide::HudSheet;
use crate::slot_cards::{SlotArt, SlotCard, SlotGame, WINDOW};
use hadron_sim::garage::Pick;

#[derive(Clone, Debug)]
pub struct SlotsValues {
    pub cards: Arc<[SlotCard; crate::slot_picker::SLOTS]>,
    pub art: Arc<SlotArt>,
    pub cursor: usize,
}

const LOOK: Look = Look {
    dark: rgb(0x080e22),
    edge: rgb(0x7fa6bd),
    soft: rgb(0x8cc8c0),
};
const TITLE: Color = rgb(0xc8d4ff);
const WARNING: Color = rgb(0xff9080);
const BRASS: Color = rgb(0x5a3806);

/// Un onglet de la liste : sa place, et l'écart entre deux.
const TAB: [f32; 4] = [6.0, 22.0, 84.0, 44.0];
const TAB_PITCH: f32 = 50.0;
/// Le coin de l'écran du bas de la DS sur l'image : la fiche y garde ses places.
const SHEET: (f32, f32) = (88.0, 6.0);
/// Les places des textes de la fiche, calés à droite (pixels de l'écran du bas).
const RIGHT: f32 = 241.0;
/// La ligne du bas.
const BAR_AT: [f32; 4] = [8.0, 174.0, 326.0, 14.5];

impl Painter<'_> {
    pub(super) fn slots(&mut self, v: &SlotsValues) {
        let title = self.tr("SELECT A FILE").to_owned();
        self.text(&title, 9.0, 5.0, BIG, TITLE, true);
        let confirm = self.tr("Confirm").to_owned();
        let x = W - 10.0 - self.hint_width(&["A"], &confirm, MID);
        self.hint(&["A"], &confirm, x, 5.5, MID);
        use hadron_sim::Buttons as B;
        self.hit([x - 3.0, 2.0, W - x, 15.0], HitTarget::Key(B::A.bits()));
        // Le menu des réglages, à gauche de la validation.
        let settings = self.tr("Settings").to_owned();
        let w = self.hint_width(&["START"], &settings, MID);
        let x = x - w - 8.0;
        self.hint(&["START"], &settings, x, 5.5, MID);
        self.hit(
            [x - 3.0, 2.0, w + 6.0, 15.0],
            HitTarget::Key(B::START.bits()),
        );
        for (k, card) in v.cards.iter().enumerate() {
            self.slot_tab(v, k, card);
        }
        let (x, y) = SHEET;
        match &v.cards[v.cursor] {
            SlotCard::Game(game) => {
                self.slot_sheet(&v.art, game);
                let bar = cut(BAR_AT[0], BAR_AT[1], BAR_AT[2], BAR_AT[3], 4.0);
                self.fill(&bar, faint(LOOK.dark, 0.88));
                self.stroke(&bar, 0.5, LOOK.edge);
                self.slot_numbers(v, game);
            }
            other => {
                let frame = [x + 4.0, y + 12.0, 247.0, 152.0];
                self.slot_frame(frame, true, 8.0);
                self.slot_emblem(
                    &v.art.emblem,
                    [x + 88.0, y + 42.0, 78.0, 77.0],
                    rgb(0x2a3c58),
                );
                let (text, ink) = self.slot_state(other);
                let at = x + 127.5 - self.width(&text, BIG) / 2.0;
                self.text(&text, at, y + 132.0, BIG, ink, true);
            }
        }
        // Un clic sur la fiche : la partie visée, comme A.
        let sheet = [x + 4.0, y + 12.0, 247.0, 153.0];
        self.hit(sheet, HitTarget::Pick(Pick::Entry(v.cursor as i32)));
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Ce que dit un emplacement sans partie.
    fn slot_state(&self, card: &SlotCard) -> (String, Color) {
        match card {
            SlotCard::Damaged => (self.tr("Damaged").to_owned(), WARNING),
            SlotCard::Unreadable => (self.tr("Unreadable").to_owned(), WARNING),
            _ => (self.tr("New game").to_owned(), INK),
        }
    }

    /// Un cadre de métal bleu-vert comme celui de la fiche, son intérieur sombre.
    fn slot_frame(&mut self, [x, y, w, h]: [f32; 4], on: bool, corner: f32) {
        let outline = |d: f32, c: f32| {
            let (x, y, w, h) = (x + d, y + d, w - 2.0 * d, h - 2.0 * d);
            [
                (x, y),
                (x + w - c, y),
                (x + w, y + c),
                (x + w, y + h),
                (x, y + h),
            ]
        };
        let [top, low, edge] = if on {
            [rgb(0xb4e4dc), rgb(0x356e70), rgb(0xe4fff8)]
        } else {
            [rgb(0x7c9c9c), rgb(0x2c4a50), rgb(0x8cacac)]
        };
        self.shaded(&outline(0.0, corner), top, low, edge);
        self.shaded(
            &outline(3.0, corner * 0.7),
            rgb(0x04060c),
            rgb(0x142848),
            rgb(0x0a1420),
        );
    }

    /// L'emblème des commandeurs, teinté, dans `at`.
    fn slot_emblem(&mut self, emblem: &HudSheet, at: [f32; 4], ink: Color) {
        let ink = ink.map(|c| (c * 255.0) as u8);
        let mut rgba = emblem.rgba.clone();
        for px in rgba.as_chunks_mut::<4>().0 {
            px[..3].copy_from_slice(&ink[..3]);
            px[3] = (f32::from(px[3]) * self.light) as u8;
        }
        let (w, h) = (emblem.width as u32, emblem.height as u32);
        self.cv.image(&rgba, emblem.width, [0, 0, w, h], at);
    }

    /// La médaille de l'histoire finie : l'emblème frappé dans l'or, qui luit doucement.
    fn slot_medal(&mut self, emblem: &HudSheet, (cx, cy): (f32, f32), r: f32) {
        let ring = |r: f32| -> Vec<(f32, f32)> {
            let point = |k: i32| {
                let a = k as f32 * std::f32::consts::PI / 8.0;
                (cx + r * a.cos(), cy + r * a.sin())
            };
            (0..16).map(point).collect()
        };
        if self.light > 0.9 {
            self.cv.glow(&ring(r), 0.2 + 0.2 * (self.t * 2.0).sin());
        }
        let a = self.light;
        let gold = [
            (0.0, faint(rgb(0xfff6c0), a)),
            (0.5, faint(rgb(0xffc830), a)),
            (1.0, faint(rgb(0xb87810), a)),
        ];
        self.cv.fill(&ring(r), &Paint::Grad(cy - r, cy + r, &gold));
        self.stroke(&ring(r), r * 0.12, BRASS);
        self.stroke(&ring(r * 0.84), r * 0.07, rgb(0xfff2b0));
        let side = r * 1.3;
        self.slot_emblem(
            emblem,
            [cx - side / 2.0, cy - side / 2.0, side, side],
            BRASS,
        );
    }

    /// Un onglet : le numéro, le nom, le jour (ou l'histoire finie et sa médaille), le temps de jeu.
    fn slot_tab(&mut self, v: &SlotsValues, k: usize, card: &SlotCard) {
        let on = k == v.cursor;
        let [x, y, w, h] = TAB;
        let y = y + TAB_PITCH * k as f32;
        self.slot_frame([x, y, w, h], on, 5.0);
        let ink = if on { rgb(0xf0f08c) } else { rgb(0x88a4a4) };
        self.text(&(k + 1).to_string(), x + 7.0, y + 6.0, BIG, ink, true);
        let left = x + 19.0;
        match card {
            SlotCard::Game(game) => {
                self.text(&game.name, left, y + 7.0, MID, INK, true);
                let (text, ink) = self.slot_day(game);
                let k = self.size(&text, if game.done { 40.0 } else { 60.0 });
                self.text(&text, left, y + 18.5 + (MID - k) * 6.0, k, ink, true);
                self.text(&game.time, left, y + 31.0, SMALL, LOOK.soft, true);
                if game.done {
                    self.slot_medal(&v.art.emblem, (x + w - 14.0, y + h / 2.0 + 2.0), 8.5);
                }
            }
            other => {
                let (text, ink) = self.slot_state(other);
                let k = self.size(&text, w - 24.0);
                self.text(&text, left, y + h / 2.0 - 6.0 * k, k, ink, true);
            }
        }
        if on {
            self.brackets(x, y, w, h);
        }
        self.hit([x, y, w, h], HitTarget::Pick(Pick::Entry(k as i32)));
    }

    fn slot_day(&self, game: &SlotGame) -> (String, Color) {
        if game.done {
            (self.tr("Clear!").to_owned(), GOLD)
        } else {
            let day = self.tr("Day {}").replace("{}", &game.day.to_string());
            (day, rgb(0xbfe8e8))
        }
    }

    /// La fiche du jeu : le fond de la fenêtre, le Robo, le cadre ; puis ses quatre textes.
    fn slot_sheet(&mut self, art: &SlotArt, game: &SlotGame) {
        let (x, y) = SHEET;
        let a = self.light;
        let whole = [x, y, 256.0, 256.0 * art.window.height as f32 / 256.0];
        self.cv.pixels(&art.window.rgba, 256, whole, a);
        let [wx, wy, ww, wh] = WINDOW.map(|v| v as f32);
        let window = [x + wx, y + wy, ww, wh];
        if !self.cv.blit(&game.robo, window, a, 1.0) {
            (self.cv).pixels(&game.robo.rgba, game.robo.width, window, a);
        }
        let whole = [x, y, 256.0, art.sheet.height as f32];
        self.cv.pixels(&art.sheet.rgba, 256, whole, a);
        let right = |p: &mut Self, s: &str, dy: f32, k: f32, ink: Color| {
            let w = p.width(s, k);
            p.text(s, x + RIGHT - w, y + dy, k, ink, true);
        };
        let k = if self.width(&game.name, BIG) <= 100.0 {
            BIG
        } else {
            MID
        };
        right(self, &game.name, 45.0, k, INK);
        let mut end = 140.0;
        if let Some(badge) = &game.badge {
            let (at, rank) = ((x + end, y + 81.0), (badge, game.class));
            end += crate::map_hud::paint_badge(self.cv, self.art, rank, self.t, at, 12.0, a);
        }
        if let Some(level) = game.level {
            let text = format!("{}{level}", game.level_word);
            let k = level_size(end, self.width(&text, BIG));
            right(self, &text, 82.0 + 6.0 * (BIG - k), k, INK);
        }
        // (L'étoile est l'icône n° 3 de la police, le signe × celui du jeu.)
        right(self, &format!("\u{b}03\u{d7}{}", game.exp), 101.0, BIG, INK);
        right(self, &game.money, 140.0, BIG, INK);
        // (La médaille d'une histoire finie est sur l'onglet seul : une seule, choix du
        // développeur le 2026-12-22.)
    }

    /// La ligne du bas : le jour, le temps de jeu, les pièces, les victoires, les missions, la date.
    fn slot_numbers(&mut self, v: &SlotsValues, game: &SlotGame) {
        let [x, y, w, h] = BAR_AT;
        let items = slot_items(game, |s| self.tr(s).to_owned());
        // Une seule taille pour les trois parties : la ligne ne saute pas de l'une à l'autre.
        let sizes = (v.cards.iter()).filter_map(|card| match card {
            SlotCard::Game(game) => {
                let items = slot_items(game, |s| self.tr(s).to_owned());
                Some(slot_numbers_size(&items, w, |s, k| self.width(s, k)))
            }
            _ => None,
        });
        let k = sizes.fold(MID, f32::min);
        let label_width = |p: &Self, label: &str| match label {
            "" => 0.0,
            label => p.width(label, SMALL) + LABEL_GAP,
        };
        let total: f32 = (items.iter())
            .map(|(label, value)| label_width(self, label) + self.width(value, k))
            .sum();
        let gap = (w - 14.0 - total) / (items.len() - 1) as f32;
        let mut at = x + 7.0;
        for (label, value) in &items {
            self.text(label, at, y + (h - 6.0) / 2.0, SMALL, LOOK.soft, false);
            at += label_width(self, label);
            at += self.text(value, at, y + (h - 12.0 * k) / 2.0, k, INK, true) + gap;
        }
    }
}

const LABEL_GAP: f32 = 3.0;

/// La taille du niveau (`w` de large en [`BIG`]) après l'insigne, qui finit en `end`.
fn level_size(end: f32, w: f32) -> f32 {
    if end + w + 2.0 <= RIGHT { BIG } else { MID }
}

/// Les nombres de la ligne du bas : leur intitulé (aucun : la valeur se suffit) et leur valeur.
fn slot_items(game: &SlotGame, tr: impl Fn(&str) -> String) -> Vec<(String, String)> {
    let of = |(n, all): (usize, usize)| format!("{n}/{all}");
    vec![
        (
            String::new(),
            tr("Day {}").replace("{}", &game.day.to_string()),
        ),
        (tr("TIME"), game.time.clone()),
        (tr("PARTS"), of(game.parts)),
        (tr("WINS"), game.wins.to_string()),
        (tr("MISSIONS"), of(game.missions)),
        (tr("SAVED"), game.saved.clone()),
    ]
}

/// La taille des valeurs de la ligne du bas : [`MID`] si tout tient, écarté d'au moins 5 pixels.
fn slot_numbers_size(items: &[(String, String)], w: f32, width: impl Fn(&str, f32) -> f32) -> f32 {
    let total = |k: f32| -> f32 {
        let one =
            |(label, value): &(String, String)| width(label, SMALL) + LABEL_GAP + width(value, k);
        items.iter().map(one).sum()
    };
    if total(MID) + 5.0 * (items.len() - 1) as f32 <= w - 14.0 {
        MID
    } else {
        SMALL
    }
}

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn slots_overflow(
    v: &SlotsValues,
    art: &HudArt,
    language: crate::enhancements::Language,
) -> Vec<String> {
    let wide = |s: &str, k: f32| super::text_size(s, art).0 * k;
    let tr = |s: &str| crate::menu_text::tr(language, s).to_owned();
    let mut out = Vec::new();
    let mut check = |s: &str, size: f32, room: f32| {
        if size > room {
            out.push(format!("{s:?} : {size} > {room}"));
        }
    };
    // (Les deux aides, leurs capuchons et leurs écarts.)
    let caps = wide("START", SMALL) + 5.0 + 9.0 + 8.0 + 14.0;
    let hint = wide(&tr("Confirm"), MID) + wide(&tr("Settings"), MID) + caps + 10.0;
    check("le titre", 9.0 + wide(&tr("SELECT A FILE"), BIG), W - hint);
    for (text, room) in [
        ("New game", 60.0),
        ("Damaged", 60.0),
        ("Unreadable", 60.0),
        ("Clear!", 40.0),
    ] {
        check(text, wide(&tr(text), SMALL), room);
    }
    for card in v.cards.iter() {
        let SlotCard::Game(game) = card else { continue };
        check(&game.name, wide(&game.name, MID), 62.0);
        let items = slot_items(game, tr);
        let k = slot_numbers_size(&items, BAR_AT[2], |s, k| wide(s, k));
        let total: f32 = items
            .iter()
            .map(|(l, v)| wide(l, SMALL) + LABEL_GAP + wide(v, k))
            .sum();
        check("la ligne du bas", total + 4.0 * 5.0, BAR_AT[2] - 14.0);
        // (L'insigne : son nom, ses bouts, la couronne du dernier rang ; `map_hud::paint_badge`.)
        let name = game.badge.as_ref().map_or(0, |b| b.w) as f32;
        let end = 140.0 + crate::map_hud::badge_width(game.class, name, 12.0);
        let level = game
            .level
            .map_or(0.0, |_| wide(&format!("{}9", game.level_word), BIG));
        check("le rang", end + level * level_size(end, level), RIGHT);
    }
    out
}
