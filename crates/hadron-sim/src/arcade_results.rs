//! Les résultats de l'arcade (`ArcadeResultsRun`) : la page *Score* de l'écran d'avant-combat
//! (mode 1) et le classement de fin de parcours (mode 3) `[CRA][code lu ; CONFIRMÉ EXP-073 :
//! captures de arcade_score]`.
//!
//! Image : un tableau d'affichage. Sept lignes (les cinq combats, les pièces employées, le
//! total) ; au classement chaque valeur monte de zéro en 30 tours, un appui sur A les pose
//! d'un coup ; puis chaque trophée mérité entre en tournant, avec son gain. La page *Score*
//! pose tout d'un coup et attend B.

use crate::adventure::Pad;
use crate::adventure::keys::{A, B};
use crate::arcade::{Results, Session, results};
use crate::arcade_screen::Screen;
use crate::bg_effect::state as fx;

/// Les tours de la montée d'une valeur (`0x1E`).
const COUNT_TOURS: i32 = 30;
/// La place de départ du trophée (`V + 0x88` = `0x19`), en unités de la scène 3D.
pub const TROPHY_AWAY: i32 = 0x19;
/// Les tours de la médaille grossie (`V + 0x383C` = `0x10`).
const MEDAL_TOURS: i32 = 0x10;

/// Une écriture de texte demandée au dessin, dans l'ordre du tour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextOp {
    /// Moteur A : la page effacée, puis « Award » et ce gain (`ArcadeResultsText`).
    Award(i32),
    /// Moteur A : la fiche des trophées du parcours (`ArcadeCourseSheetTextDraw`).
    Sheet,
    /// La dernière case de texte d'un moteur fermée (`TextSlotCloseLast` ; 0 : A, 1 : B).
    CloseLast(usize),
    /// Moteur B : la ligne `line` (0 à 4 les combats, 5 les pièces, 6 le total) avec la valeur
    /// montrée ; `twice` : une case de plus ouverte avant d'écrire (la ligne des pièces finie).
    Line {
        line: usize,
        value: i32,
        twice: bool,
    },
    /// Le texte d'un moteur effacé (0 : A, 1 : B).
    Clear(usize),
}

/// L'écran des résultats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultsScreen {
    pub base: Screen,
    pub session: Session,
    pub results: Results,
    /// Les seuils et les gains de la fiche du parcours (n° 1 l'or, 2 l'argent, 3 le bronze).
    pub thresholds: [i32; 4],
    pub awards: [i32; 4],
    /// Les trophées acquis du parcours (la partie, mise à jour par les remises).
    pub flags: u8,
    /// La ligne qui monte (`V + 0x382C`), son compteur (`+0x3830`), l'état (`+0x3834` : 0
    /// l'attente, 1 la montée, 2 tout d'un coup, 3 fini).
    pub line: i32,
    pub counter: i32,
    pub state: i32,
    /// Le fondu d'entrée fini : la boucle lit la manette.
    started: bool,
    /// Un trophée entre : la manette n'est pas lue (`local_34`).
    entering: bool,
    /// Le trophée en 3D : son modèle (`ITM00` le bronze à `ITM02` l'or), son état (`V + 0x6C` :
    /// 1 montré, 2 il sort), sa place (`+0x88`), son lacet, le bandeau du moteur A (`+0xA4`).
    pub model: u8,
    pub trophy_state: u8,
    pub trophy_x: i32,
    pub trophy_yaw: u16,
    pub banner_x: i32,
    /// Le gain du dernier trophée (`+0x70`), un trophée remis (`+0x90`), la médaille grossie
    /// (son masque `+0x3838`, son compteur `+0x383C`).
    pub award: i32,
    awarded: bool,
    medal: u8,
    medal_clock: i32,
    /// Ce que le tour laisse : les écritures, les sons communs, l'argent ajouté à la partie
    /// (centimes), le modèle à charger, l'échelle des quatre médailles à dessiner.
    pub ops: Vec<TextOp>,
    pub sounds: Vec<u8>,
    pub money: i32,
    pub new_model: Option<u8>,
    pub medals: [Option<i32>; 4],
}

