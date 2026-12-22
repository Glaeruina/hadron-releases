//! L'arcade (`ArcadeRun`, 12.5, EXP-073) : le score des combats, le classement, les trophées.
//!
//! Description et preuves : `docs/re/systems/arcade.md`.
//!
//! Image : une borne d'arcade. Chaque combat gagné donne une note (les PV restants, le temps
//! restant, le plus gros combo), réduite si le Robo porte des pièces illégales ; les cinq notes
//! s'additionnent, le total est multiplié selon le nombre de pièces différentes employées ; puis
//! chaque trophée dont le seuil est atteint pour la première fois sur ce parcours rapporte son
//! gain.
//!
//! Ici, seulement les règles (sans dessin ni temps) ; le parcours et ses fiches viennent de
//! `hadron_assets`.

use crate::rewards::Fight;

/// Les places de la liste des pièces employées pendant une séance (`S + 0x30`, 12 octets
/// chacune) [CRA][code lu].
pub const PART_SLOTS: usize = 25;

/// Le corps dont l'emploi seul, sur le parcours 10, pose le drapeau `0x400`
/// (`ArcadeEndPanelComputeScore`, texte `SP_04`) [CRA][code lu].
const ONLY_BODY: &str = "SP_04";

/// Le détail du score d'un combat (`ArcadeEndPanelComputeScore`, panneau `V + 0x3840` à
/// `V + 0x385C`), tel que le panneau l'affiche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FightScore {
    /// Nos PV ramenés sur 1 000 (`+0x3840`) et leurs points (`+0x3844`).
    pub hp: i32,
    pub hp_points: i32,
    /// Le temps restant en dixièmes de seconde (`+0x3848`) et ses points (`+0x384C`).
    pub tenths: i32,
    pub time_points: i32,
    /// Le plus gros combo (`+0x3850`) et ses points (`+0x3854`).
    pub combo: i32,
    pub combo_points: i32,
    /// Le nombre de pièces illégales portées (`+0x3858`) et le taux en % (`+0x385C`).
    pub illegal: i32,
    pub rate: i32,
    /// Le score du combat (rangé dans la séance).
    pub score: i32,
}

/// Le score d'un combat de l'arcade [CRA][code lu ; CONFIRMÉ EXP-073 : arcade_win,
/// arcade_real]. Une défaite (`won` faux) vaut 0 partout. Sinon : PV × 30 (+ 10 000 à
/// 1 000 PV), le temps restant (la durée de la fiche × 30 − `fight.duration` pas, en dixièmes
/// de seconde, tronqués) × 10, le combo × 30, le tout × le taux des pièces illégales.
pub fn fight_score(won: bool, fight: &Fight, time_limit: i32, illegal: usize) -> FightScore {
    if !won {
        return FightScore::default();
    }
    let hp = fight.hp_1000;
    let hp_points = hp * 30 + if hp == 1000 { 10_000 } else { 0 };
    // Div32Signed : la division du jeu tronque vers zéro, comme `/` et `%` de Rust.
    let left = time_limit * 30 - fight.duration;
    let tenths = left / 30 * 10 + left % 30 * 100 / 30 / 10;
    let combo = fight.best_combo;
    let rate = [100, 70, 65, 60, 55, 50][illegal.min(5)];
    let sum = (hp_points + tenths * 10 + combo * 30).wrapping_mul(100);
    FightScore {
        hp,
        hp_points,
        tenths,
        time_points: tenths * 10,
        combo,
        combo_points: combo * 30,
        illegal: illegal as i32,
        rate,
        score: sum.wrapping_mul(rate) / 10_000,
    }
}

/// La séance d'un parcours (la fiche `S`, `0x1BC` octets, sur la pile de `GameFlowLoop`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Le parcours (`S + 0`, depuis 0).
    pub course: usize,
    /// Les combats joués (`S + 4`), gagnés ou non.
    pub fought: usize,
    /// Le score de chaque combat (`S + 8 + 4 n`).
    pub scores: [i32; 5],
    /// Les pièces employées dans les combats gagnés, sans doublon (`S + 0x30`, 25 places).
    pub parts: Vec<String>,
    /// Aucun combat gagné avec un autre corps que `SP_04` (`S + 0x1B4`, 1 au départ).
    pub only_body: bool,
}

