//! L'écran de saisie du nom dessiné (`garage/rename`, moteur B ; EXP-067, Garage, G4 partie d).
//!
//! Image : un tableau de lettres. Le fond (BG2) porte les cases et la barre des onglets ; les
//! lettres sont du texte écrit dans une grande boîte, une par case ; le curseur, les onglets
//! et les boutons sont des sprites. Fiche : `docs/re/systems/garage-data.md` `[CRA][code lu]`.

use hadron_assets::GarageRenameObjArt;
use hadron_formats::Font;
use hadron_sim::garage::top::{Step, Tween};
use hadron_sim::rename::{RenameEvent, RenameScreen, zone};

use crate::hud2d::{NO_GROUP, Oam, affine_matrices};
use crate::text::Pitch;
use crate::text_layer::{TextBox, TextLayer};
use crate::title_menu::pulse_step;

/// Les places (`RenameLayoutInit`), en pixels : touches, onglets, boutons, choix.
pub fn key_at(col: i32, row: i32) -> (i32, i32) {
    (18 + 20 * col, 72 + 20 * row)
}
const TAB_Y: i32 = 44;
const CONFIRM_AT: (i32, i32) = (176, 180);
const BACK_AT: (i32, i32) = (80, 180);
const BACKSPACE_AT: (i32, i32) = (208, 40);
const NO_AT: (i32, i32) = (84, 128);
const YES_AT: (i32, i32) = (170, 128);
const CONTINUE_AT: (i32, i32) = (128, 128);

/// Le trait du nom (`+0x3E90`, cellule `0x15`) : visible les 16 premiers tours d'un cycle de
/// 30 (`0x020F4B2C`, `0x020F4BA4`), en x = 7 × longueur + 75 (l'avance fixe 6 et son espace ;
/// la dernière lettre à la limite), y = 16 (`0x020F4AE4`) `[CRA][CONFIRMÉ EXP-067 G4 d]`.
const CARET_CELL: usize = 0x15;
const CARET_CYCLE: i32 = 30;
const CARET_SHOWN: i32 = 16;

/// Un bouton du clavier (`SpriteCellTweensUpdate`) : sa place (fx), sa place à l'écran et hors
/// de l'écran (`0x020F49A0` …), son glissement (`0x400` vers sa place, `0x800` dehors, 10
/// images ; lancé au pas qui suit l'ordre), sa pulsation (`0x80000`, cellule pressée, puis la
/// sienne à la fin), ses cellules (au repos, pressée).
#[derive(Clone, Debug)]
struct Button {
    pos: (i32, i32),
    home: (i32, i32),
    away: (i32, i32),
    tween: Tween,
    slide: Option<bool>,
    pulse: Option<Option<i32>>,
    scaled: Option<i32>,
    cell: usize,
    cells: (usize, usize),
    /// Tracé : faux une fois sorti (la fin du glissement `0x800` le cache).
    drawn: bool,
}

impl Button {
    fn new(home: (i32, i32), away: (i32, i32), cells: (usize, usize)) -> Self {
        let fx = |(x, y): (i32, i32)| (x << 12, y << 12);
        Self {
            pos: fx(away),
            home: fx(home),
            away: fx(away),
            tween: Tween::default(),
            slide: None,
            pulse: None,
            scaled: None,
            cell: cells.0,
            cells,
            drawn: true,
        }
    }

    /// Un pas (`0x020F48E0` …).
    fn update(&mut self, frames: i32) {
        self.scaled = None;
        if self.pulse.is_some() {
            let (scaled, done) = pulse_step(&mut self.pulse, frames);
            self.scaled = scaled;
            if done {
                self.cell = self.cells.0;
            }
        } else if let Some(inward) = self.slide {
            match self.tween.step(&mut self.pos, frames) {
                Step::Idle => {
                    let to = if inward { self.home } else { self.away };
                    self.tween.start(self.pos, to);
                }
                Step::Done => {
                    self.drawn = inward;
                    self.slide = None;
                }
                Step::Moving => {}
            }
        }
    }

    fn slide(&mut self, inward: bool) {
        if inward {
            self.cell = self.cells.0;
            self.drawn = true;
        }
        self.slide = Some(inward);
        self.pulse = None;
        self.scaled = None;
        self.tween = Tween::default();
    }

