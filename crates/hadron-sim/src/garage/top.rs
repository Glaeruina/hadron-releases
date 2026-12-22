//! L'objet du menu du Garage (`GarageTopObj`, `0x24B0` octets) : ses sprites, leurs places,
//! leurs cellules et leurs glissements (EXP-067, Garage, G1 partie d).
//!
//! Image : des étiquettes aimantées sur un tableau. Chacune a sa place de repos (souvent hors
//! de l'écran) et sa place montrée ; une demande la fait glisser de l'une à l'autre en
//! 10 images, avec un départ et une arrivée en douceur (`EaseSine`). Le jeu les déplace dans
//! la phase logique du tour, avant les touches ; le client les colle ensuite dans l'OAM.
//!
//! Places en 20.12 (pixels × `0x1000`), dans le repère de l'écran de chaque sprite. Fiche :
//! `docs/re/systems/garage-menu.md`.

/// Les bits de `SpriteObj + 0` `[CRA][code lu]`.
pub mod bits {
    /// Montré (dessiné).
    pub const SHOWN: u32 = 4;
    /// Un effet en cours.
    pub const EFFECT: u32 = 8;
    /// Glissement vers la place montrée.
    pub const IN: u32 = 0x400;
    /// Glissement vers la place de repos, puis caché.
    pub const OUT: u32 = 0x800;
    /// Sortie, changement de cellule, puis retour (`0x1000`, titre et bannière).
    pub const SWAP: u32 = 0x1000;
}
use bits::*;

/// La durée de tous les glissements du menu, en images.
pub const SLIDE_FRAMES: i32 = 10;

/// La durée des pulsations d'échelle, en images.
pub const PULSE_FRAMES: i32 = 10;

/// `VEC_Lerp2D` sur une composante : `a·(1 − w) + b·w`, chaque produit arrondi.
fn lerp(a: i32, b: i32, w: i32) -> i32 {
    let product = |v: i32, k: i32| ((i64::from(v) * i64::from(k) + 0x800) >> 12) as i32;
    product(a, 0x1000 - w) + product(b, w)
}

/// Un glissement (`SpriteTween`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tween {
    pub active: bool,
    /// Le temps écoulé, en images (`TweenClockAdvance` : + `FramesSinceLastTick`).
    pub time: i32,
    pub from: (i32, i32),
    pub to: (i32, i32),
}

/// Ce qu'un pas de glissement a fait (`SpriteTweenStepMove`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// À l'arrêt (rend 0) : l'appelant le lance.
    Idle,
    /// En cours (rend 1).
    Moving,
    /// Fini à ce pas (rend 4).
    Done,
}

impl Tween {
    /// `SpriteTweenStartMove(de, vers, 10)`.
    pub fn start(&mut self, from: (i32, i32), to: (i32, i32)) {
        *self = Self {
            active: true,
            time: 0,
            from,
            to,
        };
    }

    /// `SpriteTweenStepMove` : l'horloge avance, la place suit la courbe douce.
    pub fn step(&mut self, pos: &mut (i32, i32), frames: i32) -> Step {
        if !self.active {
            return Step::Idle;
        }
        self.time += frames;
        let mut w = crate::ending::ease(self.time, SLIDE_FRAMES);
        let done = self.time >= SLIDE_FRAMES;
        if done {
            (self.active, self.time, w) = (false, 0, 0x1000);
        }
        *pos = (
            lerp(self.from.0, self.to.0, w),
            lerp(self.from.1, self.to.1, w),
        );
        if done { Step::Done } else { Step::Moving }
    }
}

/// Un sprite du menu (`SpriteObj`, `0xD4` octets) : ce qui compte pour l'OAM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprite {
    pub flags: u32,
    /// La place (`+0x18`, `+0x1C`).
    pub pos: (i32, i32),
    /// La cellule dessinée (`+0x2C`) et celle en attente (`+0x30`).
    pub cell: i32,
    pub pending: i32,
    pub tween: Tween,
    /// La pulsation d'échelle (`0x80000`, `SpriteTweenStartScale(1,0 ; 1,125 ; 10)`) :
    /// lancée (`Some(None)`), puis son temps en images ; l'échelle se lit au dessin.
    pub pulse: Option<Option<i32>>,
}