impl ResultsScreen {
    /// L'écran ouvert (`mode` 1 ou 3) sur la séance `session`, avec la fiche du parcours et ses
    /// trophées acquis.
    pub fn new(
        mode: u8,
        session: &Session,
        thresholds: [i32; 4],
        awards: [i32; 4],
        flags: u8,
    ) -> Self {
        let results = results(session);
        // Le trophée montré d'abord : le meilleur dont le seuil est atteint (`ITM00` sinon).
        let model = (0..4u8)
            .find(|&u| thresholds[usize::from(u)] <= results.total)
            .map_or(0, |u| 3 - u);
        Self {
            base: Screen::open(mode),
            session: session.clone(),
            results,
            thresholds,
            awards,
            flags,
            line: 0,
            counter: 0,
            state: if mode == 3 { 1 } else { 2 },
            started: false,
            entering: false,
            model: if mode == 3 { model } else { 0 },
            trophy_state: 0,
            trophy_x: TROPHY_AWAY,
            trophy_yaw: 0x800,
            banner_x: 0x100,
            award: 0,
            awarded: false,
            medal: 0,
            medal_clock: 0,
            ops: Vec::new(),
            sounds: Vec::new(),
            money: 0,
            new_model: None,
            medals: [None; 4],
        }
    }

    /// Le trophée est-il dessiné ce tour (`ArcadeTrophyDraw` : au classement, dès la fin du fondu
    /// d'entrée) ?
    pub fn trophy_drawn(&self) -> bool {
        self.started && self.base.mode == 3
    }

    /// Le haut de la fenêtre qui cache les lignes des combats pas encore joués (`SetWin0B`).
    pub fn window_top(&self) -> i32 {
        self.session.fought as i32 * 0x14 + 0x20
    }

    /// Un trophée mérité pas encore remis : le n° de son bit (3 le bronze d'abord).
    fn next_trophy(&self) -> Option<u8> {
        (1..=3u8).rev().find(|&u| {
            self.thresholds[usize::from(u)] <= self.results.total && self.flags & (1 << u) == 0
        })
    }

    /// Un tour de la boucle ; rend vrai au dernier.
    pub fn tour(&mut self, pad: &Pad) -> bool {
        self.ops.clear();
        self.sounds.clear();
        self.money = 0;
        self.new_model = None;
        let last = self.base.over();
        let lower = &self.base.fades[1];
        if !lower.active && !lower.out {
            self.started = true;
        }
        if self.started {
            self.base.effects_start();
            if self.base.mode == 3 {
                self.trophy_step(pad);
                // Le bandeau du moteur A glisse de 8 par tour : il entre jusqu'à 0, puis sort.
                if self.banner_x < 0 {
                    if self.banner_x > -0x100 {
                        self.banner_x -= 8;
                    }
                } else if self.banner_x > 0 {
                    self.banner_x = (self.banner_x - 8).max(0);
                }
            }
            if !self.entering && self.input(pad) {
                self.entering = true;
            }
        }
        // `BgEffectStepBoth(2)` : deux images par tour, quelle que soit sa durée.
        self.base.step_effects(2);
        self.text();
        self.base.step_fades();
        // `ArcadeResultsLowerCells` : les médailles acquises, la dernière grossie un moment.
        self.medals = [None; 4];
        if self.base.lower_idle() && !self.base.fades[1].active {
            for u in 0..4 {
                let bit = 1u8 << u;
                if self.flags & bit == 0 {
                    continue;
                }
                let mut scale = 0x1000;
                if self.medal & bit != 0 && self.medal_clock != 0 {
                    scale += self.medal_clock * 0x100;
                    self.medal_clock -= 1;
                }
                self.medals[u] = Some(scale);
            }
        }
        last
    }

