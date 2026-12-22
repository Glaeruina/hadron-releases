//! Les écrans de *Diorama* dessinés (EXP-067, Garage, G6 partie d) : l'OAM des sprites de
//! l'objet de la pose (`GaragePoseObjDraw`).
//!
//! Image : la logique dit où chaque panneau en est de son glissement et quelle cellule il
//! montre ; ici on les pose dans l'OAM, dans l'ordre du jeu.

use hadron_assets::{PoseObjArt, SpriteBank};
use hadron_sim::garage::diorama::Diorama;
use hadron_sim::garage::top::Sprite;

use hadron_formats::Font;

use crate::cell_anim::CellAnimation;
use crate::garage_list::{clear_list_texts, write_message_box};
use crate::hud2d::Oam;
use crate::text_layer::TextLayer;

/// Les étiquettes de l'aide du haut, dans l'ordre du dessin (`+0x4F8` à `+0xD40`) : les pages
/// qui les montrent, la cellule et la place main droite puis main gauche (créateurs
/// `0x02111748` à `0x0211108C`, `GarageDioEvent(0x12 à 0x18)`).
type Label = (&'static [u8], i32, i32, (i32, i32), (i32, i32));
const LABELS: &[Label] = &[
    (&[1, 2, 3], 2, 2, (168, 114), (40, 110)),
    (&[1, 2, 3, 4], 3, 3, (160, 70), (32, 70)),
    (&[1, 2, 3], 8, 9, (21, 80), (147, 80)),
    (&[1, 2, 3], 10, 11, (146, 164), (20, 152)),
    (&[5], 0xC, 0xD, (136, 72), (136, 72)),
    (&[6], 0xE, 0xE, (32, 88), (32, 88)),
    (&[6], 0xF, 0xF, (152, 88), (152, 88)),
    (&[7], 0x10, 0x10, (32, 88), (32, 88)),
    (&[7], 0x11, 0x11, (152, 88), (152, 88)),
    (&[4], 4, 5, (32, 56), (32, 56)),
    (&[4], 6, 7, (152, 104), (152, 104)),
];

/// La silhouette des pièces : les places (`0x02115CD8`), les palettes (`0x02115C60`) et l'os
/// de chaque case (`0x02115C9C`, −1 pour le torse, jamais allumé).
const GRID_AT: [(i32, i32); 15] = [
    (64, 79),
    (64, 95),
    (64, 116),
    (45, 95),
    (83, 95),
    (40, 113),
    (88, 113),
    (42, 129),
    (86, 129),
    (54, 128),
    (74, 128),
    (53, 156),
    (75, 156),
    (52, 172),
    (76, 172),
];
const GRID_PALETTE: [u16; 15] = [1, 1, 4, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1];
const GRID_BONE: [i32; 15] = [3, 2, -1, 8, 5, 9, 6, 10, 7, 17, 14, 18, 15, 19, 16];

/// Une banque et la place de ses tuiles (`0x02111BCC` : en unités de 128 octets).
#[derive(Clone, Copy)]
struct Bank<'a>(&'a SpriteBank, u16);

/// Une cellule d'une banque à une place fx, ses tuiles décalées de la place de la banque.
fn put(oam: &mut Oam, bank: Bank<'_>, cell: i32, pos: (i32, i32)) {
    put_pulsed(oam, bank, cell, pos, None);
}

/// [`put`], mise à l'échelle (groupe affine, sans double taille) pendant une pulsation.
fn put_pulsed(
    oam: &mut Oam,
    bank: Bank<'_>,
    cell: i32,
    pos: (i32, i32),
    pulse: Option<Option<i32>>,
) {
    if let Ok(cell) = usize::try_from(cell) {
        let sprite = Sprite {
            pos,
            pulse,
            ..Default::default()
        };
        crate::garage_scene::draw(oam, bank.0, &sprite, cell, bank.1);
    }
}

/// Un groupe montré, sa cellule (pulsée s'il pulse).
fn put_sprite(oam: &mut Oam, bank: Bank<'_>, s: &Sprite) {
    if s.shown() {
        put_pulsed(oam, bank, s.cell, s.pos, s.pulse);
    }
}

