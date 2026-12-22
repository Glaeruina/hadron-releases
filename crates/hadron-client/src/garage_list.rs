//! Les sprites de l'écran de la liste de *Customize* (`GarageCusObj`, moteur B ; EXP-067,
//! Garage, G2 partie d).
//!
//! Image : un tableau de bord. Le curseur clignote sur la ligne choisie ; chaque ligne a son
//! cadre (le choisi est éclairé) et, pour une pièce possédée, l'icône de son rang de saleté ;
//! les deux flèches s'animent, et celle qui change d'onglet pulse (appui) ou s'allume
//! (répétition) ; les boutons *Back* et *Confirm* pulsent quand on les presse.
//!
//! La simulation dit ce que la liste a fait (`hadron_sim::garage::ListEvent`) ; ici, on refait
//! les gestes du jeu sur ses sprites (`GarageCusObjShow`, `…Update`, `…Draw`) `[CRA][code lu]`.
//! Fiche : `docs/re/systems/garage-customize.md`.

use hadron_assets::GarageCusObjArt;
use hadron_formats::{Cell, CellBank};
use hadron_sim::garage::customize::PartList;
use hadron_sim::garage::{Garage, ListEvent};

use crate::cell_anim::CellAnimation;
use crate::hud2d::{NO_GROUP, Oam, affine_matrices};
use crate::title_menu::pulse_step;

/// Les places (`GarageCus…Init`).
const ARROWS_AT: [(i32, i32); 2] = [(20, 92), (236, 92)];
const BACK_AT: (i32, i32) = (128, 178);
const CONFIRM_AT: (i32, i32) = (208, 178);
const POLISH_AT: (i32, i32) = (40, 178);
const CORNER_AT: (i32, i32) = (224, 10);
const ROWS_X: i32 = 128;
const TIERS_X: i32 = 52;
/// Les cellules au repos (`+0x2C`) : *Back* 7 (pressé 8), *Confirm* 9 (10), *Polish* `0x11`,
/// le coin `0xB` ; cadres 1 (2 choisi, 0 l'en-tête) ; rangs 3 + rang.
const BACK_CELLS: (u16, u16) = (7, 8);
const CONFIRM_CELLS: (u16, u16) = (9, 10);
const POLISH_CELL: u16 = 0x11;
/// *Polish* pressé (`GaragePartListBottomLeftButtonPress`) : `0x12`, puis sa pulsation.
const POLISH_CELLS: (u16, u16) = (POLISH_CELL, 0x12);
const CORNER_CELL: u16 = 0xB;
/// L'icône *Test Fire* du coin pressée (`0x0210E7D4(0x800)`) : cellule `0xC`, gardée ; elle
/// pulse comme *Back* et *Confirm* `[CRA][code lu ; CONFIRMÉ EXP-067 G3 e]`.
const CORNER_PRESSED_CELL: u16 = 0xC;

/// La place d'une ligne de l'écran (cadre, rang, curseur) : y = 36 + 28 × ligne.
fn row_y(line: i32) -> i32 {
    36 + 28 * line
}

/// Une flèche de page : sa séquence (gauche 1 à 3, droite 4 à 6), son effet.
#[derive(Clone, Debug)]
struct Arrow {
    shown: bool,
    anim: Option<CellAnimation>,
    /// `0x800` : la pulsation ; `0x1000` : allumée, un compte à rebours de 10 tours.
    pulse: Option<Option<i32>>,
    held: Option<i32>,
    scaled: Option<i32>,
}

/// Un bouton du bas : sa cellule, sa pulsation.
#[derive(Clone, Debug, Default)]
struct Button {
    shown: bool,
    cell: u16,
    pulse: Option<Option<i32>>,
    scaled: Option<i32>,
}

/// Les sprites de la liste.
#[derive(Clone, Debug)]
pub struct ListSprites {
    arrows: [Arrow; 2],
    cursor: Option<CellAnimation>,
    cursor_line: i32,
    back: Button,
    confirm: Button,
    polish: Button,
    /// L'icône *Test Fire* du coin.
    corner: Button,
    /// Les cadres et les rangs des 5 lignes de l'écran : la cellule de chacun montré.
    frames: [Option<u16>; 5],
    tiers: [Option<u16>; 5],
    /// La question de *Load* : les deux boutons (*No*, *Yes*) montrés et le choix (vrai : Yes),
    /// le bouton qui pulse après la réponse, le curseur (séquence 7, 8 après la réponse) et sa
    /// pulsation.
    choice: Option<bool>,
    choice_pulse: Option<(usize, Option<Option<i32>>, Option<i32>)>,
    prompt: Option<(CellAnimation, (i32, i32))>,
    prompt_pulse: (Option<Option<i32>>, Option<i32>),
    /// Une liste nue : ni *Polish*, ni icône *Test Fire*, ni rangs de saleté (les listes de
    /// l'écran FREE BATTLE de la borne, `FreeBattleGarageObjAlloc`) `[CRA][CONFIRMÉ EXP-073 :
    /// captures de free_custom]`.
    pub plain: bool,
    /// Sans le bouton *Polish* (`GarageCusObj + 4` nul : [`Garage::can_polish`]).
    pub no_polish: bool,
}

/// Les boutons de la question (`GarageCusChoiceButtonsInit`) : (80, 136) et (176, 136) ;
/// cellules (*No*, *Yes*) : `0xD`, `0x10` quand Yes est choisi, `0xE`, `0xF` sinon
/// (`GarageCusChoiceButtonsHighlight`).
const CHOICE_AT: [(i32, i32); 2] = [(80, 136), (176, 136)];

impl ListSprites {
    /// L'objet créé (`GarageCusObjCreate`) : tout caché.
    pub fn new() -> Self {
        let arrow = Arrow {
            shown: false,
            anim: None,
            pulse: None,
            held: None,
            scaled: None,
        };
        Self {
            arrows: [arrow.clone(), arrow],
            cursor: None,
            cursor_line: 0,
            back: Button::default(),
            confirm: Button::default(),
            polish: Button::default(),
            corner: Button::default(),
            frames: [None; 5],
            tiers: [None; 5],
            choice: None,
            choice_pulse: None,
            prompt: None,
            prompt_pulse: (None, None),
            plain: false,
            no_polish: false,
        }
    }

    /// `GarageCusChoiceCursorPlace` : le curseur sur le bouton choisi, la séquence 7 relancée.
    fn place_prompt(&mut self, art: &GarageCusObjArt, yes: bool) {
        if let Some(anim) = Self::sequence(art, 7) {
            self.prompt = Some((anim, CHOICE_AT[usize::from(yes)]));
        }
    }

    /// Une séquence de la banque 16 couleurs, relancée (`SpriteObjSetAnimSequence`,
    /// `SpriteObjSetAnimPlaying(1)`).
    fn sequence(art: &GarageCusObjArt, n: usize) -> Option<CellAnimation> {
        art.b16.sequences.get(n).map(|s| {
            let mut a = CellAnimation::new(s);
            a.start(0x1000);
            a
        })
    }

    /// `GarageCus…ArrowOnEvent(0x400)` : la séquence de repos, l'effet arrêté.
    fn arrow_idle(&mut self, art: &GarageCusObjArt, k: usize) {
        let a = &mut self.arrows[k];
        a.anim = Self::sequence(art, 1 + 3 * k);
        a.pulse = None;
        a.held = None;
        a.scaled = None;
    }

    /// Ce que la liste a fait ce tour ; `list` la liste après le tour, `tiers` le rang de
    /// saleté de chaque ligne du catalogue de son genre, `owned` si la ligne est possédée.
    pub fn apply(
        &mut self,
        art: &GarageCusObjArt,
        events: &[ListEvent],
        list: &PartList,
        rows: &[(bool, i32)],
    ) {
        for event in events {
            match *event {
                ListEvent::Show => {
                    // `GarageCusObjShow(1)`.
                    if list.tab_count >= 2 {
                        for k in 0..2 {
                            self.arrows[k].shown = true;
                            self.arrow_idle(art, k);
                        }
                    }
                    self.cursor = Self::sequence(art, 0);
                    self.back = Button {
                        shown: true,
                        cell: BACK_CELLS.0,
                        ..self.back.clone()
                    };
                    self.confirm = Button {
                        shown: true,
                        cell: CONFIRM_CELLS.0,
                        ..self.confirm.clone()
                    };
                    self.show_frames(list);
                    if !self.plain {
                        self.show_tiers(list, rows);
                    }
                    // Les tiroirs (genres 6 et 7) et les dioramas (5) : ni *Polish* ni l'icône
                    // du coin (réglages de `GarageCusObjCreate` tirés du mot `+0x58` de la
                    // liste, nul).
                    let parts = list.slot < 5 && !self.plain;
                    self.polish = Button {
                        shown: parts && !self.no_polish,
                        cell: POLISH_CELL,
                        ..Button::default()
                    };
                    self.corner = Button {
                        shown: parts,
                        cell: CORNER_CELL,
                        ..self.corner.clone()
                    };
                    self.place_cursor(list);
                }
                ListEvent::Row => {
                    self.place_cursor(list);
                    self.show_frames(list);
                }
                ListEvent::TestFire => {
                    if self.corner.shown {
                        self.corner.cell = CORNER_PRESSED_CELL;
                        self.corner.pulse = Some(None);
                    }
                }
                ListEvent::Tab(arrow) => {
                    if let Some((left, fresh)) = arrow {
                        let k = usize::from(!left);
                        let a = &mut self.arrows[k];
                        a.anim = Self::sequence(art, 1 + 3 * k + if fresh { 1 } else { 2 });
                        a.scaled = None;
                        if fresh {
                            a.pulse = Some(None);
                            a.held = None;
                        } else {
                            a.pulse = None;
                            a.held = Some(10);
                        }
                    }
                    if !self.plain {
                        self.show_tiers(list, rows);
                    }
                }
                ListEvent::Confirm => {
                    self.confirm.cell = CONFIRM_CELLS.1;
                    self.confirm.pulse = Some(None);
                }
                ListEvent::Back => {
                    self.back.cell = BACK_CELLS.1;
                    self.back.pulse = Some(None);
                }
                ListEvent::Polish => {
                    self.polish.cell = POLISH_CELLS.1;
                    self.polish.pulse = Some(None);
                }
                ListEvent::Hide => {
                    // `GarageCusObjShow(0)` : tout caché.
                    for a in &mut self.arrows {
                        a.shown = false;
                    }
                    self.cursor = None;
                    self.back.shown = false;
                    self.confirm.shown = false;
                    self.frames = [None; 5];
                    self.tiers = [None; 5];
                    self.polish.shown = false;
                    self.corner.shown = false;
                }
                ListEvent::Question => {
                    self.choice = Some(true);
                    self.choice_pulse = None;
                    self.prompt_pulse = (None, None);
                    self.place_prompt(art, true);
                }
                ListEvent::Choice(yes) => {
                    self.choice = Some(yes);
                    self.place_prompt(art, yes);
                }
                ListEvent::Answer(yes) => {
                    // Le bouton choisi pulse (`SpriteObjStartEffect(0x80000)`) ; le curseur
                    // aussi, sans changer de séquence (l'effet rend 2 : la séquence suivante
                    // n'est prise que s'il rendait 4, `0x0210E31C`).
                    self.choice_pulse = Some((usize::from(yes), Some(None), None));
                    self.prompt_pulse = (Some(None), None);
                }
                ListEvent::QuestionClosed => {
                    self.choice = None;
                    self.choice_pulse = None;
                    self.prompt = None;
                }
            }
        }
    }