impl Session {
    /// Une séance neuve sur le parcours `course` (`ArcadeModeRun` : `S` effacée, `+0x1B4` = 1).
    pub fn new(course: usize) -> Self {
        Self {
            course,
            fought: 0,
            scores: [0; 5],
            parts: Vec::new(),
            only_body: true,
        }
    }

    /// La fin d'un combat : son score rangé à la place du combat ; s'il est gagné, ses cinq
    /// pièces ajoutées à la liste (sans doublon, 25 places au plus) et le drapeau du corps ;
    /// puis le combat compté [CRA][code lu ; CONFIRMÉ EXP-073 : arcade_win, arcade_lost].
    pub fn record_fight(&mut self, won: bool, score: i32, loadout: &[String; 5]) {
        if let Some(s) = self.scores.get_mut(self.fought) {
            *s = score;
        }
        if won {
            if loadout[0] != ONLY_BODY {
                self.only_body = false;
            }
            for name in loadout {
                if !self.parts.contains(name) && self.parts.len() < PART_SLOTS {
                    self.parts.push(name.clone());
                }
            }
        }
        self.fought += 1;
    }
}

/// Le total du classement (`ArcadeResultsCompute`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Results {
    /// La somme des scores des combats joués (`S + 0x24`).
    pub sum: i32,
    /// Le nombre de pièces employées (`S + 0x2C`).
    pub parts: usize,
    /// Le multiplicateur, en dixièmes (`S + 0x1B8`).
    pub multiplier: i32,
    /// Le total (`S + 0x28`).
    pub total: i32,
}

/// Le multiplicateur selon le nombre de pièces employées : au moins 5, 11, 16, 21, 25, 35 →
/// × 1,0, 1,2, 1,6, 2,2, 3,0, 3,0 ; moins de 5 : × 1,0 [CRA][code lu ; CONFIRMÉ EXP-073 :
/// 5 pièces → × 1,0].
const MULTIPLIERS: [(usize, i32); 6] = [(5, 10), (11, 12), (16, 16), (21, 22), (25, 30), (35, 30)];

/// Le total d'une séance [CRA][code lu ; CONFIRMÉ EXP-073 : arcade_win].
pub fn results(s: &Session) -> Results {
    let sum = s.scores[..s.fought.min(5)].iter().sum::<i32>();
    let parts = s.parts.len();
    let multiplier = MULTIPLIERS
        .iter()
        .rev()
        .find(|(at_least, _)| *at_least <= parts)
        .map_or(10, |(_, m)| *m);
    Results {
        sum,
        parts,
        multiplier,
        total: sum.wrapping_mul(multiplier) / 10,
    }
}

/// Le plafond d'un record (`ArcadeBestScoreSet`) [CRA][code lu].
pub const BEST_SCORE_MAX: i32 = 9_999_999;

/// Un trophée remis au classement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trophy {
    /// Le n° du bit dans les drapeaux du parcours : 1 l'or, 2 l'argent, 3 le bronze.
    pub bit: u8,
    /// Le gain de la fiche, en centimes.
    pub award: i32,
}

impl Trophy {
    /// L'argent vraiment ajouté : le gain compté deux fois, par la remise (`ArcadeTrophyAward`)
    /// puis par le texte de l'argent (`ArcadeResultsText`, pas `0xB`) [CRA][code lu ; CONFIRMÉ
    /// EXP-073 : arcade_win, les trois trophées].
    pub fn money(&self) -> i32 {
        2 * self.award
    }
}

/// Les trophées que le classement remet, dans l'ordre (`ArcadeTrophyNext`, un par appui) : à
/// chaque fois le premier, du bronze à l'or, dont le seuil est atteint et le bit pas encore
/// posé dans les drapeaux du parcours `flags` (mis à jour) [CRA][code lu ; CONFIRMÉ EXP-073 :
/// arcade_win, bronze, argent, or].
pub fn trophies(
    total: i32,
    thresholds: &[i32; 4],
    awards: &[i32; 4],
    flags: &mut u8,
) -> Vec<Trophy> {
    let mut out = Vec::new();
    while let Some(bit) = (1..=3u8)
        .rev()
        .find(|&b| thresholds[b as usize] <= total && *flags & (1 << b) == 0)
    {
        *flags |= 1 << bit;
        out.push(Trophy {
            bit,
            award: awards[bit as usize],
        });
    }
    out
}

