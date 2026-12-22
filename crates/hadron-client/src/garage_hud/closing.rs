//! Le HUD des derniers écrans au large (13.6) : le générique (maquette G1), « à suivre » (T1) et
//! l'effacement des données (E1). Leurs décors sont dessous ([`crate::credits_wide`],
//! [`crate::tobe_scene`], [`crate::data_clear_scene`]).

use super::shop::Look;
use super::*;
use crate::credits_wide::{CreditsPicture, CreditsValues, LAST_WIDTH, last_at, side};
use crate::hud_wide::{ClosingSheets, HudSheet};
use crate::title_wide::FINE;

/// L'un des derniers écrans, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub enum ClosingValues {
    Credits(CreditsValues),
    Tobe(TobeValues),
    Erase(EraseValues),
}

/// « À suivre ».
#[derive(Clone, Debug)]
pub struct TobeValues {
    /// Le logo montré : le x de son milieu sur l'écran de la DS, et sa luminosité.
    pub logo: Option<(f32, f32)>,
    /// L'ouverture de la boîte (0 à 1), son texte, *Yes* visé (`None` : pas de boutons).
    pub open: f32,
    pub text: Option<String>,
    pub yes: Option<bool>,
    /// Le cube de l'écriture : sa vue et sa taille (0 à 1).
    pub cube: Option<(usize, f32)>,
}

/// L'effacement des données.
#[derive(Clone, Debug)]
pub struct EraseValues {
    pub text: Option<String>,
    pub buttons: Vec<EraseButton>,
    /// Le cube qui tourne : sa cellule.
    pub cube: Option<usize>,
}

/// Un bouton de l'effacement (`hadron_sim::data_clear::buttons`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EraseButton {
    pub cell: usize,
    /// Sa taille (il « saute » quand on le choisit).
    pub scale: f32,
    pub chosen: bool,
}

/// Les couleurs de l'effacement : celles de son écran.
const ERASE: Look = Look {
    dark: rgb(0x080e22),
    edge: rgb(0x7fa6bd),
    soft: rgb(0x8fb0c4),
};
const CURSOR: Color = rgb(0xc8f070);
const TOBE_EDGE: Color = rgb(0x8fb3bd);

/// La boîte de « à suivre », le milieu de ses boutons, celui de son cube.
const TOBE_BOX: [f32; 4] = [51.0, 57.0, 240.0, 78.0];
const TOBE_BUTTONS: [(f32, f32); 2] = [(129.0, 111.0), (219.0, 111.0)];
const TOBE_CUBE: (f32, f32) = (310.0, 151.0);
/// Le cadre de l'effacement, ce que ses boutons prennent en bas, le milieu de son cube.
const ERASE_BOX: [f32; 4] = [61.0, 40.0, 220.0, 118.0];
const ERASE_BUTTONS: f32 = 38.0;
const ERASE_CUBE: (f32, f32) = (262.0, 142.0);
/// La marge du texte de chaque côté d'un cadre.
const MARGIN: f32 = 6.0;

/// Le milieu de « END » et celui des droits (leur première ligne) ; l'interligne des noms de la DS
/// vaut 18 pixels, celui des droits 13.
const END: (f32, f32) = (172.0, 174.0);
const RIGHTS: (f32, f32) = (299.0, 77.0);
const RIGHTS_PITCH: f32 = 9.0 / 13.0;
/// Un nom coupé en deux lignes : leur écart.
const NAME_PITCH: f32 = 10.0;
/// Un nom qui glisse s'efface en tant de pixels de la DS : il ne traverse pas l'illustration.
const NAME_SLIDE: f32 = 128.0;

/// La taille des lignes d'un message : la plus grande où toutes tiennent dans `room`.
fn message_size(widest: f32, room: f32) -> f32 {
    [BIG, MID]
        .into_iter()
        .find(|k| widest * k <= room)
        .unwrap_or(SMALL)
}