    /// `GarageCusListCursorPlace` : la ligne de l'écran (en-tête compris).
    fn place_cursor(&mut self, list: &PartList) {
        self.cursor_line = list.row + i32::from(list.compact);
    }

    /// `GarageCusRowFramesShow(1)` : un cadre par pièce (le choisi éclairé), l'en-tête en
    /// fenêtre compacte.
    fn show_frames(&mut self, list: &PartList) {
        self.frames = [None; 5];
        let first = usize::from(list.compact);
        if list.compact {
            self.frames[0] = Some(0);
        }
        for i in 0..list.item_count as usize {
            self.frames[first + i] = Some(if i as i32 == list.row { 2 } else { 1 });
        }
    }

    /// `GarageCusTierIconsShow(1)` : le rang de chaque pièce possédée de l'onglet.
    fn show_tiers(&mut self, list: &PartList, rows: &[(bool, i32)]) {
        self.tiers = [None; 5];
        let first = usize::from(list.compact);
        for (i, &(owned, tier)) in rows.iter().enumerate().take(list.item_count as usize) {
            if owned {
                self.tiers[first + i] = Some(3 + tier as u16);
            }
        }
    }

    /// `GarageCusObjUpdate` (phase logique, avant les touches du tour) : les flèches, les
    /// boutons.
    pub fn update(&mut self, art: &GarageCusObjArt, frames: i32) {
        // `GarageCus…ArrowStep` : 1 rien, 4 fini.
        let mut ended = [false; 2];
        for (k, end) in ended.iter_mut().enumerate() {
            let a = &mut self.arrows[k];
            a.scaled = None;
            if a.pulse.is_some() {
                let (scaled, done) = pulse_step(&mut a.pulse, frames);
                a.scaled = scaled;
                *end = done;
            } else if let Some(left) = a.held.as_mut() {
                *left -= 1;
                *end = *left < 0;
            }
            if *end {
                self.arrow_idle(art, k);
            }
        }
        // `GarageCusPageArrowsUpdate` : l'une a fini, l'autre reprend sa séquence de repos.
        if ended[0] && !ended[1] && self.arrows[1].shown && self.arrows[1].pulse.is_none() {
            self.arrow_idle(art, 1);
        } else if ended[1] && !ended[0] && self.arrows[0].shown && self.arrows[0].pulse.is_none() {
            self.arrow_idle(art, 0);
        }
        for (button, cells) in [
            (&mut self.back, BACK_CELLS),
            (&mut self.confirm, CONFIRM_CELLS),
            (&mut self.polish, POLISH_CELLS),
        ] {
            let (scaled, done) = pulse_step(&mut button.pulse, frames);
            button.scaled = scaled;
            if done {
                button.cell = cells.0;
            }
        }
        // L'icône du coin garde sa cellule pressée.
        self.corner.scaled = pulse_step(&mut self.corner.pulse, frames).0;
        if let Some((_, pulse, scaled)) = self.choice_pulse.as_mut() {
            *scaled = pulse_step(pulse, frames).0;
        }
        // `GarageCusPromptSpriteUpdate` : la pulsation finie (code 2), le curseur reprend sa
        // séquence 7 au début.
        let (scaled, done) = pulse_step(&mut self.prompt_pulse.0, frames);
        self.prompt_pulse.1 = scaled;
        if done
            && let (Some((anim, _)), Some(again)) = (self.prompt.as_mut(), Self::sequence(art, 7))
        {
            *anim = again;
        }
    }

    /// `GarageCusObjDraw` : les sprites dans l'OAM (moteur B), dans l'ordre du jeu ; `frames`
    /// les images du tour (les animations avancent au dessin).
    pub fn draw(&mut self, art: &GarageCusObjArt, oam: &mut Oam, frames: i32) {
        let b16 = (&art.b16.cells, GarageCusObjArt::OFFSET16);
        let b256 = (&art.b256.cells, GarageCusObjArt::OFFSET256);
        for (k, a) in self.arrows.iter_mut().enumerate() {
            if a.shown
                && let Some(anim) = a.anim.as_mut()
            {
                anim.step(frames << 12);
                // La page de l'animation porte une translation (la flèche qui bat).
                let p = anim.placement;
                let at = (
                    ARROWS_AT[k].0 + i32::from(p.x),
                    ARROWS_AT[k].1 + i32::from(p.y),
                );
                put(oam, b16, p.cell, at, a.scaled);
            }
        }
        if let Some(anim) = self.cursor.as_mut() {
            anim.step(frames << 12);
            let cell = anim.placement.cell;
            put(oam, b16, cell, (ROWS_X, row_y(self.cursor_line)), None);
        }
        for (button, at) in [(&self.back, BACK_AT), (&self.confirm, CONFIRM_AT)] {
            if button.shown {
                put(oam, b16, button.cell, at, button.scaled);
            }
        }
        for (i, f) in self.frames.iter().enumerate() {
            if let Some(cell) = f {
                put(oam, b256, *cell, (ROWS_X, row_y(i as i32)), None);
            }
        }
        for (i, t) in self.tiers.iter().enumerate() {
            if let Some(cell) = t {
                put(oam, b256, *cell, (TIERS_X, row_y(i as i32)), None);
            }
        }
        if self.polish.shown {
            put(oam, b16, self.polish.cell, POLISH_AT, self.polish.scaled);
        }
        if self.corner.shown {
            put(oam, b16, self.corner.cell, CORNER_AT, self.corner.scaled);
        }
        if let Some(yes) = self.choice {
            let cells = if yes { [0xD, 0x10] } else { [0xE, 0xF] };
            for (k, (&cell, &at)) in cells.iter().zip(&CHOICE_AT).enumerate() {
                let scaled = self
                    .choice_pulse
                    .as_ref()
                    .filter(|p| p.0 == k)
                    .and_then(|p| p.2);
                put(oam, b16, cell, at, scaled);
            }
        }
        if let Some((anim, at)) = self.prompt.as_mut() {
            anim.step(frames << 12);
            put(oam, b16, anim.placement.cell, *at, self.prompt_pulse.1);
        }
    }
}

impl Default for ListSprites {
    fn default() -> Self {
        Self::new()
    }
}

/// `SpriteObjCellToOam` : la cellule `cell` de la banque, tuiles décalées, à sa place ; mise à
/// l'échelle (groupe affine, sans double taille) si une pulsation la demande.
fn put(
    oam: &mut Oam,
    (bank, offset): (&CellBank, u16),
    cell: u16,
    at: (i32, i32),
    scaled: Option<i32>,
) {
    let Some(cell) = bank.cells.get(usize::from(cell)) else {
        return;
    };
    let mut moved: Cell = cell.clone();
    for obj in &mut moved.objs {
        let a2 = obj.attributes[2];
        obj.attributes[2] = (a2 & 0xFC00) | ((a2 & 0x3FF) + offset) & 0x3FF;
    }
    match scaled {
        Some(scale) => {
            let (inverse, direct) = affine_matrices(0, scale, scale);
            let group = oam.add_group(inverse);
            if group != NO_GROUP {
                oam.draw_cell_matrix_normal_size(&moved, at.0, at.1, direct, group);
            }
        }
        None => oam.draw_cell(&moved, at.0, at.1),
    }
}