impl Sprite {
    pub(crate) const fn at(x: i32, y: i32, cell: i32) -> Self {
        Self {
            flags: 0,
            pos: (x << 12, y << 12),
            cell,
            pending: 0,
            tween: Tween {
                active: false,
                time: 0,
                from: (0, 0),
                to: (0, 0),
            },
            pulse: None,
        }
    }

    pub fn shown(&self) -> bool {
        self.flags & SHOWN != 0
    }

    /// Un pas de la pulsation (`SpriteTweenStepScalePulse`) : lancée, elle démarre à ce pas ;
    /// sinon son temps avance des images du tour ; rend vrai au pas qui la finit.
    pub(crate) fn pulse_step(&mut self, frames: i32) -> bool {
        match self.pulse {
            Some(None) => {
                self.pulse = Some(Some(0));
                false
            }
            Some(Some(time)) if time + frames >= PULSE_FRAMES => {
                self.pulse = None;
                true
            }
            Some(Some(time)) => {
                self.pulse = Some(Some(time + frames));
                false
            }
            None => false,
        }
    }

    /// Lance un effet (`SpriteObjStartEffect`, `GarageTop…StartSlide`) : le glissement arrêté,
    /// montré, l'effet posé.
    pub(crate) fn effect(&mut self, effect: u32) {
        self.flags = effect | SHOWN | EFFECT;
        self.tween = Tween::default();
    }

    /// Un pas d'un sprite qui va de `rest` à `shown` (`IN`) ou revient (`OUT`, puis caché) ;
    /// rend le pas du glissement.
    pub(crate) fn slide(&mut self, rest: (i32, i32), shown: (i32, i32), frames: i32) -> Step {
        if self.flags & EFFECT == 0 {
            return Step::Idle;
        }
        let (out, target) = if self.flags & IN != 0 {
            (false, shown)
        } else if self.flags & OUT != 0 {
            (true, rest)
        } else {
            return Step::Idle;
        };
        let step = self.tween.step(&mut self.pos, frames);
        match step {
            Step::Idle => self.tween.start(self.pos, target),
            Step::Done if out => self.flags &= !(OUT | EFFECT | SHOWN),
            Step::Done => self.flags &= !(IN | EFFECT),
            Step::Moving => {}
        }
        step
    }

    /// Le titre et la bannière (`GarageTopTitleIconSlideStep`, `GarageTopBannerSlideStep`) :
    /// `SWAP` sort, prend la cellule en attente, puis rentre (`IN` reste posé).
    fn swap_slide(&mut self, rest: (i32, i32), shown: (i32, i32), frames: i32) {
        if self.flags & EFFECT == 0 {
            return;
        }
        if self.flags & (OUT | SWAP) == 0 {
            if self.flags & IN != 0 {
                match self.tween.step(&mut self.pos, frames) {
                    Step::Idle => self.tween.start(self.pos, shown),
                    Step::Done => self.flags &= !(IN | EFFECT),
                    Step::Moving => {}
                }
            }
            return;
        }
        match self.tween.step(&mut self.pos, frames) {
            Step::Idle => self.tween.start(self.pos, rest),
            Step::Done if self.flags & OUT == 0 => {
                self.flags &= !SWAP;
                self.cell = self.pending;
            }
            Step::Done => self.flags &= !(OUT | EFFECT | SHOWN),
            Step::Moving => {}
        }
    }
}

/// Le titre (en haut à gauche de l'écran du haut) : repos `(−16, 20)`, montré `(20, 20)`.
const TITLE: [(i32, i32); 2] = [(-16 << 12, 20 << 12), (20 << 12, 20 << 12)];
/// La bannière : repos `(42, −24)`, montrée `(42, 10)`.
const BANNER: [(i32, i32); 2] = [(42 << 12, -24 << 12), (42 << 12, 10 << 12)];
/// Les boutons de l'écran du bas : *Test Fire* `(224, 208)` → `(224, 176)`, *Random Select*
/// `(128, 208)` → `(128, 176)` (`GarageTopButton…Update`).
const RIGHT: [(i32, i32); 2] = [(224 << 12, 208 << 12), (224 << 12, 176 << 12)];
const MID: [(i32, i32); 2] = [(128 << 12, 208 << 12), (128 << 12, 176 << 12)];
/// Les icônes des colonnes : en haut de l'écran du bas, au-dessus du bord `(x, −16)`, puis
/// `(x, 16)` (tables `0x02115E58`, `0x02115E88`).
const ICON_X: [i32; 6] = [20, 60, 100, 140, 180, 0];
/// Les étiquettes du haut : x 36, y d'après le genre (table `0x02115E30`).
const LABEL_Y: [[i32; 5]; 2] = [[56, 84, 112, 140, 168], [60, 92, 124, 156, 188]];