impl Painter<'_> {
    pub(super) fn closing(&mut self, v: &ClosingValues) {
        match v {
            ClosingValues::Credits(v) => self.credits(v),
            ClosingValues::Tobe(v) => self.tobe(v),
            ClosingValues::Erase(v) => self.erase(v),
        }
    }

    /// Une image agrandie d'avance à la finesse `fine`, son coin en (x, y) : vite si la feuille a
    /// cette finesse (sinon, le réglage a changé pendant le générique).
    fn prepared(&mut self, sheet: &HudSheet, fine: f32, (x, y): (f32, f32), a: f32, shade: f32) {
        let at = [x, y, sheet.width as f32 / fine, sheet.height as f32 / fine];
        if a > 0.0 && !self.cv.blit(sheet, at, a, shade) {
            self.cv.pixels(&sheet.rgba, sheet.width, at, a);
        }
    }

    fn credits(&mut self, v: &CreditsValues) {
        let sheets = &*v.sheets;
        let (fine, n) = (sheets.fine, v.tableau - 1);
        let place = side(v.tableau);
        // La dernière image couvre le bout du cadre : il s'en va quand elle arrive.
        let last = match v.picture {
            Some((CreditsPicture::Last(_), level)) => (1.0 + level).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let at = (place.frame, 0.0);
        self.prepared(&sheets.frames[n], fine, at, v.frame * (1.0 - last), v.level);
        let at = (place.robo + v.robo.0, 0.0);
        self.prepared(&sheets.robos[n], fine, at, v.robo.1, 1.0);
        if let Some((picture, level)) = v.picture {
            let a = 1.0 + level.min(0.0);
            match picture {
                CreditsPicture::Tableau(n) => {
                    let place = (side(n).art, 0.0);
                    self.prepared(&sheets.arts[n - 1], fine, place, a, 1.0);
                }
                CreditsPicture::Last(mono) if mono > 0.0 && mono < 1.0 => {
                    self.prepared(&sheets.coloring(mono), fine, (0.0, 0.0), a, 1.0);
                }
                CreditsPicture::Last(mono) => {
                    let sheet = &sheets.last[usize::from(mono > 0.0)];
                    self.prepared(sheet, fine, (0.0, 0.0), a, 1.0);
                }
            }
            // L'éclair blanc d'avant la dernière image.
            if level > 0.0 {
                self.cv.across([0.0, 0.0, LAST_WIDTH, H], |t| {
                    [1.0, 1.0, 1.0, level * last_at(t * LAST_WIDTH)]
                });
            }
            if v.end {
                let (w, h) = (sheets.end.width as f32, sheets.end.height as f32);
                let at = (END.0 - w / fine / 2.0, END.1 - h / fine / 2.0);
                self.prepared(&sheets.end, fine, at, a, 1.0);
            }
        }
        let light = std::mem::replace(&mut self.light, v.level);
        for name in &v.names {
            self.credits_name(v.tableau, name);
        }
        self.light = light;
        // Depuis Notes, le stylet passe le générique, où qu'il touche.
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Tap(128, 96));
    }

    /// Une ligne de l'équipe : sa place de la DS ramenée à l'échelle de la colonne des noms.
    fn credits_name(&mut self, tableau: usize, name: &crate::credits_wide::CreditsName) {
        let (dx, dy) = (name.slide.0 as f32, name.slide.1 as f32);
        if name.rights {
            let x = RIGHTS.0 - self.width(&name.text, SMALL) / 2.0;
            let y = RIGHTS.1 + (name.at.1 - 64) as f32 * RIGHTS_PITCH + dy;
            self.text(&name.text, x, y, SMALL, INK, true);
            return;
        }
        let shown = 1.0 - dx.abs() / NAME_SLIDE;
        if shown <= 0.0 {
            return;
        }
        let x = name_x(tableau, name.at.0);
        let room = side(tableau).names.1 - x;
        let lines = name_lines(&name.text, room, |s| self.width(s, MID));
        let y = H / 2.0 + (name.at.1 as f32 + 6.0 - H / 2.0 + dy) * MID;
        // Coupée, elle monte : sa dernière ligne garde la place du jeu.
        let top = y - NAME_PITCH * (lines.len() as f32 - 1.0);
        let light = self.light;
        self.light *= shown;
        for (k, line) in lines.iter().enumerate() {
            let y = top + NAME_PITCH * k as f32;
            self.text(line, x + dx * MID, y, MID, INK, true);
        }
        self.light = light;
    }

    /// Les lignes d'un message centrées entre `top` et `low`, au milieu `cx`, dans `room` pixels.
    fn message(&mut self, text: &str, cx: f32, (top, low): (f32, f32), room: f32) {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let widest = (lines.iter()).fold(0.0, |w: f32, l| w.max(self.width(l, BIG)));
        let k = message_size(widest, room);
        let pitch = 14.0 * k;
        let y = (top + low - pitch * lines.len() as f32) / 2.0;
        for (n, line) in lines.iter().enumerate() {
            let x = cx - self.width(line, k) / 2.0;
            self.text(line, x, y + pitch * n as f32, k, INK, true);
        }
    }

    fn tobe(&mut self, v: &TobeValues) {
        let art = self.art;
        if let Some((x, level)) = v.logo {
            let sheet = &art.closing.logo;
            let (w, h) = (sheet.width as f32 / FINE, sheet.height as f32 / FINE);
            // (La DS le fait entrer par la droite : le même chemin, jusqu'au bord de l'image.)
            let cx = W / 2.0 + (x - 128.0) * W / 256.0;
            let at = (cx - w / 2.0, (H - h) / 2.0);
            self.prepared(sheet, FINE, at, level * self.motion.shown, 1.0);
        }
        if v.open > 0.0 {
            let [x, y, w, h] = TOBE_BOX;
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let (w, h) = (w * v.open, h * v.open);
            let (x, y, c) = (cx - w / 2.0, cy - h / 2.0, 8.0 * v.open);
            let frame = [
                (x, y),
                (x + w - c, y),
                (x + w, y + c),
                (x + w, y + h),
                (x, y + h),
            ];
            self.stroke(&frame, 1.0, TOBE_EDGE);
            if let Some(text) = &v.text {
                let top = TOBE_BOX[1];
                let low = top + TOBE_BOX[3] - if v.yes.is_some() { 34.0 } else { 0.0 };
                self.message(text, cx, (top, low), TOBE_BOX[2] - 2.0 * MARGIN);
            }
        }
        self.hit_all();
        if let Some(yes) = v.yes {
            for (n, (cx, cy)) in TOBE_BUTTONS.into_iter().enumerate() {
                let on = yes == (n == 1);
                let button = &art.stairs.buttons[n][usize::from(on)];
                let target = hadron_sim::tobe::BUTTONS[n];
                self.closing_button(button, (cx, cy), 1.0, on, target);
            }
        }
        if let Some((view, k)) = v.cube {
            self.cube(art.closing.cube.get(view), TOBE_CUBE, k);
        }
    }

    fn erase(&mut self, v: &EraseValues) {
        let art = &self.art.closing;
        self.shop_scaled(&art.erase_icon, [8.0, 3.0, 20.0, 20.0], 1.0);
        let title = &art.erase_title;
        self.centered(title, 32.0, 13.0, 1.0, 1.0);
        self.shop_frame(&ERASE, ERASE_BOX, 6.0, false);
        let [x, y, w, h] = ERASE_BOX;
        let cx = x + w / 2.0;
        let buttons = if v.buttons.is_empty() {
            0.0
        } else {
            ERASE_BUTTONS
        };
        if let Some(text) = &v.text {
            self.message(text, cx, (y, y + h - buttons), w - 2.0 * MARGIN);
        }
        if let Some(view) = v.cube {
            let view = view.checked_sub(ClosingSheets::ERASE_CUBE);
            self.cube(view.and_then(|n| art.erase_cube.get(n)), ERASE_CUBE, 1.0);
        }
        self.fade(false, 20.0, 0.85);
        let keys: [(&[&str], &str); 2] = [(&["A"], "Confirm"), (&["B"], "Back")];
        // (Rien à presser pendant l'effacement ; un seul bouton une fois fini.)
        self.key_bar(&keys[..v.buttons.len().min(2)], &[]);
        for b in &v.buttons {
            let sheet = &art.erase_buttons[b.cell - hadron_sim::data_clear::buttons::YES_ON];
            let (tx, ty) = hadron_sim::data_clear::button_center(b.cell);
            // Les places de la DS autour de son milieu : *No* à gauche, *Yes* à droite.
            let at = (cx + (tx - 128) as f32, y + h - 22.0);
            self.closing_button(sheet, at, b.scale, b.chosen, (tx, ty));
        }
        self.hit_all();
    }

    /// Hors des boutons déjà posés, un clic ne touche rien.
    fn hit_all(&mut self) {
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// Un bouton du jeu, son milieu en (cx, cy), et ses coins s'il est visé ; un clic touche celui
    /// de la DS.
    fn closing_button(
        &mut self,
        sheet: &HudSheet,
        (cx, cy): (f32, f32),
        k: f32,
        on: bool,
        (tx, ty): (i32, i32),
    ) {
        let (w, h) = (sheet.width as f32 * k, sheet.height as f32 * k);
        self.centered(sheet, cx - w / 2.0, cy, k, 1.0);
        if on {
            self.corners(cx - w / 2.0, cy - h / 2.0, w, h, CURSOR);
        }
        let zone = [cx - w / 2.0 - 3.0, cy - h / 2.0 - 3.0, w + 6.0, h + 6.0];
        self.hits.insert(
            0,
            crate::hud_wide::Hit {
                rect: zone,
                target: HitTarget::Tap(tx, ty),
            },
        );
    }

    /// Une vue du cube qui tourne, à sa place (x, y), de taille `k`.
    fn cube(&mut self, view: Option<&(HudSheet, (i32, i32))>, (x, y): (f32, f32), k: f32) {
        if let Some((sheet, (dx, dy))) = view {
            let (w, h) = (sheet.width as f32 * k, sheet.height as f32 * k);
            let at = [x + *dx as f32 * k, y + *dy as f32 * k, w, h];
            self.cv.pixels(&sheet.rgba, sheet.width, at, self.light);
        }
    }
}