/// Réécrit les textes de la liste (`GarageListDrawRowsByKind` : `GaragePartListDrawWithHeader`
/// pour les corps et les guns, `GaragePartListDrawNames` sinon) dans le calque du texte du
/// moteur B (`obj_b`) : tout effacé, puis l'en-tête du groupe (centré, encre 8) et une case par
/// pièce de l'onglet, en x = `0x40`, y = 28 × ligne de l'écran − 8 `[CRA][code lu]`. Une pièce
/// non possédée s'écrit « ??? » (encre 9) ; une possédée, son nom : encre 9 si interdite, 5
/// sans le bit 2 de ses drapeaux, 8 avec.
pub fn write_list_texts(
    layer: &mut crate::text_layer::TextLayer,
    obj_b: &mut [u8],
    font: &hadron_formats::Font,
    texts: &hadron_assets::GarageListTexts,
    list: &PartList,
    catalog: &hadron_sim::garage::customize::SlotCatalog,
) {
    use crate::text::{Align, Pitch};
    use crate::text_layer::TextBox;
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
    let mut line = |layer: &mut crate::text_layer::TextLayer,
                    (x, y, width): (i32, i32, i32),
                    ink: u8,
                    text: &str,
                    align: Align| {
        layer.set_box(TextBox {
            x,
            y,
            width: width as u32,
            height: 0x10,
        });
        layer.open_next(obj_b);
        if align == Align::Left {
            // Un nom, ses icônes en ligne comprises.
            layer.print(obj_b, font, &texts.icons, ink, text);
        } else if let Some(canvas) = layer.current(ink) {
            canvas.draw_line(obj_b, font, text, Pitch::Proportional, align, 0);
        }
    };
    let slot = list.slot;
    let lines = catalog.tab_lines(list.tab);
    let first = i32::from(list.compact);
    if list.compact
        && let Some(&k) = lines.first()
    {
        // `"%s%s"` avec le code `\x08CT` : l'intitulé centré.
        let label = &texts.labels[slot][catalog.lines[k].group as usize];
        line(layer, (0x38, 0x1C, 0x90), 8, label, Align::Center);
    }
    const X: i32 = 0x40;
    for (i, &k) in lines.iter().enumerate() {
        let at = (X, 28 * (i as i32 + 1 + first), 200 - X);
        let flags = catalog.lines[k].flags;
        if flags & 2 == 0 {
            line(layer, at, 9, &texts.unknown, Align::Left);
        } else {
            // Possédée : encre 9 si elle est inutilisable (`PartInfo.forbidden` : pas vue, ou
            // refusée par le filtre des règles d'un combat `[CRA][code lu ; CONFIRMÉ EXP-073 :
            // mis_garage]`), sinon 5, ou 8 une fois vue.
            let ink = if flags & 1 == 0 || catalog.lines[k].forbidden {
                9
            } else if flags & 4 == 0 {
                5
            } else {
                8
            };
            line(layer, at, ink, &texts.names[slot][k], Align::Left);
        }
    }
}

/// Réécrit les textes de la liste des dioramas (`GaragePartListDrawNames`, catégorie 13) :
/// tout effacé, puis une case par diorama de l'onglet en x = `0x38`, y = 28 × (ligne + 1),
/// comme les pièces (« ??? » encre 9 s'il n'est pas possédé), et le nombre possédé « x%02d »
/// en x = `0xB0` `[CRA][code lu]`.
pub fn write_diorama_texts(
    layer: &mut crate::text_layer::TextLayer,
    obj_b: &mut [u8],
    font: &hadron_formats::Font,
    list: &PartList,
    parts: &hadron_sim::garage::Parts,
    names: &[String],
    unknown: &str,
) {
    use crate::text::{Align, Pitch};
    use crate::text_layer::TextBox;
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
    let mut line = |layer: &mut crate::text_layer::TextLayer,
                    (x, y, width): (i32, i32, i32),
                    ink: u8,
                    text: &str| {
        layer.set_box(TextBox {
            x,
            y,
            width: width as u32,
            height: 0x10,
        });
        layer.open_next(obj_b);
        if let Some(canvas) = layer.current(ink) {
            canvas.draw_line(obj_b, font, text, Pitch::Proportional, Align::Left, 0);
        }
    };
    const X: i32 = 0x38;
    let catalog = &parts.dioramas;
    for (i, &k) in catalog.tab_lines(list.tab).iter().enumerate() {
        let y = 28 * (i as i32 + 1);
        let flags = catalog.lines[k].flags;
        if flags & 2 == 0 {
            line(layer, (X, y, 200 - X), 9, unknown);
            continue;
        }
        let ink = if flags & 1 == 0 {
            9
        } else if flags & 4 == 0 {
            5
        } else {
            8
        };
        line(
            layer,
            (X, y, 200 - X),
            ink,
            names.get(k).map_or("", String::as_str),
        );
        let count = parts.diorama_counts.get(k).copied().unwrap_or(0);
        line(
            layer,
            (X + 0x78, y, 200 - (X + 0x78)),
            ink,
            &format!("x{count:02}"),
        );
    }
}

/// Réécrit les textes d'une liste de tiroirs (genres 6 et 7, `0x0204EEA4`) : tout effacé,
/// puis encre 8, une case par ligne en (`0x38`, 28 × (ligne + 1)), large de `0x90`, le nom du
/// tiroir (`GarageScene + 0x8B0`) `[CRA][code lu]`.
pub fn write_drawer_texts(
    layer: &mut crate::text_layer::TextLayer,
    obj_b: &mut [u8],
    font: &hadron_formats::Font,
    list: &PartList,
    names: &[Vec<u8>; 8],
) {
    use crate::text::{Align, Pitch};
    use crate::text_layer::TextBox;
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
    for i in 0..list.item_count {
        layer.set_box(TextBox {
            x: 0x38,
            y: 0x1C * (i + 1),
            width: 0x90,
            height: 0x10,
        });
        layer.open_next(obj_b);
        let name = &names[(list.item_count * (list.tab - 1) + i) as usize];
        let text: String = name.iter().map(|&b| b as char).collect();
        if let Some(canvas) = layer.current(8) {
            canvas.draw_line(obj_b, font, &text, Pitch::Proportional, Align::Left, 0);
        }
    }
}

/// `MessageBoxWrite(message, lignes)` : tout effacé (`TextClear020527CC`), puis le message
/// centré ligne par ligne (`08 "CT"` en tête et après chaque retour) dans un cadre
/// (12, `0x30` + (6 − lignes) × 8) de `0xE8` × 16 × lignes, encre 8, priorité 0
/// `[CRA][code lu]`.
pub fn write_message_box(
    layer: &mut crate::text_layer::TextLayer,
    obj_b: &mut [u8],
    font: &hadron_formats::Font,
    message: &str,
    lines: i32,
) {
    write_message_box_ink(layer, obj_b, font, message, lines, 8);
}

/// Comme [`write_message_box`], à l'encre `ink` (`TextSetColor`).
pub fn write_message_box_ink(
    layer: &mut crate::text_layer::TextLayer,
    obj_b: &mut [u8],
    font: &hadron_formats::Font,
    message: &str,
    lines: i32,
    ink: u8,
) {
    use crate::text::Pitch;
    use crate::text_layer::TextBox;
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
    layer.priority = 0;
    let centred = format!("\u{8}CT{}", message.replace('\n', "\n\u{8}CT"));
    layer.set_box(TextBox {
        x: 0xC,
        y: 0x30 + (6 - lines) * 8,
        width: 0xE8,
        height: (16 * lines) as u32,
    });
    layer.open_next(obj_b);
    if let Some(canvas) = layer.current(ink) {
        canvas.print(obj_b, font, &centred, Pitch::Proportional);
    }
}

/// Efface le texte de la liste (`TextClear020527CC`).
pub fn clear_list_texts(layer: &mut crate::text_layer::TextLayer, obj_b: &mut [u8]) {
    while layer.close_last() {}
    layer.clear_page(obj_b);
    while layer.close_last() {}
}

/// La palette du texte du panneau du Garage.
const TEXT_PALETTE: u16 = 14;

/// Le panneau d'informations de la pièce essayée (`GarageInfo`, moteur A, en haut pendant une
/// liste) : le badge et l'icône du genre, les jauges, l'étiquette du style, le nom et la
/// description tapée (`GarageInfoWritePartText`), comme Battle Data `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct GaragePanel {
    pub panel: crate::battle_data_scene::Panel,
    pub text: crate::text_layer::TextLayer,
    description: String,
    typed: usize,
    /// La manette du tour (appuyées, tenues), posée par l'appelant avant [`GaragePanel::frame`].
    pub keys: (u16, u16),
    /// Le reste de la description écrit d'un coup au prochain pas (`TextCtx + 0x1C`).
    skip: bool,
}

impl GaragePanel {
    /// Le panneau vide : le texte du moteur A comme celui de Battle Data, mais en palette 14
    /// (celle du système de texte du Garage) `[CRA][CONFIRMÉ EXP-067 G2 d]`.
    pub fn new() -> Self {
        use crate::items_scene::bottom_text::*;
        Self {
            panel: crate::battle_data_scene::Panel::default(),
            text: crate::text_layer::TextLayer::new(FIRST_OAM, OAM_COUNT, FIRST_TILE, TEXT_PALETTE),
            description: String::new(),
            typed: 0,
            keys: (0, 0),
            skip: false,
        }
    }

    /// `HubSceneOpenScreen` : le badge et l'icône du genre `slot` ; l'écran 13 (les dioramas) :
    /// le badge 5, sans icône (`GarageInfoBadgeShow`).
    pub fn open(&mut self, slot: usize) {
        use crate::battle_data_scene::panel::BADGE;
        if slot == 5 {
            self.panel.open(5, None);
        } else {
            self.panel.open(BADGE[slot], (slot < 4).then_some(slot));
        }
    }

    /// Le diorama de la ligne montré : son nom seul, ni jauges ni description.
    pub fn show_name(&mut self, name: &str, obj_a: &mut [u8], font: &hadron_formats::Font) {
        self.panel.gauges(false, None, 0, None);
        self.panel.set_tag(None);
        crate::items_scene::write_part_text(&mut self.text, obj_a, font, name);
        self.description.clear();
        self.typed = 0;
    }

