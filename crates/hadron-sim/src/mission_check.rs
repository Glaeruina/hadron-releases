//! L'écran *Mission Battle* de Notes (`MissionCheckRun`, ov003 `0x021262A8`) : la logique de ses
//! deux listes, M6-c0 lot d `[CRA][code lu ; CONFIRMÉ EXP-074 : notes_missions]`.
//!
//! Image : un classeur de cinq feuilles. La première liste choisit la feuille (le groupe de
//! missions) ; la seconde, une pastille sur une grille de 8 × 4 ; seule une mission déjà réussie
//! peut être rejouée. Au retour du combat, on retrouve la grille là où on l'a laissée.
//!
//! Un tour par image. Les états (`0x02125AA0`) : 0 l'entrée en fondu, 1 le cadre des groupes
//! s'ouvre, 2 la liste des groupes, 3 il se ferme, 4 le cadre de la grille s'ouvre, 5 la grille,
//! 6 elle se ferme, 7 la sortie en fondu, 8 fini.

use crate::adventure::{Pad, keys};
use crate::bg_effect::{BgEffects, state};
use crate::garage::Pick;
use crate::movie::brightness_step;
use crate::shop::REPEAT;

/// Les lignes montrées de la liste des groupes, les colonnes et rangées de la grille.
pub const VISIBLE: u8 = 4;
pub const COLUMNS: u8 = 8;
pub const LINES: u8 = 4;

/// Les sons communs : A (7), B (8), le curseur (9).
const SOUND_YES: u8 = 7;
const SOUND_NO: u8 = 8;
const SOUND_MOVE: u8 = 9;

/// Le cadre de chaque écran (BG3) et la durée de son zoom.
const FRAME: u32 = 8;
const ZOOM: i32 = 10;

/// Ce que la logique sait d'une mission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Déjà réussie (bit 2 de son octet d'état), et les pièces demandées possédées.
    pub playable: bool,
}

/// Où l'écran est rouvert après une mission (le bloc de 12 octets de `MissionCheckRun`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub row: u8,
    pub top: u8,
    pub column: u8,
    pub line: u8,
}

#[derive(Clone, Debug)]
pub struct MissionCheck {
    /// Les missions de chaque groupe.
    groups: Vec<Vec<Mark>>,
    /// `+0x00`, `+0x0C` : l'état, les tours.
    pub state: u8,
    pub tours: u32,
    /// `+0x18`, `+0x19` : le groupe et la mission.
    pub group: u8,
    pub rank: u8,
    /// Le curseur : la ligne et le haut de la liste, la colonne et la rangée de la grille.
    pub at: Kept,
    /// Le texte des listes et celui de la fiche à réécrire (bit 1 de `+0x31` et de `+0x1D`).
    pub list_dirty: bool,
    pub sheet_dirty: bool,
    /// Les flèches de la liste (bits 2 et 4 de `+0x31`).
    pub arrows: (bool, bool),
    /// Le cadre des listes : celui de la grille (`scr1_up_B`) ; sinon celui des groupes.
    pub grid_frame: bool,
    /// Les luminosités : les listes (moteur B), la fiche (moteur A).
    pub bright: [i8; 2],
    /// Les effets de fond des deux moteurs, dans le même ordre.
    pub effects: [BgEffects; 2],
    /// Une mission choisie (le mot 0 du bloc de retour mis à 0).
    pub chosen: bool,
    pub sounds: Vec<u8>,
    /// Amélioration PC (13.6, l'écran au large) : ce que la souris désigne (un groupe : `Entry` ; une
    /// mission du groupe montré : `Line` ; déjà choisis, ils valent A ; la molette), pris au tour.
    pub picked: Option<Pick>,
    /// La mission où la grille s'ouvrira, quand c'est la souris qui ouvre le groupe.
    opening: u8,
}

impl MissionCheck {
    /// L'écran ouvert (`0x02125EA8`), ou rouvert après une mission sur `kept`.
    pub fn new(groups: Vec<Vec<Mark>>, kept: Option<Kept>) -> Self {
        let mut s = Self {
            groups,
            state: 0,
            tours: 0,
            group: 0,
            rank: 0,
            at: Kept::default(),
            list_dirty: false,
            sheet_dirty: false,
            arrows: (false, false),
            grid_frame: false,
            bright: [-16; 2],
            effects: [BgEffects::default(); 2],
            chosen: false,
            sounds: Vec::new(),
            picked: None,
            opening: 0,
        };
        if let Some(kept) = kept {
            s.at = kept;
            s.group = kept.row + kept.top;
            s.rank = kept.column + kept.line * COLUMNS;
            s.state = 4;
            // La luminosité que la scène de fin du combat a laissée `[CRA][mesuré : notes_missions]`.
            s.bright = [-17; 2];
            s.open_grid();
            s.at = kept;
            // Le premier pas du zoom compte toutes les images du chargement : le cadre est ouvert
            // d'un coup `[CRA][CONFIRMÉ EXP-074 : notes_missions]`.
            s.effects[0].step(ZOOM - 1);
        }
        s
    }