/// Ce que le dessin garde d'un tour à l'autre : l'animation des cellules des deux boutons de
/// la question (`SpriteObjAnimateAndDraw`), avec la séquence et le nombre de poses qu'elle suit.
#[derive(Clone)]
pub struct DioDraw {
    choices: [Option<((i32, u32), CellAnimation)>; 2],
    /// Le texte du bas (`TextUpperScreen…`, moteur A : OAM `0x20`, tuile `0x368`, palette 14,
    /// priorité 0, comme la boîte de l'établi), et si la question y est écrite.
    pub text: TextLayer,
    asked: bool,
    /// Le texte du haut (le calque du menu, moteur B) et la page d'aide qu'il montre.
    pub top_text: TextLayer,
    page: u8,
}

impl Default for DioDraw {
    fn default() -> Self {
        let mut text = TextLayer::new(0x20, 0x60, 0x368, 14);
        text.priority = 0;
        Self {
            choices: Default::default(),
            text,
            asked: false,
            top_text: crate::garage_scene::top_text_layer(),
            page: 0,
        }
    }
}

impl DioDraw {
    /// Le texte de l'aide du haut dans la mémoire des sprites du moteur B `obj_b`, réécrit
    /// quand la page change (`GarageDioEvent(0x12 à 0x18)` : `0x0204E3A4` *Camera*,
    /// `0x0204EA6C` / `0x0204E8C4` *General*, `0x0204E76C` *Posing*, `0x0204E634` *Turn*,
    /// `0x0204E4FC` *Parts* ; `msg` : `msg_system`). Rend vrai si `obj_b` a changé.
    pub fn update_top_text(
        &mut self,
        d: &Diorama,
        obj_b: &mut [u8],
        font: &Font,
        msg: &[String],
    ) -> bool {
        use crate::garage_polish::{clear, write, write_centred};
        if d.page == self.page {
            return false;
        }
        self.page = d.page;
        let m = |n: usize| msg.get(n).map_or("", String::as_str);
        let l = &mut self.top_text;
        clear(l, obj_b);
        // Le titre et les deux onglets des pages de *Pose Robo*.
        let head = |l: &mut TextLayer, obj_b: &mut [u8], tabs: [(i32, i32); 2], third: usize| {
            write(l, obj_b, font, (48, 12, 80, 16), m(165));
            write(l, obj_b, font, (tabs[0].0, tabs[0].1, 56, 16), m(166));
            write(l, obj_b, font, (tabs[1].0, tabs[1].1, 56, 16), m(third));
        };
        match d.page {
            4 => {
                write(l, obj_b, font, (48, 12, 80, 16), m(191));
                write(l, obj_b, font, (182, 18, 72, 16), m(192));
                write_centred(l, obj_b, font, (64, 56, 64), m(196));
                write_centred(l, obj_b, font, (64, 92, 64), m(195));
                write_centred(l, obj_b, font, (64, 152, 64), m(194));
                write(l, obj_b, font, (152, 60, 96, 32), m(193));
                write_centred(l, obj_b, font, (168, 112, 80), m(172));
                write_centred(l, obj_b, font, (168, 148, 80), m(197));
                write_centred(l, obj_b, font, (168, 176, 80), m(175));
            }
            1..=3 => {
                head(
                    l,
                    obj_b,
                    [(12, 40), (72, 43)],
                    [167, 168, 190][d.page as usize - 1],
                );
                if d.left_hand {
                    write(l, obj_b, font, (32, 82, 96, 32), m(169));
                    write(l, obj_b, font, (32, 122, 96, 32), m(173));
                    write_centred(l, obj_b, font, (36, 168, 92), m(175));
                    write_centred(l, obj_b, font, (171, 80, 77), m(170));
                    write_centred(l, obj_b, font, (171, 122, 77), m(171));
                    write_centred(l, obj_b, font, (171, 164, 77), m(172));
                } else {
                    write_centred(l, obj_b, font, (45, 80, 83), m(170));
                    write_centred(l, obj_b, font, (45, 122, 83), m(171));
                    write_centred(l, obj_b, font, (45, 164, 83), m(172));
                    write(l, obj_b, font, (152, 82, 96, 32), m(169));
                    write(l, obj_b, font, (152, 130, 96, 32), m(173));
                    write_centred(l, obj_b, font, (164, 172, 84), m(175));
                }
            }
            5 => {
                head(l, obj_b, [(12, 43), (72, 40)], 167);
                for (k, y) in [64, 83, 102, 121].into_iter().enumerate() {
                    write(l, obj_b, font, (152, y, 96, 16), m(176 + k));
                }
                write_centred(l, obj_b, font, (152, 168, 96), m(174));
            }
            6 => {
                head(l, obj_b, [(12, 43), (72, 40)], 168);
                write(l, obj_b, font, (56, 80, 72, 32), m(180));
                write(l, obj_b, font, (56, 144, 72, 32), m(181));
                write(l, obj_b, font, (192, 72, 80, 32), m(182));
                write(l, obj_b, font, (192, 128, 80, 32), m(183));
            }
            7 => {
                head(l, obj_b, [(12, 43), (72, 40)], 190);
                write(l, obj_b, font, (56, 80, 72, 32), m(186));
                write(l, obj_b, font, (56, 144, 72, 32), m(188));
                write(l, obj_b, font, (176, 80, 72, 32), m(187));
                write(l, obj_b, font, (176, 144, 72, 32), m(189));
            }
            _ => {}
        }
        true
    }