    /// La pièce de la ligne de la liste `list` montrée (`GarageInfoGaugesRefresh`,
    /// `GarageInfoTagShow`, `GarageInfoWritePartText`) : une pièce non possédée montre « ??? »,
    /// ses jauges vidées, le style du corps de remplacement.
    pub fn show(
        &mut self,
        list: &PartList,
        catalog: &hadron_sim::garage::customize::SlotCatalog,
        texts: &hadron_assets::GarageListTexts,
        obj_a: &mut [u8],
        font: &hadron_formats::Font,
    ) {
        let slot = list.slot;
        let Some(line) = list.line(catalog) else {
            return;
        };
        let owned = catalog.lines[line].flags & 2 != 0;
        let values = if owned {
            texts.stats[slot][line]
        } else {
            texts.placeholder_stats
        };
        let shown = slot < 4;
        if owned {
            let count = if slot == 0 { 4 } else { 5 };
            let fifth = (slot == 0).then_some(values[4] + 0xF);
            self.panel.gauges(shown, Some(values), count, fifth);
        } else {
            self.panel.gauges(shown, None, 0, None);
            self.panel.clear_gauges();
        }
        self.panel
            .set_tag((slot == 0).then_some((values[5] + 8) as usize));
        let (name, description) = if owned {
            (&texts.names[slot][line], &texts.descriptions[slot][line])
        } else {
            (&texts.unknown, &texts.unknown)
        };
        crate::items_scene::write_part_text_with_icons(
            &mut self.text,
            obj_a,
            font,
            &texts.icons,
            name,
        );
        self.description = description.clone();
        self.typed = 0;
        self.skip = false;
    }

    /// Un tour (`HubSceneUpdate`, puis le texte du haut) : les jauges avancent (`step` : sauf au
    /// tour où elles reçoivent leurs cibles, à l'ouverture ou à une autre ligne `[CRA][CONFIRMÉ
    /// EXP-067 G2 d6]`), le panneau est versé dans l'OAM du moteur A, la description avance de 3
    /// caractères.
    pub fn frame(
        &mut self,
        step: bool,
        info: &hadron_assets::InfoObjArt,
        oam: &mut Oam,
        obj_a: &mut [u8],
        font: &hadron_formats::Font,
    ) {
        if step {
            self.panel.step();
        }
        self.panel.draw(info, oam);
        // `TextPrintf` : un texte sautable que A ou B (appuyés) ou L (tenu) interrompent s'écrit
        // en entier au pas suivant `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` (*Confirm* pendant la
        // frappe, démo `grg01`).
        // Aucune description n'attend ni ne dépasse sa boîte (`part_descriptions_never_wait`) :
        // l'avance automatique des attentes (`TextCtx + 0x6C`, `+0x70`) n'a rien à y faire.
        let total = self.description.chars().count();
        if std::mem::take(&mut self.skip) {
            self.typed = self.typed.max(total);
        }
        crate::items_scene::type_description(
            &mut self.text,
            obj_a,
            font,
            &self.description,
            &mut self.typed,
        );
        let (pressed, held) = self.keys;
        self.skip = self.typed < total && (pressed & 3 != 0 || held & 0x200 != 0);
        self.text.build_oam(oam);
    }
}

impl Default for GaragePanel {
    fn default() -> Self {
        Self::new()
    }
}

/// Ce que la liste de *Customize* lit, une fois : les fonds et les sprites de l'écran de la
/// liste (moteur B), ses textes et la police, le panneau d'informations (moteur A : la plaque,
/// la boîte, ses sprites), la palette de chaque groupe d'onglets.
#[derive(Clone)]
pub struct ListArt {
    pub cus: hadron_assets::GarageCusArt,
    pub obj: GarageCusObjArt,
    pub texts: hadron_assets::GarageListTexts,
    pub font: hadron_formats::Font,
    pub info: hadron_assets::InfoObjArt,
    pub panel: hadron_assets::BattleDataBottomArt,
    pub classes: [[u16; 21]; 5],
    /// *Load / Save Garage Data* (EXP-067 G4) : la boîte du haut, le clavier (fonds,
    /// sprites), et les textes de `msg_system` : la question de *Load* (`0x9D`), « Name »
    /// (`0xCE`), « Use this name? » (`0xCF`), « Please enter a name. » (`0xD0`), les titres
    /// « Load Garage Data » et « Save Garage Data » (`0xA1`, `0xA2`).
    pub boxed: hadron_assets::GarageBoxArt,
    pub rename: hadron_assets::GarageRenameArt,
    pub rename_obj: hadron_assets::GarageRenameObjArt,
    pub data_texts: [String; 6],
}

impl ListArt {
    pub fn load(rom: &hadron_rom::Rom) -> anyhow::Result<Self> {
        let font =
            hadron_formats::read_font(&hadron_assets::plain_file(rom, hadron_assets::END_FONT)?)?;
        Ok(Self {
            cus: hadron_assets::load_garage_cus(rom)?,
            obj: hadron_assets::load_garage_cus_obj(rom)?,
            texts: hadron_assets::load_garage_list_texts(rom)?,
            font,
            info: hadron_assets::load_info_obj(rom)?,
            panel: hadron_assets::load_battle_data_bottom(rom)?,
            classes: hadron_assets::part_order_classes(rom),
            boxed: hadron_assets::load_garage_box(rom)?,
            rename: hadron_assets::load_garage_rename(rom)?,
            rename_obj: hadron_assets::load_garage_rename_obj(rom)?,
            data_texts: {
                let system = hadron_formats::read_messages(&hadron_assets::plain_file(
                    rom,
                    "msg/msg_system.cbmg",
                )?)?;
                let text = |k: usize| system.get(k).map(|m| m.text.clone()).unwrap_or_default();
                [
                    text(0x9D),
                    text(0xCE),
                    text(0xCF),
                    text(0xD0),
                    text(0xA1),
                    text(0xA2),
                ]
            },
        })
    }

    /// La possession et le rang de saleté de chaque ligne de l'onglet courant (les dioramas :
    /// aucun rang).
    fn rows(&self, garage: &Garage) -> Vec<(bool, i32)> {
        let slot = garage.list.slot;
        if slot == 5 {
            return Vec::new();
        }
        let catalog = &garage.parts.catalogs[slot];
        catalog
            .tab_lines(garage.list.tab)
            .iter()
            .map(|&k| (catalog.lines[k].flags & 2 != 0, catalog.lines[k].tier))
            .collect()
    }

    /// La palette de chaque onglet de l'emplacement `slot` : la classe de son groupe
    /// (`PartListTabPalettesBuild`).
    fn tab_palettes(&self, garage: &Garage, slot: usize) -> Vec<u16> {
        // `PartListTabPalettesBuild` : toutes à 6 pour les dioramas.
        if slot == 5 {
            return vec![6; garage.list.tab_count.max(0) as usize];
        }
        let mut groups: Vec<u32> = garage.parts.catalogs[slot]
            .lines
            .iter()
            .filter(|l| l.flags & 1 != 0 && (1..=20).contains(&l.group))
            .map(|l| l.group)
            .collect();
        groups.sort_unstable();
        groups.dedup();
        groups
            .iter()
            .map(|&g| self.classes[slot][g as usize])
            .collect()
    }
}

/// La plaque (BG2) du panneau de chaque genre (`GarageInfoBg2ShowForCategory` : corps 0 ; gun,
/// bombe, pod 1 ; jambes 2) `[CRA][CONFIRMÉ EXP-067 G2 d4]`.
const PANEL_CATEGORY: [usize; 5] = [0, 1, 1, 1, 2];

/// Les registres des deux moteurs pendant une liste, relevés (EXP-067 G2 d6) : en haut le moteur
/// A (`POWCNT1` bit 15 : la 3D sur BG0, le fond du diorama, la plaque et la boîte du panneau),
/// en bas le moteur B (les fonds BG0 et BG2 de la liste).
pub mod list_registers {
    pub const TOP_DISPCNT: u32 = 0x8021_1F19;
    pub const BOTTOM_DISPCNT: u32 = 0xC021_1515;
    pub const BLD: (u16, u16) = (0x334C, 0x0808);
}

/// Les deux écrans pendant une liste : la mémoire du menu reprise à l'ouverture, la liste posée
/// sur le moteur B, le panneau sur le moteur A ; puis, à chaque tour, les gestes du jeu.
#[derive(Clone)]
pub struct ListScreens {
    pub top: crate::garage_scene::EngineMemory,
    pub bottom: crate::garage_scene::EngineMemory,
    pub sprites: ListSprites,
    pub panel: GaragePanel,
    /// Le tour qui ouvre la liste n'a pas encore fait avancer le panneau.
    opened: bool,
    /// La liste des dioramas (l'écran 13 : BG3 éteint dès l'ouverture, `GarageInfoPanelShow`).
    dio: bool,
    /// Les effets de fond du bas (le zoom de BG2 à l'ouverture, `GarageBgEffectOpenDir400`).
    effects: hadron_sim::bg_effect::BgEffects,
    /// La liste des dioramas : le diorama dont le fond est posé sur BG1 du haut, et le
    /// défilement de ce fond.
    dio_bg: Option<usize>,
    bg1_scroll: u16,
}