    /// `ArcadeTrophyStep` : A passe au trophée suivant ou demande la sortie ; le trophée entre
    /// (sa place de `0x19` à 0), tourne sur place, sort (jusqu'à `−0x19`).
    fn trophy_step(&mut self, pad: &Pad) {
        if self.trophy_state == 1 && self.trophy_x == 0 {
            let more = self.line == 7 && self.medal_clock == 0 && self.next_trophy().is_some();
            if pad.pressed & A != 0 && self.base.request == 0 {
                if more {
                    self.trophy_state = 2;
                    self.base.fx[0].open(fx::CLOSE, 10, 0xC);
                    self.ops
                        .extend([TextOp::CloseLast(0), TextOp::CloseLast(0)]);
                } else {
                    self.sounds.push(7);
                    self.base.request = 3;
                }
            }
        } else if self.trophy_state == 2 && self.trophy_x == -TROPHY_AWAY {
            self.trophy_state = 0;
            self.entering = false;
        }
        let entering = self.trophy_state == 1 && self.trophy_x != 0 && self.entering;
        let leaving = self.trophy_state == 2 && self.trophy_x != -TROPHY_AWAY;
        if entering || leaving {
            self.trophy_x -= 1;
        } else if self.trophy_x == 0 {
            self.trophy_yaw = self.trophy_yaw.wrapping_add(0xFF00);
        }
    }

    /// `ArcadeResultsInput` ; rend vrai quand un trophée vient d'être remis.
    fn input(&mut self, pad: &Pad) -> bool {
        let given = self.state == 3 && self.base.mode == 3 && self.trophy_next();
        if self.base.mode == 1 {
            if pad.pressed & B != 0 && self.state == 3 {
                self.base.request = 3;
                self.sounds.push(8);
            }
        } else if pad.pressed & A != 0 && self.base.request == 0 {
            match self.state {
                3 if !self.awarded => {
                    self.base.request = 3;
                    self.sounds.push(7);
                }
                1 => {
                    self.state = 2;
                    self.sounds.push(7);
                }
                0 => {
                    self.state = 1;
                    self.sounds.push(7);
                }
                _ => {}
            }
        }
        given
    }

    /// `ArcadeTrophyNext`, `ArcadeTrophyAward` : le prochain trophée mérité, son bit posé, son
    /// gain ajouté, son modèle chargé (lacet remis à zéro), les cadres du moteur A rouverts.
    fn trophy_next(&mut self) -> bool {
        if self.line != 7 || self.medal_clock != 0 {
            return false;
        }
        let Some(u) = self.next_trophy() else {
            return false;
        };
        self.flags |= 1 << u;
        self.award = self.awards[usize::from(u)];
        self.money += self.award;
        self.medal = 1 << u;
        self.medal_clock = MEDAL_TOURS;
        self.model = 3 - u;
        self.new_model = Some(self.model);
        self.trophy_yaw = 0;
        self.trophy_x = TROPHY_AWAY;
        self.trophy_state = 1;
        self.sounds.push(0x26);
        if self.banner_x == 0 {
            self.banner_x = -1;
        }
        self.base.fx[0].open(fx::OPEN, 10, 0xC);
        self.awarded = true;
        true
    }

    /// `ArcadeResultsText` : le gain écrit (et ajouté une seconde fois) quand les cadres du
    /// moteur A finissent de s'ouvrir ; les lignes du moteur B ; les textes effacés pendant que
    /// ses cadres se ferment.
    fn text(&mut self) {
        if self.base.fx[0].state(4) == fx::OPENED {
            self.ops.push(TextOp::Award(self.award));
            self.money += self.award;
        }
        let state = self.base.fx[1].state(4);
        if matches!(state, fx::OPENED | fx::OFF) {
            if state == fx::OPENED && self.base.mode == 1 {
                self.ops.push(TextOp::Sheet);
            }
            self.score_text();
        }
        if (7..=9).contains(&state) {
            self.ops.push(TextOp::Clear(1));
            if self.base.mode == 1 {
                self.ops.push(TextOp::Clear(0));
            }
        }
    }