    /// L'OAM du haut (le premier gestionnaire de `GaragePoseObjDraw`) : l'onglet et la légende
    /// d'en-tête, les étiquettes de la page d'aide, la silhouette des pièces.
    pub fn draw_top(&self, d: &Diorama, art: &PoseObjArt, oam: &mut Oam) {
        let sp = &d.sprites;
        // Tuiles de `obj_s_256` en `0xD000`, de `obj_s_16` en `0x15800` (par 128 octets).
        let (b0, b1) = (Bank(&art.b_256, 0x1A0), Bank(&art.b_16, 0x2B0));
        put_sprite(oam, b0, &sp.header_tab);
        put_sprite(oam, b1, &sp.caption);
        let left = d.left_hand;
        for &(pages, right_cell, left_cell, right_at, left_at) in LABELS {
            if pages.contains(&d.page) {
                let (cell, at) = if left {
                    (left_cell, left_at)
                } else {
                    (right_cell, right_at)
                };
                // `0x02111604` : l'étiquette de la page *Camera* plus haut.
                let at = if d.page == 4 && cell == 3 {
                    (160, 48)
                } else {
                    at
                };
                put(oam, b0, cell, (at.0 << 12, at.1 << 12));
            }
        }
        // `GaragePoseIconGridDraw` : 15 cases (cellules 0 à 14) ; chacune sauf la 3e prend sa
        // palette (`0x02115C60`), + 5 pour celle de l'os saisi (`0x02115C9C`).
        if d.page == 5 {
            for (k, &(x, y)) in GRID_AT.iter().enumerate() {
                let Some(cell) = art.b_16.cells.cells.get(k) else {
                    continue;
                };
                let mut moved = cell.clone();
                for obj in &mut moved.objs {
                    let a2 = obj.attributes[2];
                    let pal = if k == 2 {
                        a2 >> 12
                    } else {
                        GRID_PALETTE[k] + if d.held == GRID_BONE[k] { 5 } else { 0 }
                    };
                    obj.attributes[2] =
                        (pal << 12) | (a2 & 0xC00) | (((a2 & 0x3FF) + 0x2B0) & 0x3FF);
                }
                oam.draw_cell(&moved, x, y);
            }
        }
    }

    /// Le texte de la question dans la mémoire des sprites du moteur A `obj_a` : écrit quand
    /// ses boutons apparaissent (`GarageResetPoseMsgShow` dans l'état `0xE` : `questions.0`
    /// sur 6 lignes ; `GarageResetCameraMsgShow` dans l'état `0xF` : `questions.1` sur 4),
    /// effacé quand ils partent (`TextUpperScreenResetAll`). Rend vrai si `obj_a` a changé.
    pub fn update_text(
        &mut self,
        d: &Diorama,
        state: i32,
        obj_a: &mut [u8],
        font: &Font,
        questions: (&str, &str),
    ) -> bool {
        let asked = d.choices_shown;
        if asked == self.asked {
            return false;
        }
        self.asked = asked;
        if asked {
            let (text, lines) = if state == 14 {
                (questions.0, 6)
            } else {
                (questions.1, 4)
            };
            write_message_box(&mut self.text, obj_a, font, text, lines);
        } else {
            clear_list_texts(&mut self.text, obj_a);
        }
        true
    }

