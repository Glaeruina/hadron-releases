//! Les sprites des écrans de *Diorama* (EXP-067, Garage, G6 partie d2) : les groupes de l'objet
//! de la pose (`+0x7268`, `garage/pose/obj.lz`), leurs glissements et leurs cellules ; fiche
//! `docs/re/systems/garage-diorama.md` (table des sprites).
//!
//! Image : des panneaux qui entrent par les bords de l'écran du bas quand on ouvre un mode, et
//! en ressortent quand on le quitte ou qu'on cache les icônes.

use super::top::{Sprite, Step};

/// Les bits d'effet (`SpriteObjStartEffect`).
const SHOWN: u32 = 4;
const EFFECT: u32 = 8;
pub const IN: u32 = 0x400;
pub const OUT: u32 = 0x800;

const fn p(x: i32, y: i32) -> (i32, i32) {
    (x << 12, y << 12)
}

/// Les glissements (repos, montré), main droite puis main gauche (tables `0x02115B80` à
/// `0x02115C5F`).
pub mod slides {
    use super::p;
    pub const BUTTONS: [[(i32, i32); 2]; 2] = [[p(-16, 8), p(16, 32)], [p(272, 8), p(240, 32)]];
    pub const SIDE_TAB: [[(i32, i32); 2]; 2] =
        [[p(-16, 117), p(16, 112)], [p(272, 117), p(240, 112)]];
    pub const ARROW: [[(i32, i32); 2]; 2] = [[p(-16, 200), p(16, 176)], [p(272, 200), p(240, 176)]];
    pub const PANEL: [[(i32, i32); 2]; 2] = [[p(256, 208), p(216, 176)], [p(0, 208), p(40, 176)]];
    pub const LABEL: [[(i32, i32); 2]; 2] = [[p(264, -16), p(224, 16)], [p(-8, -16), p(32, 16)]];
    pub const GAUGE: [[(i32, i32); 2]; 2] = [[p(272, 96), p(240, 96)], [p(-16, 96), p(16, 96)]];
    pub const HEADER_TAB: [(i32, i32); 2] = [p(-16, 20), p(16, 20)];
    pub const CAPTION: [(i32, i32); 2] = [p(296, 48), p(208, 48)];
}

/// Un pas d'une pulsation (comme `Sprite::pulse_step`) : lancée, elle démarre à ce pas ; sinon
/// son temps avance des images du tour, jusqu'à 10.
fn pulse_step(pulse: &mut Option<Option<i32>>, frames: i32) {
    *pulse = match *pulse {
        Some(None) => Some(Some(0)),
        Some(Some(t)) if t + frames >= super::top::PULSE_FRAMES => None,
        Some(Some(t)) => Some(Some(t + frames)),
        None => None,
    };
}

/// Un sprite qui glisse entre deux places.
fn effect(s: &mut Sprite, e: u32) {
    s.flags = e | SHOWN | EFFECT;
    s.tween = Default::default();
    s.pulse = None;
}

fn at(rest: (i32, i32), cell: i32) -> Sprite {
    Sprite {
        pos: rest,
        cell,
        ..Default::default()
    }
}