    /// `ArcadeResultsScoreText` : la ligne en cours réécrite avec sa valeur qui monte ; à
    /// l'état 2, toutes les lignes restantes d'un coup.
    fn score_text(&mut self) {
        if !(1..=2).contains(&self.state) {
            return;
        }
        if self.state == 2 && self.counter != 0 {
            self.ops.push(TextOp::CloseLast(1));
        }
        loop {
            if self.state == 2 {
                self.counter = COUNT_TOURS;
            } else if self.counter != 0 {
                self.ops.push(TextOp::CloseLast(1));
            }
            let line = self.line.max(0) as usize;
            let whole = match line {
                0..=4 => self.session.scores[line],
                5 => self.results.parts as i32,
                _ => self.results.total,
            };
            self.ops.push(TextOp::Line {
                line,
                value: whole.wrapping_mul(self.counter) / COUNT_TOURS,
                twice: line == 5 && self.counter >= COUNT_TOURS,
            });
            if self.counter < COUNT_TOURS {
                self.counter += 1;
                if self.counter % 3 == 0 {
                    self.sounds.push(0x14);
                }
            } else {
                self.counter = 0;
                self.line += 1;
                if self.line == 7 {
                    self.state = 3;
                    return;
                }
            }
            if self.state != 2 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La séance de `arcade_win` : cinq victoires, 5 pièces.
    fn won() -> Session {
        let mut s = Session::new(0);
        let loadout = ["SP_07", "gun001", "bomb001", "pod001", "leg001"].map(String::from);
        for score in [51950, 40250, 30880, 38760, 30310] {
            s.record_fight(true, score, &loadout);
        }
        s
    }

    const THRESHOLDS: [i32; 4] = [999_000, 135_000, 115_000, 100_000];
    const AWARDS: [i32; 4] = [20_000, 4_000, 3_500, 3_000];

    #[test]
    fn the_score_page_writes_all_lines_at_once_and_leaves_on_b() {
        let mut s = Session::new(0);
        s.record_fight(true, 51950, &["a", "b", "c", "d", "e"].map(String::from));
        let mut screen = ResultsScreen::new(1, &s, THRESHOLDS, AWARDS, 0);
        let mut pad = Pad::default();
        let mut lines = 0;
        let mut tours = 0;
        for tour in 0..200 {
            pad.read(if tour == 60 { B } else { 0 }, 1);
            let last = screen.tour(&pad);
            lines += screen
                .ops
                .iter()
                .filter(|op| matches!(op, TextOp::Line { .. }))
                .count();
            if last {
                tours = tour;
                break;
            }
        }
        assert_eq!(lines, 7);
        assert_eq!(screen.state, 3);
        assert_eq!(screen.money, 0);
        // B au tour 60, vue au tour suivant ; le fondu de sortie : 8 pas, vu fini après.
        assert_eq!(tours, 70);
    }

    #[test]
    fn the_ranking_gives_bronze_silver_gold_and_adds_each_award_twice() {
        let mut screen = ResultsScreen::new(3, &won(), THRESHOLDS, AWARDS, 0);
        assert_eq!(screen.results.total, 192_150);
        assert_eq!(screen.model, 2, "le meilleur trophée atteint d'abord");
        let mut pad = Pad::default();
        let (mut money, mut models, mut held) = (0, Vec::new(), false);
        for _ in 0..2000 {
            // A appuyée un tour sur deux : elle fait avancer tout l'écran.
            held = !held;
            pad.read(if held { A } else { 0 }, 1);
            let last = screen.tour(&pad);
            money += screen.money;
            models.extend(screen.new_model);
            if last {
                break;
            }
        }
        assert_eq!(models, [0, 1, 2], "bronze, argent, or");
        assert_eq!(screen.flags, 0b1110);
        assert_eq!(money, 2 * (3_000 + 3_500 + 4_000));
        assert!(screen.base.over());
    }
}