    /// L'OAM du bas ; `frames` les images du tour (les animations avancent au dessin).
    pub fn draw_bottom(&mut self, d: &Diorama, art: &PoseObjArt, oam: &mut Oam, frames: i32) {
        draw_bottom(d, art, oam, |oam| {
            // `GaragePoseChoiceDraw` : chaque bouton montré anime sa séquence, tuiles + 0x280.
            for (k, s) in d.sprites.choices.iter().enumerate() {
                let key = d.sprites.choice_anim[k];
                if self.choices[k].as_ref().is_none_or(|(at, _)| *at != key) {
                    self.choices[k] = art.a_16.sequences.get(key.0 as usize).map(|q| {
                        let mut a = CellAnimation::new(q);
                        a.start(0x1000);
                        (key, a)
                    });
                }
                if let (true, Some((_, anim))) = (s.shown(), self.choices[k].as_mut()) {
                    anim.step(frames << 12);
                    let cell = usize::from(anim.placement.cell);
                    crate::garage_scene::draw(oam, &art.a_16, s, cell, 0x280);
                }
            }
        });
    }
}

/// L'OAM du bas (le second gestionnaire de `GaragePoseObjDraw`) : le curseur des boutons, les
/// boutons, la flèche, les points, le panneau *POSITION*, l'interrupteur et l'étiquette
/// *DIORAMA*, le curseur de la jauge et la jauge, le bouton de la pose spéciale, la question
/// (`choices`), les boutons de *PARTS* et leurs marques.
fn draw_bottom(d: &Diorama, art: &PoseObjArt, oam: &mut Oam, choices: impl FnOnce(&mut Oam)) {
    let sp = &d.sprites;
    // Tuiles de `obj_m_256` en `0xE000`, de `obj_m_16` en `0x14000` (par 128 octets).
    let (b2, b3) = (Bank(&art.a_256, 0x1C0), Bank(&art.a_16, 0x280));
    // `GaragePoseTopLeftCursorDraw` : sur les boutons, décalé du mode.
    if sp.cursor_shown && sp.buttons.shown() {
        let at = (sp.buttons.pos.0, sp.buttons.pos.1 + sp.cursor_dy);
        put_pulsed(oam, b3, sp.cursor_cell, at, sp.cursor_pulse);
    }
    put_sprite(oam, b3, &sp.buttons);
    put_sprite(oam, b3, &d.arrow);
    // `GaragePoseSlotIconsDraw` : les trois points sur le panneau, cellule 7 pour le choisi.
    if sp.slots_shown {
        for k in 0..3 {
            let cell = if k as i32 == d.slot { 7 } else { 8 };
            put_pulsed(oam, b2, cell, sp.slot_at(k), sp.slot_pulse[k]);
        }
    }
    put_sprite(oam, b2, &sp.panel);
    // `GaragePoseTopRightBadgeDraw` : sur l'étiquette, décalé de (20, −4).
    if sp.badge_shown && sp.label.shown() {
        put_pulsed(
            oam,
            b2,
            10 + i32::from(d.mode),
            sp.badge_at(),
            sp.badge_pulse,
        );
    }
    put_sprite(oam, b2, &sp.label);
    // `GaragePoseGaugeCursorDraw` : sur la jauge, plus haut avec la hauteur du Robo.
    if sp.gauge_cursor_shown {
        put_pulsed(oam, b2, 0xE, sp.gauge_cursor_at(d.height), sp.gauge_pulse);
    }
    put_sprite(oam, b2, &sp.gauge);
    if sp.special {
        put_sprite(oam, b2, &sp.side_tab);
    }
    choices(oam);
    // `GaragePoseBottomButtonsDraw`, `GaragePoseButtonMarksDraw` : les boutons de *PARTS*, et
    // leurs marques 4 pixels plus bas.
    for s in &sp.parts {
        put_sprite(oam, b2, s);
    }
    if sp.marks_shown {
        // `0x0210FC98` : la marque pressée prend la cellule 7, rendue à 8 à la fin de sa
        // pulsation (`0x0210FCD8`).
        for (k, &pulse) in sp.mark_pulse.iter().enumerate() {
            let cell = if pulse.is_some() { 7 } else { 8 };
            put_pulsed(oam, b2, cell, sp.mark_at(k), pulse);
        }
    }
}
