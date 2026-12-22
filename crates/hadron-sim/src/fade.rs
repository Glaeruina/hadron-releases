//! Le fondu de luminosité d'un écran (`ScreenFade*`, EXP-067) : celui des écrans des menus.
//!
//! Image : un variateur de lumière. Le niveau va de −16 (noir) ou +16 (blanc) à 0 (l'image
//! normale) pour une entrée, ou de 0 à ±16 pour une sortie, d'un pas fixe à chaque tour. Le
//! client règle la luminosité de l'écran (`MASTER_BRIGHT`) d'après ce niveau.

/// Un pas de l'entrée ou de la sortie, en 20.12 : 1/8 de la luminosité (`0x2000`), celui de
/// l'écran System.
pub const STEP_EIGHTH: i32 = 0x2000;

/// Un fondu (structure `ScreenFade` de l'atlas, `0x30` octets) `[CRA][code lu ; CONFIRMÉ
/// EXP-067]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenFade {
    /// 0 le moteur A (l'écran du bas), 1 le moteur B (celui du haut).
    pub screen: u8,
    pub active: bool,
    /// Vrai pour une sortie (vers ±16), faux pour une entrée (vers 0).
    pub out: bool,
    /// Vrai pour le blanc, faux pour le noir.
    pub white: bool,
    /// Le pas par tour (20.12, signé).
    pub step: i32,
    /// Le niveau (20.12) : −16 noir … 0 … +16 blanc.
    pub level: i32,
    /// Tours d'attente avant de commencer.
    pub delay: i32,
    /// Répétitions restantes d'une entrée.
    pub repeats: i32,
}

impl ScreenFade {
    /// `ScreenFadeInit` : au repos, niveau +16, sens « sortie ».
    pub fn new(screen: u8) -> Self {
        Self {
            screen,
            active: false,
            out: true,
            white: false,
            step: 1,
            level: 0x10000,
            delay: 0,
            repeats: 0,
        }
    }

    /// Au repos après une entrée, l'écran allumé (niveau 0) : une carte prise en cours de jeu.
    pub fn lit(screen: u8) -> Self {
        Self {
            level: 0,
            out: false,
            ..Self::new(screen)
        }
    }

    /// `ScreenFadeStart(sortie, blanc, pas, 0, 0)` (`ScreenFadeStartSimple`) : ne fait rien si
    /// un fondu est en cours, ni s'il est déjà au but (une entrée depuis 0, une sortie depuis
    /// un niveau non nul). Rend faux quand le but est déjà atteint : au repos, comme ci-dessus ;
    /// en cours, une sortie noire arrivée à −16 (ou blanche à +16) `[CRA][code lu ; CONFIRMÉ
    /// EXP-067]`.
    pub fn start(&mut self, out: bool, white: bool, step: i32) -> bool {
        if self.active {
            // (Pour une entrée en cours, le jeu compare le niveau rangé par le dernier pas de tous
            // les fondus, `0x020C80CC`, ici le sien. Sans effet : aucun appel du jeu ne lit le
            // résultat dans ce cas ; les trois qui le lisent demandent une sortie, ou aucun fondu
            // en cours, `0x02138E84`, `0x0213B7BC`, `0x021417AC` `[CRA][code lu]`.)
            let whole = self.level >> 12;
            return !((!out && self.level == 0)
                || (out && !white && whole == -0x10)
                || (white && whole == 0x10));
        }
        self.delay = 0;
        self.repeats = 0;
        self.step = step;
        if out {
            if self.level != 0 {
                return false;
            }
            // Vers le noir : le pas descend.
            if !white {
                self.step = -self.step;
            }
        } else {
            if self.level == 0 {
                return false;
            }
            // Une entrée part du noir (−16), ou du blanc (+16) en descendant.
            self.level = -0x10000;
            if white {
                self.level = 0x10000;
                self.step = -self.step;
            }
        }
        self.active = true;
        self.out = out;
        self.white = white;
        true
    }

    /// `ScreenFadeStart(sortie, blanc, pas, attente, 0)` : comme [`ScreenFade::start`], avec
    /// `delay` tours d'attente avant le premier pas (un fondu déjà en cours n'est pas relancé)
    /// (EXP-072 : la sortie d'une carte par un passage).
    pub fn start_after(&mut self, out: bool, white: bool, step: i32, delay: i32) -> bool {
        let fresh = !self.active;
        let started = self.start(out, white, step);
        if fresh && started {
            self.delay = delay;
        }
        started
    }

    /// `ScreenFadeStep` : un tour ; rend vrai à la fin du fondu. Le niveau lu par la luminosité
    /// est [`ScreenFade::brightness`] **avant** ce tour (le jeu la règle, puis avance).
    pub fn step(&mut self) -> bool {
        if self.delay != 0 {
            self.delay -= 1;
            return false;
        }
        if !self.active {
            return false;
        }
        self.level += self.step;
        if !self.out {
            // Une entrée finit quand le niveau franchit 0 (par en bas pour le noir).
            let crossed = if self.white {
                self.level >> 12 < 1
            } else {
                self.level >> 12 >= 0
            };
            if crossed {
                self.level = 0;
                if self.repeats == 0 {
                    self.active = false;
                } else {
                    self.repeats -= 1;
                }
                return true;
            }
            false
        } else {
            let whole = self.level >> 12;
            if !(-0x10..=0x10).contains(&whole) {
                self.level = whole.signum() * 0x10000;
                self.active = false;
                return true;
            }
            false
        }
    }

    /// La luminosité de l'écran (−16 à +16), le niveau en entier.
    pub fn brightness(&self) -> i32 {
        self.level >> 12
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_entry_takes_eight_tours() {
        let mut fade = ScreenFade::new(0);
        fade.start(false, false, STEP_EIGHTH);
        assert_eq!(fade.level, -0x10000);
        let tours = (1..).find(|_| fade.step()).unwrap();
        assert_eq!((tours, fade.level, fade.active), (8, 0, false));
    }

    #[test]
    fn a_black_exit_stops_at_minus_sixteen() {
        let mut fade = ScreenFade::new(1);
        fade.level = 0;
        fade.start(true, false, STEP_EIGHTH);
        let tours = (1..).find(|_| fade.step()).unwrap();
        assert_eq!((tours, fade.level, fade.active), (9, -0x10000, false));
    }
}