/// Les drapeaux de l'arcade (partie + `0x2EEC`) après un parcours (`ArcadeModeRun`,
/// `ArcadeResultsCompute`, `ArcadeResultsRun`) : `won` les cinq combats gagnés ;
/// `course_flags` les drapeaux des dix parcours, déjà mis à jour par les trophées
/// [CRA][code lu].
pub fn arcade_flags(mut flags: u16, s: &Session, won: bool, course_flags: &[u8; 10]) -> u16 {
    if !won {
        return flags;
    }
    // Le parcours 10 fini avec le seul corps SP_04.
    if s.only_body && s.course == 9 {
        flags |= 0x400;
    }
    // Plus de 6 parcours avec l'or.
    if course_flags.iter().filter(|f| *f & 2 != 0).count() > 6 {
        flags |= 0x800;
    }
    // Les parcours 5 à 9 finis ouvrent le suivant.
    if (4..9).contains(&s.course) {
        flags |= 1 << (s.course + 1);
    }
    flags
}

/// Le résultat que la commande `ArcadeRun` range dans sa variable (`GameFlowLoop`, état `0xC`) :
/// le n° du parcours + 1 après cinq victoires, sinon −1 ; 0 quand on sort du choix du parcours
/// sans jouer [CRA][code lu].
pub fn run_result(course: usize, won: bool) -> i32 {
    if won { course as i32 + 1 } else { -1 }
}

/// L'état de l'écran du choix du parcours (`V + 8`) : la liste.
pub const LIST: i32 = 6;
/// L'état de l'écran du choix du parcours (`V + 8`) : la question « OK? ».
pub const QUESTION: i32 = 0xB;

/// L'écran du choix du parcours, sa logique (`ArcadeCourseSelectInput`, un appel par tour)
/// [CRA][code lu ; relevés EXP-073 : A, A (Yes) et B].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CourseSelect {
    /// L'état (`V + 8`) : [`LIST`] ou [`QUESTION`].
    pub state: i32,
    /// Les parcours proposés (`V + 0xC`), le curseur (`+0x10`), la ligne du haut (`+0x14`), les
    /// lignes visibles (`+0x18`, 3 au plus).
    pub count: i32,
    pub cursor: i32,
    pub top: i32,
    pub visible: i32,
    /// La liste à redessiner (`+0x58`).
    pub redraw: bool,
    /// La boîte de la question qui s'ouvre ou se ferme (`+0x5C`).
    pub box_moving: bool,
    /// Le choix de la question (`+0x60`) : `false` *Yes*, `true` *No*.
    pub no: bool,
    /// Le parcours confirmé (`+0x64`, rendu par `ArcadeCourseSelectRun`).
    pub confirmed: bool,
    /// La sortie demandée (`+0x68` = 3).
    pub leaving: bool,
    /// Les sons communs du tour (7 valider, 8 revenir, 9 bouger).
    pub sounds: Vec<u8>,
    /// Amélioration PC (13.6, l'écran au large) : ce que la souris désigne (un parcours ; déjà visé,
    /// il vaut A ; la molette), pris au tour ; et la première des [`WIDE_ROWS`] lignes montrées.
    pub picked: Option<crate::garage::Pick>,
    pub wide_top: i32,
    /// L'écran au large est montré : sa question a ses réponses côte à côte, *No* à gauche ; gauche et
    /// droite les choisissent, en plus de haut et bas.
    pub wide: bool,
}

/// Les parcours que la liste au large montre (la DS : 3).
pub const WIDE_ROWS: i32 = 5;

impl CourseSelect {
    /// L'écran ouvert sur `count` parcours (`ArcadeCoursesLoad`).
    pub fn new(count: usize) -> Self {
        let count = count as i32;
        Self {
            state: LIST,
            count,
            cursor: 0,
            top: 0,
            visible: count.min(3),
            redraw: true,
            box_moving: false,
            no: false,
            confirmed: false,
            leaving: false,
            sounds: Vec::new(),
            picked: None,
            wide_top: 0,
            wide: false,
        }
    }