/// Les groupes de sprites de l'objet de la pose, sauf la flèche de sortie (tenue par
/// [`super::diorama::Diorama`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DioSprites {
    pub left_hand: bool,
    /// Le haut : l'onglet d'en-tête (cellule 0 *Pose Robo*, 1 *Camera*), la légende.
    pub header_tab: Sprite,
    pub caption: Sprite,
    /// Le bas : les boutons et leur curseur (montré, cellule du mode, décalage y).
    pub buttons: Sprite,
    pub cursor_shown: bool,
    pub cursor_cell: i32,
    pub cursor_dy: i32,
    /// Le bouton de la pose spéciale : cellule 1, ou 0 pendant la transformation.
    pub side_tab: Sprite,
    /// Le corps a une pose spéciale : le bouton `side_tab` est dessiné.
    pub special: bool,
    pub panel: Sprite,
    pub slots_shown: bool,
    pub label: Sprite,
    pub badge_shown: bool,
    pub gauge: Sprite,
    pub gauge_cursor_shown: bool,
    pub parts: [Sprite; 4],
    pub marks_shown: bool,
    /// Les boutons de la question (`+0x2470`, `0x02110148`) : *No* (84, 128) puis *Yes*
    /// (170, 128).
    pub choices: [Sprite; 2],
    /// Les pulsations (`SpriteObjStartEffect(0x80000)`, 10 tours ; lancée : `Some(None)`) des
    /// sprites sans glissement : le curseur des boutons (cas 3 à 5), l'interrupteur *DIORAMA*
    /// (cas 8), le curseur de la jauge saisie, les trois points, les marques de *PARTS*.
    pub cursor_pulse: Option<Option<i32>>,
    pub badge_pulse: Option<Option<i32>>,
    pub gauge_pulse: Option<Option<i32>>,
    pub slot_pulse: [Option<Option<i32>>; 3],
    pub mark_pulse: [Option<Option<i32>>; 4],
    /// Leur séquence d'animation (`SpriteObjSetAnimSequence`) et le nombre de fois qu'elle a
    /// été posée : chaque pose relance l'animation à sa première page.
    pub choice_anim: [(i32, u32); 2],
}

impl DioSprites {
    pub fn new(left_hand: bool) -> Self {
        let h = usize::from(left_hand);
        Self {
            left_hand,
            header_tab: at(slides::HEADER_TAB[0], 0),
            caption: at(slides::CAPTION[0], 0x12),
            buttons: at(slides::BUTTONS[h][0], 0),
            cursor_shown: false,
            cursor_cell: 1,
            cursor_dy: 0,
            side_tab: at(slides::SIDE_TAB[h][0], 1),
            special: false,
            panel: at(slides::PANEL[h][0], 2),
            slots_shown: false,
            label: at(slides::LABEL[h][0], 9),
            badge_shown: false,
            gauge: at(slides::GAUGE[h][0], 0xD),
            gauge_cursor_shown: false,
            // `0x0210FF1C` : x = 64 + 56 k (main gauche 24 + 56 k), repos y 208, cellules 3 à 6.
            parts: std::array::from_fn(|k| {
                let x = if left_hand { 0x18 } else { 0x40 } + 0x38 * k as i32;
                at(p(x, 208), 3 + k as i32)
            }),
            marks_shown: false,
            choices: [at(p(84, 128), 0), at(p(170, 128), 0)],
            cursor_pulse: None,
            badge_pulse: None,
            gauge_pulse: None,
            slot_pulse: [None; 3],
            mark_pulse: [None; 4],
            choice_anim: [(0, 0); 2],
        }
    }

    /// Les places des sprites posés sur un autre, dessinées et touchées (`+0x18` de chacun) : le
    /// point `k` de *TURN* sur le panneau, l'interrupteur sur l'étiquette *DIORAMA*, le curseur
    /// sur la jauge (plus haut avec la hauteur `height` du Robo), la marque `k` de *PARTS*.
    pub fn slot_at(&self, k: usize) -> (i32, i32) {
        let (x, y) = self.panel.pos;
        (x + ((24 * k as i32 - 24) << 12), y + (4 << 12))
    }

    pub fn badge_at(&self) -> (i32, i32) {
        (self.label.pos.0 + (20 << 12), self.label.pos.1 - (4 << 12))
    }

    pub fn gauge_cursor_at(&self, height: i32) -> (i32, i32) {
        let up = hadron_fx::Fx32::from_raw(height * 0x30)
            .div(hadron_fx::Fx32::from_raw(0x14000))
            .raw();
        (self.gauge.pos.0, self.gauge.pos.1 - up)
    }

    pub fn mark_at(&self, k: usize) -> (i32, i32) {
        (self.parts[k].pos.0, self.parts[k].pos.1 + (4 << 12))
    }

    /// Lance l'entrée (`IN`) ou la sortie (`OUT`) d'un groupe.
    pub fn slide(s: &mut Sprite, e: u32) {
        effect(s, e);
    }