    /// Le nombre de missions du groupe choisi (`0x02044DA4`).
    fn count(&self) -> u8 {
        self.groups
            .get(usize::from(self.group))
            .map_or(0, |g| g.len() as u8)
    }

    /// `0x02125674` : le cadre de la grille s'ouvre, le curseur en tête.
    fn open_grid(&mut self) {
        self.effects[0].open(state::OPEN, ZOOM, FRAME);
        self.grid_frame = true;
        (self.at.column, self.at.line) = (0, 0);
    }

    /// `0x02125A24` : les cadres des groupes et de la fiche s'ouvrent.
    fn open_groups(&mut self) {
        for e in &mut self.effects {
            e.open(state::OPEN, ZOOM, FRAME);
        }
        self.grid_frame = false;
        self.sheet_dirty = true;
    }

    fn fade(&mut self, target: i8) -> bool {
        let [list, sheet] = &mut self.bright;
        brightness_step(sheet, self.tours, target, 1, 2);
        brightness_step(list, self.tours, target, 1, 2)
    }

    /// Un tour : `frames` images depuis le précédent (les zooms) ; vrai quand l'écran est fini.
    pub fn tour(&mut self, pad: &mut Pad, frames: i32) -> bool {
        self.sounds.clear();
        let picked = self.picked.take();
        // `BgEffectStepBoth(-1)`, en tête du tour.
        for e in &mut self.effects {
            e.step(frames);
        }
        let zoom = self.effects[0].state(FRAME);
        match self.state {
            0 => {
                if self.fade(0) {
                    self.open_groups();
                    self.state = 1;
                }
            }
            1 if zoom == state::OPENED => {
                self.list_dirty = true;
                self.state = 2;
            }
            2 => match self.choose_group(pad).or_else(|| self.pick_group(picked)) {
                Some(true) => {
                    for e in &mut self.effects {
                        e.open(state::CLOSE, ZOOM, FRAME);
                    }
                    self.state = 3;
                }
                Some(false) => self.state = 7,
                None => {}
            },
            3 if zoom == state::CLOSED => {
                self.open_grid();
                let at = std::mem::take(&mut self.opening);
                (self.at.column, self.at.line) = (at % COLUMNS, at / COLUMNS);
                self.state = 4;
            }
            4 if zoom == state::OPENED => {
                self.list_dirty = true;
                self.sheet_dirty = true;
                self.state = 5;
            }
            5 => {
                let choice = (self.choose_mission(pad)).or_else(|| self.pick_mission(picked));
                self.fade(0);
                match choice {
                    Some(true) => {
                        self.chosen = true;
                        self.state = 7;
                    }
                    Some(false) => {
                        self.effects[0].open(state::CLOSE, ZOOM, FRAME);
                        self.state = 6;
                    }
                    None => {}
                }
            }
            6 if zoom == state::CLOSED => {
                self.open_groups();
                self.state = 1;
            }
            7 => {
                if self.fade(-16) {
                    self.state = 8;
                }
            }
            8 => return true,
            _ => {}
        }
        self.tours += 1;
        false
    }

    /// `0x02125724` : la liste des groupes ; `Some(true)` A, `Some(false)` B.
    fn choose_group(&mut self, pad: &mut Pad) -> Option<bool> {
        if pad.pressed & keys::A != 0 {
            self.sounds.push(SOUND_YES);
            self.rank = 0;
            return Some(true);
        }
        if pad.pressed & keys::B != 0 {
            self.sounds.push(SOUND_NO);
            return Some(false);
        }
        let last = (self.groups.len() as u8).saturating_sub(VISIBLE);
        let (row, top) = (self.at.row, self.at.top);
        // Une flèche appuyée fait le tour de la liste ; répétée, elle bute aux deux bouts.
        let pressed = |key: u16| pad.pressed & key != 0;
        let (up, down) = (pressed(keys::UP), pressed(keys::DOWN));
        let moved = if up || pad.repeat(keys::UP, REPEAT.0, REPEAT.1) {
            match (row, top) {
                (0, 0) if up => Some((VISIBLE - 1, last)),
                (0, 0) => None,
                (0, _) => Some((0, top - 1)),
                _ => Some((row - 1, top)),
            }
        } else if down || pad.repeat(keys::DOWN, REPEAT.0, REPEAT.1) {
            match row {
                r if r < VISIBLE - 1 => Some((r + 1, top)),
                _ if top < last => Some((row, top + 1)),
                _ if down => Some((0, 0)),
                _ => None,
            }
        } else {
            None
        };
        if let Some((r, t)) = moved {
            self.list_dirty |= t != top;
            self.sheet_dirty = true;
            (self.at.row, self.at.top) = (r, t);
            self.sounds.push(SOUND_MOVE);
        }
        self.arrows = (self.at.top != 0, self.at.top != last);
        self.group = self.at.top + self.at.row;
        None
    }

