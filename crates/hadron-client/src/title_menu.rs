//! L'interface du menu de l'écran-titre (EXP-068, partie d2c2) : le curseur, les cinq cases,
//! leurs surbrillances, les boutons *Back* et *Confirm* du sous-menu (`TitleMenuUiInit`,
//! `TitleMenuTweensStep`, `TitleMenuUiDrawOam`).
//!
//! Image : des étiquettes posées sur un tableau. Chacune peut être montrée ou cachée ; le
//! curseur est une petite animation ; à la validation, ce qui est choisi « respire » : il
//! grossit un peu puis revient, en 10 images.
//!
//! Le jeu les tient comme des objets sprites (`SpriteObj`, 0xD4 octets) `[CRA][code lu ;
//! CONFIRMÉ EXP-068]` :
//! - montrer lève le bit 2 et ôte le groupe affine, sans arrêter un effet ; cacher remet tous
//!   les drapeaux à zéro, effet compris (`SpriteObjShowRange`, `SpriteObjHideRange`) ;
//! - la validation lance l'effet `0x80000` (`SpriteObjStartEffect`) : au tour suivant, une
//!   interpolation d'échelle de 1,0 à 1,125 sur 10 images démarre ; ensuite, à chaque tour,
//!   le temps avance des images écoulées et l'échelle vaut `départ × (1 − s) + arrivée × s`
//!   avec `s = sin(temps × 180° / 10)` ; tant qu'elle dure, l'objet prend un groupe affine
//!   (dans l'ordre des demandes du tour) et se dessine mis à l'échelle sans double taille ; au
//!   terme, il redevient normal, et le curseur relance son animation, les boutons reprennent
//!   leur cellule de repos (`SpriteCellTweensUpdate`, `SpriteTweenStepScalePulse`) ;
//! - le dessin, dans les cases d'OAM `0x50` à `0x7F` : le curseur (son animation avancée des
//!   images écoulées), les cases (leur palette = leur état : 1 allumée, 2 grisée), les
//!   surbrillances, *Back*, *Confirm* ; les tuiles décalées de `0x70` (`obj_s.NCGR` en
//!   `0x3800`).

use hadron_assets::TitleObjArt;
use hadron_formats::CellBank;

use crate::cell_anim::CellAnimation;
use crate::hud2d::{NO_GROUP, Oam, affine_matrices};

/// La part d'OAM de l'interface et le décalage de ses tuiles.
pub const FIRST_OAM: usize = 0x50;
pub const OAM_COUNT: usize = 0x30;
pub const TILE_OFFSET: u16 = 0x70;

/// Les places des cinq cases (table `0x02157A08`) et des deux boutons.
const ENTRY_AT: [(i32, i32); 5] = [(128, 32), (128, 72), (128, 112), (68, 160), (188, 160)];
const BACK_AT: (i32, i32) = (86, 166);
const OK_AT: (i32, i32) = (172, 166);
/// Les cellules des boutons, au repos et pendant leur effet.
const BACK_CELLS: (u16, u16) = (4, 5);
const OK_CELLS: (u16, u16) = (6, 7);
/// La pulsation : de 1,0 à 1,125 en 10 images.
const PULSE: (i32, i32, i32) = (0x1000, 0x1200, 10);

/// Un pas d'une pulsation (`SpriteTweenStepScalePulse` après `SpriteTweenStartScale(1,0 ;
/// 1,125 ; 10)`) : lancée (`Some(None)`), elle démarre à ce pas sans échelle ; en cours, son
/// temps avance des images du tour et l'échelle suit une bosse de sinus. Rend l'échelle de ce
/// pas (aucune au démarrage et à la fin) et vrai quand elle finit.
pub fn pulse_step(pulse: &mut Option<Option<i32>>, frames: i32) -> (Option<i32>, bool) {
    let Some(state) = *pulse else {
        return (None, false);
    };
    let Some(time) = state else {
        *pulse = Some(Some(0));
        return (None, false);
    };
    let time = time + frames;
    match pulse_scale(time) {
        Some(scale) => {
            *pulse = Some(Some(time));
            (Some(scale), false)
        }
        None => {
            *pulse = None;
            (None, true)
        }
    }
}