/// L'objet du menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopObj {
    /// Écran du haut : les étiquettes de la liste, le titre, la bannière, les lignes de rang
    /// (colonne des pièces).
    pub labels: [Sprite; 5],
    pub title: Sprite,
    pub banner: Sprite,
    pub rows: [Sprite; 5],
    /// La silhouette de la saleté (12 taches, colonne *Polish* : `DirtScreenShow`).
    pub dirt: bool,
    /// Écran du bas : les deux boutons (s'ils existent), le curseur de la liste, les icônes
    /// des colonnes, les entrées de la liste.
    pub right: Option<Sprite>,
    pub mid: Option<Sprite>,
    pub cursor: Sprite,
    pub icons: Vec<Sprite>,
    pub items: [Sprite; 5],
    /// Les pages de l'adversaire (drapeaux `0x30000`, EXP-070) : la bannière « Enemy »
    /// (`0x19`) à la place de « Customize » (`0x13`) `[CRA][code lu : GarageTopMenuShowColumn]`.
    pub enemy: bool,
    /// La marque de coin (`+0x1818`, « B Back » qui clignote, en (228, 184) : séquence 0) :
    /// montrée pendant la fiche d'une pièce de l'adversaire (mode 3), et le nombre de fois
    /// qu'elle a été montrée (chaque fois, l'animation repart) `[CRA][code lu :
    /// GarageTopCornerMarkShow, GaragePartListOpenKind, GaragePartListCloseToTop]`.
    pub corner: (bool, u32),
}

/// Ce que l'objet du menu sait d'une colonne : son genre et les étiquettes de ses entrées
/// (cellules de `obj_m_256`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnLook {
    pub kind: u8,
    pub labels: [i32; 5],
    pub entries: i32,
}

impl TopObj {
    /// `GarageTopObjCreate` : tout caché à sa place de départ ; les boutons s'ils sont permis.
    pub fn new(columns: &[ColumnLook], right: bool, mid: bool) -> Self {
        let icons = columns
            .iter()
            .enumerate()
            .map(|(i, c)| Sprite::at(ICON_X[i], -16, i32::from(c.kind)))
            .collect::<Vec<_>>();
        // Sans colonne comptée (mode 4) : la place de la première icône.
        let icon0 = icons
            .first()
            .map_or((ICON_X[0] << 12, -16 << 12), |i| i.pos);
        let items = std::array::from_fn(|i| Sprite {
            pos: (icon0.0, icon0.1 + i as i32 * (28 << 12)),
            ..Sprite::default()
        });
        Self {
            labels: [Sprite::default(); 5],
            title: Sprite {
                pos: TITLE[0],
                ..Sprite::default()
            },
            banner: Sprite {
                pos: BANNER[0],
                cell: 0x13,
                ..Sprite::default()
            },
            rows: std::array::from_fn(|i| Sprite::at(60, 56 + 28 * i as i32, 0x1A)),
            dirt: false,
            right: right.then_some(Sprite {
                pos: RIGHT[0],
                cell: 3,
                ..Sprite::default()
            }),
            mid: mid.then_some(Sprite {
                pos: MID[0],
                cell: 5,
                ..Sprite::default()
            }),
            cursor: Sprite::default(),
            icons,
            items,
            enemy: false,
            corner: (false, 0),
        }
    }

    /// `GarageTopButtonRightStartEffect`, `…MidStartEffect` : `IN` remet la cellule de repos
    /// (3, 5).
    fn buttons(&mut self, effect: u32) {
        for (button, cell) in [(&mut self.right, 3), (&mut self.mid, 5)] {
            if let Some(b) = button {
                b.effect(effect);
                if effect == IN {
                    b.cell = cell;
                }
            }
        }
    }