/// Un nom trop long pour `room`, coupé en deux lignes les plus égales possible (« CUSTOM ROBO ARENA »,
/// « STAFF CREDITS »).
fn name_lines(s: &str, room: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    if width(s) <= room {
        return vec![s.to_owned()];
    }
    let cuts = s.match_indices(' ').map(|(k, _)| [&s[..k], &s[k + 1..]]);
    let widest = |two: &[&str; 2]| width(two[0]).max(width(two[1]));
    cuts.min_by(|a, b| widest(a).total_cmp(&widest(b)))
        .map_or_else(|| vec![s.to_owned()], |two| two.map(str::to_owned).into())
}

/// Le x d'une ligne au large : son écart à la première colonne de la DS, réduit comme les lettres.
fn name_x(tableau: usize, x: i32) -> f32 {
    let first = match tableau {
        2 => 90,
        4 | 6 => 52,
        _ => 24,
    };
    side(tableau).names.0 + (x - first).max(0) as f32 * MID
}

/// Pour les juges : ce qui déborde de sa place.
#[cfg(test)]
pub(crate) fn closing_overflow(v: &ClosingValues, art: &HudArt) -> Vec<String> {
    let wide = |s: &str, k: f32| super::text_size(s, art).0 * k;
    let mut out = Vec::new();
    let mut check = |s: &str, size: f32, room: f32| {
        if size > room {
            out.push(format!("{s:?} : {size} > {room}"));
        }
    };
    let mut message = |text: &str, width: f32, height: f32| {
        let widest = text
            .lines()
            .fold(0.0, |w: f32, l| w.max(wide(l.trim(), BIG)));
        let k = message_size(widest, width);
        check(text, widest * k, width);
        check(text, 14.0 * k * text.lines().count() as f32, height);
        // Une seule taille au-dessus de la petite : le texte reste lisible.
        check(text, MID, k);
    };
    match v {
        ClosingValues::Credits(v) => {
            for name in v.names.iter().filter(|n| n.slide == (0, 0)) {
                if name.rights {
                    let half = wide(&name.text, SMALL) / 2.0;
                    check(&name.text, RIGHTS.0 + half, W);
                    check(&name.text, LAST_WIDTH, RIGHTS.0 - half);
                    continue;
                }
                let x = name_x(v.tableau, name.at.0);
                let room = side(v.tableau).names.1 - x;
                let lines = name_lines(&name.text, room, |s| wide(s, MID));
                check(&name.text, lines.len() as f32, 2.0);
                for line in lines {
                    check(&line, wide(&line, MID), room);
                }
            }
        }
        ClosingValues::Tobe(v) => {
            if let Some(text) = &v.text {
                let buttons = if v.yes.is_some() { 34.0 } else { 0.0 };
                message(text, TOBE_BOX[2] - 2.0 * MARGIN, TOBE_BOX[3] - buttons);
            }
        }
        ClosingValues::Erase(v) => {
            if let Some(text) = &v.text {
                let buttons = if v.buttons.is_empty() {
                    0.0
                } else {
                    ERASE_BUTTONS
                };
                message(text, ERASE_BOX[2] - 2.0 * MARGIN, ERASE_BOX[3] - buttons);
            }
        }
    }
    out
}