impl ListScreens {
    /// L'ouverture de la liste de `garage` (`GaragePartListOpenKind`) : l'objet du menu libéré
    /// (OAM vidées), l'écran et les sprites de la liste, le panneau du genre.
    pub fn open(
        art: &ListArt,
        dio: &crate::garage_dio_screens::DioArt,
        menu: &crate::garage_scene::GarageScreens,
        garage: &Garage,
    ) -> Self {
        let slot = garage.list.slot;
        let (mut top, mut bottom) = (menu.bottom.clone(), menu.top.clone());
        top.oam = Oam::default();
        bottom.oam = Oam::default();
        // Une liste de pièces : le fond du socle de la vitrine (`DioramaBgLoad` de
        // `DIO_PARTS`), la liste des dioramas pose ensuite celui de sa ligne.
        if slot < 5
            && let Some(Some(back)) = garage
                .parts
                .dioramas
                .lines
                .iter()
                .position(|l| l.file == PARTS_DIORAMA)
                .and_then(|k| dio.backs.get(k))
        {
            back.place_back(&mut top.bg, &mut top.palette[..0x200]);
        }
        art.cus.place(&mut bottom.bg, &mut bottom.bg_ext);
        let palettes = art.tab_palettes(garage, slot);
        art.cus.tab_bar(
            garage.list.tab_count,
            garage.list.tab,
            &palettes,
            &mut bottom.bg,
        );
        art.obj.place(
            &mut bottom.obj,
            &mut bottom.palette[0x200..0x400],
            &mut bottom.obj_ext,
        );
        // `GarageInfoPanelShow(1, catégorie, …)` : la plaque des jambes pour l'écran 13 (la
        // liste des dioramas), et sa variante de palette, 1 (`GarageInfoQueuePaletteVariant`) ;
        // les listes de Customize, 0.
        let category = PANEL_CATEGORY.get(slot).copied().unwrap_or(2);
        let variant = usize::from(slot == 5);
        art.panel
            .place_panel(&mut top.bg, &mut top.palette, category, variant);
        art.info
            .place(&mut top.obj, &mut top.palette, &mut top.obj_ext);
        let mut panel = GaragePanel::new();
        panel.open(slot);
        if slot == 5 {
            let name = garage
                .list
                .line(&garage.parts.dioramas)
                .and_then(|k| dio.names.get(k))
                .map_or("", String::as_str);
            panel.show_name(name, &mut top.obj, &art.font);
        } else {
            let catalog = &garage.parts.catalogs[slot];
            panel.show(&garage.list, catalog, &art.texts, &mut top.obj, &art.font);
        }
        Self {
            top,
            bottom,
            sprites: ListSprites::new(),
            panel,
            opened: true,
            dio: slot == 5,
            effects: garage.effects,
            dio_bg: None,
            bg1_scroll: 0,
        }
    }

    /// Une liste nue ([`ListSprites::plain`], la borne). Elle s'ouvre au début d'un tour (dans
    /// le rappel du fondu) : son panneau avance dès ce tour-là `[CRA][CONFIRMÉ EXP-073 : les
    /// jauges des captures de free_custom]`.
    pub fn make_plain(&mut self) {
        self.sprites.plain = true;
        self.opened = false;
    }

    /// Le retour de l'établi (`HubSceneOpenScreenFresh`) : la pièce de la ligne remontrée, sa
    /// description retapée depuis le début.
    pub fn reopen_panel(&mut self, art: &ListArt, garage: &Garage) {
        let slot = garage.list.slot;
        // Les jauges repartent de zéro.
        self.panel.panel.clear_gauges();
        if slot < 5 {
            self.panel.show(
                &garage.list,
                &garage.parts.catalogs[slot],
                &art.texts,
                &mut self.top.obj,
                &art.font,
            );
        }
        self.opened = true;
    }

    /// Un tour de la liste (après `Garage::tour`) : le panneau (la pièce de la ligne essayée),
    /// les sprites, les textes du moteur B (dans `text`, le calque du texte du moteur B), l'OAM.
    pub fn after_tour(
        &mut self,
        art: &ListArt,
        dio: &crate::garage_dio_screens::DioArt,
        garage: &Garage,
        events: &[ListEvent],
        text: &mut crate::text_layer::TextLayer,
        frames: i32,
    ) {
        let slot = garage.list.slot;
        let row = events.contains(&ListEvent::Row);
        self.effects = garage.effects;
        if slot == 5 {
            // La maquette de la ligne : son fond posé par sa tâche (`PartViewJobDioramaBg`),
            // qui défile avec la rotation de la maquette.
            let bg = garage.view.model.bg;
            if bg.is_some() && bg != self.dio_bg {
                self.dio_bg = bg;
                if let Some(Some(back)) = bg.and_then(|k| dio.backs.get(k)) {
                    back.place_back(&mut self.top.bg, &mut self.top.palette[..0x200]);
                }
            }
            self.bg1_scroll = garage.view.bg1_scroll;
            if row {
                let name = garage
                    .list
                    .line(&garage.parts.dioramas)
                    .and_then(|k| dio.names.get(k))
                    .map_or("", String::as_str);
                self.panel.show_name(name, &mut self.top.obj, &art.font);
            }
        } else if row {
            self.panel.show(
                &garage.list,
                &garage.parts.catalogs[slot],
                &art.texts,
                &mut self.top.obj,
                &art.font,
            );
        }
        let shown = std::mem::take(&mut self.opened) || row;
        self.panel.frame(
            !shown,
            &art.info,
            &mut self.top.oam,
            &mut self.top.obj,
            &art.font,
        );
        self.sprites.update(&art.obj, frames);
        self.sprites.no_polish = !garage.can_polish();
        self.sprites
            .apply(&art.obj, events, &garage.list, &art.rows(garage));
        let tab = events.iter().any(|e| matches!(e, ListEvent::Tab(_)));
        if tab {
            let palettes = art.tab_palettes(garage, slot);
            art.cus.tab_bar(
                garage.list.tab_count,
                garage.list.tab,
                &palettes,
                &mut self.bottom.bg,
            );
        }
        if (tab || events.contains(&ListEvent::Show)) && slot == 5 {
            write_diorama_texts(
                text,
                &mut self.bottom.obj,
                &art.font,
                &garage.list,
                &garage.parts,
                &dio.names,
                &art.texts.unknown,
            );
        } else if tab || events.contains(&ListEvent::Show) {
            write_list_texts(
                text,
                &mut self.bottom.obj,
                &art.font,
                &art.texts,
                &garage.list,
                &garage.parts.catalogs[slot],
            );
        }
        self.bottom.oam.begin(0, 0x30);
        self.sprites.draw(&art.obj, &mut self.bottom.oam, frames);
        self.bottom.oam.finish();
        text.build_oam(&mut self.bottom.oam);
    }

    /// L'écran du haut (moteur A, RGBA 256 × 192), la vitrine 3D `scene3d` sur BG0.
    pub fn top_image(
        &self,
        brightness: i32,
        scene3d: &crate::hd::Painted,
    ) -> (Vec<u8>, crate::hd::Recipe) {
        top_image_of(&self.top, self.top_look(), brightness, scene3d)
    }

    /// Ce qui règle les registres du haut : la liste des dioramas (vrai) et le défilement de
    /// BG1. Gardé par la première image d'un tour (la 2D d'avant).
    pub fn top_look(&self) -> (bool, u16) {
        (self.dio, self.bg1_scroll)
    }

    /// L'écran du bas (moteur B, RGBA 256 × 192).
    pub fn bottom_image(&self, brightness: i32) -> Vec<u8> {
        use crate::garage_scene::registers::TOP_BGCNT;
        let (dispcnt, affine) =
            crate::garage_data_screens::moving(&self.effects, list_registers::BOTTOM_DISPCNT);
        self.bottom.image_moving(
            hadron_raster::engine2d::Unit::B,
            (dispcnt, TOP_BGCNT, list_registers::BLD),
            ([0; 4], affine),
            brightness,
            None,
        )
    }
}

/// Le socle de la vitrine des listes de pièces (`MenuModelLoadPartsDiorama`) : sa maquette et son
/// fond `[CRA][code lu ; CONFIRMÉ EXP-067 G7]` (la fiche `DIO00_2` du développeur nomme les mêmes :
/// G2 ne pouvait pas les distinguer du diorama porté).
pub const PARTS_DIORAMA: &str = "DIO_PARTS";

/// Les fiches du Robo pour les lignes `lines` du catalogue : chaque pièce possédée sous son nom,
/// une pièce « ??? » sous celui du modèle de remplacement du genre (`SP_05`, `gun999`…).
pub fn shown_names(parts: &hadron_sim::garage::Parts, lines: [usize; 5]) -> [String; 5] {
    std::array::from_fn(|k| {
        let line = &parts.catalogs[k].lines[lines[k]];
        if line.flags & 2 != 0 {
            line.file.clone()
        } else {
            hadron_assets::PLACEHOLDERS[k].to_owned()
        }
    })
}

/// La 3D du Garage (moteur A) : la vitrine pendant une liste (`PartViewLook::load_garage`, le
/// Robo des lignes montrées, sali à leur rang), le Robo immobile du menu sinon
/// (`ShownRobo::load_garage`, l'équipement), chacun chargé à sa première vue puis gardé.
pub struct ShowcasePainter {
    diorama: String,
    pose: Vec<u8>,
    looks: std::collections::HashMap<
        ([usize; 5], hadron_assets::DirtLevels, bool),
        crate::part_view::PartViewLook,
    >,
    menu: std::collections::HashMap<
        ([usize; 5], hadron_assets::DirtLevels),
        crate::garage_robo::ShownRobo,
    >,
    renderer: hadron_raster::render::Renderer,
    /// L'établi ouvert (*Polish Robo*, EXP-067 G5).
    polish: Option<crate::garage_polish_view::PolishView>,
    /// La caméra laissée par l'établi refermé vers une liste, jusqu'à la tâche du cadrage.
    polish_cam: Option<hadron_sim::part_view::MenuCamera>,
    /// *Diorama* (EXP-067 G6) : le Robo du Garage suivi dès l'entrée, l'image du dernier tour.
    dio: Option<crate::garage_dio_view::DioView>,
    /// Les pièces portées (lignes) pour lesquelles le Robo de *Diorama* a été chargé.
    dio_worn: Option<([usize; 5], hadron_assets::DirtLevels)>,
    dio_frame: Option<crate::garage_dio_view::DioFrame>,
    /// La réserve des numéros de polygone du Garage, suivie dessin après dessin.
    ids: crate::poly_ids::PolyIdPool,
    /// Garder la liste des polygones du dernier dessin (les juges de la puce).
    pub keep_list: bool,
    pub last_list: Option<crate::software::DrawList>,
    /// Les pages *Enemy* (modes 3 et 4, EXP-070) : le Robo montré et sa caméra.
    view_only: Option<Box<ViewOnly>>,
    /// Le Robo non habillé ([`ShowcasePainter::set_plain`]).
    plain: bool,
}