    /// `GarageTopIconsSetCells` : la cellule du genre, + 1 pour la colonne choisie.
    pub(crate) fn icon_cells(&mut self, columns: &[ColumnLook], column: usize) {
        for (i, (icon, c)) in self.icons.iter_mut().zip(columns).enumerate() {
            icon.cell = i32::from(c.kind) + i32::from(i == column);
        }
    }

    /// `GarageTopSubLabelsSetCells(1)` : les étiquettes de la colonne, montrées à leur place.
    fn label_cells(&mut self, look: &ColumnLook) {
        let (first, ys) = match look.kind {
            0 => (6, LABEL_Y[0]),
            2 => (0xB, LABEL_Y[1]),
            4 => (0xE, LABEL_Y[0]),
            6 => (0xF, LABEL_Y[1]),
            8 => (0x11, LABEL_Y[0]),
            _ => (0x12, LABEL_Y[0]),
        };
        for (i, label) in self.labels.iter_mut().enumerate() {
            if (i as i32) < look.entries {
                label.flags |= SHOWN;
                label.cell = first + i as i32;
                label.pos = (36 << 12, ys[i] << 12);
            } else {
                label.flags = 0;
            }
        }
    }

    /// `GarageTopMenuShowColumn` : la colonne d'avant rangée (rangs et boutons de la colonne
    /// des pièces), la nouvelle montrée (étiquettes, titre et bannière en attente, rangs et
    /// boutons de la colonne des pièces). `tiers` : le rang 0 à 3 des cinq pièces portées.
    pub fn show_column(&mut self, prev: &ColumnLook, look: &ColumnLook, tiers: [i32; 5]) {
        if prev.kind == 0 {
            for row in &mut self.rows {
                row.flags &= !SHOWN;
            }
            self.buttons(OUT);
        } else if prev.kind == 4 {
            self.dirt = false;
        }
        self.label_cells(look);
        let (title, banner) = match look.kind {
            0 if self.enemy => (0, 0x19),
            0 => (0, 0x13),
            2 => (1, 0x14),
            4 => (2, 0x15),
            6 => (3, 0x16),
            8 => (4, 0x17),
            _ => (5, 0x18),
        };
        self.title.pending = title;
        self.banner.pending = banner;
        if look.kind == 4 {
            self.dirt = true;
        }
        if look.kind == 0 {
            self.buttons(IN);
            for row in &mut self.rows {
                row.flags = SHOWN;
            }
            self.set_tiers(tiers);
        }
    }

    /// `GarageTopMenuOpen` (après `GarageEnterTopMenu`) : cellules, entrée glissée de tout,
    /// colonne montrée, cellules du titre et de la bannière posées tout de suite.
    pub fn open(&mut self, columns: &[ColumnLook], column: usize, tiers: [i32; 5]) {
        self.icon_cells(columns, column);
        self.label_cells(&columns[column]);
        self.title.effect(IN);
        self.banner.effect(IN);
        for icon in &mut self.icons {
            icon.effect(IN);
        }
        if columns[column].kind == 0 {
            self.buttons(IN);
        }
        // `GarageTopMenuShowColumn` avec la colonne d'avant = 0.
        self.show_column(&columns[0], &columns[column], tiers);
        self.title.cell = self.title.pending;
        self.banner.cell = self.banner.pending;
    }

    /// `0x0210BD7C` (le retour de *View Diorama* et de *Pose Robo*) : le titre et la bannière
    /// entrent (`0x400`), la colonne est montrée, les icônes entrent.
    pub(crate) fn come_back(&mut self, columns: &[ColumnLook], column: usize, tiers: [i32; 5]) {
        self.title.effect(IN);
        self.banner.effect(IN);
        self.show_column(&columns[column], &columns[column], tiers);
        for icon in &mut self.icons {
            icon.effect(IN);
        }
    }

    /// `GarageTopMenuStartSlide(1)` (le retour de l'établi) : le titre et la bannière, partis
    /// de leur repos, changent de case (`0x1000`) avant d'entrer.
    pub(crate) fn swap_in_title(&mut self) {
        for s in [&mut self.title, &mut self.banner] {
            s.effect(SWAP | IN);
        }
        self.title.pos = TITLE[0];
        self.banner.pos = BANNER[0];
    }