    /// La souris dans la liste des groupes : comme [`Self::choose_group`].
    fn pick_group(&mut self, picked: Option<Pick>) -> Option<bool> {
        let count = self.groups.len() as i32;
        let to = match picked? {
            Pick::Entry(g) if g == i32::from(self.group) => {
                self.sounds.push(SOUND_YES);
                self.rank = 0;
                return Some(true);
            }
            Pick::Line(n) if n < usize::from(self.count()) => {
                self.sounds.push(SOUND_YES);
                (self.rank, self.opening) = (n as u8, n as u8);
                return Some(true);
            }
            Pick::Entry(g) => g,
            Pick::Step(by) => (i32::from(self.group) + by).rem_euclid(count.max(1)),
            _ => return None,
        };
        if (0..count).contains(&to) {
            self.go_to_group(to as u8);
            self.sounds.push(SOUND_MOVE);
        }
        None
    }

    /// Le groupe `to` choisi, la liste de quatre lignes décalée juste assez pour le montrer.
    fn go_to_group(&mut self, to: u8) {
        let top = self.at.top.clamp((to + 1).saturating_sub(VISIBLE), to);
        self.list_dirty |= top != self.at.top;
        self.sheet_dirty = true;
        (self.at.top, self.at.row, self.group) = (top, to - top, to);
        let last = (self.groups.len() as u8).saturating_sub(VISIBLE);
        self.arrows = (top != 0, top != last);
    }

    /// La souris sur la grille : comme [`Self::choose_mission`] ; un groupe y ramène.
    fn pick_mission(&mut self, picked: Option<Pick>) -> Option<bool> {
        let count = usize::from(self.count());
        let to = match picked? {
            Pick::Entry(g) if (0..self.groups.len() as i32).contains(&g) => {
                self.go_to_group(g as u8);
                self.rank = 0;
                self.sounds.push(SOUND_NO);
                return Some(false);
            }
            Pick::Line(n) if n == usize::from(self.rank) => {
                let marks = self.groups.get(usize::from(self.group))?;
                if marks.get(n)?.playable {
                    self.sounds.push(SOUND_YES);
                    return Some(true);
                }
                return None;
            }
            Pick::Line(n) => n,
            Pick::Step(by) => (i32::from(self.rank) + by).rem_euclid(count.max(1) as i32) as usize,
            _ => return None,
        };
        if to < count {
            self.rank = to as u8;
            (self.at.column, self.at.line) = (self.rank % COLUMNS, self.rank / COLUMNS);
            (self.list_dirty, self.sheet_dirty) = (true, true);
            self.sounds.push(SOUND_MOVE);
        }
        None
    }

    /// `0x02125380` : la grille ; `Some(true)` une mission réussie choisie, `Some(false)` B.
    fn choose_mission(&mut self, pad: &mut Pad) -> Option<bool> {
        if pad.pressed & keys::A != 0 {
            let mark = self
                .groups
                .get(usize::from(self.group))
                .and_then(|g| g.get(usize::from(self.rank)));
            if mark.is_some_and(|m| m.playable) {
                self.sounds.push(SOUND_YES);
                return Some(true);
            }
        } else if pad.pressed & keys::B != 0 {
            self.sounds.push(SOUND_NO);
            return Some(false);
        }
        let count = self.count();
        // Au-delà de la dernière mission du groupe (`0x02125358`).
        let over = |column: u8, line: u8| count != 0 && count <= column + line * COLUMNS;
        let mut arrow = |key: u16| pad.repeat(key, REPEAT.0, REPEAT.1) | (pad.pressed & key != 0);
        let mut at = self.at;
        let mut moved = false;
        if arrow(keys::UP) {
            moved = true;
            if at.line == 0 {
                at.line = LINES - 1;
                while over(at.column, at.line) {
                    at.line -= 1;
                }
            } else {
                at.line -= 1;
            }
            self.sounds.push(SOUND_MOVE);
        } else if arrow(keys::DOWN) {
            moved = true;
            at.line += 1;
            if at.line == LINES || over(at.column, at.line) {
                at.line = 0;
            }
            self.sounds.push(SOUND_MOVE);
        }
        if arrow(keys::LEFT) {
            moved = true;
            if at.column == 0 {
                at.column = COLUMNS - 1;
                while over(at.column, at.line) {
                    at.column -= 1;
                }
            } else {
                at.column -= 1;
            }
            self.sounds.push(SOUND_MOVE);
        } else if arrow(keys::RIGHT) {
            moved = true;
            at.column += 1;
            if at.column == COLUMNS || over(at.column, at.line) {
                at.column = 0;
            }
            self.sounds.push(SOUND_MOVE);
        }
        self.at = at;
        if moved {
            self.list_dirty = true;
            self.sheet_dirty = true;
        }
        if self.sheet_dirty {
            self.rank = at.column + at.line * COLUMNS;
        }
        None
    }
}
