//! Le HUD de l'écran d'avant-combat au large (13.6, maquette A1 en miroir, jauge J3) : à gauche le
//! menu du jeu dans la même disposition (la croix y garde ses gestes), la jauge de la Fusion pure en
//! tête de son cadre ; à droite le nom et la description de l'arène, qui tourne dessous
//! ([`crate::ready_scene`]).

use super::shop::Look;
use super::*;
use hadron_sim::ready::choice;

/// L'écran d'avant-combat, pour le HUD d'un tour.
#[derive(Clone, Debug)]
pub struct ReadyValues {
    /// Les boutons de la rangée, dans l'ordre : leur état (`hadron_sim::ready::choice`) et leur
    /// cellule ; *Battle* et *Quit* sont toujours là.
    pub row: Vec<(i32, ReadyWord)>,
    /// Le bouton choisi, et s'il vient d'être validé (il clignote avant le fondu).
    pub chosen: i32,
    pub pressed: bool,
    /// La jauge de la Fusion pure : sa part remplie, et si ce combat la permet.
    pub soul: Option<(f32, bool)>,
    /// L'arène : son nom, sa description jusqu'où elle est écrite.
    pub name: String,
    pub text: String,
    /// *Quit the battle?*, et si *Yes* est choisi.
    pub question: Option<(String, bool)>,
}

/// Les mots des boutons, des images de la ROM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadyWord {
    Battle,
    Garage,
    Score,
    Enemy,
    Quit,
}

impl ReadyWord {
    pub const ALL: [Self; 5] = [
        Self::Battle,
        Self::Garage,
        Self::Score,
        Self::Enemy,
        Self::Quit,
    ];

    /// La cellule du mot (`obj_top_256`).
    pub(crate) const fn cell(self) -> usize {
        match self {
            Self::Battle => 4,
            Self::Garage => 5,
            Self::Score => 7,
            Self::Enemy => 8,
            Self::Quit => 11,
        }
    }
}

pub(super) const LOOK: Look = Look {
    dark: rgb(0x060c22),
    edge: rgb(0x9fc4e4),
    soft: rgb(0x9fc4e4),
};
/// Le curseur du jeu.
const CURSOR: Color = rgb(0xf0f08c);
/// Un bouton : éteint, son bord ; allumé, son bas plus clair, son bord.
type Paints = [Color; 5];
const GREEN: Paints = [
    rgb(0x0a2a3c),
    rgb(0x3a8ad0),
    rgb(0x00806a),
    rgb(0x1a9c84),
    rgb(0x48f0c8),
];
const RED: Paints = [
    rgb(0x3c0404),
    rgb(0xa83030),
    rgb(0xa03838),
    rgb(0xc46058),
    rgb(0xffb0a0),
];
const BLUE: Paints = [
    rgb(0x100c48),
    rgb(0x5048c0),
    rgb(0x4a48a0),
    rgb(0x6c6ac8),
    rgb(0xb0b0ff),
];

/// Le cadre du menu ; celui de la description ; la place du nom.
const MENU: [f32; 4] = [6.0, 8.0, 124.0, 164.0];
const TEXT: [f32; 4] = [138.0, 128.0, 196.0, 44.0];
const NAME_X: f32 = 140.0;
const NAME_WIDTH: f32 = 162.0;

/// Les places des boutons dans le cadre du menu : sous la jauge s'il y en a une.
fn places(v: &ReadyValues) -> Vec<(i32, ReadyWord, Paints, [f32; 4])> {
    let y = MENU[1] + if v.soul.is_some() { 20.0 } else { 0.0 };
    // Les hauteurs du jeu, réduites à la place qui reste.
    let k = (MENU[1] + MENU[3] - y - 14.0) / 120.0;
    let (x, w, gap) = (MENU[0] + 6.0, MENU[2] - 12.0, 6.0);
    let n = v.row.len() as f32;
    let each = (w - gap * (n - 1.0)) / n;
    let mut out: Vec<_> = (v.row.iter().enumerate())
        .map(|(i, &(state, word))| {
            let left = x + (each + gap) * i as f32;
            (state, word, GREEN, [left, y + 7.0, each, 38.0 * k])
        })
        .collect();
    let battle = [x, y + 7.0 + 46.0 * k, w, 38.0 * k];
    out.push((choice::BATTLE, ReadyWord::Battle, RED, battle));
    let quit = [x + (w - 54.0) / 2.0, y + 7.0 + 94.0 * k, 54.0, 24.0 * k];
    out.push((choice::QUIT, ReadyWord::Quit, BLUE, quit));
    out
}