    /// `GarageTopMenuMoveColumn` : la colonne montrée, les icônes recasées, la liste fermée,
    /// le titre et la bannière sortent pour changer.
    pub fn move_column(
        &mut self,
        columns: &[ColumnLook],
        prev: usize,
        column: usize,
        tiers: [i32; 5],
    ) {
        self.show_column(&columns[prev], &columns[column], tiers);
        self.icon_cells(columns, column);
        self.hide_list();
        self.title.effect(SWAP | IN);
        self.banner.effect(SWAP | IN);
    }

    /// `GarageTopSubMenuHide(0)` : les entrées et le curseur cachés ; `SpriteObjHideRange` met
    /// **tous** les drapeaux des entrées à 0, ce qui arrête aussi leur dépliage `[CRA][code lu]`
    /// (une colonne changée pendant le dépliage le laissait aller au bout sur des entrées
    /// cachées : le curseur revenait, les entrées jamais ; rapport du développeur, 2026-11-29).
    pub fn hide_list(&mut self) {
        for item in &mut self.items {
            item.flags = 0;
        }
        self.cursor.flags = 0;
    }

    /// `GarageTopSubItemsSetCells` : la cellule de chaque entrée (son étiquette, + 1 pour la
    /// choisie) ; une entrée absente perd ses bits.
    pub fn item_cells(&mut self, look: &ColumnLook, entry: i32) {
        for (i, item) in self.items.iter_mut().enumerate() {
            if i as i32 >= look.entries {
                item.flags = 0;
                item.cell = 0x7FFF;
            } else {
                item.cell = look.labels[i] + i32::from(i as i32 == entry);
            }
        }
    }

    /// `GarageTopSubItemsStartAnim(0x400)` : les entrées partent de l'icône choisie.
    pub fn unfold(&mut self, look: &ColumnLook, column: usize, entry: i32) {
        self.item_cells(look, entry);
        let from = self.icons[column].pos;
        for item in &mut self.items {
            item.tween = Tween::default();
            if item.cell != 0x7FFF {
                item.flags = IN | SHOWN | EFFECT;
                item.pos = from;
            }
        }
    }

    /// `GarageTopSubCursorPlace(1)` : le curseur sur l'entrée choisie ; montré (et son
    /// animation relancée, ce que rend vrai) s'il était caché.
    pub fn place_cursor(&mut self, look: &ColumnLook, entry: i32) -> bool {
        if look.entries < 1 {
            self.cursor.flags = 0;
            return false;
        }
        self.cursor.pos = self.items[entry as usize].pos;
        let fresh = !self.cursor.shown();
        if fresh {
            self.cursor.flags = SHOWN;
        }
        fresh
    }

    /// `GarageTopRowsSetCells` : la cellule de chaque ligne de rang (0x1A + rang).
    pub fn set_tiers(&mut self, tiers: [i32; 5]) {
        for (row, tier) in self.rows.iter_mut().zip(tiers) {
            row.cell = 0x1A + tier;
        }
    }

    /// `GarageTopSubMenuOnEvent(0x80000)` (A sur une entrée de *Customize*) : le curseur
    /// pressé (`GarageTopSubCursorPressed` : son animation arrêtée sur sa première page) et
    /// l'entrée choisie pulsent `[CRA][code lu ; CONFIRMÉ EXP-067 G2 d6]`.
    pub fn press(&mut self, entry: i32) {
        self.cursor.pulse = Some(None);
        if let Some(item) = self.items.get_mut(entry as usize) {
            item.tween = Tween::default();
            item.pulse = Some(None);
        }
    }

    /// `GarageTopButtonMidStartEffect(…, 0x80000)` (*Random Select*) : le bouton du milieu prend
    /// sa cellule pressée (6) et pulse ; il reprendra la 5 à la fin.
    pub fn press_mid(&mut self) {
        if let Some(mid) = self.mid.as_mut() {
            mid.cell = 6;
            mid.pulse = Some(None);
        }
    }