/// Ce que la fiche de l'adversaire dit du Robo montré (`perform/commander`) : le mouvement de
/// sa pose (`+0x70`), la hauteur ajoutée à la caméra (`+0x94`), le facteur d'échelle (`+0x98`),
/// le nom de sa caméra (`+0x80`, vide : `CAM_TEST`) `[CRA][code lu : GarageViewOnlyCamSetup,
/// GarageViewOnlyRoboSetPose]`. La hauteur et l'échelle ne règlent que `CAM_TEST`, la caméra
/// commune : une caméra nommée est prise telle quelle, dans le repère du diorama.
#[derive(Clone, Debug)]
pub struct ViewOnlySheet {
    /// Le diorama de l'adversaire (`+0x60`).
    pub diorama: String,
    pub motion: String,
    pub height: i32,
    pub scale: i32,
    pub camera: String,
    /// La fiche nomme sa caméra.
    pub own_camera: bool,
}

impl ViewOnlySheet {
    /// Lue dans `perform/commander/<commander>.bin`.
    pub fn read(rom: &hadron_rom::Rom, commander: &str) -> anyhow::Result<Self> {
        let sheet = hadron_assets::plain_file(rom, &format!("perform/commander/{commander}.bin"))?;
        let text = |at: usize| -> String {
            sheet[at..at + 0x10]
                .iter()
                .take_while(|&&b| b != 0)
                .map(|&b| b as char)
                .collect()
        };
        let word = |at: usize| i32::from_le_bytes(sheet[at..at + 4].try_into().expect("mot"));
        let camera = text(0x80);
        Ok(Self {
            diorama: text(0x60),
            motion: text(0x70),
            height: word(0x94),
            scale: word(0x98),
            own_camera: !camera.is_empty(),
            camera: if camera.is_empty() {
                "CAM_TEST".to_owned()
            } else {
                camera
            },
        })
    }
}

/// La caméra des pages *Enemy* (`ViewCamCtrlSetMode(6)` : `CamModelAnimStep` à chaque tour) :
/// le trajet de son os, son horloge, l'échelle (taille du corps / 10 × le facteur de la fiche).
struct ViewOnly {
    sheet: ViewOnlySheet,
    path: hadron_sim::camera::IntroPath,
    scale: i32,
    clock: i32,
    was_list: bool,
    /// Les mouvements lus, par nom : la pose de vue seule et celles des fiches (la fiche
    /// `body_motion_hi` du corps, cases 4 à 7), avec leur longueur (20.12).
    clips: std::collections::HashMap<String, Option<(hadron_sim::pose::Clip, i32)>>,
    /// Le Robo est dans la pose d'une fiche (pas dans celle de vue seule).
    posed: bool,
    /// Le Robo montré, dans le diorama de l'adversaire puis, pendant une fiche, dans le décor de la
    /// vitrine (`HubSceneOpenScreen` → `MenuModelLoadPartsDiorama`, comme la liste de
    /// *Customize*) `[CRA][code lu]` : chacun chargé à sa première montre.
    robos: [Option<crate::garage_robo::ShownRobo>; 2],
    /// La base du modèle de caméra (la place de `jnt_base` + la hauteur de la fiche), lue une
    /// seule fois, comme `GarageViewOnlyCamSetup` à l'entrée du menu.
    base: Option<hadron_fx::Vec3>,
}