    fn press(&mut self) {
        // `0x020F440C(0x80000)` … : la pulsation repart, sans échelle à ce tour.
        self.scaled = None;
        self.cell = self.cells.1;
        self.slide = None;
        self.tween = Tween::default();
        self.pulse = Some(None);
    }
}

/// Une cellule, mise à l'échelle (groupe affine) si une pulsation la demande.
fn put(oam: &mut Oam, cell: &hadron_formats::Cell, (x, y): (i32, i32), scaled: Option<i32>) {
    match scaled {
        Some(scale) => {
            let (inverse, direct) = affine_matrices(0, scale, scale);
            let group = oam.add_group(inverse);
            if group != NO_GROUP {
                oam.draw_cell_matrix_normal_size(cell, x, y, direct, group);
            }
        }
        None => oam.draw_cell(cell, x, y),
    }
}

/// Les sprites du clavier : le curseur (`+0x3DBC`) — son animation, sa place, sa séquence de
/// base (0, 2, 4), sa pulsation, montré ou non —, le trait et les onglets, les trois boutons,
/// les choix de la question et *Continue*.
#[derive(Clone, Debug)]
pub struct KeyboardSprites {
    cursor: Option<crate::cell_anim::CellAnimation>,
    at: (i32, i32),
    base: usize,
    pulse: Option<Option<i32>>,
    scaled: Option<i32>,
    shown: bool,
    keys_shown: bool,
    caret_clock: i32,
    buttons: [Button; 3],
    choices: bool,
    choice_pulse: Option<(usize, Option<Option<i32>>, Option<i32>)>,
    /// *Continue* montré, et sa cellule : `0x1B`, `0x1C` une fois pressé (`0x020F4058`).
    continue_shown: bool,
    continue_cell: usize,
    continue_pulse: (Option<Option<i32>>, Option<i32>),
}

impl Default for KeyboardSprites {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyboardSprites {
    /// Les sprites créés (`0x020F5894`) : tout caché, les boutons hors de l'écran (*Confirm* et
    /// *Back* en y = 208, *Backspace* en x = 288).
    pub fn new() -> Self {
        Self {
            cursor: None,
            at: (0, 0),
            base: 0,
            pulse: None,
            scaled: None,
            shown: false,
            keys_shown: false,
            caret_clock: 0,
            buttons: [
                Button::new(CONFIRM_AT, (CONFIRM_AT.0, 208), (10, 11)),
                Button::new(BACK_AT, (BACK_AT.0, 208), (0xC, 0xD)),
                Button::new(BACKSPACE_AT, (288, BACKSPACE_AT.1), (0xE, 0xF)),
            ],
            choices: false,
            choice_pulse: None,
            continue_shown: false,
            continue_cell: 0x1B,
            continue_pulse: (None, None),
        }
    }

    /// La place et la séquence du curseur pour l'état de l'écran (`0x020F4E38`) : une touche
    /// ou un onglet (séquence 0), un bouton (2), un choix ou *Continue* (4).
    fn cursor_place(r: &RenameScreen) -> ((i32, i32), usize) {
        match r.zone {
            zone::GRID => (key_at(r.col, r.row), 0),
            zone::TABS => {
                let k = match r.col {
                    0..=1 => 0,
                    2..=3 => 1,
                    _ => 2,
                };
                ((32 + 32 * k, TAB_Y), 0)
            }
            zone::CONFIRM => (CONFIRM_AT, 2),
            zone::BACK => (BACK_AT, 2),
            zone::BACKSPACE => (BACKSPACE_AT, 2),
            zone::QUESTION => (if r.question_yes { YES_AT } else { NO_AT }, 4),
            _ => (CONTINUE_AT, 4),
        }
    }

    /// Une séquence relancée.
    fn sequence(art: &GarageRenameObjArt, n: usize) -> Option<crate::cell_anim::CellAnimation> {
        art.sequences.get(n).map(|s| {
            let mut a = crate::cell_anim::CellAnimation::new(s);
            a.start(0x1000);
            a
        })
    }