    /// Ce que la souris désigne dans la liste ; vrai : le parcours visé, encore (A).
    fn pick(&mut self, picked: crate::garage::Pick) -> bool {
        use crate::garage::Pick;
        let to = match picked {
            Pick::Line(n) => n as i32,
            Pick::Step(by) => (self.cursor + by).min(self.count - 1).max(0),
            _ => return false,
        };
        if to == self.cursor {
            return matches!(picked, Pick::Line(_));
        }
        if (0..self.count).contains(&to) {
            self.cursor = to;
            self.top = self.top.clamp((to + 1 - self.visible).max(0), to);
            self.redraw = true;
            self.sounds.push(9);
        }
        false
    }

    /// Un tour. `busy` : l'effet de fond du bas en cours (`BgEffectGetState(1, 4)`) ou la sortie
    /// commencée (`V + 0xF0`) : la manette n'est pas lue.
    pub fn step(&mut self, pad: &mut crate::adventure::Pad, busy: bool) {
        use crate::adventure::keys::{A, B, DOWN, LEFT, RIGHT, UP};
        const REPEAT: (u16, u16) = (8, 0x14);
        self.sounds.clear();
        let (mut box_moves, mut leave) = (false, false);
        let picked = (self.picked.take()).filter(|_| !busy && self.state == LIST);
        let confirmed = picked.is_some_and(|p| self.pick(p));
        if !busy {
            // `PadKeyRepeat` est appelée dès que la flèche est tenue (elle remet son compteur).
            let (mut up, mut down) = (false, false);
            if pad.held & UP != 0 {
                up = pad.repeat(UP, REPEAT.0, REPEAT.1) || pad.pressed & UP != 0;
            } else if pad.held & DOWN != 0 {
                down = pad.repeat(DOWN, REPEAT.0, REPEAT.1) || pad.pressed & DOWN != 0;
            }
            if self.state == LIST {
                if pad.pressed & A != 0 || confirmed {
                    box_moves = true;
                    self.state = QUESTION;
                    self.sounds.push(7);
                }
                if pad.pressed & B != 0 {
                    leave = true;
                    self.confirmed = false;
                    self.sounds.push(8);
                }
                if up {
                    self.cursor -= 1;
                    if self.cursor < 0 {
                        // Au bord : la liste boucle sur un appui neuf, pas sur une répétition.
                        if pad.pressed & UP == 0 {
                            self.cursor += 1;
                        } else {
                            self.cursor = self.count - 1;
                            self.top = self.count - self.visible;
                            self.sounds.push(9);
                        }
                    } else {
                        self.sounds.push(9);
                    }
                    if self.cursor < self.top {
                        self.top -= 1;
                    }
                    self.redraw = true;
                }
                if down {
                    self.cursor += 1;
                    if self.cursor < self.count {
                        self.sounds.push(9);
                    } else if pad.pressed & DOWN == 0 {
                        self.cursor -= 1;
                    } else {
                        self.cursor = 0;
                        self.top = 0;
                        self.sounds.push(9);
                    }
                    if self.top + self.visible <= self.cursor {
                        self.top += 1;
                    }
                    self.redraw = true;
                }
            } else {
                if pad.pressed & A != 0 {
                    if self.no {
                        box_moves = true;
                        self.state = LIST;
                        self.sounds.push(8);
                    } else {
                        leave = true;
                        self.confirmed = true;
                        self.sounds.push(7);
                    }
                }
                if pad.pressed & B != 0 {
                    box_moves = true;
                    self.state = LIST;
                    self.sounds.push(8);
                }
                let side = |key: u16| self.wide && pad.pressed & key != 0;
                if up || down || (side(LEFT) && !self.no) || (side(RIGHT) && self.no) {
                    self.no = !self.no;
                    self.sounds.push(9);
                }
            }
        }
        let first = (self.cursor + 1 - WIDE_ROWS).max(0);
        self.wide_top = self.wide_top.clamp(first, self.cursor.max(first));
        // La boîte qui bouge l'emporte sur la sortie demandée au même tour.
        if box_moves {
            self.box_moving = true;
            self.no = false;
        } else if leave {
            self.leaving = true;
        }
    }
}