    /// `GaragePoseObjUpdate` : un pas des glissements.
    pub fn step(&mut self, frames: i32) {
        let h = usize::from(self.left_hand);
        let go = |s: &mut Sprite, [rest, shown]: [(i32, i32); 2]| {
            let _: Step = s.slide(rest, shown, frames);
        };
        go(&mut self.header_tab, slides::HEADER_TAB);
        go(&mut self.caption, slides::CAPTION);
        go(&mut self.buttons, slides::BUTTONS[h]);
        go(&mut self.side_tab, slides::SIDE_TAB[h]);
        self.side_tab.pulse_step(frames);
        go(&mut self.panel, slides::PANEL[h]);
        go(&mut self.label, slides::LABEL[h]);
        go(&mut self.gauge, slides::GAUGE[h]);
        // `GaragePoseChoiceUpdate` : la pulsation d'un bouton répondu ; les autres pulsations.
        for s in &mut self.choices {
            s.pulse_step(frames);
        }
        for pulse in [
            &mut self.cursor_pulse,
            &mut self.badge_pulse,
            &mut self.gauge_pulse,
        ]
        .into_iter()
        .chain(&mut self.slot_pulse)
        .chain(&mut self.mark_pulse)
        {
            pulse_step(pulse, frames);
        }
        for s in &mut self.parts {
            let x = s.tween.from.0.max(s.pos.0);
            let x = if s.tween.active { s.tween.from.0 } else { x };
            go(s, [(x, 208 << 12), (x, 176 << 12)]);
        }
    }

    /// *DIORAMA* en *TURN* (`GarageDioEvent(8)`) : le panneau et la jauge entrent si le
    /// diorama est montré, sortent sinon.
    pub fn diorama_mode(&mut self, shown: bool) {
        let e = if shown { IN } else { OUT };
        effect(&mut self.panel, e);
        effect(&mut self.gauge, e);
    }

    /// Le mode (`GarageDioEvent(3 à 5)` : `0x02110C40`) : le curseur sur le bouton, le panneau
    /// *POSITION* et la jauge en *TURN* (si le diorama est montré), les boutons de *PARTS*.
    pub fn mode(&mut self, state: i32, diorama_shown: bool) {
        self.cursor_pulse = Some(None);
        let k = state - 2;
        self.cursor_cell = 1 + k;
        self.cursor_dy = (k * 0x20 - 0x10) << 12;
        let turn = state == 3;
        if turn {
            self.slots_shown = true;
            self.gauge_cursor_shown = true;
        }
        let panels = if turn && diorama_shown { IN } else { OUT };
        effect(&mut self.panel, panels);
        effect(&mut self.gauge, panels);
        let parts = if state == 4 { IN } else { OUT };
        for s in &mut self.parts {
            effect(s, parts);
        }
        self.marks_shown = state == 4;
    }

    /// La séquence `seq` posée sur le bouton `k` (0 *No*, 1 *Yes*), base 0 ou 3 (`+0x30`).
    fn choice_seq(&mut self, k: usize, plus: i32) {
        let (_, n) = self.choice_anim[k];
        self.choice_anim[k] = (3 * k as i32 + plus, n.wrapping_add(1));
    }

    /// `GaragePoseChoiceShow` : les boutons montrés (leur séquence de base relancée) ou cachés.
    pub fn choice_show(&mut self, show: bool) {
        for k in 0..2 {
            let s = &mut self.choices[k];
            s.flags = if show { SHOWN } else { 0 };
            s.pulse = None;
            if show {
                self.choice_seq(k, 0);
            }
        }
    }

    /// `GaragePoseChoiceSetHighlight` (`0xB` *Yes*, `10` *No*) : le bouton choisi en séquence
    /// de base + 1, l'autre en séquence de base.
    pub fn choice_highlight(&mut self, yes: bool) {
        self.choice_seq(0, i32::from(!yes));
        self.choice_seq(1, i32::from(yes));
    }

    /// La réponse (`GarageDioEvent(0xB ou 0xC)`) : le choix éclairé, puis le bouton répondu
    /// pulse (`SpriteObjStartEffect(0x80000)`, qui rend 2 : séquence de base + 2).
    pub fn choice_answer(&mut self, yes: bool) {
        self.choice_highlight(yes);
        let k = usize::from(yes);
        effect(&mut self.choices[k], 0x80000);
        self.choices[k].pulse = Some(None);
        self.choice_seq(k, 2);
    }
}