    /// Un tour (`0x020F56E8`, avant la saisie) : la pulsation du curseur avance (à sa fin, sa
    /// séquence de base relancée), le trait, les boutons, les choix, *Continue*.
    pub fn update(&mut self, art: &GarageRenameObjArt, frames: i32) {
        let (scaled, done) = pulse_step(&mut self.pulse, frames);
        self.scaled = scaled;
        if done {
            self.cursor = Self::sequence(art, self.base);
        }
        self.caret_clock = (self.caret_clock + 1) % CARET_CYCLE;
        for b in &mut self.buttons {
            b.update(frames);
        }
        if let Some((_, pulse, scaled)) = self.choice_pulse.as_mut() {
            *scaled = pulse_step(pulse, frames).0;
        }
        self.continue_pulse.1 = pulse_step(&mut self.continue_pulse.0, frames).0;
    }

    /// Ce que le clavier a fait ce tour (`RenameScreen::events`), `r` après le tour ; `early` :
    /// les événements des appels différés et des effets (avant `update`), sinon ceux de la
    /// saisie (après).
    pub fn apply(&mut self, art: &GarageRenameObjArt, r: &RenameScreen, early: bool) {
        let events = if early {
            &r.events[..r.early]
        } else {
            &r.events[r.early..]
        };
        for event in events {
            match *event {
                RenameEvent::Place => {
                    let (at, base) = Self::cursor_place(r);
                    self.at = at;
                    self.base = base;
                    self.cursor = Self::sequence(art, base);
                }
                RenameEvent::Pulse => {
                    self.cursor = Self::sequence(art, self.base + 1);
                    self.pulse = Some(None);
                    self.scaled = None;
                }
                RenameEvent::CursorShown(shown) => {
                    self.shown = shown;
                    if shown {
                        self.cursor = Self::sequence(art, 0);
                    }
                }
                RenameEvent::KeysShown(shown) => self.keys_shown = shown,
                RenameEvent::Slide(inward) => {
                    for b in &mut self.buttons {
                        b.slide(inward);
                    }
                }
                RenameEvent::ButtonPulse(k) => self.buttons[usize::from(k)].press(),
                RenameEvent::ChoicesShown(shown) => {
                    self.choices = shown;
                    self.choice_pulse = None;
                }
                RenameEvent::ContinueShown(shown) => {
                    self.continue_shown = shown;
                    self.continue_cell = 0x1B;
                    self.continue_pulse = (None, None);
                }
                RenameEvent::ChoicePulse(k) => {
                    self.choice_pulse = Some((usize::from(k), Some(None), None));
                }
                RenameEvent::ContinuePulse => {
                    self.continue_pulse = (Some(None), None);
                    self.continue_cell = 0x1C;
                }
                RenameEvent::Text(_) => {}
            }
        }
    }

