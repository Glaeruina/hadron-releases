//! Le HUD de Notes au large (13.6, maquette N1 : le classeur) : les intercalaires et la liste du jeu
//! à gauche, la fiche à droite, son texte à sa taille ; celle d'un personnage, plus étroite, laisse
//! sa place au portrait. Le décor et le portrait sont dessous ([`crate::notes_scene`]).

use super::shop::{BAR, Look};
use super::*;

/// Notes, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct NotesValues {
    /// Le niveau ouvert : 0, les rubriques.
    pub level: usize,
    /// Les intercalaires montrés : leur titre, leur glissement (de 0, caché, à 16, posé).
    pub tabs: Vec<(String, i32)>,
    /// Les lignes de la liste, et la choisie.
    pub rows: Vec<String>,
    pub line: usize,
    /// La liste des personnages.
    pub characters: bool,
    /// La fiche, jusqu'où elle est écrite ; sa page et ses pages.
    pub text: String,
    pub page: usize,
    pub pages: usize,
    /// Ce que fait A sur la ligne choisie (`hadron_sim::notes::Entry::kind`).
    pub kind: i8,
}

/// Les couleurs de l'écran du jeu.
const LOOK: Look = Look {
    dark: rgb(0x220a34),
    edge: rgb(0xd9a8f0),
    soft: rgb(0xd3a6e8),
};
const ROW: Color = rgb(0xdcc4e8);
/// Un intercalaire ouvert, un intercalaire recouvert : le fond, le bord, l'encre.
const OPEN: [Color; 3] = [rgb(0xb000c8), rgb(0xf6c8ff), INK];
const COVERED: [Color; 3] = [rgb(0x4a1058), rgb(0x8a4a9c), rgb(0xb88ac4)];
const ARROW: Color = rgb(0xf09cf8);

/// L'interligne de la fiche à sa taille, et celle d'un personnage.
const LINE: f32 = 15.8;
const SHEET_LINE: f32 = 12.2;