impl ShowcasePainter {
    /// Pour le diorama porté `diorama` (la saleté se lit dans les pièces du Garage ; `_game`
    /// gardé pour les appelants).
    pub fn new(
        rom: &hadron_rom::Rom,
        _game: &hadron_formats::GameBlock,
        diorama: &str,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            diorama: diorama.to_owned(),
            pose: hadron_assets::plain_file(rom, crate::garage_robo::POSE_FILE)?,
            looks: Default::default(),
            menu: Default::default(),
            renderer: hadron_raster::render::Renderer::new(),
            polish: None,
            polish_cam: None,
            dio: None,
            dio_worn: None,
            dio_frame: None,
            ids: Default::default(),
            keep_list: false,
            last_list: None,
            view_only: None,
            plain: false,
        })
    }

    /// Les pages *Enemy* : le Robo montré dans la pose de la fiche `sheet`, vu par sa caméra
    /// (`CamModelInit`, `GarageViewOnlyCamSetup`, `CamModelLoad`) ; `body` le corps (sa taille,
    /// `perform/body +0x24`).
    pub fn set_view_only(
        &mut self,
        rom: &hadron_rom::Rom,
        sheet: ViewOnlySheet,
        body: &str,
    ) -> anyhow::Result<()> {
        let path = hadron_assets::load_camera_path(rom, &sheet.camera)?;
        let bytes = hadron_assets::plain_file(rom, &format!("perform/body/{body}.bin"))?;
        let size = i32::from_le_bytes(bytes[0x24..0x28].try_into().expect("taille"));
        // `FX_Div(taille, 10,0)` (arrondi, pas tronqué), puis × le facteur (`+ 0x800 >> 12`).
        let tenth = hadron_fx::Fx32::from_raw(size)
            .div(hadron_fx::Fx32::from_raw(0xA000))
            .raw();
        // Une caméra nommée : échelle 1, aucun déplacement (`CamModelSetEyeTarget` avec les
        // valeurs de départ) `[CRA][code lu : GarageViewOnlyCamSetup]`.
        let scale = if sheet.own_camera {
            0x1000
        } else {
            ((i64::from(tenth) * i64::from(sheet.scale) + 0x800) >> 12) as i32
        };
        self.view_only = Some(Box::new(ViewOnly {
            sheet,
            path,
            scale,
            // Le dessin de la création de la séance (pas un tour du jeu) fait aussi son pas : il
            // montre l'image 0 du modèle chargé, le premier tour l'image 1.
            clock: -0x1000,
            was_list: false,
            clips: std::collections::HashMap::new(),
            posed: false,
            robos: [None, None],
            base: None,
        }));
        Ok(())
    }

    /// Le Robo non habillé de la borne (`HubScene` en mode 8, comme Battle Data : les textures
    /// de chaque modèle, sans archive de salissure) `[CRA][code lu : HubSceneOpenScreen ;
    /// CONFIRMÉ EXP-073 : captures de free_custom]`, ou le Robo habillé du Garage.
    pub fn set_plain(&mut self, plain: bool) {
        if self.plain != plain {
            self.plain = plain;
            self.looks.clear();
        }
    }

    /// Le Robo des lignes `lines`, pour la vitrine.
    fn look(
        &mut self,
        rom: &hadron_rom::Rom,
        parts: &hadron_sim::garage::Parts,
        lines: [usize; 5],
        list: bool,
    ) -> anyhow::Result<&crate::part_view::PartViewLook> {
        let dirt = crate::garage_scene::parts_dirt(parts, lines);
        if !self.looks.contains_key(&(lines, dirt, list)) {
            let names = shown_names(parts, lines);
            // (Un Robo non habillé : aucune pièce ne lit son archive de salissure.)
            let dummy = std::array::from_fn(|k| {
                self.plain || parts.catalogs[k].lines[lines[k]].flags & 2 == 0
            });
            let look = crate::part_view::PartViewLook::load_garage(
                rom,
                [&names[0], &names[1], &names[2], &names[3], &names[4]],
                &dirt,
                dummy,
                // Une liste : le socle de la vitrine (`HubSceneOpenScreen` →
                // `MenuModelLoadPartsDiorama`) ; le menu : le diorama porté.
                if list { PARTS_DIORAMA } else { &self.diorama },
            )?;
            self.looks.insert((lines, dirt, list), look);
        }
        Ok(&self.looks[&(lines, dirt, list)])
    }

    /// Les points visés du cadrage du gun, de la bombe et du pod sur le Robo porté, à chaque
    /// image de la pose de chaque genre (`PartViewLook::joint_targets`), pour `Parts::aims`.
    pub fn aims(
        &mut self,
        rom: &hadron_rom::Rom,
        parts: &hadron_sim::garage::Parts,
    ) -> anyhow::Result<[Vec<[i32; 3]>; 3]> {
        use hadron_sim::part_view::Part;
        let look = self.look(rom, parts, parts.equipped, false)?;
        let mut aims: [Vec<[i32; 3]>; 3] = Default::default();
        for (k, part) in [Part::Gun, Part::Bomb, Part::Pod].into_iter().enumerate() {
            aims[k] = look
                .joint_targets(part, part.pose())
                .ok_or_else(|| anyhow::anyhow!("os visé de {part:?} absent"))?;
        }
        Ok(aims)
    }

    /// Le chercheur du rayon de l'établi pour le tour qui vient, s'il est ouvert.
    pub fn polish_picker(
        &mut self,
        frames: i32,
    ) -> Option<crate::garage_polish_view::RayPicker<'_>> {
        self.polish.as_mut().map(|v| v.picker(frames))
    }

    /// Après chaque tour : l'établi ouvert (sa vue 3D sur les pièces de `polish_lines`), suivi
    /// (la caméra, la saleté) ou refermé.
    pub fn polish_tour(
        &mut self,
        rom: &hadron_rom::Rom,
        garage: &Garage,
        frames: i32,
    ) -> anyhow::Result<()> {
        self.dio_tour(rom, garage)?;
        let Some(polish) = &garage.polish else {
            // `GarageCusPolishOpen` confie à l'établi la caméra des menus (`camera.current`) ;
            // `GarageListReopenAfterPolish` ne la touche pas (mode 3) : la vitrine rouverte la
            // garde, sa transition avançant (`ViewCamCtrlUpdate`), jusqu'à la tâche du cadrage
            // qui la remet par défaut (bit 4) `[CRA][code lu]`.
            if let Some(view) = self.polish.take().filter(|_| garage.in_list) {
                self.polish_cam = Some(view.camera.cam);
            }
            if garage.view.bits & 4 != 0 || !garage.in_list {
                self.polish_cam = None;
            }
            if let Some(cam) = self.polish_cam.as_mut() {
                cam.step(frames);
            }
            return Ok(());
        };
        if self.polish.is_none() {
            let n: [String; 5] = std::array::from_fn(|k| {
                garage.parts.catalogs[k].lines[garage.polish_lines[k]]
                    .file
                    .clone()
            });
            let loadout = hadron_assets::Loadout {
                body: n[0].clone(),
                gun: n[1].clone(),
                bomb: n[2].clone(),
                pod: n[3].clone(),
                legs: n[4].clone(),
            };
            self.polish = Some(crate::garage_polish_view::PolishView::open(
                rom,
                &loadout,
                polish,
                Some(&self.diorama),
            )?);
        }
        if let Some(view) = self.polish.as_mut() {
            view.after_tour(rom, polish, frames)?;
        }
        Ok(())
    }

    /// Le rayon du stylet de *POSE* (le Robo du dernier dessin).
    pub fn dio_picker(
        &mut self,
        rom: &hadron_rom::Rom,
        garage: &Garage,
    ) -> crate::garage_dio_view::DioPicker<'_> {
        match self.dio.as_mut() {
            Some(v) => v.picker(rom, garage),
            None => crate::garage_dio_view::DioPicker(None),
        }
    }

    /// Les repères de la maquette (`nul_pos1` à 3) au dessin de ce tour.
    pub fn nul_positions(
        &mut self,
        rom: &hadron_rom::Rom,
        garage: &Garage,
    ) -> anyhow::Result<[[i32; 3]; 3]> {
        match self.dio.as_mut() {
            Some(v) => v.nul_positions(rom, garage),
            None => Ok([[0; 3]; 3]),
        }
    }

    /// La réserve des numéros de polygone vidée (un Garage qui s'ouvre).
    pub fn reset_ids(&mut self) {
        self.ids = Default::default();
    }

    /// *Diorama* : le Robo du Garage suivi à chaque tour depuis l'entrée (ses pièces animées
    /// dans leur sens rangé, la lueur, les pièces de base), l'image de la 3D de *Diorama* si
    /// elle est montrée.
    fn dio_tour(&mut self, rom: &hadron_rom::Rom, garage: &Garage) -> anyhow::Result<()> {
        // Rechargé quand les pièces portées changent (*Customize*, *Random Select*, un tiroir) ou
        // leur saleté (l'établi) : le jeu recharge alors le Robo du Garage `[CRA][CONFIRMÉ EXP-067
        // G7]`.
        let lines = garage.parts.equipped;
        let dirt = crate::garage_scene::parts_dirt(&garage.parts, lines);
        if self.dio_worn != Some((lines, dirt)) {
            self.dio_worn = Some((lines, dirt));
            let n = shown_names(&garage.parts, lines);
            let loadout = hadron_assets::Loadout {
                body: n[0].clone(),
                gun: n[1].clone(),
                bomb: n[2].clone(),
                pod: n[3].clone(),
                legs: n[4].clone(),
            };
            let dirs = garage.dio_dirs.unwrap_or_default();
            self.dio = Some(crate::garage_dio_view::DioView::new(
                rom,
                &loadout,
                &dirt,
                &self.diorama,
                dirs,
            )?);
        }
        self.dio_frame = self.dio.as_mut().and_then(|v| v.tour(garage));
        Ok(())
    }

    /// L'image 3D du tour de `garage` (256 × 192) : `GarageDraw3D` dessine toujours le même
    /// Robo, avec la caméra du moment ; dans sa pose de menu (`PoseReturn`, toutes ses pièces
    /// prêtes), c'est le Robo immobile du menu ; sinon (une liste, le retour d'une liste ou
    /// *Random Select* avant `PoseReturn`), la vitrine telle qu'elle est `[CRA][CONFIRMÉ EXP-067
    /// G2 d6]`.
    /// L'établi ouvert : sa vue 3D.
    pub fn paint(
        &mut self,
        rom: &hadron_rom::Rom,
        garage: &Garage,
    ) -> anyhow::Result<crate::hd::Painted> {
        if let (Some(polish), Some(view)) = (&garage.polish, self.polish.as_mut()) {
            // L'établi monte `DIO_BRUSH` à la place du décor (le Robo garde ses numéros).
            let n = crate::garage_robo::diorama_materials(rom, "DIO_BRUSH")?;
            self.ids.mount_floor(("DIO_BRUSH", n as usize));
            return Ok(view.render(polish));
        }
        // Les pages *Enemy* (vue seule) n'ont pas de *Diorama* : leur diorama d'entrée est celui
        // de l'adversaire, que le catalogue de notre partie ne porte pas `[CRA][CONFIRMÉ
        // EXP-073 : captures de la page Enemy de cmd002]`.
        if let (None, Some(f), Some(view)) = (
            self.view_only.as_ref(),
            self.dio_frame.as_ref(),
            self.dio.as_mut(),
        ) {
            let robo = view.robo(rom, f)?;
            let (floor, parts) = robo.id_keys();
            let ids = self.ids.sync(floor, parts);
            robo.set_poly_ids(ids);
            if self.keep_list {
                self.last_list = Some(robo.draw_list());
            }
            return Ok(robo.render());
        }
        if let Some(view) = self.view_only.as_mut() {
            // `GaragePartListCloseToTop` recharge le modèle de caméra (`CamModelLoad`) : son
            // animation repart de l'image 0 ; chaque tour, `CamModelAnimStep` l'avance puis lit
            // l'os, ce tour-ci compris `[CRA][CONFIRMÉ EXP-070 : captures datées par l'échange
            // 3D]`.
            if view.was_list && !garage.in_list {
                view.clock = 0;
            }
            view.was_list = garage.in_list;
            // `ViewCamCtrlUpdate` : le modèle de caméra n'avance qu'en mode 6 (pas pendant une
            // fiche, `GaragePartListOpenKind` → mode 3).
            if !garage.in_list {
                let end = view.path.end().raw();
                view.clock = (view.clock + 0x1000).min(end);
            }
            let lines = garage.parts.equipped;
            let dirt = crate::garage_scene::parts_dirt(&garage.parts, lines);
            let (shown, floor) = if garage.in_list {
                (&mut view.robos[1], PARTS_DIORAMA)
            } else {
                (&mut view.robos[0], self.diorama.as_str())
            };
            let robo = match shown {
                Some(robo) => robo,
                None => {
                    let n = shown_names(&garage.parts, lines);
                    let loadout = hadron_assets::Loadout {
                        body: n[0].clone(),
                        gun: n[1].clone(),
                        bomb: n[2].clone(),
                        pod: n[3].clone(),
                        legs: n[4].clone(),
                    };
                    shown.insert(crate::garage_robo::ShownRobo::load_motion(
                        rom,
                        &loadout,
                        &dirt,
                        &view.sheet.motion,
                        floor,
                    )?)
                }
            };
            // Pendant une fiche, la pose de la pièce joue sur le Robo montré (`PartViewJob…Pose`,
            // l'horloge du présentoir : une image par tour) ; sinon, sa pose de vue seule
            // `[CRA][code lu : GaragePartListOpenKind ; CONFIRMÉ EXP-070 : captures]`.
            let v = &garage.view;
            // `EndDrawBody` et les autres : une pièce pas prête (sans le bit 4) n'est pas
            // dessinée ; à l'ouverture d'une fiche, les cinq le redeviennent ensemble, à la tâche
            // VRAM `[CRA][code lu ; CONFIRMÉ EXP-070 : relevé npc_jobs, captures]`.
            robo.set_robo_shown(v.states[0] & 4 != 0);
            // La maquette de l'adversaire (son diorama) animée à l'horloge du présentoir
            // (`PartView::model`), comme dans *Diorama* `[CRA][CONFIRMÉ EXP-073 : polygones de
            // la page Enemy de cmd002]`.
            // Une image en avance sur l'horloge du présentoir `[CRA][CONFIRMÉ EXP-073 : le chariot
            // de DIO00_4 (cmd006) et la mer de DIO00_6 (cmd002), captures]` ; la règle du jeu n'est
            // pas lue.
            robo.set_floor_clock(v.model.clock + 0x1000, v.model.yaw);
            // Posé sur le repère n° 1 de la maquette (`EndRoboPlaceOnMenuModel`).
            let place = robo.floor_nul_positions()[0];
            robo.set_place(place);
            // L'animation propre de la pièce d'une fiche (`PartViewJob…AnimStart`), à l'horloge
            // du présentoir, comme la liste de *Customize*.
            robo.set_part_players(std::array::from_fn(|k| crate::garage_robo::PartPlayer {
                frame: v.clocks[k + 1],
                speed: 0x1000,
                playing: v.anim_on[k + 1] || v.dummy_playing[k + 1],
            }));
            let pose = if v.anim_on[0] && v.pose > 0 {
                let body = shown_names(&garage.parts, lines)[0].clone();
                hadron_assets::body_motion_hi_names(rom, &body)?
                    .get(usize::try_from(v.pose + 3).unwrap_or(usize::MAX))
                    .cloned()
            } else {
                None
            };
            if pose.is_some() || view.posed {
                let name = pose.clone().unwrap_or_else(|| view.sheet.motion.clone());
                let clip = view.clips.entry(name.clone()).or_insert_with(|| {
                    crate::garage_robo::motion_clip(rom, robo.body_model(), &name)
                        .ok()
                        .map(|c| {
                            let length = i32::from(c.frame_count) << 12;
                            (c, length)
                        })
                });
                if let Some((clip, length)) = clip {
                    let frame = match pose {
                        Some(_) => hadron_sim::part_view::loop_frame(v.clocks[0], *length),
                        None => (*length - 0x1000).max(0),
                    };
                    robo.set_clip_frame(clip, frame);
                }
                view.posed = pose.is_some();
            }
            let own_camera = view.sheet.own_camera;
            let trans = *view.base.get_or_insert_with(|| {
                if own_camera {
                    return hadron_fx::Vec3::ZERO;
                }
                let [x, y, z] = robo.base_position();
                hadron_fx::Vec3::from_raw([x, y + view.sheet.height, z])
            });
            let (eye, target, up) =
                view.path
                    .pose_based(hadron_fx::Fx32::from_raw(view.clock), view.scale, trans);
            let mut camera = garage.view.camera;
            camera.eye = eye.raw();
            camera.target = target.raw();
            camera.up = up.raw();
            camera.lens = hadron_sim::part_view::PART_LENS;
            // Pendant une fiche (mode 3), la caméra courante des menus (`ViewCamCtrlApply`).
            let flush_p = if garage.in_list {
                crate::part_view::projection(&garage.view)
            } else {
                crate::part_view::camera_projection(&camera)
            };
            let (floor, parts) = robo.id_keys();
            let ids = self.ids.sync(floor, parts);
            robo.set_poly_ids(ids);
            if self.keep_list {
                self.last_list = Some(robo.draw_list_from(flush_p));
            }
            return Ok(robo.render_from(flush_p));
        }
        let v = &garage.view;
        let settled = v.states.iter().all(|&s| s & 4 != 0) && v.menu_pose;
        // Une liste de tiroirs (genres 6 et 7, clavier compris) garde la figurine du menu, avec
        // le tiroir de la ligne `[CRA][CONFIRMÉ EXP-067 G4 d5]`.
        let parts_list = garage.in_list && garage.list.slot < 6;
        if parts_list || !settled {
            let lines = garage.shown_lines();
            self.look(rom, &garage.parts, lines, parts_list)?;
            let dirt = crate::garage_scene::parts_dirt(&garage.parts, lines);
            let look = self
                .looks
                .get_mut(&(lines, dirt, parts_list))
                .expect("vitrine");
            let (floor, parts) = look.id_keys();
            let ids = self.ids.sync(floor, parts);
            look.set_poly_ids(ids);
            let list = match self.polish_cam {
                Some(camera) => {
                    let mut v = v.clone();
                    v.camera = camera;
                    look.draw_list(&v)
                }
                None => look.draw_list(v),
            };
            let image = look.render(&mut self.renderer, &list);
            if self.keep_list {
                self.last_list = Some(list);
            }
            return Ok(image);
        }
        let lines = garage.parts.equipped;
        let dirt = crate::garage_scene::parts_dirt(&garage.parts, lines);
        if !self.menu.contains_key(&(lines, dirt)) {
            // L'aperçu d'un tiroir charge le modèle de chaque pièce, même non possédée.
            let n = if garage.in_list {
                std::array::from_fn(|k| garage.parts.catalogs[k].lines[lines[k]].file.clone())
            } else {
                shown_names(&garage.parts, lines)
            };
            let loadout = hadron_assets::Loadout {
                body: n[0].clone(),
                gun: n[1].clone(),
                bomb: n[2].clone(),
                pod: n[3].clone(),
                legs: n[4].clone(),
            };
            let robo = crate::garage_robo::ShownRobo::load_garage(
                rom,
                &loadout,
                &dirt,
                &self.pose,
                &self.diorama,
            )?;
            self.menu.insert((lines, dirt), robo);
        }
        let flush_p = crate::part_view::projection(v);
        let robo = self.menu.get_mut(&(lines, dirt)).expect("Robo du menu");
        let (floor, parts) = robo.id_keys();
        let ids = self.ids.sync(floor, parts);
        robo.set_poly_ids(ids);
        if self.keep_list {
            self.last_list = Some(robo.draw_list_from(flush_p));
        }
        Ok(robo.render_from(flush_p))
    }
}