    /// `0x020F55EC` : le curseur, le trait, les onglets, *Confirm*, *Back*, *Backspace*, les
    /// choix, *Continue* ; `frames` : les images du tour.
    pub fn draw(&mut self, art: &GarageRenameObjArt, r: &RenameScreen, oam: &mut Oam, frames: i32) {
        let cell = |n: usize| art.cells.cells.get(n);
        if self.shown
            && let Some(anim) = self.cursor.as_mut()
        {
            anim.step(frames << 12);
            if let Some(c) = cell(usize::from(anim.placement.cell)) {
                put(oam, c, self.at, self.scaled);
            }
        }
        if self.keys_shown {
            if self.caret_clock < CARET_SHOWN {
                let len = r.typed.len().min(r.max_len - 1) as i32;
                if let Some(c) = cell(CARET_CELL) {
                    oam.draw_cell(c, 7 * len + 75, 16);
                }
            }
            for k in 0..3 {
                if let Some(c) = cell(0x10 + k) {
                    oam.draw_cell(c, 32 + 32 * k as i32, TAB_Y);
                }
            }
        }
        for b in self.buttons.iter().filter(|b| b.drawn) {
            if let Some(c) = cell(b.cell) {
                // Arrondie au pixel le plus proche, comme les sprites du menu.
                put(
                    oam,
                    c,
                    ((b.pos.0 + 0x800) >> 12, (b.pos.1 + 0x800) >> 12),
                    b.scaled,
                );
            }
        }
        if self.choices {
            let (no, yes) = if r.question_yes {
                (0x17, 0x1A)
            } else {
                (0x18, 0x19)
            };
            for (k, (n, at)) in [(no, NO_AT), (yes, YES_AT)].into_iter().enumerate() {
                let scaled = self
                    .choice_pulse
                    .as_ref()
                    .filter(|p| p.0 == k)
                    .and_then(|p| p.2);
                if let Some(c) = cell(n) {
                    put(oam, c, at, scaled);
                }
            }
        }
        if self.continue_shown
            && let Some(c) = cell(self.continue_cell)
        {
            put(oam, c, CONTINUE_AT, self.continue_pulse.1);
        }
    }
}

/// Tout effacé (`TextClear020527CC`).
fn clear(layer: &mut TextLayer, obj_b: &mut [u8]) {
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
}

/// Une case de texte ouverte dans la boîte `(x, y, w, h)`, à l'encre `ink`, où `paint` écrit.
fn slot(
    layer: &mut TextLayer,
    obj_b: &mut [u8],
    (x, y, width, height): (i32, i32, u32, u32),
    ink: u8,
    paint: impl FnOnce(&crate::text::Canvas, &mut [u8]),
) {
    layer.set_box(TextBox {
        x,
        y,
        width,
        height,
    });
    layer.open_next(obj_b);
    if let Some(canvas) = layer.current(ink) {
        paint(&canvas, obj_b);
    }
}

/// Les textes du clavier (`0x020F3D88`) : « Name » en (`0x18`, 8) ; le nom tapé en
/// (`0x48`, 8), à chasse fixe ; les touches de l'onglet courant dans une boîte (`0xE`, `0x40`)
/// de `0xF0` × 100, chacune en (20 × colonne, 20 × ligne) ; encre 8.
pub fn write_keyboard_texts(
    layer: &mut TextLayer,
    obj_b: &mut [u8],
    font: &Font,
    label: &str,
    r: &RenameScreen,
) {
    clear(layer, obj_b);
    // La priorité du calque (1) : celle que montrent les relevés, même après une question.
    layer.priority = crate::garage_scene::top_text::PRIORITY;
    slot(layer, obj_b, (0x18, 8, 0xF0, 0x10), 8, |c, v| {
        c.draw_at(v, font, label, Pitch::Proportional, 0, 0)
    });
    if !r.typed.is_empty() {
        let name: String = r.typed.iter().map(|&b| char::from(b)).collect();
        slot(layer, obj_b, (0x48, 8, 0x90, 0x10), 8, |c, v| {
            c.draw_at(v, font, &name, Pitch::Fixed, 0, 0)
        });
    }
    slot(layer, obj_b, (0xE, 0x40, 0xF0, 100), 8, |c, v| {
        for row in 0..5 {
            for col in 0..12 {
                let key = r.key(r.tab, row, col);
                if key != 0 {
                    let text = char::from(key).to_string();
                    c.draw_at(
                        v,
                        font,
                        &text,
                        Pitch::Proportional,
                        20 * col,
                        (20 * row) as u32,
                    );
                }
            }
        }
    });
}

/// La question (`0x020F3C5C`) : priorité 0, une boîte (`0xC`, `0x30`) de `0xE8` × `0xA0` ; le
/// nom validé centré à l'encre 5, puis `question` centrée ligne par ligne à l'encre 8, 16
/// pixels plus bas.
pub fn write_name_question(
    layer: &mut TextLayer,
    obj_b: &mut [u8],
    font: &Font,
    name: &[u8],
    question: &str,
) {
    clear(layer, obj_b);
    layer.priority = 0;
    let name: String = name.iter().map(|&b| char::from(b)).collect();
    slot(layer, obj_b, (0xC, 0x30, 0xE8, 0xA0), 5, |c, v| {
        c.draw_coded_line(v, font, &format!("\u{8}CT{name}"), Pitch::Proportional, 0);
    });
    if let Some(canvas) = layer.current(8) {
        for (k, line) in question.lines().enumerate() {
            canvas.draw_coded_line(
                obj_b,
                font,
                &format!("\u{8}CT{line}"),
                Pitch::Proportional,
                16 * (k as u32 + 1),
            );
        }
    }
}