/// L'échelle d'une pulsation à son temps `time` (en images) : une bosse de sinus de 1,0 à
/// 1,125 ; aucune une fois finie.
pub fn pulse_scale(time: i32) -> Option<i32> {
    let (from, to, duration) = PULSE;
    if time >= duration {
        return None;
    }
    let angle = ((time << 15) / duration) & 0xFFFF;
    let s = i32::from(hadron_fx::SIN_COS[(angle >> 4) as usize][0]);
    let mix = |a: i32, w: i32| ((i64::from(a) * i64::from(w) + 0x800) >> 12) as i32;
    Some(mix(from, 0x1000 - s) + mix(to, s))
}

/// Un objet sprite de l'interface.
#[derive(Clone, Debug, Default)]
struct Sprite {
    shown: bool,
    /// La pulsation : lancée (`Some(None)`, elle démarre au tour suivant) ou en cours
    /// (`Some(Some(temps))`).
    pulse: Option<Option<i32>>,
    /// L'échelle de ce tour, si l'objet se dessine mis à l'échelle.
    scaled: Option<i32>,
    at: (i32, i32),
    cell: u16,
    /// L'état (`+0x30`) : la séquence du curseur, la cellule de base d'une surbrillance, la
    /// palette d'une case.
    state: i32,
    anim: Option<CellAnimation>,
}

impl Sprite {
    fn at(at: (i32, i32), cell: u16, state: i32) -> Self {
        Self {
            at,
            cell,
            state,
            ..Self::default()
        }
    }

    fn show(&mut self, show: bool) {
        if show {
            self.shown = true;
        } else {
            self.shown = false;
            self.pulse = None;
        }
    }

    /// `SpriteObjStartEffect(0x80000)` : montré, la pulsation lancée.
    fn start_pulse(&mut self) {
        self.shown = true;
        self.pulse = Some(None);
    }

    /// Un pas de la pulsation (`SpriteCellTweensUpdate`) ; vrai quand elle finit.
    fn tween(&mut self, frames: i32) -> bool {
        let (scaled, done) = pulse_step(&mut self.pulse, frames);
        self.scaled = scaled;
        done
    }

    /// Colle la cellule `cell` de `bank` à la place de l'objet (plus `offset`), mise à
    /// l'échelle si la pulsation le demande ; `palette` remplace celle de ses OBJ.
    fn draw(
        &self,
        oam: &mut Oam,
        bank: &CellBank,
        cell: u16,
        offset: (i32, i32),
        palette: Option<u16>,
    ) {
        let Some(cell) = bank.cells.get(usize::from(cell)) else {
            return;
        };
        let mut cell = cell.clone();
        for obj in &mut cell.objs {
            let a2 = obj.attributes[2];
            let tile = (a2 & 0x3FF).wrapping_add(TILE_OFFSET) & 0x3FF;
            let pal = palette.map_or(a2 & 0xF000, |p| p << 12);
            obj.attributes[2] = (a2 & 0x0C00) | pal | tile;
        }
        let (x, y) = (self.at.0 + offset.0, self.at.1 + offset.1);
        match self.scaled {
            Some(scale) => {
                let (inverse, direct) = affine_matrices(0, scale, scale);
                let group = oam.add_group(inverse);
                if group != NO_GROUP {
                    oam.draw_cell_matrix_normal_size(&cell, x, y, direct, group);
                }
            }
            None => oam.draw_cell(&cell, x, y),
        }
    }
}

/// L'interface du menu.
#[derive(Clone, Debug)]
pub struct MenuUi {
    cursor: Sprite,
    highlights: [Sprite; 5],
    entries: [Sprite; 5],
    back: Sprite,
    ok: Sprite,
    art: TitleObjArt,
}

impl MenuUi {
    /// `TitleMenuUiInit` : tout caché ; les surbrillances (cellule 0 pour la colonne, 2 pour la
    /// rangée du bas), les cases (cellules 8 à 12, état 1), les boutons à leurs places.
    pub fn new(art: &TitleObjArt) -> Self {
        Self {
            cursor: Sprite::default(),
            highlights: std::array::from_fn(|i| {
                let base = if i < 3 { 0 } else { 2 };
                Sprite::at(ENTRY_AT[i], base, i32::from(base))
            }),
            entries: std::array::from_fn(|i| Sprite::at(ENTRY_AT[i], 8 + i as u16, 1)),
            back: Sprite::at(BACK_AT, BACK_CELLS.0, 0),
            ok: Sprite::at(OK_AT, OK_CELLS.0, 0),
            art: art.clone(),
        }
    }