    /// `GarageTopButtonRightStartEffect(…, 0x80000)` (*Test Fire*) : cellule pressée 4, et la
    /// pulsation.
    pub fn press_right(&mut self) {
        if let Some(right) = self.right.as_mut() {
            right.cell = 4;
            right.pulse = Some(None);
        }
    }

    /// `GarageTopMenuStartSlide(3)` (A sur *Back*) : titre, bannière et icônes remontent, la
    /// liste se ferme ; les boutons sortent (colonne des pièces).
    /// `GarageTopMenuStartSlide(5)` (la fiche d'une pièce de l'adversaire, mode 3) : seules
    /// les icônes sortent (et la liste), le titre et la bannière restent.
    pub fn leave_icons(&mut self, kind: u8) {
        self.hide_list();
        for icon in &mut self.icons {
            icon.effect(OUT);
        }
        if kind == 0 {
            self.buttons(OUT);
        }
    }

    pub fn leave(&mut self, kind: u8) {
        self.title.effect(OUT);
        self.banner.effect(OUT);
        self.hide_list();
        for icon in &mut self.icons {
            icon.effect(OUT);
        }
        if kind == 0 {
            self.buttons(OUT);
        }
    }

    /// `GarageTopMenuUpdate`, première moitié : titre, bannière, icônes ; rend vrai si les
    /// icônes viennent de finir de descendre (`GarageTopIconsAnimStep` rend 4).
    pub fn update_head(&mut self, frames: i32) -> bool {
        self.title.swap_slide(TITLE[0], TITLE[1], frames);
        self.banner.swap_slide(BANNER[0], BANNER[1], frames);
        let mut down = false;
        for (i, icon) in self.icons.iter_mut().enumerate() {
            let rest = (ICON_X[i] << 12, -16 << 12);
            let shown = (ICON_X[i] << 12, 16 << 12);
            // La descente part toujours du haut (table), la remontée d'où l'icône est.
            if icon.flags & (IN | EFFECT) == IN | EFFECT && !icon.tween.active {
                icon.pos = rest;
            }
            let step = icon.slide(rest, shown, frames);
            if i == 0 && step == Step::Done && icon.shown() {
                down = true;
            }
        }
        down
    }

    /// `GarageTopMenuUpdate`, seconde moitié : la liste qui se déplie depuis l'icône de la
    /// colonne `column`, puis les boutons ; rend vrai si la liste vient de finir.
    pub fn update_tail(&mut self, column: usize, frames: i32) -> bool {
        let mut done = false;
        let origin = self.icons[column].pos;
        for (i, item) in self.items.iter_mut().enumerate() {
            if item.flags & (IN | EFFECT) != IN | EFFECT {
                continue;
            }
            // Le décalage glisse de (−4, 0) à (−4, 32 + 28 i) depuis l'icône.
            let mut offset = (item.pos.0 - origin.0, item.pos.1 - origin.1);
            let step = item.tween.step(&mut offset, frames);
            match step {
                Step::Idle => {
                    item.tween
                        .start((-4 << 12, 0), (-4 << 12, (32 + 28 * i as i32) << 12));
                }
                Step::Done => {
                    item.flags &= !(IN | EFFECT);
                    done = true;
                }
                Step::Moving => {}
            }
            if step != Step::Idle {
                item.pos = (origin.0 + offset.0, origin.1 + offset.1);
            }
        }
        for (button, places) in [(&mut self.right, RIGHT), (&mut self.mid, MID)] {
            if let Some(b) = button {
                b.slide(places[0], places[1], frames);
            }
        }
        // Les pulsations (`GarageTopSubItemsAnimStep`, `GarageTopSubCursorPulseStep`,
        // `GarageTopButtonMidUpdate` : le bouton reprend sa cellule 5 à la fin).
        self.cursor.pulse_step(frames);
        for item in &mut self.items {
            item.pulse_step(frames);
        }
        if let Some(mid) = self.mid.as_mut()
            && mid.pulse_step(frames)
        {
            mid.cell = 5;
        }
        // `GarageTopButtonRightUpdate` : la pulsation seule ; le bouton garde sa cellule
        // pressée jusqu'à la sortie `[CRA][code lu ; CONFIRMÉ EXP-067 G3 e]`.
        if let Some(right) = self.right.as_mut() {
            right.pulse_step(frames);
        }
        done
    }
}