/// Le haut d'une liste de tiroirs (*Load / Save Garage Data*, moteur A) : la boîte
/// (`GarageBoxObj` : l'icône *LOAD* ou *SAVE*, les icônes des six fiches) et l'aperçu écrit
/// (`GarageTopDrawLoadPreview`, `…SavePreview`) `[CRA][code lu]`.
#[derive(Clone, Debug)]
pub struct DrawerTop {
    pub text: crate::text_layer::TextLayer,
}

impl DrawerTop {
    /// Le texte du moteur A comme le panneau des pièces (palette 14, dès la tuile `0x368`).
    pub fn new() -> Self {
        use crate::items_scene::bottom_text::*;
        Self {
            text: crate::text_layer::TextLayer::new(FIRST_OAM, OAM_COUNT, FIRST_TILE, TEXT_PALETTE),
        }
    }

    /// Réécrit l'aperçu : tout effacé (`TextUpperScreenResetAll`), priorité 0, l'intitulé
    /// (encre 8, en (`0x26`, 8)), puis les six fiches (corps à jambes, puis le diorama) en
    /// (`0x40`, `0x28` + 25 × n), chacune avec son encre (8, ou 5 sans le bit 2 de ses
    /// drapeaux) ; les balises développées (icônes en ligne).
    pub fn write(
        &mut self,
        obj_a: &mut [u8],
        font: &hadron_formats::Font,
        icon_art: &[u8],
        title: &str,
        lines: &[(String, u8); 6],
    ) {
        use crate::text_layer::TextBox;
        let layer = &mut self.text;
        while layer.close_last() {}
        layer.forget_icons();
        layer.priority = 0;
        let mut put =
            |layer: &mut crate::text_layer::TextLayer, (x, y): (i32, i32), ink: u8, text: &str| {
                layer.set_box(TextBox {
                    x,
                    y,
                    width: 0x90,
                    height: 0x10,
                });
                layer.open_next(obj_a);
                layer.print(obj_a, font, icon_art, ink, text);
            };
        put(layer, (0x26, 8), 8, title);
        for (n, (text, ink)) in lines.iter().enumerate() {
            put(layer, (0x40, 0x28 + 25 * n as i32), *ink, text);
        }
    }

    /// `GarageBoxObjDraw` : l'icône du genre (cellule 7 *LOAD*, 6 *SAVE*) en (16, 16), puis
    /// les icônes des six fiches (cellules 0 à 5) en (40, 48 + 25 × n) ; tuiles en `0xE000`
    /// (unité `0x1C0`).
    pub fn draw_sprites(art: &hadron_assets::GarageBoxArt, kind: u8, oam: &mut Oam) {
        let place = |oam: &mut Oam, cell: usize, (x, y): (i32, i32)| {
            let Some(cell) = art.obj_cells.cells.get(cell) else {
                return;
            };
            let mut moved: Cell = cell.clone();
            for obj in &mut moved.objs {
                let a2 = obj.attributes[2];
                obj.attributes[2] = (a2 & 0xFC00) | ((a2 & 0x3FF) + 0x1C0) & 0x3FF;
            }
            oam.draw_cell(&moved, x, y);
        };
        place(oam, if kind == 6 { 7 } else { 6 }, (16, 16));
        for n in 0..6 {
            place(oam, n, (40, 48 + 25 * n as i32));
        }
    }
}

impl Default for DrawerTop {
    fn default() -> Self {
        Self::new()
    }
}

/// L'écran du haut d'une liste (moteur A, RGBA 256 × 192), d'après sa mémoire et
/// [`ListScreens::top_look`].
pub fn top_image_of(
    top: &crate::garage_scene::EngineMemory,
    (dio, bg1_scroll): (bool, u16),
    brightness: i32,
    scene3d: &crate::hd::Painted,
) -> (Vec<u8>, crate::hd::Recipe) {
    use crate::garage_scene::registers::BOTTOM_BGCNT;
    // La liste des dioramas : ni la boîte (BG3), BG1 qui défile `[CRA][relevé EXP-067 G6
    // d4b : registres]`.
    if dio {
        return top.image_with_shot(
            hadron_raster::engine2d::Unit::A,
            hadron_raster::engine2d::Registers {
                dispcnt: list_registers::TOP_DISPCNT & !0x800,
                bgcnt: BOTTOM_BGCNT,
                hofs: [0, bg1_scroll, 0, 0],
                affine: [hadron_raster::engine2d::Affine {
                    pa: 0x100,
                    pb: 0,
                    pc: 0,
                    pd: 0x100,
                    x: 0,
                    y: 0,
                }; 2],
                bldcnt: list_registers::BLD.0,
                bldalpha: list_registers::BLD.1,
                ..Default::default()
            },
            brightness,
            Some(scene3d),
        );
    }
    top.image_shot(
        hadron_raster::engine2d::Unit::A,
        (
            list_registers::TOP_DISPCNT,
            BOTTOM_BGCNT,
            list_registers::BLD,
        ),
        brightness,
        Some(scene3d),
    )
}