    /// `TitleMainMenuShow` : le curseur et les cases (allumées, ou seule la première sans
    /// partie), puis la sélection replacée sur `choice`.
    pub fn show_main(&mut self, show: bool, has_save: bool, choice: i32) {
        self.cursor.show(show);
        for (i, entry) in self.entries.iter_mut().enumerate() {
            entry.show(show);
            if show {
                entry.state = if has_save || i == 0 { 1 } else { 2 };
            }
        }
        if show {
            self.refresh(choice, 5);
        }
    }

    /// `TitleSubMenuShow` : le curseur et les deux boutons, puis la sélection replacée sur
    /// `sub_choice`.
    pub fn show_sub(&mut self, show: bool, sub_choice: i32) {
        self.cursor.show(show);
        self.back.show(show);
        self.ok.show(show);
        if show {
            self.refresh(sub_choice, 3);
        }
    }

    /// `TitleMenuSelectionRefresh` : le curseur sur la case `choice` (sa séquence, 0 en colonne
    /// ou 2 en bas, relancée), les `shown` premières surbrillances montrées, celle du choix
    /// allumée (cellule + 1).
    pub fn refresh(&mut self, choice: i32, shown: usize) {
        let i = choice.clamp(0, 4) as usize;
        self.cursor.state = if i < 3 { 0 } else { 2 };
        self.set_cursor_sequence();
        self.cursor.at = ENTRY_AT[i];
        for (k, h) in self.highlights.iter_mut().enumerate() {
            h.show(false);
            h.show(k < shown);
            h.cell = h.state as u16 + u16::from(k == i);
        }
    }

    /// `SpriteObjSetAnimSequence(état)` puis la lecture (vitesse 1,0).
    fn set_cursor_sequence(&mut self) {
        let sequence = &self.art.menu_sequences[self.cursor.state as usize];
        let mut anim = CellAnimation::new(sequence);
        anim.start(0x1000);
        self.cursor.anim = Some(anim);
    }

    /// Une validation : au menu, le curseur et la surbrillance du choix pulsent ; au sous-menu,
    /// le bouton (et sa cellule d'effet).
    pub fn confirm(&mut self, confirm: hadron_sim::title::Confirm, choice: i32) {
        use hadron_sim::title::Confirm;
        match confirm {
            Confirm::Menu => {
                self.cursor.start_pulse();
                self.highlights[choice.clamp(0, 4) as usize].start_pulse();
            }
            Confirm::Ok => {
                self.ok.start_pulse();
                self.ok.cell = OK_CELLS.1;
            }
            Confirm::Back => {
                self.back.start_pulse();
                self.back.cell = BACK_CELLS.1;
            }
        }
    }

    /// `TitleMenuTweensStep` : les pulsations du tour, dans l'ordre du jeu.
    pub fn tweens(&mut self, frames: i32) {
        if self.cursor.tween(frames) {
            self.set_cursor_sequence();
        }
        for h in &mut self.highlights {
            h.tween(frames);
        }
        if self.back.tween(frames) {
            self.back.cell = BACK_CELLS.0;
        }
        if self.ok.tween(frames) {
            self.ok.cell = OK_CELLS.0;
        }
    }

    /// Le sous-menu est montré.
    pub fn sub_shown(&self) -> bool {
        self.ok.shown
    }

    /// La taille de ce qu'une validation fait pulser à ce tour (1 au repos), pour le HUD au large.
    pub fn pulse(&self) -> f32 {
        let scaled = (self.highlights.iter().chain([&self.ok])).find_map(|s| s.scaled);
        scaled.map_or(1.0, |fx| fx as f32 / 4096.0)
    }

    /// `TitleMenuUiDrawOam` : la part d'OAM de l'interface, remplie dans l'ordre du jeu.
    pub fn draw(&mut self, oam: &mut Oam, frames: i32) {
        oam.begin(FIRST_OAM, OAM_COUNT);
        let bank = &self.art.menu_cells;
        if self.cursor.shown
            && let Some(anim) = &mut self.cursor.anim
        {
            anim.step(frames << 12);
            let p = anim.placement;
            let cursor = self.cursor.clone();
            cursor.draw(oam, bank, p.cell, (i32::from(p.x), i32::from(p.y)), None);
        }
        for entry in self.entries.iter().filter(|e| e.shown) {
            entry.draw(oam, bank, entry.cell, (0, 0), Some(entry.state as u16));
        }
        for sprite in self.highlights.iter().chain([&self.back, &self.ok]) {
            if sprite.shown {
                sprite.draw(oam, bank, sprite.cell, (0, 0), None);
            }
        }
        oam.finish();
    }
}