impl Painter<'_> {
    pub(super) fn ready(&mut self, v: &ReadyValues) {
        self.shop_frame(&LOOK, MENU, 5.0, false);
        if let Some((level, live)) = v.soul {
            let name = self.tr("SOULBOOST").to_owned();
            let ink = if live { rgb(0xffc860) } else { rgb(0x8a949c) };
            self.text(&name, MENU[0] + 8.0, MENU[1] + 4.5, SMALL, ink, true);
            // (1,5 pixel plus bas que le mot : le liseré de la jauge dépasse de 2,6 pixels.)
            let at = [MENU[0] + 6.0, MENU[1] + 13.5, MENU[2] - 12.0, 5.0];
            crate::map_hud::soul_blade(self.cv, at, level, live, self.t, self.light);
        }
        let places = places(v);
        // Les mots de la rangée, tous à la même échelle (« Adversaire » est long).
        let art = &self.art.ready;
        let fits = |word: ReadyWord, w: f32| ((w - 4.0) / art[word as usize].width as f32).min(1.0);
        let row = &places[..v.row.len()];
        let small = row.iter().fold(1.0, |k, p| fits(p.1, p.3[2]).min(k));
        for (state, word, paints, at) in places {
            let k = match state {
                choice::BATTLE | choice::QUIT => fits(word, at[2]),
                _ => small,
            };
            let on = state == v.chosen && v.question.is_none();
            self.ready_button((word, k), paints, at, on, on && v.pressed);
            // Le stylet de la DS au milieu du bouton du jeu : il le choisit et le valide.
            let (x, y) = hadron_sim::ready::place(v.row.len() == 3, state);
            self.hit(at, HitTarget::Tap(x, y));
        }
        self.arena_words(&v.name, Some(&v.text));
        self.fade(false, 20.0, 0.85);
        let keys: [(&[&str], &str); 3] = [
            (&["B"], "Quit"),
            (&["A"], "Confirm"),
            (&["START"], "Battle"),
        ];
        self.key_bar(&keys, &[]);
        if let Some((text, yes)) = &v.question {
            self.ready_question(text, *yes);
        }
        self.hit([-100.0, 0.0, W + 200.0, H], HitTarget::Block);
    }

    /// L'arène montrée : sa pastille, son nom, sa description (partagés avec le choix de l'arène de
    /// la borne, [`super::arenas`]).
    pub(super) fn arena_words(&mut self, name: &str, text: Option<&str>) {
        self.shop_badge(5, NAME_X, 7.0, 15.0, true);
        let k = if self.width(name, BIG) <= NAME_WIDTH {
            BIG
        } else {
            MID
        };
        let w = self.width(name, k);
        self.shop_frame(&LOOK, [NAME_X + 18.0, 7.0, w + 15.0, 15.0], 4.0, false);
        self.text(name, NAME_X + 25.0, 14.5 - 6.0 * k, k, INK, true);
        let Some(text) = text else { return };
        self.shop_frame(&LOOK, TEXT, 5.0, false);
        for (k, line) in text.lines().enumerate() {
            self.text(line, 145.0, 132.5 + 12.0 * k as f32, MID, INK, true);
        }
    }

    /// Un bouton dans les couleurs du jeu, son mot (une image de la ROM), à l'échelle `k`, au
    /// milieu ; validé, il
    /// clignote.
    fn ready_button(
        &mut self,
        (word, k): (ReadyWord, f32),
        paints: Paints,
        [x, y, w, h]: [f32; 4],
        on: bool,
        pressed: bool,
    ) {
        // Les quatre coins adoucis.
        let c = 2.0;
        let shape = [
            (x + c, y),
            (x + w - c, y),
            (x + w, y + c),
            (x + w, y + h - c),
            (x + w - c, y + h),
            (x + c, y + h),
            (x, y + h - c),
            (x, y + c),
        ];
        let [cold, cold_edge, hot, low, hot_edge] = paints;
        let light = 0.95 * self.light;
        if on {
            let stops = [(0.0, faint(hot, light)), (1.0, faint(low, light))];
            self.cv.fill(&shape, &Paint::Grad(y, y + h, &stops));
        } else {
            self.fill(&shape, faint(cold, 0.95));
        }
        if pressed {
            let flash = 0.25 + 0.25 * (self.t * 30.0).sin();
            self.fill(&shape, faint(INK, flash));
        }
        let (edge, thick) = if on {
            (hot_edge, 1.1)
        } else {
            (cold_edge, 0.8)
        };
        self.stroke(&shape, thick, edge);
        let label = &self.art.ready[word as usize];
        let (lw, lh) = (label.width as f32, label.height as f32);
        let at = [
            x + (w - lw * k) / 2.0,
            y + (h - lh * k) / 2.0,
            lw * k,
            lh * k,
        ];
        self.shop_scaled(label, at, 1.0);
        if on {
            self.corners(x, y, w, h, CURSOR);
        }
    }

    /// *Quit the battle?* : la boîte de nos questions ; un clic répond. (La DS n'a pas de stylet
    /// ici : *No* est B ; *Yes* est A, ou la croix quand *No* est choisi.)
    pub(super) fn ready_question(&mut self, text: &str, yes: bool) {
        use hadron_sim::Buttons as B;
        self.hits.clear();
        let (cx, by) = self.notice(text);
        let held = if yes { B::A } else { B::RIGHT };
        for (left, label, on, key) in [(-64.0, "No", !yes, B::B), (8.0, "Yes", yes, held)] {
            let at = [cx + left, by, 56.0, 14.0];
            self.button(at, label, MID, on);
            self.hit(at, HitTarget::Key(key.bits()));
        }
    }
}

/// Pour les juges : ce qui déborde (la description, le nom).
#[cfg(test)]
pub(crate) fn ready_overflow(v: &ReadyValues, art: &HudArt) -> Vec<String> {
    let mut out = Vec::new();
    let lines = v.text.lines().count();
    let wide = super::text_size(&v.text, art).0 * MID;
    if wide > TEXT[2] - 12.0 || lines > 3 {
        out.push(format!("{:?} : {wide} × {lines}", v.text));
    }
    let name = super::text_size(&v.name, art).0 * MID;
    if name > NAME_WIDTH {
        out.push(format!("{:?} : {name}", v.name));
    }
    out
}