/// Le nombre de parcours proposés (`ArcadeCoursesLoad`) : les bits des drapeaux de l'arcade
/// posés depuis le bit 0, sans trou, 10 au plus [CRA][code lu ; CONFIRMÉ EXP-073 : 1 → un
/// parcours].
pub fn open_courses(flags: u16) -> usize {
    (0..10).take_while(|b| flags & (1 << b) != 0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fight(hp_1000: i32, duration: i32, best_combo: i32) -> Fight {
        Fight {
            hp_1000,
            duration,
            best_combo,
            parts: 0,
            illegal: false,
        }
    }

    #[test]
    fn the_relevé_scores_come_out() {
        // arcade_win, combats 1 et 2 ; arcade_real, combat 1 (panneau du jeu : P).
        assert_eq!(fight_score(true, &fight(1000, 14, 0), 120, 0).score, 51_950);
        let s = fight_score(true, &fight(970, 255, 0), 120, 0);
        assert_eq!((s.hp_points, s.tenths, s.score), (29_100, 1115, 40_250));
        let s = fight_score(true, &fight(454, 2494, 172), 120, 0);
        assert_eq!((s.tenths, s.combo_points, s.score), (368, 5160, 22_460));
        assert_eq!(
            fight_score(false, &fight(0, 25, 0), 120, 0),
            FightScore::default()
        );
    }

    #[test]
    fn illegal_parts_cut_the_score() {
        let s = fight_score(true, &fight(1000, 14, 0), 120, 2);
        assert_eq!((s.rate, s.score), (65, 51_950 * 65 / 100));
    }

    #[test]
    fn trophies_come_from_bronze_to_gold_once() {
        let (t, a) = (
            [999_000, 135_000, 115_000, 100_000],
            [20_000, 4000, 3500, 3000],
        );
        let mut flags = 0;
        let got = trophies(192_150, &t, &a, &mut flags);
        assert_eq!(got.iter().map(|x| x.bit).collect::<Vec<_>>(), [3, 2, 1]);
        assert_eq!(got.iter().map(Trophy::money).sum::<i32>(), 21_000);
        assert_eq!(flags, 0xE);
        assert!(trophies(192_150, &t, &a, &mut flags).is_empty());
        let mut flags = 0;
        assert_eq!(trophies(110_000, &t, &a, &mut flags).len(), 1);
    }

    #[test]
    fn the_course_select_answers_like_the_relevés() {
        use crate::adventure::{Pad, keys};
        let tap = |s: &mut CourseSelect, pad: &mut Pad, k: u16| {
            pad.read(k, 1);
            s.step(pad, false);
            pad.read(0, 1);
            s.step(pad, false);
        };
        // A, A : la question, puis Yes (arcade_win).
        let (mut s, mut pad) = (CourseSelect::new(1), Pad::default());
        tap(&mut s, &mut pad, keys::A);
        assert_eq!((s.state, s.box_moving, s.leaving), (QUESTION, true, false));
        tap(&mut s, &mut pad, keys::A);
        assert_eq!((s.confirmed, s.leaving, s.cursor), (true, true, 0));
        // B sur la liste : sortie sans parcours (arcade_back).
        let (mut s, mut pad) = (CourseSelect::new(1), Pad::default());
        tap(&mut s, &mut pad, keys::B);
        assert_eq!((s.confirmed, s.leaving), (false, true));
        // Trois parcours : haut boucle sur un appui neuf, la ligne du haut suit.
        let (mut s, mut pad) = (CourseSelect::new(5), Pad::default());
        tap(&mut s, &mut pad, keys::UP);
        assert_eq!((s.cursor, s.top), (4, 2));
        tap(&mut s, &mut pad, keys::DOWN);
        assert_eq!((s.cursor, s.top), (0, 0));
    }

    #[test]
    fn the_multiplier_follows_the_part_count() {
        let mut s = Session::new(0);
        let names = |k: usize| std::array::from_fn(|n| format!("p{}", 5 * k + n));
        for k in 0..3 {
            s.record_fight(true, 100, &names(k));
        }
        assert_eq!(
            results(&s),
            Results {
                sum: 300,
                parts: 15,
                multiplier: 12,
                total: 360
            }
        );
        // Une défaite : score 0, aucune pièce, mais le combat compte.
        s.record_fight(false, 0, &names(9));
        assert_eq!((s.fought, s.parts.len()), (4, 15));
    }
}