impl Painter<'_> {
    pub(super) fn notes(&mut self, v: &NotesValues) {
        let art = self.art;
        let [icon, title] = &art.notes;
        self.shop_scaled(icon, [8.0, 3.0, 20.0, 20.0], 1.0);
        self.shop_sprite(title, 32.0, 13.0 - (title.height / 2) as f32, 1.0);
        // Les intercalaires en escalier, qui glissent de la gauche comme ceux du jeu.
        let mut y = 26.0;
        for (n, (name, slide)) in v.tabs.iter().enumerate() {
            let out = ((16 - slide) * (16 - slide)) as f32;
            let [fill, edge, ink] = if n + 1 == v.level { OPEN } else { COVERED };
            let at = [8.0 + 7.0 * n as f32 - out, y, 110.0, 12.0];
            let tab = cut(at[0], at[1], at[2], at[3], 3.0);
            self.fill(&tab, fill);
            self.stroke(&tab, 0.6, edge);
            let k = self.size(name, 100.0);
            self.text(name, at[0] + 6.0, y + 6.0 - 6.0 * k, k, ink, true);
            if n < v.level {
                self.hit(at, HitTarget::Pick(Pick::Entry(n as i32)));
            }
            y += 13.0 * *slide as f32 / 16.0;
        }
        y += 2.0;
        self.notes_list(v, y);
        self.notes_sheet(v);
        let mut keys: Vec<(&[&str], &str)> = Vec::new();
        keys.push((&["B"], if v.level == 0 { "Exit" } else { "Back" }));
        match v.kind {
            -1 => {}
            -4 | -3 => keys.push((&["A"], "Play")),
            _ => keys.push((&["A"], "Open")),
        }
        self.fade(false, 20.0, 0.85);
        self.key_bar(&keys, &[]);
    }

    /// La liste du niveau ouvert, la ligne choisie gardée au milieu.
    fn notes_list(&mut self, v: &NotesValues, y: f32) {
        // (Des noms courts : la fiche et le portrait prennent le reste.)
        let (x, w) = (6.0, if v.characters { 88.0 } else { 133.0 });
        let shown = 9 - v.level.min(2);
        // Le même bas que la fiche.
        let frame = [x, y, w, 172.0 - y];
        let pitch = (frame[3] - 5.0) / shown as f32;
        self.shop_frame(&LOOK, frame, 5.0, false);
        // Une seule taille pour toute la liste ; un nom de personnage trop long rapetisse seul.
        let fits = v.rows.iter().all(|r| self.width(r, MID) <= w - 20.0);
        let k = if fits { MID } else { SMALL };
        let n = v.rows.len();
        let top = (v.line.saturating_sub(shown / 2)).min(n.saturating_sub(shown));
        for (i, name) in v.rows.iter().enumerate().skip(top).take(shown) {
            let (yy, h) = (y + 3.0 + pitch * (i - top) as f32, pitch - 2.0);
            let on = i == v.line;
            if on {
                self.shop_frame(&LOOK, [x + 3.0, yy, w - 12.0, h], 2.5, true);
            }
            let ink = if on { INK } else { ROW };
            let k = if v.characters {
                self.size(name, w - 20.0)
            } else {
                k
            };
            self.text(name, x + 8.0, yy + (h - 12.0 * k) / 2.0, k, ink, true);
            let hit = [x, yy - 1.0, w, pitch];
            self.hit(hit, HitTarget::Pick(Pick::Line(i)));
        }
        self.hit(frame, HitTarget::Block);
        if n > shown {
            let (bx, by, bh) = (x + w - 6.0, y + 3.0, pitch * shown as f32 - 2.0);
            let bar = |y: f32, h: f32| [(bx, y), (bx + 2.0, y), (bx + 2.0, y + h), (bx, y + h)];
            self.fill(&bar(by, bh), faint(EDGE, 0.6));
            let part = |k: usize| bh * k as f32 / n as f32;
            self.fill(&bar(by + part(top), part(shown)), BAR);
        }
    }

    /// La fiche : son texte à la taille du jeu et ses pages ; celle d'un personnage, plus étroite,
    /// à gauche de son portrait.
    fn notes_sheet(&mut self, v: &NotesValues) {
        if v.characters {
            let top = 41.0;
            self.shop_frame(&LOOK, [98.0, top, 105.0, 131.0], 4.0, false);
            for (k, line) in v.text.lines().enumerate() {
                let y = top + 5.0 + SHEET_LINE * k as f32;
                self.text(line, 103.0, y, MID, INK, true);
            }
            return;
        }
        self.shop_frame(&LOOK, [144.0, 8.0, 192.0, 164.0], 5.0, false);
        for (k, line) in v.text.lines().enumerate() {
            self.text(line, 151.0, 13.0 + LINE * k as f32, BIG, INK, true);
        }
        if v.pages < 2 {
            return;
        }
        let (cx, y) = (240.0, 159.0);
        let place = format!("{} / {}", v.page + 1, v.pages);
        let w = self.width(&place, MID);
        self.text(&place, cx - w / 2.0, y, MID, INK, true);
        for (dir, key, held) in [
            (-1.0, "L", hadron_sim::Buttons::L),
            (1.0, "R", hadron_sim::Buttons::R),
        ] {
            let x = cx + dir * 28.5;
            self.hint(&[key], "", x - 4.5, y, SMALL);
            let tip = cx + dir * 43.0;
            let arrow = [
                (tip, y + 4.5),
                (tip - dir * 5.0, y),
                (tip - dir * 5.0, y + 9.0),
            ];
            self.fill(&arrow, ARROW);
            let left = if dir < 0.0 { cx - 48.0 } else { cx + 12.0 };
            self.hit([left, y - 3.0, 36.0, 15.0], HitTarget::Key(held.bits()));
        }
    }
}
